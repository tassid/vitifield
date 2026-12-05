use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

use vitifield_rs::build_app;
use vitifield_rs::config::AppConfig;
use vitifield_rs::db::Database;
use vitifield_rs::services::meteo::compute_indices;
use vitifield_rs::services::vision::{generate_sample_vineyard_png, nms_iou, prepare_yolo_tensor_640, YoloDetection};

async fn read_json(resp: axum::response::Response) -> Value {
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

fn test_app() -> axum::Router {
    let db = Database::open_in_memory().unwrap();
    let cfg = AppConfig::from_env();
    build_app(db, cfg)
}

/// Numero esperado de ferramentas MCP (atualizado a cada sprint que adiciona ferramentas).
const EXPECTED_MCP_TOOLS: usize = 44;

#[tokio::test]
async fn test_health_openapi_docs_prometheus_and_parcels() {
    let app = test_app();
    let resp = app
        .clone()
        .oneshot(Request::builder().uri("/api/v1/health").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(resp.headers().contains_key("x-response-time-us"));
    let body = read_json(resp).await;
    assert_eq!(body["status"], "ok");
    assert_eq!(body["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(body["mcp_tools_count"], EXPECTED_MCP_TOOLS);
    assert_eq!(body["edge_nodes_count"], 2);
    assert_eq!(body["properties_count"], 1);
    assert_eq!(body["storage_backend"], "sqlite");

    // OpenAPI 3.1 JSON
    let spec_resp = app
        .clone()
        .oneshot(Request::builder().uri("/api/v1/openapi.json").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(spec_resp.status(), StatusCode::OK);
    let spec = read_json(spec_resp).await;
    assert_eq!(spec["openapi"], "3.1.0");
    assert!(spec["paths"]["/metrics"].is_object());
    assert!(spec["paths"]["/api/v1/field-logs"].is_object());

    // Prometheus /metrics
    let m_resp = app
        .clone()
        .oneshot(Request::builder().uri("/metrics").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(m_resp.status(), StatusCode::OK);
    let m_txt = String::from_utf8(m_resp.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(m_txt.contains("vitifield_http_requests_total"));
    assert!(m_txt.contains("vitifield_parcels_total 5"));

    // Interactive /docs page
    let docs_resp = app
        .clone()
        .oneshot(Request::builder().uri("/docs").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(docs_resp.status(), StatusCode::OK);

    let rp = app
        .oneshot(Request::builder().uri("/api/v1/parcels").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(rp.status(), StatusCode::OK);
    let parcels = read_json(rp).await;
    assert_eq!(parcels.as_array().unwrap().len(), 5);
}

#[tokio::test]
async fn test_jwt_auth_rbac_parcel_crud_and_field_logs_phi() {
    let app = test_app();

    // Unauthenticated parcel creation -> 401
    let unauth = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/parcels")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"code":"VF-TEST","name":"Teste","crop_type":"uva","cultivar":"Merlot","area_ha":3.5}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

    // Login seeded admin
    let login = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"email": "admin@vitifield.local", "password": "vitifield2026"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(login.status(), StatusCode::OK);
    let token = read_json(login).await["token"].as_str().unwrap().to_string();

    // Create & delete parcel
    let created = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/parcels")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::from(
                    json!({"code":"VF-UVA-06","name":"P6 Merlot","crop_type":"uva","cultivar":"Merlot","area_ha":3.8,"altitude_m":980}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::CREATED);
    let new_id = read_json(created).await["id"].as_str().unwrap().to_string();

    // Register field log with 14-day pre-harvest interval (carencia)
    let fl_post = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/field-logs")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::from(
                    json!({
                        "parcel_id": "p2",
                        "operation_type": "pulverizacao",
                        "product_name": "Mancozebe + Cobre",
                        "dose_per_ha": 260.0,
                        "unit": "L/ha",
                        "cost_brl_ha": 195.0,
                        "phi_days": 14,
                        "notes": "Controle preventivo de mildio"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(fl_post.status(), StatusCode::CREATED);
    let fl_body = read_json(fl_post).await;
    assert_eq!(fl_body["phi_active"], true);
    assert_eq!(fl_body["operator_email"], "admin@vitifield.local");

    // List field logs
    let fl_get = app
        .clone()
        .oneshot(Request::builder().uri("/api/v1/field-logs?parcel_id=p2").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(fl_get.status(), StatusCode::OK);
    assert!(!read_json(fl_get).await.as_array().unwrap().is_empty());

    // Delete created parcel
    let del = app
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v1/parcels/{new_id}"))
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_economics_kml_iot_alerts_csv_and_report() {
    let app = test_app();

    // Economics & ROI simulator
    let eco = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/economics/simulate")
                .header("content-type", "application/json")
                .body(Body::from(json!({"grape_price_brl_kg":6.0,"apple_price_brl_kg":3.4,"esp32_nodes_count":2}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(eco.status(), StatusCode::OK);
    let ebody = read_json(eco).await;
    assert_eq!(ebody["summary"]["parcels_evaluated"], 5);
    assert!(ebody["summary"]["vra_input_savings_brl"].as_f64().unwrap() > 1000.0);
    assert_eq!(ebody["summary"]["cloud_opex_oci_always_free_brl"], 0.0);

    // KML Google Earth prescription export
    let kml_r = app
        .clone()
        .oneshot(Request::builder().uri("/api/v1/prescriptions/p3/kml").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(kml_r.status(), StatusCode::OK);
    let kml_xml = String::from_utf8(kml_r.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(kml_xml.contains("<kml xmlns=\"http://www.opengis.net/kml/2.2\">"));
    assert!(kml_xml.contains("<Placemark>"));

    // Invalid X-API-Key rejected with 401
    let bad_key = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/iot/readings")
                .header("content-type", "application/json")
                .header("x-api-key", "chave_errada")
                .body(Body::from(json!({"parcel_id":"p5","temperature_c":-1.2,"relative_humidity_pct":95.0,"soil_moisture_pct":18.5}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_key.status(), StatusCode::UNAUTHORIZED);

    // Valid X-API-Key triggers 2 alerts
    let ok_iot = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/iot/readings")
                .header("content-type", "application/json")
                .header("x-api-key", "vf_iot_demo_key_2026")
                .body(Body::from(json!({"parcel_id":"p5","temperature_c":-1.2,"relative_humidity_pct":95.0,"soil_moisture_pct":18.5,"source":"esp32_vacaria_node_05"}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ok_iot.status(), StatusCode::OK);
    assert_eq!(read_json(ok_iot).await["alerts_triggered"].as_array().unwrap().len(), 2);

    // CSV export & HTML Report
    let csv_resp = app
        .clone()
        .oneshot(Request::builder().uri("/api/v1/iot/export.csv?parcel_id=p5").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(csv_resp.status(), StatusCode::OK);

    let rep_resp = app
        .oneshot(Request::builder().uri("/api/v1/parcels/p5/report").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(rep_resp.status(), StatusCode::OK);
}

#[test]
fn test_agrometeo_and_yolov8_tensor_nms() {
    let base_t = [4.0, 3.0, 1.5, -0.5, 5.0, 7.0, 11.0, 14.0, 16.5, 17.0, 15.0, 12.0];
    let base_rh = [94.0, 95.0, 96.0, 95.0, 92.0, 90.0, 90.0, 91.0, 90.0, 89.0, 92.0, 94.0];
    let base_r = [0.0, 0.5, 1.0, 0.0, 0.5, 1.2, 2.0, 1.5, 0.8, 0.2, 0.0, 0.0];
    let temps: Vec<f64> = base_t.iter().copied().cycle().take(48).collect();
    let rhs: Vec<f64> = base_rh.iter().copied().cycle().take(48).collect();
    let rains: Vec<f64> = base_r.iter().copied().cycle().take(48).collect();

    let idx = compute_indices(&temps, &rhs, &rains, None, None, None);
    assert_eq!(idx["chilling_hours_le_7_2"], 24);
    assert_eq!(idx["frost_risk"]["level"], "Critico");

    let sample = generate_sample_vineyard_png();
    let (tensor, meta) = prepare_yolo_tensor_640(&sample).unwrap();
    assert_eq!(tensor.len(), 3 * 640 * 640);
    assert!(meta.scale > 0.0);

    let dets = vec![
        YoloDetection { x1: 10.0, y1: 10.0, x2: 110.0, y2: 110.0, confidence: 0.92, class_id: 0 },
        YoloDetection { x1: 14.0, y1: 12.0, x2: 108.0, y2: 109.0, confidence: 0.80, class_id: 0 },
        YoloDetection { x1: 300.0, y1: 200.0, x2: 420.0, y2: 330.0, confidence: 0.88, class_id: 0 },
    ];
    let kept = nms_iou(dets, 0.45);
    assert_eq!(kept.len(), 2);
}

#[tokio::test]
async fn test_vision_optimizer_and_native_mcp_15_tools() {
    let app = test_app();

    let rpng = app
        .clone()
        .oneshot(Request::builder().method("POST").uri("/api/v1/vision/annotate?parcel_id=p2&use_sample=true").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(rpng.status(), StatusCode::OK);
    let png_bytes = rpng.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&png_bytes[0..4], b"\x89PNG");

    let list = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/mcp")
                .header("content-type", "application/json")
                .body(Body::from(json!({"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let lb = read_json(list).await;
    assert_eq!(lb["result"]["tools"].as_array().unwrap().len(), EXPECTED_MCP_TOOLS);

    let sim_call = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/mcp")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "jsonrpc":"2.0",
                        "id":2,
                        "method":"tools/call",
                        "params":{"name":"simular_margem_safra","arguments":{"esp32_nodes_count":2}}
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let sb = read_json(sim_call).await;
    assert_eq!(sb["result"]["isError"], false);
    assert_eq!(sb["result"]["structuredContent"]["summary"]["parcels_evaluated"], 5);
}

#[tokio::test]
async fn test_v5_lorawan_binary_decoder_rate_limiter_and_atomic_backup() {
    let mut cfg = AppConfig::from_env();
    let tmp_dir = std::env::temp_dir().join(format!("vitifield_v5_test_{}", chrono::Utc::now().timestamp_millis()));
    cfg.db_path = tmp_dir.join("test.db");
    let db = Database::open_in_memory().unwrap();
    let app = build_app(db, cfg);

    // 1. Encode 10-byte compact binary AU915 payload (-0.8 C, 95% RH, 19% soil, 10h wetness, 12.5mm rain)
    let b64 = vitifield_rs::services::lorawan::encode_compact_10b(-0.8, 95.0, 19.0, 10.0, 12.5);
    let lw = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/iot/lorawan")
                .header("content-type", "application/json")
                .header("x-api-key", "vf_iot_demo_key_2026")
                .body(Body::from(
                    json!({
                        "end_device_ids": {"device_id": "lora-vacaria-p5"},
                        "uplink_message": {
                            "frm_payload": b64,
                            "rx_metadata": [{"rssi": -104, "snr": 6.5}]
                        }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(lw.status(), StatusCode::OK);
    let lw_body = read_json(lw).await;
    assert_eq!(lw_body["packet"]["format"], "lorawan_compact_10b_binary");
    assert_eq!(lw_body["packet"]["rssi_dbm"], -104);
    assert_eq!(lw_body["alerts_triggered"].as_array().unwrap().len(), 2);

    // 2. Login as admin and trigger atomic SQLite backup
    let login = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header("content-type", "application/json")
                .header("x-forwarded-for", "10.0.0.10")
                .body(Body::from(
                    json!({"email": "admin@vitifield.local", "password": "vitifield2026"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(login.status(), StatusCode::OK);
    let token = read_json(login).await["token"].as_str().unwrap().to_string();

    let bkp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/admin/backup")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bkp.status(), StatusCode::CREATED);
    let bkp_body = read_json(bkp).await;
    assert!(bkp_body["size_bytes"].as_u64().unwrap() > 1024);

    let list_bkp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/admin/backups")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(list_bkp.status(), StatusCode::OK);
    assert!(!read_json(list_bkp).await.as_array().unwrap().is_empty());

    // 3. Rate limiter must return 429 on 21st login attempt from same IP
    let mut got_429 = false;
    for _ in 0..22 {
        let r = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/login")
                    .header("content-type", "application/json")
                    .header("x-forwarded-for", "198.51.100.77")
                    .body(Body::from(json!({"email": "x@y.z", "password": "wrong"}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        if r.status() == StatusCode::TOO_MANY_REQUESTS {
            assert!(r.headers().contains_key("retry-after"));
            got_429 = true;
            break;
        }
    }
    assert!(got_429, "Rate limiter deveria retornar 429 Too Many Requests");

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test]
async fn test_v51_geospatial_engine_geodesic_accuracy_import_locate_and_subzones() {
    use vitifield_rs::services::geo::{polygon_area_ha, ring_perimeter_m};

    // 1. Geodesic accuracy check at Vacaria/RS latitude (-28.514 deg):
    // 100m North-South (~0.0008993 deg lat) x 100m East-West (~0.0010234 deg lon at cos(-28.514))
    let dlat = 100.0 / 111_195.0;
    let dlon = 100.0 / (111_195.0 * (-28.514f64).to_radians().cos());
    let sq = vec![
        [-50.880, -28.514],
        [-50.880 + dlon, -28.514],
        [-50.880 + dlon, -28.514 + dlat],
        [-50.880, -28.514 + dlat],
        [-50.880, -28.514],
    ];
    let area = polygon_area_ha(std::slice::from_ref(&sq));
    let perim = ring_perimeter_m(&sq);
    assert!((area - 1.0).abs() < 0.03, "Esperado ~1.00 ha, obtido {area}");
    assert!((perim - 400.0).abs() < 4.0, "Esperado ~400 m, obtido {perim}");

    // 2. Hole subtraction check (inner 50m x 50m hole = 0.25 ha -> net ~0.75 ha)
    let hole = vec![
        [-50.880 + dlon * 0.25, -28.514 + dlat * 0.25],
        [-50.880 + dlon * 0.75, -28.514 + dlat * 0.25],
        [-50.880 + dlon * 0.75, -28.514 + dlat * 0.75],
        [-50.880 + dlon * 0.25, -28.514 + dlat * 0.75],
        [-50.880 + dlon * 0.25, -28.514 + dlat * 0.25],
    ];
    let net_area = polygon_area_ha(&[sq, hole]);
    assert!((net_area - 0.75).abs() < 0.03, "Esperado ~0.75 ha com furo, obtido {net_area}");

    let app = test_app();

    // 3. Analyze overlapping WKT (overlaps p1)
    let ov_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/geo/analyze")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "content": "POLYGON((-50.8860 -28.5115,-50.8835 -28.5115,-50.8835 -28.5130,-50.8860 -28.5130,-50.8860 -28.5115))"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ov_resp.status(), StatusCode::OK);
    let ov_body = read_json(ov_resp).await;
    assert_eq!(ov_body["format_detected"], "wkt");
    assert!(ov_body["features"][0]["overlaps_with"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v == "p1"));

    // 4. Import KML 2.2 parcel via JWT
    let login = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"email": "admin@vitifield.local", "password": "vitifield2026"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let token = read_json(login).await["token"].as_str().unwrap().to_string();

    let kml = r#"<?xml version="1.0" encoding="UTF-8"?>
<kml xmlns="http://www.opengis.net/kml/2.2"><Document><Placemark><name>Talhao KML Teste</name>
<Polygon><outerBoundaryIs><LinearRing><coordinates>
-50.8730,-28.5090,0 -50.8705,-28.5090,0 -50.8705,-28.5070,0 -50.8730,-28.5070,0 -50.8730,-28.5090,0
</coordinates></LinearRing></outerBoundaryIs></Polygon></Placemark></Document></kml>"#;

    let imp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/parcels/import-spatial")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::from(json!({"content": kml, "default_cultivar": "Merlot"}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(imp.status(), StatusCode::CREATED);
    let imp_body = read_json(imp).await;
    assert_eq!(imp_body["imported_count"], 1);
    assert!(imp_body["parcels"][0]["area_ha"].as_f64().unwrap() > 4.0);

    // 5. Locate GPS inside p1 and outside
    let loc_in = app
        .clone()
        .oneshot(Request::builder().uri("/api/v1/geo/locate?lat=-28.5122&lon=-50.8848").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(loc_in.status(), StatusCode::OK);
    let li_body = read_json(loc_in).await;
    assert_eq!(li_body["inside_parcel"]["id"], "p1");
    assert_eq!(li_body["distance_m"], 0.0);

    let loc_out = app
        .clone()
        .oneshot(Request::builder().uri("/api/v1/geo/locate?lat=-28.5250&lon=-50.8850").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let lo_body = read_json(loc_out).await;
    assert!(lo_body["inside_parcel"].is_null());
    assert!(lo_body["distance_m"].as_f64().unwrap() > 500.0);

    // 6. Management sub-zones 2x2 grid
    let zones = app
        .oneshot(Request::builder().uri("/api/v1/parcels/p1/zones?rows=2&cols=2").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(zones.status(), StatusCode::OK);
    let zbody = read_json(zones).await;
    assert_eq!(zbody["type"], "FeatureCollection");
    assert_eq!(zbody["zones_count"], 4);
}

#[tokio::test]
async fn test_v52_season_chill_models_cache_compare_custom_and_validations() {
    use vitifield_rs::services::season::compute_dynamic_chill_portions;

    // 1. Dynamic Model (Fishman/Erez) mathematical edge checks:
    // 720 hours (30 days) at optimal 6.0 C must produce ~20-26 Chill Portions; 720h at 26.0 C must produce 0.0 CP
    let cold_series = vec![6.0_f64; 720];
    let cp_cold = compute_dynamic_chill_portions(&cold_series);
    assert!(
        (18.0..=30.0).contains(&cp_cold),
        "Esperado 18-30 Chill Portions em 720h a 6 C, obtido {cp_cold}"
    );
    let warm_series = vec![26.0_f64; 720];
    let cp_warm = compute_dynamic_chill_portions(&warm_series);
    assert_eq!(cp_warm, 0.0, "Esperado 0.0 Chill Portions a 26 C, obtido {cp_warm}");

    let app = test_app();

    // 2. First call offline=true computes May-Sep 2025 (3672h) and populates SQLite cache
    let r1 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/meteo/season-chill?year=2025&offline=true")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r1.status(), StatusCode::OK);
    let b1 = read_json(r1).await;
    assert_eq!(b1["season_year"], 2025);
    assert_eq!(b1["is_synthetic"], true);
    assert_eq!(b1["cache_hit"], false);
    assert_eq!(b1["summary"]["hours_analyzed"], 3672);
    assert_eq!(b1["monthly_breakdown"].as_array().unwrap().len(), 5);
    assert_eq!(b1["cultivar_benchmarks"].as_array().unwrap().len(), 5);
    assert_eq!(b1["parcel_dormancy"].as_array().unwrap().len(), 5);
    assert!(b1["summary"]["hf_le_7_2"].as_u64().unwrap() > 250);
    assert!(b1["summary"]["chill_portions_dynamic"].as_f64().unwrap() > 20.0);

    // Chardonnay (250 HF) must have an exact dormancy_break_date in 2025
    let chard = b1["cultivar_benchmarks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["cultivar"] == "Chardonnay")
        .unwrap();
    assert_eq!(chard["status"], "satisfeito");
    assert!(chard["dormancy_break_date"].as_str().unwrap().starts_with("2025-"));

    // Altitude adiabatic check: P5 (984m) >= P3 (958m) accumulated HF
    let p3_hf = b1["parcel_dormancy"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "p3")
        .unwrap()["accumulated_hf"]
        .as_u64()
        .unwrap();
    let p5_hf = b1["parcel_dormancy"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "p5")
        .unwrap()["accumulated_hf"]
        .as_u64()
        .unwrap();
    assert!(
        p5_hf >= p3_hf,
        "Parcela mais alta P5 (984m, {p5_hf} HF) deve acumular >= frio que P3 (958m, {p3_hf} HF)"
    );

    // 3. Second call hits SQLite cache
    let r2 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/meteo/season-chill?year=2025&offline=true")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r2.status(), StatusCode::OK);
    let b2 = read_json(r2).await;
    assert_eq!(b2["cache_hit"], true);
    assert_eq!(b2["summary"]["hf_le_7_2"], b1["summary"]["hf_le_7_2"]);

    // 4. Inter-annual season compare (2024 vs 2025 offline)
    let cmp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/meteo/season-chill/compare?years=2024,2025&offline=true")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cmp.status(), StatusCode::OK);
    let cbody = read_json(cmp).await;
    assert_eq!(cbody["seasons_compared"], 2);
    assert!(cbody["delta_hf_last_minus_first"].as_i64().unwrap() > 0);

    // 5. Custom station evaluation (300h at 5.0 C -> exactly 300 HF: Chardonnay 250 satisfied, Syrah 300 satisfied, Fuji 750 deficit 450)
    let eval_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/meteo/season-chill/evaluate")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "year": 2025,
                        "altitude_m": 970,
                        "label": "Estacao Propria Teste 300h",
                        "temperatures_c": vec![5.0; 300]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(eval_resp.status(), StatusCode::OK);
    let eb = read_json(eval_resp).await;
    assert_eq!(eb["summary"]["hf_le_7_2"], 300);
    let fuji = eb["cultivar_benchmarks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["cultivar"] == "Fuji")
        .unwrap();
    assert_eq!(fuji["deficit_hf"], 450);
    assert_eq!(fuji["status"], "deficit_severo");

    // 6. Validation 400 Bad Request edge cases
    for bad_uri in [
        "/api/v1/meteo/season-chill?year=1950&offline=true",
        "/api/v1/meteo/season-chill?year=2025&lat=-95.0&offline=true",
        "/api/v1/meteo/season-chill?year=2025&start_date=2025-09-30&end_date=2025-05-01&offline=true",
        "/api/v1/meteo/season-chill/compare?years=2020,2021,2022,2023,2024,2025&offline=true",
    ] {
        let bad = app
            .clone()
            .oneshot(Request::builder().uri(bad_uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(bad.status(), StatusCode::BAD_REQUEST, "Esperado 400 para {bad_uri}");
    }

    let bad_temp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/meteo/season-chill/evaluate")
                .header("content-type", "application/json")
                .body(Body::from(json!({"year": 2025, "temperatures_c": [5.0, 99.5]}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_temp.status(), StatusCode::BAD_REQUEST);

    // 7. MCP tools: rastrear_frio_sazonal & comparar_safras_frio
    let mcp_season = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/mcp")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "jsonrpc": "2.0",
                        "id": 30,
                        "method": "tools/call",
                        "params": {"name": "rastrear_frio_sazonal", "arguments": {"year": 2025, "offline": true}}
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(mcp_season.status(), StatusCode::OK);
    let ms = read_json(mcp_season).await;
    assert_eq!(ms["result"]["isError"], false);
    assert_eq!(ms["result"]["structuredContent"]["season_year"], 2025);

    let mcp_cmp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/mcp")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "jsonrpc": "2.0",
                        "id": 31,
                        "method": "tools/call",
                        "params": {"name": "comparar_safras_frio", "arguments": {"years": [2024, 2025], "offline": true}}
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(mcp_cmp.status(), StatusCode::OK);
    let mc = read_json(mcp_cmp).await;
    assert_eq!(mc["result"]["isError"], false);
    assert_eq!(mc["result"]["structuredContent"]["seasons_compared"], 2);
}

async fn login_token(app: &axum::Router, email: &str, password: &str, ip: &str) -> String {
    let r = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header("content-type", "application/json")
                .header("x-forwarded-for", ip)
                .body(Body::from(json!({"email": email, "password": password}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    read_json(r).await["token"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn test_v53_multi_property_crud_rbac_and_parcel_isolation() {
    let app = test_app();

    // 1. Default seeded property exists with 5 linked parcels
    let list0 = app
        .clone()
        .oneshot(Request::builder().uri("/api/v1/properties").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(list0.status(), StatusCode::OK);
    let props0 = read_json(list0).await;
    assert_eq!(props0.as_array().unwrap().len(), 1);
    assert_eq!(props0[0]["id"], "prop-vacaria-01");
    assert_eq!(props0[0]["parcels_count"], 5);

    // 2. Unauthenticated POST /api/v1/properties -> 401
    let unauth = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/properties")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "code": "PROP-SC-02",
                        "name": "Pomar Sao Joaquim",
                        "municipality": "Sao Joaquim",
                        "state_code": "SC",
                        "total_area_ha": 40.0
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

    // Register a 'produtor' user and verify RBAC 403 on governance routes
    let reg_prod = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/register")
                .header("content-type", "application/json")
                .header("x-forwarded-for", "10.10.0.1")
                .body(Body::from(
                    json!({"email": "produtor@vitifield.local", "name": "Produtor Teste", "password": "secret123", "role": "produtor"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(reg_prod.status(), StatusCode::CREATED);
    let prod_token = read_json(reg_prod).await["token"].as_str().unwrap().to_string();

    let prod_prop_post = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/properties")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {prod_token}"))
                .body(Body::from(
                    json!({"code":"PROP-NO","name":"Sem Permissao","municipality":"Lages","state_code":"SC","total_area_ha":12.0}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(prod_prop_post.status(), StatusCode::FORBIDDEN);

    let admin_token = login_token(&app, "admin@vitifield.local", "vitifield2026", "10.10.0.2").await;
    let agro_token = login_token(&app, "agronomo@vitifield.local", "campo2026", "10.10.0.3").await;

    // 3. Validation 400 Bad Request edge cases (invalid UF, invalid lat, zero area)
    for bad_payload in [
        json!({"code":"PROP-BAD1","name":"UF Errada","municipality":"Vacaria","state_code":"XX","total_area_ha":10.0}),
        json!({"code":"PROP-BAD2","name":"Lat Errada","municipality":"Vacaria","state_code":"RS","center_lat":-95.0,"total_area_ha":10.0}),
        json!({"code":"PROP-BAD3","name":"Area Zero","municipality":"Vacaria","state_code":"RS","total_area_ha":0.0}),
    ] {
        let bad = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/properties")
                    .header("content-type", "application/json")
                    .header("authorization", format!("Bearer {admin_token}"))
                    .body(Body::from(bad_payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad.status(), StatusCode::BAD_REQUEST);
    }

    // 4. Agronomo creates a second property (201) + duplicate code rejected (409)
    let created_prop = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/properties")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {agro_token}"))
                .body(Body::from(
                    json!({
                        "code": "PROP-SC-02",
                        "name": "Pomar Sao Joaquim Altitude",
                        "region": "Serra Catarinense",
                        "municipality": "Sao Joaquim",
                        "state_code": "sc",
                        "altitude_avg_m": 1360,
                        "center_lat": -28.2939,
                        "center_lon": -49.9317,
                        "total_area_ha": 42.5,
                        "car_code": "SC-4216008-TESTE"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(created_prop.status(), StatusCode::CREATED);
    let prop2 = read_json(created_prop).await;
    let prop2_id = prop2["id"].as_str().unwrap().to_string();
    assert_eq!(prop2["state_code"], "SC");
    assert_eq!(prop2["parcels_count"], 0);

    let dup = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/properties")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {admin_token}"))
                .body(Body::from(
                    json!({"code":"PROP-SC-02","name":"Duplicada","municipality":"Sao Joaquim","state_code":"SC","total_area_ha":10.0}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(dup.status(), StatusCode::CONFLICT);

    // 5. PUT update property + 404 on unknown property
    let updated = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!("/api/v1/properties/{prop2_id}"))
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {agro_token}"))
                .body(Body::from(json!({"total_area_ha": 48.0, "altitude_avg_m": 1380}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(updated.status(), StatusCode::OK);
    let upd_body = read_json(updated).await;
    assert_eq!(upd_body["total_area_ha"], 48.0);
    assert_eq!(upd_body["altitude_avg_m"], 1380);

    let not_found_prop = app
        .clone()
        .oneshot(Request::builder().uri("/api/v1/properties/nao-existe").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(not_found_prop.status(), StatusCode::NOT_FOUND);

    // 6. Create a parcel inside prop2 and verify isolation via GET /api/v1/parcels?property_id=...
    let p_create = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/parcels")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {admin_token}"))
                .body(Body::from(
                    json!({
                        "property_id": prop2_id,
                        "code": "SJ-MAC-01",
                        "name": "P6 Fuji Sao Joaquim",
                        "crop_type": "maca",
                        "cultivar": "Fuji",
                        "area_ha": 7.5,
                        "altitude_m": 1380
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(p_create.status(), StatusCode::CREATED);
    let p6_id = read_json(p_create).await["id"].as_str().unwrap().to_string();

    let filtered = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/parcels?property_id={prop2_id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(filtered.status(), StatusCode::OK);
    let filtered_arr = read_json(filtered).await;
    assert_eq!(filtered_arr.as_array().unwrap().len(), 1);
    assert_eq!(filtered_arr[0]["id"], p6_id);

    // 7. Agronomo cannot delete property (403); Admin cannot delete while parcel is linked (409)
    let del_agro = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v1/properties/{prop2_id}"))
                .header("authorization", format!("Bearer {agro_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del_agro.status(), StatusCode::FORBIDDEN);

    let del_conflict = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v1/properties/{prop2_id}"))
                .header("authorization", format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del_conflict.status(), StatusCode::CONFLICT);

    // Delete linked parcel, then delete empty property -> 200
    let del_p6 = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v1/parcels/{p6_id}"))
                .header("authorization", format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del_p6.status(), StatusCode::OK);

    let del_ok = app
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v1/properties/{prop2_id}"))
                .header("authorization", format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del_ok.status(), StatusCode::OK);
    assert_eq!(read_json(del_ok).await["deleted"], true);
}

#[tokio::test]
async fn test_v53_iot_api_keys_sha256_lifecycle_audit_chain_and_mcp_24() {
    let app = test_app();
    let admin_token = login_token(&app, "admin@vitifield.local", "vitifield2026", "10.20.0.1").await;
    let agro_token = login_token(&app, "agronomo@vitifield.local", "campo2026", "10.20.0.2").await;

    // 1. Unauthenticated / Agronomo cannot create station IoT keys (401 / 403)
    let unauth_keys = app
        .clone()
        .oneshot(Request::builder().uri("/api/v1/admin/api-keys").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(unauth_keys.status(), StatusCode::UNAUTHORIZED);

    let agro_create = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/admin/api-keys")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {agro_token}"))
                .body(Body::from(json!({"name":"Estacao P3","station_id":"esp32-p3"}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(agro_create.status(), StatusCode::FORBIDDEN);

    // 2. Admin generates a station key scoped to parcel p3
    let gen_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/admin/api-keys")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {admin_token}"))
                .body(Body::from(
                    json!({
                        "name": "Estacao ESP32 Encosta Sul",
                        "station_id": "esp32-vacaria-p3",
                        "property_id": "prop-vacaria-01",
                        "parcel_id": "p3",
                        "expires_in_days": 90
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(gen_resp.status(), StatusCode::CREATED);
    let gen_body = read_json(gen_resp).await;
    let raw_key = gen_body["api_key"].as_str().unwrap().to_string();
    let key_id = gen_body["key"]["id"].as_i64().unwrap();
    assert!(raw_key.starts_with("vf_iot_"));
    assert_eq!(gen_body["key"]["station_id"], "esp32-vacaria-p3");
    assert_eq!(gen_body["key"]["parcel_id"], "p3");

    // 3. Listing keys NEVER exposes plaintext secret or key_hash
    let list_keys = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/admin/api-keys")
                .header("authorization", format!("Bearer {agro_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(list_keys.status(), StatusCode::OK);
    let list_json = read_json(list_keys).await;
    let serialized = list_json.to_string();
    assert!(!serialized.contains(&raw_key));
    assert!(!serialized.contains("key_hash"));

    // 4. Station key works on parcel p3 (200), is blocked on p1 (403 parcel scope), works on LoRaWAN p3 (200)
    let iot_ok = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/iot/readings")
                .header("content-type", "application/json")
                .header("x-api-key", &raw_key)
                .body(Body::from(
                    json!({"parcel_id":"p3","temperature_c":16.2,"relative_humidity_pct":84.0,"soil_moisture_pct":38.0}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(iot_ok.status(), StatusCode::OK);
    let iot_body = read_json(iot_ok).await;
    assert_eq!(iot_body["auth"]["mode"], "station_key");
    assert_eq!(iot_body["auth"]["station_id"], "esp32-vacaria-p3");

    let iot_wrong_parcel = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/iot/readings")
                .header("content-type", "application/json")
                .header("x-api-key", &raw_key)
                .body(Body::from(
                    json!({"parcel_id":"p1","temperature_c":16.2,"relative_humidity_pct":84.0,"soil_moisture_pct":38.0}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(iot_wrong_parcel.status(), StatusCode::FORBIDDEN);

    let b64 = vitifield_rs::services::lorawan::encode_compact_10b(15.4, 82.0, 35.0, 2.0, 1.5);
    let lw_ok = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/iot/lorawan")
                .header("content-type", "application/json")
                .header("x-api-key", &raw_key)
                .body(Body::from(
                    json!({"parcel_id":"p3","device_id":"lora-p3","frm_payload":b64}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(lw_ok.status(), StatusCode::OK);
    assert_eq!(read_json(lw_ok).await["auth"]["mode"], "station_key");

    // 5. Revoke key -> usage_count == 2 before revoke, and subsequent IoT call returns 401
    let rev = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/admin/api-keys/{key_id}/revoke"))
                .header("authorization", format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(rev.status(), StatusCode::OK);
    let rev_body = read_json(rev).await;
    assert_eq!(rev_body["revoked"], true);
    assert_eq!(rev_body["key"]["usage_count"], 2);

    let after_revoke = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/iot/readings")
                .header("content-type", "application/json")
                .header("x-api-key", &raw_key)
                .body(Body::from(
                    json!({"parcel_id":"p3","temperature_c":16.2,"relative_humidity_pct":84.0,"soil_moisture_pct":38.0}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(after_revoke.status(), StatusCode::UNAUTHORIZED);

    // 6. Audit logs verify tamper-evident SHA-256 chain
    let audit_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/admin/audit-logs?resource_type=api_key")
                .header("authorization", format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(audit_resp.status(), StatusCode::OK);
    let audit_body = read_json(audit_resp).await;
    assert_eq!(audit_body["chain_valid"], true);
    assert!(audit_body["broken_entry_id"].is_null());
    assert_eq!(audit_body["logs"].as_array().unwrap().len(), 2);

    // 7. MCP tools: listar_propriedades, gerenciar_chaves_iot, consultar_trilha_auditoria
    let mcp_props = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/mcp")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"jsonrpc":"2.0","id":40,"method":"tools/call","params":{"name":"listar_propriedades","arguments":{}}}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(read_json(mcp_props).await["result"]["structuredContent"].as_array().unwrap().len(), 1);

    let mcp_key_create = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/mcp")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"jsonrpc":"2.0","id":41,"method":"tools/call","params":{"name":"gerenciar_chaves_iot","arguments":{"action":"create","name":"No MCP","station_id":"esp32-mcp-01"}}}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let mk = read_json(mcp_key_create).await;
    assert_eq!(mk["result"]["isError"], false);
    assert!(mk["result"]["structuredContent"]["api_key"].as_str().unwrap().starts_with("vf_iot_"));

    let mcp_audit = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/mcp")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"jsonrpc":"2.0","id":42,"method":"tools/call","params":{"name":"consultar_trilha_auditoria","arguments":{"limit":20}}}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let ma = read_json(mcp_audit).await;
    assert_eq!(ma["result"]["isError"], false);
    assert_eq!(ma["result"]["structuredContent"]["chain_valid"], true);
    assert!(ma["result"]["structuredContent"]["total_entries"].as_u64().unwrap() >= 3);
}

#[tokio::test]
async fn test_v54_dual_storage_status_postgis_check_migrate_and_rbac() {
    let app = test_app();

    // 1. Unauthenticated access -> 401
    let unauth_st = app
        .clone()
        .oneshot(Request::builder().uri("/api/v1/admin/storage/status").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(unauth_st.status(), StatusCode::UNAUTHORIZED);

    // Register 'produtor' -> 403 on storage status
    let reg_prod = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/register")
                .header("content-type", "application/json")
                .header("x-forwarded-for", "10.54.0.1")
                .body(Body::from(
                    json!({"email":"prod54@vitifield.local","name":"Produtor 54","password":"secret123","role":"produtor"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(reg_prod.status(), StatusCode::CREATED);
    let prod_token = read_json(reg_prod).await["token"].as_str().unwrap().to_string();

    let prod_st = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/admin/storage/status")
                .header("authorization", format!("Bearer {prod_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(prod_st.status(), StatusCode::FORBIDDEN);

    // Login agronomo & admin
    let agro_token = login_token(&app, "agronomo@vitifield.local", "campo2026", "10.54.0.2").await;
    let admin_token = login_token(&app, "admin@vitifield.local", "vitifield2026", "10.54.0.3").await;

    // 2. Agronomo can read storage status
    let agro_st = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/admin/storage/status")
                .header("authorization", format!("Bearer {agro_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(agro_st.status(), StatusCode::OK);
    let st_body = read_json(agro_st).await;
    assert_eq!(st_body["active_backend"], "sqlite");
    assert_eq!(st_body["dual_backend_ready"], true);
    assert_eq!(st_body["sqlite"]["table_counts"]["parcels"], 5);
    assert_eq!(st_body["sqlite"]["table_counts"]["properties"], 1);
    assert!(st_body["postgis"]["migration_plan"]["statements_count"].as_u64().unwrap() >= 25);
    assert_eq!(
        st_body["postgis"]["migration_plan"]["checksum_sha256"].as_str().unwrap().len(),
        64
    );

    // 3. PostGIS check: invalid DSN -> 400
    let bad_dsn = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/admin/storage/postgis/check")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {admin_token}"))
                .body(Body::from(json!({"database_url": "mysql://user:pass@127.0.0.1/db"}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_dsn.status(), StatusCode::BAD_REQUEST);

    // 4. PostGIS check against guaranteed-closed ephemeral port: must return 200 reachable=false and redact password
    let closed_port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let secret_pw = "SuperSenhaUltraSecreta999";
    let closed_dsn = format!("postgres://vitifield:{secret_pw}@127.0.0.1:{closed_port}/vitifield");
    let chk_closed = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/admin/storage/postgis/check")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {admin_token}"))
                .body(Body::from(json!({"database_url": closed_dsn, "timeout_ms": 1500}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(chk_closed.status(), StatusCode::OK);
    let chk_raw = chk_closed.into_body().collect().await.unwrap().to_bytes();
    let chk_str = String::from_utf8(chk_raw.to_vec()).unwrap();
    assert!(!chk_str.contains(secret_pw), "Senha PostgreSQL vazou na resposta de diagnostico!");
    let chk_json: Value = serde_json::from_str(&chk_str).unwrap();
    assert_eq!(chk_json["configured"], true);
    assert_eq!(chk_json["reachable"], false);
    assert!(chk_json["sanitized_dsn"].as_str().unwrap().contains("vitifield:***@127.0.0.1"));
    assert!(matches!(
        chk_json["error_kind"].as_str().unwrap_or(""),
        "connection_refused" | "timeout" | "connection_error"
    ));

    // 5. PostGIS migrate RBAC: agronomo -> 403
    let agro_mig = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/admin/storage/postgis/migrate")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {agro_token}"))
                .body(Body::from(json!({"dry_run": true}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(agro_mig.status(), StatusCode::FORBIDDEN);

    // 6. PostGIS migrate dry_run=true -> 200 OK with full DDL plan
    let dry_mig = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/admin/storage/postgis/migrate")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {admin_token}"))
                .body(Body::from(json!({"dry_run": true}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(dry_mig.status(), StatusCode::OK);
    let dry_body = read_json(dry_mig).await;
    assert_eq!(dry_body["dry_run"], true);
    assert_eq!(dry_body["applied"], false);
    assert!(dry_body["plan"]["statements_count"].as_u64().unwrap() >= 25);
    assert!(dry_body["plan"]["tables"]
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t == "schema_migrations"));

    // 7. PostGIS migrate dry_run=false against closed port -> 502 Bad Gateway
    let live_fail = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/admin/storage/postgis/migrate")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {admin_token}"))
                .body(Body::from(json!({"database_url": closed_dsn, "dry_run": false, "timeout_ms": 1500}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(live_fail.status(), StatusCode::BAD_GATEWAY);

    // 8. PostGIS migrate dry_run=false without DSN -> 400 Bad Request
    let no_dsn_mig = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/admin/storage/postgis/migrate")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {admin_token}"))
                .body(Body::from(json!({"dry_run": false}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(no_dsn_mig.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn test_v54_export_state_snapshot_integrity_filtering_and_mcp() {
    let app = test_app();

    // 1. Unauthenticated export -> 401
    let unauth = app
        .clone()
        .oneshot(Request::builder().uri("/api/v1/admin/export-state").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

    let agro_token = login_token(&app, "agronomo@vitifield.local", "campo2026", "10.54.1.1").await;
    let admin_token = login_token(&app, "admin@vitifield.local", "vitifield2026", "10.54.1.2").await;

    // 2. Agronomo cannot export full state -> 403
    let agro_exp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/admin/export-state")
                .header("authorization", format!("Bearer {agro_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(agro_exp.status(), StatusCode::FORBIDDEN);

    // Create an IoT key first to guarantee its secret and hash are never leaked in export-state
    let key_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/admin/api-keys")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {admin_token}"))
                .body(Body::from(
                    json!({"name":"Estacao Export Test","station_id":"esp32-exp-01","property_id":"prop-vacaria-01"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(key_resp.status(), StatusCode::CREATED);
    let raw_iot_secret = read_json(key_resp).await["api_key"].as_str().unwrap().to_string();

    // 3. Full JSON state export with download=true
    let exp_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/admin/export-state?download=true")
                .header("authorization", format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(exp_resp.status(), StatusCode::OK);
    let hdr_sha = exp_resp
        .headers()
        .get("x-snapshot-sha256")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    let disp = exp_resp
        .headers()
        .get("content-disposition")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(disp.contains("attachment; filename=\"vitifield_state_"));

    let raw_bytes = exp_resp.into_body().collect().await.unwrap().to_bytes();
    let raw_str = String::from_utf8(raw_bytes.to_vec()).unwrap();
    assert!(!raw_str.contains(&raw_iot_secret), "Segredo IoT vazou no export-state!");
    assert!(!raw_str.contains("vf_salt_admin_01"), "Salt de senha vazou no export-state!");
    assert!(!raw_str.contains("vitifield2026"), "Senha demo vazou no export-state!");

    let snap: Value = serde_json::from_str(&raw_str).unwrap();
    let tables_str = serde_json::to_string(&snap["tables"]).unwrap();
    assert!(!tables_str.contains("password_hash"), "password_hash vazou em tables!");
    assert!(!tables_str.contains("password_salt"), "password_salt vazou em tables!");
    assert!(!tables_str.contains("key_hash"), "key_hash vazou em tables!");
    assert_eq!(snap["schema_version"], "vitifield-state-v1");
    assert_eq!(snap["app_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(snap["backend"], "sqlite");
    assert_eq!(snap["integrity"]["snapshot_sha256"], hdr_sha);
    assert_eq!(hdr_sha.len(), 64);
    assert_eq!(snap["integrity"]["audit_chain_valid"], true);
    assert_eq!(snap["counts"]["properties"], 1);
    assert_eq!(snap["counts"]["parcels"], 5);
    assert_eq!(snap["counts"]["api_keys"], 1);
    assert!(snap["counts"]["users"].as_u64().unwrap() >= 2);

    // 4. Scoped export by unknown property_id -> 404
    let exp_404 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/admin/export-state?property_id=prop-inexistente")
                .header("authorization", format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(exp_404.status(), StatusCode::NOT_FOUND);

    // 5. Scoped export by existing property_id -> 200
    let exp_scoped = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/admin/export-state?property_id=prop-vacaria-01")
                .header("authorization", format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(exp_scoped.status(), StatusCode::OK);
    let sc_body = read_json(exp_scoped).await;
    assert_eq!(sc_body["scope_property_id"], "prop-vacaria-01");
    assert_eq!(sc_body["counts"]["parcels"], 5);

    // 6. OpenAPI 3.1 & Prometheus metrics reflect v5.4 endpoints/counters
    let oa = read_json(
        app.clone()
            .oneshot(Request::builder().uri("/api/v1/openapi.json").body(Body::empty()).unwrap())
            .await
            .unwrap(),
    )
    .await;
    for ep in [
        "/api/v1/admin/storage/status",
        "/api/v1/admin/storage/postgis/check",
        "/api/v1/admin/storage/postgis/migrate",
        "/api/v1/admin/export-state",
    ] {
        assert!(oa["paths"][ep].is_object(), "Faltando rota OpenAPI: {ep}");
    }

    let m_resp = app
        .clone()
        .oneshot(Request::builder().uri("/metrics").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let m_txt = String::from_utf8(m_resp.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(m_txt.contains("vitifield_state_exports_total 2"));
    assert!(m_txt.contains("vitifield_storage_backend_info{backend=\"sqlite\""));

    // 7. MCP tools: diagnosticar_storage_dual & exportar_estado_json
    let mcp_st = read_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({"jsonrpc":"2.0","id":50,"method":"tools/call","params":{"name":"diagnosticar_storage_dual","arguments":{"check_postgis":false}}}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(mcp_st["result"]["isError"], false);
    assert_eq!(mcp_st["result"]["structuredContent"]["active_backend"], "sqlite");

    let mcp_exp = read_json(
        app.oneshot(
            Request::builder()
                .method("POST")
                .uri("/mcp")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"jsonrpc":"2.0","id":51,"method":"tools/call","params":{"name":"exportar_estado_json","arguments":{"include_season_series":false}}}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap(),
    )
    .await;
    assert_eq!(mcp_exp["result"]["isError"], false);
    assert_eq!(
        mcp_exp["result"]["structuredContent"]["integrity"]["audit_chain_valid"],
        true
    );
    assert_eq!(mcp_exp["result"]["structuredContent"]["counts"]["parcels"], 5);
}

#[tokio::test]
async fn test_v55_spray_windows_antidrift_and_validation() {
    let app = test_app();

    // 1. Offline deterministic 72h forecast for parcel p3 (Syrah)
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/spray/windows?parcel_id=p3&hours=72&offline=true")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = read_json(resp).await;
    assert_eq!(body["is_synthetic"], true);
    assert_eq!(body["parcel_id"], "p3");
    assert_eq!(body["summary"]["total_hours"], 72);
    assert!(body["summary"]["green_hours"].as_u64().unwrap() > 0, "Deve haver janelas verdes");
    assert!(body["summary"]["yellow_hours"].as_u64().unwrap() > 0, "Deve haver horas amarelas");
    assert!(body["summary"]["red_hours"].as_u64().unwrap() > 0, "Deve haver horas vermelhas");
    assert_eq!(
        body["summary"]["green_hours"].as_u64().unwrap()
            + body["summary"]["yellow_hours"].as_u64().unwrap()
            + body["summary"]["red_hours"].as_u64().unwrap(),
        72
    );
    assert!(!body["best_windows"].as_array().unwrap().is_empty());
    let h0 = &body["hourly"][0];
    assert!(h0["delta_t_c"].as_f64().is_some());
    assert!(h0["dew_point_c"].as_f64().is_some());
    assert!(h0["vpd_kpa"].as_f64().is_some());

    // 2. Unknown parcel -> 404
    let nf = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/spray/windows?parcel_id=nao-existe&offline=true")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(nf.status(), StatusCode::NOT_FOUND);

    // 3. Invalid params -> 400
    for bad_uri in [
        "/api/v1/spray/windows?lat=99.0&lon=-50.8&offline=true",
        "/api/v1/spray/windows?lat=-28.5&lon=-250.0&offline=true",
        "/api/v1/spray/windows?hours=4&offline=true",
        "/api/v1/spray/windows?hours=240&offline=true",
    ] {
        let bad = app
            .clone()
            .oneshot(Request::builder().uri(bad_uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(bad.status(), StatusCode::BAD_REQUEST, "Esperado 400 para {bad_uri}");
    }
}

#[tokio::test]
async fn test_v55_spray_plan_vra_trv_uniform_persistence_audit_and_mcp() {
    let app = test_app();

    // 1. VRA 2x2 mode on p3 (4.8 ha) with mixed dose_basis (per_ha, per_100l, pct_vv) and unsorted formulations to verify WALES order
    let vra_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/spray/plan")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "parcel_id": "p3",
                        "volume_mode": "vra_subzones",
                        "vra_rows": 2,
                        "vra_cols": 2,
                        "tank_capacity_l": 400.0,
                        "dead_volume_l": 12.0,
                        "safety_margin_pct": 5.0,
                        "work_rate_ha_h": 1.6,
                        "refill_time_min": 18.0,
                        "offline": true,
                        "products": [
                            {"name": "Adjuvante Antideriva", "formulation": "AD", "dose_value": 0.1, "dose_basis": "pct_vv", "unit": "L", "unit_price_brl": 55.0, "phi_days": 0},
                            {"name": "Enxofre 800 SC", "formulation": "SC", "dose_value": 250.0, "dose_basis": "per_100l", "unit": "mL", "unit_price_brl": 0.03, "phi_days": 7},
                            {"name": "Cobre 500 WG", "formulation": "WG", "dose_value": 2.0, "dose_basis": "per_ha", "unit": "kg", "unit_price_brl": 50.0, "phi_days": 14},
                            {"name": "Redutor pH", "formulation": "PH", "dose_value": 50.0, "dose_basis": "per_100l", "unit": "mL", "unit_price_brl": 0.04, "phi_days": 0}
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(vra_resp.status(), StatusCode::OK);
    let vra = read_json(vra_resp).await;
    assert_eq!(vra["parcel_id"], "p3");
    assert_eq!(vra["total_area_ha"], 4.8);
    assert_eq!(vra["effective_tank_l"], 388.0);
    assert_eq!(vra["max_phi_days"], 14);
    assert!(vra["total_tanks_count"].as_u64().unwrap() >= 3);
    assert!(!vra["zones"].as_array().unwrap().is_empty());
    let zone_area_sum: f64 = vra["zones"]
        .as_array()
        .unwrap()
        .iter()
        .map(|z| z["area_ha"].as_f64().unwrap())
        .sum();
    assert!((zone_area_sum - 4.8).abs() < 0.02, "Soma de areas VRA divergente: {zone_area_sum}");
    // Verify WALES mixing order: PH (1) < WG (3) < SC (4) < AD (7)
    let ranks: Vec<u64> = vra["products"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["mixing_order_rank"].as_u64().unwrap())
        .collect();
    assert_eq!(ranks, vec![1, 3, 4, 7]);
    assert!(vra["mixing_sequence"].as_array().unwrap().len() == 6);
    assert!(vra["weather_windows"]["summary"]["total_hours"] == 72);

    // 2. Exact mathematical check on uniform mode with 1 full tank + 1 half-full partial tank
    let exact_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/spray/plan")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "custom_area_ha": 2.0,
                        "crop_type": "uva",
                        "volume_mode": "uniform",
                        "base_volume_l_ha": 300.0,
                        "tank_capacity_l": 400.0,
                        "dead_volume_l": 0.0,
                        "safety_margin_pct": 0.0,
                        "include_weather_windows": false,
                        "products": [
                            {"name": "Produto Teste", "formulation": "WG", "dose_value": 3.0, "dose_basis": "per_ha", "unit": "kg", "unit_price_brl": 100.0, "phi_days": 10}
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(exact_resp.status(), StatusCode::OK);
    let ex = read_json(exact_resp).await;
    assert_eq!(ex["gross_mix_volume_l"], 600.0);
    assert_eq!(ex["full_tanks_count"], 1);
    assert_eq!(ex["partial_tank_l"], 200.0);
    assert_eq!(ex["total_tanks_count"], 2);
    assert_eq!(ex["products"][0]["total_amount"], 6.0);
    assert_eq!(ex["products"][0]["per_full_tank_amount"], 4.0);
    assert_eq!(ex["products"][0]["per_partial_tank_amount"], 2.0);
    assert_eq!(ex["total_products_cost_brl"], 600.0);
    assert_eq!(ex["operational_verdict"], "CALCULO_CALDA_SEM_METEO");

    // 3. TRV mode on p4 (apple orchard)
    let trv_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/spray/plan")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "parcel_id": "p4",
                        "volume_mode": "trv",
                        "canopy_height_m": 3.2,
                        "canopy_width_m": 1.5,
                        "row_spacing_m": 3.8,
                        "tank_capacity_l": 1000.0,
                        "offline": true
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(trv_resp.status(), StatusCode::OK);
    let trv = read_json(trv_resp).await;
    assert!((trv["trv_m3_ha"].as_f64().unwrap() - 12631.6).abs() < 0.2);
    assert_eq!(trv["used_default_recipe"], true);

    // 4. Validation 400 & 404 edge cases
    for bad_payload in [
        json!({"parcel_id":"p1","volume_mode":"invalido","offline":true}),
        json!({"parcel_id":"p1","tank_capacity_l":5.0,"offline":true}),
        json!({"parcel_id":"p1","tank_capacity_l":400.0,"dead_volume_l":150.0,"offline":true}),
        json!({"parcel_id":"p1","safety_margin_pct":40.0,"offline":true}),
        json!({"parcel_id":"p1","offline":true,"products":[{"name":"X","dose_value":0.0}]}),
        json!({"parcel_id":"p1","offline":true,"products":[{"name":"X","dose_value":15.0,"dose_basis":"pct_vv","unit":"L"}]}),
        json!({"parcel_id":"p1","offline":true,"products":[{"name":"X","dose_value":1.0,"unit":"ton"}]}),
    ] {
        let bad = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/spray/plan")
                    .header("content-type", "application/json")
                    .body(Body::from(bad_payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad.status(), StatusCode::BAD_REQUEST);
    }

    let nf_plan = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/spray/plan")
                .header("content-type", "application/json")
                .body(Body::from(json!({"parcel_id":"inexistente","offline":true}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(nf_plan.status(), StatusCode::NOT_FOUND);

    // 5. Save plan requires JWT (401 without token, 201 with token) + lists in /api/v1/spray/plans + audit log + export-state + Prometheus
    let unauth_save = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/spray/plan")
                .header("content-type", "application/json")
                .body(Body::from(json!({"parcel_id":"p3","save_plan":true,"offline":true}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth_save.status(), StatusCode::UNAUTHORIZED);

    let admin_token = login_token(&app, "admin@vitifield.local", "vitifield2026", "10.55.0.1").await;
    let saved_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/spray/plan")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {admin_token}"))
                .body(Body::from(
                    json!({"parcel_id":"p3","tank_capacity_l":400.0,"save_plan":true,"offline":true,"notes":"Plano integrado Sprint 6"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(saved_resp.status(), StatusCode::CREATED);
    let saved = read_json(saved_resp).await;
    assert!(saved["saved_plan_id"].as_i64().unwrap() >= 1);

    let list_saved = read_json(
        app.clone()
            .oneshot(Request::builder().uri("/api/v1/spray/plans?parcel_id=p3").body(Body::empty()).unwrap())
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(list_saved["count"], 1);
    assert_eq!(list_saved["plans"][0]["notes"], "Plano integrado Sprint 6");

    // Verify OpenAPI, Prometheus, export-state & audit chain
    let oa = read_json(
        app.clone()
            .oneshot(Request::builder().uri("/api/v1/openapi.json").body(Body::empty()).unwrap())
            .await
            .unwrap(),
    )
    .await;
    for ep in ["/api/v1/spray/windows", "/api/v1/spray/plan", "/api/v1/spray/plans"] {
        assert!(oa["paths"][ep].is_object(), "Faltando rota OpenAPI: {ep}");
    }

    let metrics_txt = String::from_utf8(
        app.clone()
            .oneshot(Request::builder().uri("/metrics").body(Body::empty()).unwrap())
            .await
            .unwrap()
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(metrics_txt.contains("vitifield_spray_plans_computed_total"));
    assert!(metrics_txt.contains("vitifield_spray_windows_queries_total"));
    assert!(metrics_txt.contains("vitifield_spray_plans_saved 1"));

    // 6. MCP tools: consultar_janelas_pulverizacao & planejar_calda_pulverizacao
    let mcp_win = read_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({"jsonrpc":"2.0","id":60,"method":"tools/call","params":{"name":"consultar_janelas_pulverizacao","arguments":{"parcel_id":"p3","hours":72,"offline":true}}}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(mcp_win["result"]["isError"], false);
    assert_eq!(mcp_win["result"]["structuredContent"]["summary"]["total_hours"], 72);

    let mcp_plan = read_json(
        app.oneshot(
            Request::builder()
                .method("POST")
                .uri("/mcp")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"jsonrpc":"2.0","id":61,"method":"tools/call","params":{"name":"planejar_calda_pulverizacao","arguments":{"parcel_id":"p3","volume_mode":"vra_subzones","tank_capacity_l":400,"offline":true}}}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap(),
    )
    .await;
    assert_eq!(mcp_plan["result"]["isError"], false);
    assert_eq!(mcp_plan["result"]["structuredContent"]["parcel_id"], "p3");
    assert!(mcp_plan["result"]["structuredContent"]["total_tanks_count"].as_u64().unwrap() >= 3);
}

#[tokio::test]
async fn test_v56_edge_codec_chirpstack_provision_and_validation_edges() {
    let app = test_app();

    // 1. Canonical frost encode via POST /api/v1/iot/edge/codec
    let enc_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/iot/edge/codec")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "mode": "encode",
                        "temperature_c": -0.65,
                        "relative_humidity_pct": 95.5,
                        "soil_moisture_pct": 20.5,
                        "leaf_wetness_hours": 8.5,
                        "precipitation_mm": 11.25,
                        "spreading_factor": 9,
                        "tx_interval_sec": 900,
                        "battery_mah": 3000.0,
                        "rssi_dbm": -91,
                        "snr_db": 7.8
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(enc_resp.status(), StatusCode::OK);
    let enc = read_json(enc_resp).await;
    assert_eq!(enc["hex_payload"], "FFBF254E080201FE0465");
    assert_eq!(enc["frm_payload_base64"], "/78lTggCAf4EZQ==");
    assert_eq!(enc["breakdown"].as_array().unwrap().len(), 5);
    assert_eq!(enc["rf_au915"]["link_quality"], "excelente");
    assert_eq!(enc["rf_au915"]["anatel_channels_mhz"].as_array().unwrap().len(), 8);
    assert!(enc["rf_au915"]["time_on_air_ms"].as_f64().unwrap() > 150.0);

    // 2. Decode from Base64 and from Hex
    let dec_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/iot/edge/codec")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "mode": "decode",
                        "frm_payload": "/78lTggCAf4EZQ==",
                        "spreading_factor": 12,
                        "rssi_dbm": -125,
                        "snr_db": -12.0
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(dec_resp.status(), StatusCode::OK);
    let dec = read_json(dec_resp).await;
    assert_eq!(dec["temperature_c"], -0.65);
    assert_eq!(dec["relative_humidity_pct"], 95.5);
    assert_eq!(dec["rf_au915"]["low_data_rate_optimize"], true);
    assert_eq!(dec["rf_au915"]["link_quality"], "critico");

    // 3. Invalid codec cases -> 400
    for bad_body in [
        json!({"mode": "invalid"}),
        json!({"mode": "encode", "temperature_c": 120.0}),
        json!({"mode": "encode", "temperature_c": 12.0, "spreading_factor": 14}),
        json!({"mode": "decode", "frm_payload": "AAAA"}),
        json!({"mode": "decode", "hex_payload": "ZZ12"}),
    ] {
        let r = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/iot/edge/codec")
                    .header("content-type", "application/json")
                    .body(Body::from(bad_body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::BAD_REQUEST, "Esperado 400 para {bad_body}");
    }

    // 4. ChirpStack v4 uplink via POST /api/v1/iot/lorawan updates edge_nodes & triggers frost alert
    let cs_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/iot/lorawan")
                .header("content-type", "application/json")
                .header("x-api-key", "vf_iot_demo_key_2026")
                .header("x-forwarded-for", "10.56.0.1")
                .body(Body::from(
                    json!({
                        "deviceInfo": {
                            "deviceName": "lora-au915-p5-fuji",
                            "devEui": "70B3D57ED0060005",
                            "tags": {"parcel_id": "p5"}
                        },
                        "data": "/78lTggCAf4EZQ==",
                        "rxInfo": [{"gatewayId": "gw-vacaria-sul", "rssi": -102, "snr": 3.5}],
                        "txInfo": {"frequency": 917600000, "modulation": {"lora": {"spreadingFactor": 10}}}
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cs_resp.status(), StatusCode::OK);
    let cs = read_json(cs_resp).await;
    assert_eq!(cs["packet"]["format"], "chirpstack_v4_10b_binary");
    assert_eq!(cs["packet"]["reading"]["parcel_id"], "p5");
    assert_eq!(cs["node"]["device_id"], "lora-au915-p5-fuji");
    assert_eq!(cs["node"]["gateway_id"], "gw-vacaria-sul");
    assert_eq!(cs["node"]["spreading_factor"], 10);
    assert!(!cs["alerts_triggered"].as_array().unwrap().is_empty());

    // 5. Provision bundle 200 & 404
    let prov_ok = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/iot/edge/provision?parcel_id=p3&device_id=lora-syrah-03&gateway_id=gw-sede-01")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(prov_ok.status(), StatusCode::OK);
    let prov = read_json(prov_ok).await;
    assert_eq!(prov["parcel_id"], "p3");
    assert_eq!(prov["canonical_test_vector"]["hex_payload"], "FFBF254E080201FE0465");
    assert!(prov["snippets"]["esp32_lorawan_defines_h"].as_str().unwrap().contains("LORAWAN_AU915_SUBBAND"));
    assert!(prov["snippets"]["mqtt_bridge_env"].as_str().unwrap().contains("BRIDGE_SPOOL_DB"));

    let prov_404 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/iot/edge/provision?parcel_id=nao-existe")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(prov_404.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn test_v56_edge_batch_auth_rbac_offline_replay_metrics_openapi_and_mcp() {
    let app = test_app();

    // 1. Unauthenticated POST /api/v1/iot/edge/batch -> 401
    let unauth = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/iot/edge/batch")
                .header("content-type", "application/json")
                .header("x-forwarded-for", "10.56.1.1")
                .body(Body::from(json!({"items": [{"parcel_id": "p1", "temperature_c": 14.0}]}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

    // 2. Produtor JWT -> 403
    let reg_prod = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/register")
                .header("content-type", "application/json")
                .header("x-forwarded-for", "10.56.1.2")
                .body(Body::from(
                    json!({"email": "edge_prod@vitifield.local", "name": "Prod Edge", "password": "secret123", "role": "produtor"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(reg_prod.status(), StatusCode::CREATED);
    let prod_token = read_json(reg_prod).await["token"].as_str().unwrap().to_string();

    let prod_forb = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/iot/edge/batch")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {prod_token}"))
                .header("x-forwarded-for", "10.56.1.3")
                .body(Body::from(json!({"items": [{"parcel_id": "p1", "temperature_c": 14.0}]}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(prod_forb.status(), StatusCode::FORBIDDEN);

    // 3. Empty batch -> 400
    let empty_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/iot/edge/batch")
                .header("content-type", "application/json")
                .header("x-api-key", "vf_iot_demo_key_2026")
                .header("x-forwarded-for", "10.56.1.4")
                .body(Body::from(json!({"items": []}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(empty_resp.status(), StatusCode::BAD_REQUEST);

    // 4. Scoped station API key (parcel p2 only) rejecting p1 batch -> 403
    let admin_token = login_token(&app, "admin@vitifield.local", "vitifield2026", "10.56.1.5").await;
    let create_key = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/admin/api-keys")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {admin_token}"))
                .body(Body::from(
                    json!({
                        "name": "Gateway Restrito P2",
                        "station_id": "gw-p2-only",
                        "property_id": "prop-vacaria-01",
                        "parcel_id": "p2",
                        "scopes": "iot:write,lorawan:write"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create_key.status(), StatusCode::CREATED);
    let p2_key = read_json(create_key).await["api_key"].as_str().unwrap().to_string();

    let wrong_parcel_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/iot/edge/batch")
                .header("content-type", "application/json")
                .header("x-api-key", &p2_key)
                .header("x-forwarded-for", "10.56.1.6")
                .body(Body::from(json!({"items": [{"parcel_id": "p1", "temperature_c": 14.0}]}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(wrong_parcel_resp.status(), StatusCode::FORBIDDEN);

    // 5. Mixed offline replay batch (10B Base64 + Hex + Structured JSON + 1 invalid parcel -> partial resilience)
    let batch_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/iot/edge/batch")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {admin_token}"))
                .header("x-forwarded-for", "10.56.1.7")
                .body(Body::from(
                    json!({
                        "gateway_id": "gw-fazenda-vacaria-01",
                        "bridge_version": "vitifield-mqtt-bridge/6.0.0",
                        "items": [
                            {
                                "event_id": "ev-replay-1",
                                "device_id": "lora-au915-p1-chardonnay",
                                "parcel_id": "p1",
                                "protocol": "lorawan_au915",
                                "frm_payload": "/78lTggCAf4EZQ==",
                                "rssi_dbm": -92,
                                "snr_db": 7.5,
                                "spreading_factor": 9,
                                "frequency_mhz": 916.8,
                                "battery_v": 4.01,
                                "buffered_offline": true
                            },
                            {
                                "event_id": "ev-replay-2",
                                "device_id": "mqtt-gw-vacaria-p3",
                                "parcel_id": "p3",
                                "protocol": "mqtt_bridge",
                                "temperature_c": 18.0,
                                "relative_humidity_pct": 92.0,
                                "soil_moisture_pct": 30.0,
                                "leaf_wetness_hours": 11.0,
                                "precipitation_mm": 13.5,
                                "buffered_offline": true
                            },
                            {
                                "event_id": "ev-replay-bad-parcel",
                                "device_id": "lora-ghost",
                                "parcel_id": "parcela-inexistente",
                                "temperature_c": 15.0
                            }
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(batch_resp.status(), StatusCode::CREATED);
    let batch = read_json(batch_resp).await;
    assert_eq!(batch["accepted_count"], 2);
    assert_eq!(batch["rejected_count"], 1);
    assert_eq!(batch["buffered_replays_count"], 2);
    assert!(batch["alerts_triggered_count"].as_u64().unwrap() >= 2);

    // 6. Verify edge nodes listing, export-state, Prometheus & OpenAPI
    let nodes = read_json(
        app.clone()
            .oneshot(Request::builder().uri("/api/v1/iot/edge/nodes?gateway_id=gw-fazenda-vacaria-01").body(Body::empty()).unwrap())
            .await
            .unwrap(),
    )
    .await;
    assert!(nodes["count"].as_u64().unwrap() >= 2);
    assert!(nodes["total_buffered_replays"].as_u64().unwrap() >= 11);

    let snap = read_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/admin/export-state")
                    .header("authorization", format!("Bearer {admin_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert!(snap["counts"]["edge_nodes"].as_u64().unwrap() >= 2);
    assert!(snap["tables"]["edge_nodes"].is_array());

    let metrics_txt = String::from_utf8(
        app.clone()
            .oneshot(Request::builder().uri("/metrics").body(Body::empty()).unwrap())
            .await
            .unwrap()
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(metrics_txt.contains("vitifield_edge_batches_ingested_total 1"));
    assert!(metrics_txt.contains("vitifield_edge_nodes_total 2"));

    let oa = read_json(
        app.clone()
            .oneshot(Request::builder().uri("/api/v1/openapi.json").body(Body::empty()).unwrap())
            .await
            .unwrap(),
    )
    .await;
    for ep in [
        "/api/v1/iot/edge/nodes",
        "/api/v1/iot/edge/codec",
        "/api/v1/iot/edge/batch",
        "/api/v1/iot/edge/provision",
    ] {
        assert!(oa["paths"][ep].is_object(), "Faltando rota OpenAPI: {ep}");
    }

    // 7. MCP tools: codificar_decodificar_lorawan_10b & diagnosticar_nos_edge
    let mcp_codec = read_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({"jsonrpc":"2.0","id":70,"method":"tools/call","params":{"name":"codificar_decodificar_lorawan_10b","arguments":{"mode":"encode","temperature_c":-0.65,"relative_humidity_pct":95.5,"soil_moisture_pct":20.5,"leaf_wetness_hours":8.5,"precipitation_mm":11.25,"spreading_factor":9}}}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(mcp_codec["result"]["isError"], false);
    assert_eq!(mcp_codec["result"]["structuredContent"]["hex_payload"], "FFBF254E080201FE0465");

    let mcp_nodes = read_json(
        app.oneshot(
            Request::builder()
                .method("POST")
                .uri("/mcp")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"jsonrpc":"2.0","id":71,"method":"tools/call","params":{"name":"diagnosticar_nos_edge","arguments":{"parcel_id":"p1","include_provision":true}}}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap(),
    )
    .await;
    assert_eq!(mcp_nodes["result"]["isError"], false);
    assert!(mcp_nodes["result"]["structuredContent"]["count"].as_u64().unwrap() >= 1);
    assert!(mcp_nodes["result"]["structuredContent"]["provision"]["snippets"]["esp32_lorawan_defines_h"].is_string());
}

#[tokio::test]
async fn test_v6_security_hardening_rbac_headers_audit_and_mcp_31_tools() {
    let app = test_app();

    // 1. HTTP Security Headers present on health + X-Engine v6
    let health_resp = app
        .clone()
        .oneshot(Request::builder().uri("/api/v1/health").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(health_resp.status(), StatusCode::OK);
    assert_eq!(
        health_resp.headers().get("x-engine").and_then(|v| v.to_str().ok()),
        Some("vitifield-rs/axum-v6")
    );
    assert_eq!(
        health_resp.headers().get("x-content-type-options").and_then(|v| v.to_str().ok()),
        Some("nosniff")
    );
    assert_eq!(
        health_resp.headers().get("x-frame-options").and_then(|v| v.to_str().ok()),
        Some("SAMEORIGIN")
    );
    assert!(health_resp.headers().contains_key("referrer-policy"));
    assert!(health_resp.headers().contains_key("permissions-policy"));

    // 2. Privilege escalation blocked: anonymous user CANNOT self-register as admin or agronomo
    for forbidden_role in ["admin", "agronomo"] {
        let esc_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/register")
                    .header("content-type", "application/json")
                    .header("x-forwarded-for", "10.60.0.1")
                    .body(Body::from(
                        json!({
                            "email": format!("escalate_{forbidden_role}@vitifield.local"),
                            "name": "Tentativa Escalonamento",
                            "password": "password123",
                            "role": forbidden_role
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(esc_resp.status(), StatusCode::FORBIDDEN);
    }

    // Unknown role rejected with 400
    let bad_role = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/register")
                .header("content-type", "application/json")
                .header("x-forwarded-for", "10.60.0.2")
                .body(Body::from(
                    json!({
                        "email": "badrole@vitifield.local",
                        "name": "Bad Role",
                        "password": "password123",
                        "role": "superuser"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_role.status(), StatusCode::BAD_REQUEST);

    // 3. Authenticated admin CAN create an agronomo account
    let admin_token = login_token(&app, "admin@vitifield.local", "vitifield2026", "10.60.0.3").await;
    let agro_token = login_token(&app, "agronomo@vitifield.local", "campo2026", "10.60.0.4").await;

    let admin_reg_agro = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/register")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {admin_token}"))
                .header("x-forwarded-for", "10.60.0.5")
                .body(Body::from(
                    json!({
                        "email": "novo_agro_v6@vitifield.local",
                        "name": "Novo Agronomo v6",
                        "password": "password123",
                        "role": "agronomo"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(admin_reg_agro.status(), StatusCode::CREATED);
    assert_eq!(read_json(admin_reg_agro).await["user"]["role"], "agronomo");

    // 4. GET /api/v1/admin/security-audit RBAC: 401 unauth, 403 agronomo, 200 admin
    let unauth_audit = app
        .clone()
        .oneshot(Request::builder().uri("/api/v1/admin/security-audit").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(unauth_audit.status(), StatusCode::UNAUTHORIZED);

    let agro_audit = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/admin/security-audit")
                .header("authorization", format!("Bearer {agro_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(agro_audit.status(), StatusCode::FORBIDDEN);

    let ok_audit = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/admin/security-audit")
                .header("authorization", format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ok_audit.status(), StatusCode::OK);
    let audit_body = read_json(ok_audit).await;
    assert_eq!(audit_body["app_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(audit_body["failed_checks"], 0);
    assert_eq!(audit_body["audit_chain"]["valid"], true);
    assert_eq!(audit_body["sqlite"]["integrity_ok"], true);
    assert_eq!(audit_body["sqlite"]["foreign_keys_enabled"], true);
    assert!(audit_body["checks"].as_array().unwrap().len() >= 9);

    // 5. Prometheus exposes vitifield_build_info and vitifield_security_audits_total
    let m_txt = String::from_utf8(
        app.clone()
            .oneshot(Request::builder().uri("/metrics").body(Body::empty()).unwrap())
            .await
            .unwrap()
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(m_txt.contains(&format!(
        "vitifield_build_info{{version=\"{}\",engine=\"axum-0.8\"}} 1",
        env!("CARGO_PKG_VERSION")
    )));
    assert!(m_txt.contains("vitifield_security_audits_total 1"));

    // 6. OpenAPI 3.1 includes /api/v1/admin/security-audit
    let oa = read_json(
        app.clone()
            .oneshot(Request::builder().uri("/api/v1/openapi.json").body(Body::empty()).unwrap())
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(oa["info"]["version"], env!("CARGO_PKG_VERSION"));
    assert!(oa["paths"]["/api/v1/admin/security-audit"].is_object());

    // 7. MCP tools/list = 31 tools & auditar_seguranca_sistema executes cleanly
    let mcp_list = read_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("content-type", "application/json")
                    .body(Body::from(json!({"jsonrpc":"2.0","id":80,"method":"tools/list","params":{}}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(mcp_list["result"]["tools"].as_array().unwrap().len(), EXPECTED_MCP_TOOLS);

    let mcp_sec = read_json(
        app.oneshot(
            Request::builder()
                .method("POST")
                .uri("/mcp")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"jsonrpc":"2.0","id":81,"method":"tools/call","params":{"name":"auditar_seguranca_sistema","arguments":{}}}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap(),
    )
    .await;
    assert_eq!(mcp_sec["result"]["isError"], false);
    assert_eq!(mcp_sec["result"]["structuredContent"]["app_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(mcp_sec["result"]["structuredContent"]["audit_chain"]["valid"], true);
}

#[tokio::test]
async fn test_v61_ai_copilot_chat_history_providers_and_mcp_32() {
    let app = test_app();

    // 1. Detect AI providers (Ollama probe + local router + ONNX status)
    let prov = app
        .clone()
        .oneshot(Request::builder().uri("/api/v1/ai/providers").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(prov.status(), StatusCode::OK);
    let pbody = read_json(prov).await;
    assert_eq!(pbody["local_router"]["available"], true);
    assert_eq!(pbody["local_router"]["mcp_tools_connected"], EXPECTED_MCP_TOOLS);

    // 2. Empty message returns 400
    let bad = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/copilot/chat")
                .header("content-type", "application/json")
                .body(Body::from(json!({"message": "   "}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad.status(), StatusCode::BAD_REQUEST);

    // 3. Multi-tool agronomic query (alerts + carencia/caderno + ROI) using local_router
    let chat = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/copilot/chat")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "message": "Quais alertas criticos ativos existem, qual a carencia da P3 e qual o ROI?",
                        "session_id": "test-ai-01",
                        "parcel_id": "p3",
                        "provider": "local_router"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(chat.status(), StatusCode::OK);
    let cbody = read_json(chat).await;
    assert_eq!(cbody["provider_used"], "local_grounded_router");
    let tools = cbody["tools_executed"].as_array().unwrap();
    assert!(tools.len() >= 3);
    assert!(tools.iter().any(|t| t["name"] == "listar_alertas_ativos" && t["ok"] == true));
    assert!(tools.iter().any(|t| t["name"] == "listar_manejo_campo" && t["ok"] == true));
    assert!(tools.iter().any(|t| t["name"] == "simular_margem_safra" && t["ok"] == true));
    assert!(cbody["reply"].as_str().unwrap().len() > 40);

    // 4. Persistent history returns user + assistant messages, then DELETE clears
    let hist = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/copilot/history?session_id=test-ai-01&limit=20")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(hist.status(), StatusCode::OK);
    let hbody = read_json(hist).await;
    assert_eq!(hbody.as_array().unwrap().len(), 2);
    assert_eq!(hbody[0]["role"], "user");
    assert_eq!(hbody[1]["role"], "assistant");

    let clr = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri("/api/v1/copilot/history?session_id=test-ai-01")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(clr.status(), StatusCode::OK);
    assert_eq!(read_json(clr).await["deleted_rows"], 2);

    // 5. MCP tool #32 perguntar_copiloto_agronomico works over JSON-RPC 2.0
    let mcp_ai = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/mcp")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "jsonrpc": "2.0",
                        "id": 90,
                        "method": "tools/call",
                        "params": {
                            "name": "perguntar_copiloto_agronomico",
                            "arguments": {
                                "message": "Resuma as parcelas e a auditoria de seguranca",
                                "provider": "local_router"
                            }
                        }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(mcp_ai.status(), StatusCode::OK);
    let mbody = read_json(mcp_ai).await;
    assert_eq!(mbody["result"]["isError"], false);
    assert!(mbody["result"]["structuredContent"]["tools_executed"].as_array().unwrap().len() >= 2);
}

fn parse_sse_events(raw: &str) -> Vec<(String, Value)> {
    let mut events = Vec::new();
    for block in raw.split("\n\n") {
        let trimmed = block.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut ev_name = "message".to_string();
        let mut data_lines: Vec<&str> = Vec::new();
        for line in trimmed.lines() {
            let l = line.trim_end_matches('\r');
            if l.starts_with(':') || l.is_empty() {
                continue;
            }
            if let Some(rest) = l.strip_prefix("event:") {
                ev_name = rest.trim().to_string();
            } else if let Some(rest) = l.strip_prefix("data:") {
                data_lines.push(rest.trim_start());
            }
        }
        if !data_lines.is_empty() {
            let joined = data_lines.join("\n");
            let val: Value = serde_json::from_str(&joined).unwrap_or_else(|_| json!({"raw": joined}));
            events.push((ev_name, val));
        }
    }
    events
}

#[tokio::test]
async fn test_v62_copilot_sse_stream_react_chaining_evidence_and_verdicts() {
    let app = test_app();

    // 1. Empty message on /api/v1/copilot/stream -> 400 Bad Request (before opening SSE)
    let bad = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/copilot/stream")
                .header("content-type", "application/json")
                .body(Body::from(json!({"message": "   "}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad.status(), StatusCode::BAD_REQUEST);

    // 2. Compound spraying query via SSE streaming with ReAct multi-tool chaining
    let sse_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/copilot/stream")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "message": "Posso pulverizar a P3 amanha considerando vento, carencia e alertas?",
                        "session_id": "test-sse-v62",
                        "parcel_id": "p1",
                        "provider": "local_router",
                        "max_steps": 5,
                        "offline": true
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(sse_resp.status(), StatusCode::OK);
    let ct = sse_resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(ct.contains("text/event-stream"), "Expected SSE content-type, got {ct}");

    let raw_bytes = sse_resp.into_body().collect().await.unwrap().to_bytes();
    let raw_sse = String::from_utf8(raw_bytes.to_vec()).unwrap();
    let events = parse_sse_events(&raw_sse);

    // Verify full ReAct SSE lifecycle events
    assert!(events.iter().any(|(e, d)| e == "session_start" && d["parcel_id"] == "p3"));
    let thoughts: Vec<&Value> = events.iter().filter(|(e, _)| e == "thought").map(|(_, d)| d).collect();
    let tool_results: Vec<&Value> = events.iter().filter(|(e, _)| e == "tool_result").map(|(_, d)| d).collect();
    let chains: Vec<&Value> = events.iter().filter(|(e, _)| e == "chain_planned").map(|(_, d)| d).collect();
    let decisions: Vec<&Value> = events.iter().filter(|(e, _)| e == "decision").map(|(_, d)| d).collect();
    let tokens: Vec<&Value> = events.iter().filter(|(e, _)| e == "token").map(|(_, d)| d).collect();
    let done = events.iter().find(|(e, _)| e == "done").map(|(_, d)| d).expect("missing done event");

    assert!(thoughts.len() >= 4, "expected >=4 ReAct thoughts (3 initial + 1 chained)");
    assert_eq!(tool_results.len(), thoughts.len());
    assert!(
        chains.iter().any(|c| c["added_tool"] == "planejar_calda_pulverizacao"),
        "expected dynamic ReAct chaining of planejar_calda_pulverizacao"
    );
    assert_eq!(decisions.len(), 1);
    assert_eq!(decisions[0]["parcel_id"], "p3");
    assert!(
        matches!(
            decisions[0]["verdict"].as_str(),
            Some("APROVADO") | Some("APROVADO_COM_RESSALVAS") | Some("BLOQUEADO")
        )
    );
    assert!(tokens.len() >= 4, "expected progressive token chunks");

    // Reconstructed stream tokens must equal done.reply losslessly
    let reconstructed: String = tokens
        .iter()
        .filter_map(|t| t["delta"].as_str())
        .collect();
    assert_eq!(reconstructed, done["reply"].as_str().unwrap());
    assert!(done["chained_followups"].as_u64().unwrap() >= 1);
    assert!(done["evidence_cards"].as_array().unwrap().len() >= 4);
    assert!(done["react_steps"].as_array().unwrap().len() >= 4);

    // 3. History restores full ReAct trace, evidence cards & decision verdict
    let hist = read_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/copilot/history?session_id=test-sse-v62&limit=10")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let h_arr = hist.as_array().unwrap();
    assert_eq!(h_arr.len(), 2);
    assert_eq!(h_arr[1]["role"], "assistant");
    assert!(h_arr[1]["react_steps"].as_array().unwrap().len() >= 4);
    assert!(h_arr[1]["evidence_cards"].as_array().unwrap().len() >= 4);
    assert_eq!(h_arr[1]["decision"]["parcel_id"], "p3");
    assert!(h_arr[1]["chained_followups"].as_u64().unwrap() >= 1);

    // 4. Harvest PHI query on P3 (seeded with active 7-day PHI) -> BLOQUEADO + chained listar_parcelas
    let harv = read_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/copilot/chat")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "message": "Posso colher a P3 hoje verificando a carencia PHI?",
                            "session_id": "test-harvest-v62",
                            "provider": "local_router",
                            "offline": true
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(harv["decision"]["verdict"], "BLOQUEADO");
    assert!(harv["chained_followups"].as_u64().unwrap() >= 1);
    assert!(harv["tools_executed"]
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["name"] == "listar_parcelas"));

    // 5. Prometheus metrics, OpenAPI 3.1 & Healthcheck reflect Sprint AI-2 v6.2
    let m_txt = String::from_utf8(
        app.clone()
            .oneshot(Request::builder().uri("/metrics").body(Body::empty()).unwrap())
            .await
            .unwrap()
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(m_txt.contains("vitifield_copilot_streams_total 1"));
    assert!(m_txt.contains("vitifield_copilot_react_steps_total "));

    let oa = read_json(
        app.clone()
            .oneshot(Request::builder().uri("/api/v1/openapi.json").body(Body::empty()).unwrap())
            .await
            .unwrap(),
    )
    .await;
    assert!(oa["paths"]["/api/v1/copilot/stream"].is_object());

    let health = read_json(
        app.clone()
            .oneshot(Request::builder().uri("/api/v1/health").body(Body::empty()).unwrap())
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(health["copilot_stream_api"], "/api/v1/copilot/stream");
    assert_eq!(health["copilot_engine"], "react_multi_tool_sse_v2");

    // 6. MCP tool #32 returns ReAct steps, evidence cards and decision over JSON-RPC 2.0
    let mcp_react = read_json(
        app.oneshot(
            Request::builder()
                .method("POST")
                .uri("/mcp")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "jsonrpc": "2.0",
                        "id": 92,
                        "method": "tools/call",
                        "params": {
                            "name": "perguntar_copiloto_agronomico",
                            "arguments": {
                                "message": "Posso pulverizar a P3 amanha considerando vento, carencia e alertas?",
                                "provider": "local_router",
                                "offline": true,
                                "max_steps": 5
                            }
                        }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap(),
    )
    .await;
    assert_eq!(mcp_react["result"]["isError"], false);
    assert!(mcp_react["result"]["structuredContent"]["react_steps"].as_array().unwrap().len() >= 4);
    assert!(mcp_react["result"]["structuredContent"]["evidence_cards"].as_array().unwrap().len() >= 4);
    assert!(mcp_react["result"]["structuredContent"]["decision"].is_object());
}

#[tokio::test]
async fn test_v63_onnx_engine_status_decode_test_fallback_metrics_openapi_and_mcp_33() {
    let app = test_app();

    // 1. GET /api/v1/vision/onnx/status
    let st_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/vision/onnx/status")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(st_resp.status(), StatusCode::OK);
    let st = read_json(st_resp).await;
    assert_eq!(st["fallback_engine"], "rust_native_image_cc");
    assert!(st["decoder_supported_shapes"].as_array().unwrap().len() >= 3);
    assert!(st["recommended_build_command"].as_str().unwrap().contains("cargo build"));

    // 2. POST /api/v1/vision/onnx/decode-test (WGISD [1, 5, 8400] padrao)
    let dec_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/vision/onnx/decode-test")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "parcel_id": "p2",
                        "orig_w": 640,
                        "orig_h": 360,
                        "num_classes": 1,
                        "num_anchors": 8400,
                        "conf_threshold": 0.25,
                        "iou_threshold": 0.45
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(dec_resp.status(), StatusCode::OK);
    let dec = read_json(dec_resp).await;
    assert_eq!(dec["tensor_shape"], json!([1, 5, 8400]));
    assert_eq!(dec["layout"], "chw_yolov8");
    assert_eq!(dec["candidates_before_nms"], 4);
    assert_eq!(dec["suppressed_by_nms"], 1);
    assert_eq!(dec["detections"].as_array().unwrap().len(), 3);
    assert_eq!(dec["detections"][0]["bbox_px"], json!([117, 128, 183, 192]));

    // 3. POST /api/v1/vision/onnx/decode-test multiclasse transposto [1, 8400, 6]
    let mc_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/vision/onnx/decode-test")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "parcel_id": "p3",
                        "orig_w": 1280,
                        "orig_h": 720,
                        "num_classes": 2,
                        "num_anchors": 8400,
                        "transposed": true,
                        "boxes": [
                            {"cx": 320.0, "cy": 320.0, "w": 100.0, "h": 80.0, "confidence": 0.92, "class_id": 0, "anchor_index": 5},
                            {"cx": 322.0, "cy": 321.0, "w": 96.0, "h": 78.0, "confidence": 0.85, "class_id": 1, "anchor_index": 6}
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(mc_resp.status(), StatusCode::OK);
    let mc = read_json(mc_resp).await;
    assert_eq!(mc["layout"], "hwc_transposed");
    assert_eq!(mc["detections"].as_array().unwrap().len(), 2);
    assert_eq!(mc["suppressed_by_nms"], 0);
    // Unletterbox 1280x720 (scale=0.5, pad_y=140): (320,320,100,80) -> [540, 280, 740, 440]
    assert_eq!(mc["detections"][0]["bbox_px"], json!([540, 280, 740, 440]));

    // 4. Validacoes de erro 400 (limiares e dimensoes invalidas)
    let bad_dec = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/vision/onnx/decode-test")
                .header("content-type", "application/json")
                .body(Body::from(json!({"conf_threshold": 1.5}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_dec.status(), StatusCode::BAD_REQUEST);

    let bad_zero = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/vision/onnx/decode-test")
                .header("content-type", "application/json")
                .body(Body::from(json!({"orig_w": 0, "orig_h": 360}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_zero.status(), StatusCode::BAD_REQUEST);

    let bad_vision_conf = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/vision/analyze?parcel_id=p2&use_sample=true&conf=1.8")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_vision_conf.status(), StatusCode::BAD_REQUEST);

    // 5. Analyze + Annotate com telemetria onnx_runtime e header X-Vision-Backend
    let an_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/vision/analyze?parcel_id=p2&use_sample=true&conf=0.30&iou=0.45")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(an_resp.status(), StatusCode::OK);
    let an = read_json(an_resp).await;
    assert_eq!(an["clusters_or_fruits_detected"], 3);
    assert!(an["onnx_runtime"].is_object());
    assert_eq!(an["onnx_runtime"]["fallback_used"], true);

    let ann_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/vision/annotate?parcel_id=p2&use_sample=true&conf=0.25&iou=0.45")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ann_resp.status(), StatusCode::OK);
    assert!(ann_resp.headers().get("X-Vision-Backend").is_some());

    // 6. Metricas Prometheus + OpenAPI 3.1
    let met_resp = app
        .clone()
        .oneshot(Request::builder().uri("/metrics").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(met_resp.status(), StatusCode::OK);
    let met_text = String::from_utf8(
        met_resp.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
    .unwrap();
    assert!(met_text.contains("vitifield_vision_onnx_inferences_total"));
    assert!(met_text.contains("vitifield_vision_fallback_inferences_total 2"));
    assert!(met_text.contains("vitifield_vision_yolov8_decodes_total 2"));
    assert!(met_text.contains("vitifield_onnx_engine_info{"));

    let oa_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/openapi.json")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(oa_resp.status(), StatusCode::OK);
    let oa = read_json(oa_resp).await;
    assert!(oa["paths"]["/api/v1/vision/onnx/status"].is_object());
    assert!(oa["paths"]["/api/v1/vision/onnx/decode-test"].is_object());

    // 7. MCP tool #33 diagnosticar_motor_onnx
    let mcp_onnx = read_json(
        app.oneshot(
            Request::builder()
                .method("POST")
                .uri("/mcp")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "jsonrpc": "2.0",
                        "id": 93,
                        "method": "tools/call",
                        "params": {
                            "name": "diagnosticar_motor_onnx",
                            "arguments": {
                                "run_decode_self_test": true,
                                "parcel_id": "p2",
                                "conf_threshold": 0.25,
                                "iou_threshold": 0.45
                            }
                        }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap(),
    )
    .await;
    assert_eq!(mcp_onnx["result"]["isError"], false);
    assert_eq!(
        mcp_onnx["result"]["structuredContent"]["decode_self_test"]["detections"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        mcp_onnx["result"]["structuredContent"]["decode_self_test"]["suppressed_by_nms"],
        1
    );
}

#[tokio::test]
async fn test_v64_vision_analytics_horsfall_barratt_history_calibration_errors_and_mcp_35() {
    let app = test_app();

    // 1. GET /api/v1/vision/calibration
    let cal_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/vision/calibration")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cal_resp.status(), StatusCode::OK);
    let cal = read_json(cal_resp).await;
    assert_eq!(cal["horsfall_barratt_scale"].as_array().unwrap().len(), 12);
    assert!(cal["cultivar_profiles"].as_array().unwrap().len() >= 10);

    // 2. GET /api/v1/vision/history inicial (com seed temporal de 6 inspecoes em 4 parcelas)
    let hist_init_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/vision/history")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(hist_init_resp.status(), StatusCode::OK);
    let hist_init = read_json(hist_init_resp).await;
    assert_eq!(hist_init["total_inspections"], 6);
    assert_eq!(hist_init["comparative_summary"]["parcels_inspected"], 4);
    assert_eq!(
        hist_init["comparative_summary"]["highest_severity_parcel_id"],
        "p3"
    );

    // 3. POST /api/v1/vision/analyze com calibracao explicita (plants_in_frame=0.25 -> 12 cachos visiveis/planta)
    let analyze_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/vision/analyze?parcel_id=p1&use_sample=true&plants_in_frame=0.25")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(analyze_resp.status(), StatusCode::OK);
    let an = read_json(analyze_resp).await;
    assert!(an["log_id"].as_i64().unwrap() > 0);
    let y = &an["agronomic_analytics"]["yield_estimate"];
    let f = &an["agronomic_analytics"]["foliar_severity"];
    assert_eq!(y["cultivar"], "Chardonnay");
    assert_eq!(y["calibration_profile"], "chardonnay");
    assert!(y["clusters_per_plant"].as_f64().unwrap() > 12.0);
    assert!(y["kg_per_plant"].as_f64().unwrap() > 1.5);
    assert!(y["estimated_yield_t_ha"].as_f64().unwrap() > 5.0);
    assert!(y["confidence_interval"]["high_t_ha"].as_f64().unwrap() > y["confidence_interval"]["low_t_ha"].as_f64().unwrap());
    let hb_grade = f["grade"].as_u64().unwrap();
    assert!((1..=12).contains(&hb_grade));
    assert!(f["canopy_severity_pct"].as_f64().unwrap() >= 0.0);

    // 4. POST /api/v1/vision/annotate retorna PNG + cabecalhos X-Yield-Est-T-Ha e X-HB-Grade
    let ann_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/vision/annotate?parcel_id=p4&use_sample=true&plants_in_frame=0.1")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ann_resp.status(), StatusCode::OK);
    assert!(ann_resp.headers().get("X-Yield-Est-T-Ha").is_some());
    assert!(ann_resp.headers().get("X-HB-Grade").is_some());

    // 5. GET /api/v1/vision/history filtrado por parcela p1 reflete nova inspecao (3 registros em p1)
    let hist_p1_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/vision/history?parcel_id=p1&limit=20")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(hist_p1_resp.status(), StatusCode::OK);
    let hist_p1 = read_json(hist_p1_resp).await;
    assert_eq!(hist_p1["parcel_filter"], "p1");
    assert_eq!(hist_p1["total_inspections"], 3);
    assert_eq!(hist_p1["parcel_trends"].as_array().unwrap().len(), 1);
    assert_eq!(
        hist_p1["parcel_trends"][0]["sparkline_points"]
            .as_array()
            .unwrap()
            .len(),
        3
    );

    // 6. Casos de erro HTTP 400 e 404
    let err_404_analyze = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/vision/analyze?parcel_id=nao-existe&use_sample=true")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(err_404_analyze.status(), StatusCode::NOT_FOUND);

    let err_400_plants = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/vision/analyze?parcel_id=p1&use_sample=true&plants_in_frame=0")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(err_400_plants.status(), StatusCode::BAD_REQUEST);

    let err_400_occ = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/vision/analyze?parcel_id=p1&use_sample=true&occlusion_factor=9.0")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(err_400_occ.status(), StatusCode::BAD_REQUEST);

    let err_404_hist_parcel = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/vision/history?parcel_id=nao-existe")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(err_404_hist_parcel.status(), StatusCode::NOT_FOUND);

    let err_404_hist_prop = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/vision/history?property_id=prop-inexistente")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(err_404_hist_prop.status(), StatusCode::NOT_FOUND);

    let err_400_limit = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/vision/history?limit=0")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(err_400_limit.status(), StatusCode::BAD_REQUEST);

    // 7. Prometheus & OpenAPI 3.1
    let met_resp = app
        .clone()
        .oneshot(Request::builder().uri("/metrics").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let met_text =
        String::from_utf8(met_resp.into_body().collect().await.unwrap().to_bytes().to_vec())
            .unwrap();
    assert!(met_text.contains("vitifield_vision_analytics_computed_total 2"));
    assert!(met_text.contains("vitifield_vision_history_queries_total 2"));
    assert!(met_text.contains("vitifield_vision_logs_total 8"));

    let oa = read_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/openapi.json")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert!(oa["paths"]["/api/v1/vision/history"].is_object());
    assert!(oa["paths"]["/api/v1/vision/calibration"].is_object());

    // 8. MCP tools #34 analisar_produtividade_e_severidade_visao & #35 historico_comparativo_visao
    let mcp_an = read_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "jsonrpc": "2.0",
                            "id": 94,
                            "method": "tools/call",
                            "params": {
                                "name": "analisar_produtividade_e_severidade_visao",
                                "arguments": {
                                    "parcel_id": "p3",
                                    "detected_units": 12,
                                    "lesion_spots_detected": 3,
                                    "image_lesion_coverage_pct": 5.5,
                                    "green_canopy_coverage_pct": 28.0,
                                    "plants_in_frame": 1.0,
                                    "persist_log": true
                                }
                            }
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(mcp_an["result"]["isError"], false);
    assert!(mcp_an["result"]["structuredContent"]["log_id"].as_i64().unwrap() > 0);
    assert_eq!(
        mcp_an["result"]["structuredContent"]["agronomic_analytics"]["foliar_severity"]["grade"],
        5
    );

    let mcp_hist = read_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "jsonrpc": "2.0",
                            "id": 95,
                            "method": "tools/call",
                            "params": {
                                "name": "historico_comparativo_visao",
                                "arguments": { "limit": 50 }
                            }
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(mcp_hist["result"]["isError"], false);
    assert_eq!(mcp_hist["result"]["structuredContent"]["total_inspections"], 9);

    // 9. Copiloto IA ReAct aciona automaticamente historico_comparativo_visao para pergunta sobre Horsfall-Barratt
    let cop_resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/copilot/chat")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "message": "Qual o historico de visao e severidade foliar Horsfall-Barratt da parcela P3?",
                        "parcel_id": "p3",
                        "provider": "local_router",
                        "offline": true
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cop_resp.status(), StatusCode::OK);
    let cop = read_json(cop_resp).await;
    let executed: Vec<&str> = cop["tools_executed"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert!(
        executed.contains(&"historico_comparativo_visao"),
        "Copiloto nao acionou historico_comparativo_visao: {executed:?}"
    );
}

#[tokio::test]
async fn test_v65_ml_yield_ridge_gbds_5fold_cv_predict_and_errors() {
    let app = test_app();

    // 1. GET /api/v1/ml/yield/history (seed de 30 safras 2020-2025)
    let hist_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/ml/yield/history")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(hist_resp.status(), StatusCode::OK);
    let hist = read_json(hist_resp).await;
    assert_eq!(hist["count"], 30);
    assert_eq!(hist["total_in_database"], 30);
    assert_eq!(hist["summary"]["uva_records"], 18);
    assert_eq!(hist["summary"]["maca_records"], 12);
    assert!(hist["sample_csv"].as_str().unwrap().contains("actual_yield_t_ha"));

    // Filtros validos e erros 400 / 404
    let hist_maca = read_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/ml/yield/history?crop_type=maca&limit=50")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(hist_maca["count"], 12);

    let err_404_hist = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/ml/yield/history?parcel_id=nao-existe")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(err_404_hist.status(), StatusCode::NOT_FOUND);

    let err_400_crop = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/ml/yield/history?crop_type=banana")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(err_400_crop.status(), StatusCode::BAD_REQUEST);

    let err_400_limit = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/ml/yield/history?limit=0")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(err_400_limit.status(), StatusCode::BAD_REQUEST);

    // 2. POST /api/v1/ml/yield/train (validacao cruzada 5-fold + comparativo + feature importance)
    let train_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/ml/yield/train")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "ridge_lambda": 1.25,
                        "n_estimators": 48,
                        "learning_rate": 0.10,
                        "cv_folds": 5
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(train_resp.status(), StatusCode::OK);
    let tr = read_json(train_resp).await;
    assert_eq!(tr["sample_count"], 30);
    assert_eq!(tr["fold_metrics"].as_array().unwrap().len(), 5);
    assert_eq!(tr["model_comparison"].as_array().unwrap().len(), 3);
    assert!(tr["cv_metrics"]["r2"].as_f64().unwrap() > 0.96);
    assert!(tr["cv_metrics"]["mae_t_ha"].as_f64().unwrap() < 2.2);
    assert!(tr["cv_metrics"]["rmse_t_ha"].as_f64().unwrap() < 3.0);
    assert!(tr["ci90_coverage_oof_pct"].as_f64().unwrap() >= 80.0);
    let imp_sum: f64 = tr["feature_importance"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["combined_importance_pct"].as_f64().unwrap())
        .sum();
    assert!((imp_sum - 100.0).abs() <= 0.2, "Soma importancia: {imp_sum}");

    // Hiperparametro invalido -> 400
    let bad_train = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/ml/yield/train")
                .header("content-type", "application/json")
                .body(Body::from(json!({"ridge_lambda": -5.0}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_train.status(), StatusCode::BAD_REQUEST);

    // 3. GET /api/v1/ml/yield/predict (todas as 5 parcelas)
    let pred_all_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/ml/yield/predict")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(pred_all_resp.status(), StatusCode::OK);
    let pred_all = read_json(pred_all_resp).await;
    assert_eq!(pred_all["mode"], "all_parcels");
    assert_eq!(pred_all["count"], 5);
    assert!(pred_all["farm_totals"]["predicted_total_tons"].as_f64().unwrap() > 400.0);

    // 4. GET /api/v1/ml/yield/predict?parcel_id=p1 e 404 para inexistente
    let pred_p1 = read_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/ml/yield/predict?parcel_id=p1")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(pred_p1["mode"], "single_parcel");
    let p1 = &pred_p1["prediction"];
    assert_eq!(p1["parcel_id"], "p1");
    assert!(p1["ci90_low_t_ha"].as_f64().unwrap() < p1["predicted_yield_t_ha"].as_f64().unwrap());
    assert!(p1["predicted_yield_t_ha"].as_f64().unwrap() < p1["ci90_high_t_ha"].as_f64().unwrap());

    let pred_404 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/ml/yield/predict?parcel_id=inexistente")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(pred_404.status(), StatusCode::NOT_FOUND);

    // 5. POST /api/v1/ml/yield/predict (override com severidade alta reduz produtividade prevista)
    let pred_clean = read_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/ml/yield/predict")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "parcel_id": "p4",
                            "disease_severity_pct": 1.0,
                            "ndvi_mean": 0.80
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let pred_sick = read_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/ml/yield/predict")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "parcel_id": "p4",
                            "disease_severity_pct": 25.0,
                            "ndvi_mean": 0.65
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert!(
        pred_sick["prediction"]["predicted_yield_t_ha"].as_f64().unwrap()
            < pred_clean["prediction"]["predicted_yield_t_ha"].as_f64().unwrap(),
        "Maior severidade foliar + menor NDVI deve reduzir produtividade prevista"
    );

    // Override fora da faixa fisica -> 400
    let pred_400 = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/ml/yield/predict")
                .header("content-type", "application/json")
                .body(Body::from(json!({"parcel_id": "p1", "ndvi_mean": 1.8}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(pred_400.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn test_v65_ml_import_history_csv_auth_rbac_retrain_audit_mcp_and_copilot() {
    let app = test_app();
    let sample_csv = vitifield_rs::services::ml_yield::sample_harvest_csv();

    // 1. Sem JWT -> 401
    let no_auth = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/ml/import-history-csv")
                .header("content-type", "text/csv")
                .body(Body::from(sample_csv))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(no_auth.status(), StatusCode::UNAUTHORIZED);

    // 2. Perfil 'produtor' -> 403
    let reg_prod = read_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/register")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "email": "produtor_ml@vitifield.local",
                            "name": "Produtor ML",
                            "password": "senha_segura_123",
                            "role": "produtor"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let prod_token = reg_prod["token"].as_str().unwrap().to_string();

    let forb = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/ml/import-history-csv")
                .header("authorization", format!("Bearer {prod_token}"))
                .header("content-type", "text/csv")
                .body(Body::from(sample_csv))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(forb.status(), StatusCode::FORBIDDEN);

    // 3. Admin JWT + CSV invalido -> 400
    let login_res = read_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/login")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({"email":"admin@vitifield.local","password":"vitifield2026"}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let admin_token = login_res["token"].as_str().unwrap().to_string();
    let bad_csv = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/ml/import-history-csv")
                .header("authorization", format!("Bearer {admin_token}"))
                .header("content-type", "text/csv")
                .body(Body::from("coluna_a;coluna_b\n1;2\n"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_csv.status(), StatusCode::BAD_REQUEST);

    // 4. Admin JWT + CSV real PT-BR (text/csv) -> 201 + re-treino automatico (30 + 5 = 35)
    let imp_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/ml/import-history-csv")
                .header("authorization", format!("Bearer {admin_token}"))
                .header("content-type", "text/csv")
                .body(Body::from(sample_csv))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(imp_resp.status(), StatusCode::CREATED);
    let imp = read_json(imp_resp).await;
    assert_eq!(imp["imported_count"], 5);
    assert_eq!(imp["rejected_count"], 0);
    assert_eq!(imp["delimiter_detected"], ";");
    assert_eq!(imp["total_history_records"], 35);
    assert_eq!(imp["retrained_model"]["sample_count"], 35);
    assert!(imp["retrained_model"]["cv_metrics"]["r2"].as_f64().unwrap() > 0.96);

    // 5. Prometheus e OpenAPI 3.1 refletem as metricas e rotas ML
    let met_resp = app
        .clone()
        .oneshot(Request::builder().uri("/metrics").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let met_text =
        String::from_utf8(met_resp.into_body().collect().await.unwrap().to_bytes().to_vec())
            .unwrap();
    assert!(met_text.contains("vitifield_ml_csv_imports_total 1"));
    assert!(met_text.contains("vitifield_ml_yield_trains_total 1"));
    assert!(met_text.contains("vitifield_harvest_history_total 35"));
    assert!(met_text.contains("vitifield_ml_yield_cv_r2 0.9"));

    let oa = read_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/openapi.json")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert!(oa["paths"]["/api/v1/ml/import-history-csv"].is_object());
    assert!(oa["paths"]["/api/v1/ml/yield/train"].is_object());
    assert!(oa["paths"]["/api/v1/ml/yield/predict"].is_object());
    assert!(oa["paths"]["/api/v1/ml/yield/history"].is_object());

    // 6. MCP tools #36 prever_produtividade_ml & #37 treinar_modelo_produtividade_ml
    let mcp36 = read_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "jsonrpc": "2.0",
                            "id": 136,
                            "method": "tools/call",
                            "params": {
                                "name": "prever_produtividade_ml",
                                "arguments": {"parcel_id": "p5"}
                            }
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(mcp36["result"]["isError"], false);
    assert_eq!(mcp36["result"]["structuredContent"]["prediction"]["parcel_id"], "p5");
    assert!(
        mcp36["result"]["structuredContent"]["prediction"]["predicted_yield_t_ha"]
            .as_f64()
            .unwrap()
            > 30.0
    );

    let mcp37 = read_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "jsonrpc": "2.0",
                            "id": 137,
                            "method": "tools/call",
                            "params": {
                                "name": "treinar_modelo_produtividade_ml",
                                "arguments": {"cv_folds": 5}
                            }
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(mcp37["result"]["isError"], false);
    assert_eq!(mcp37["result"]["structuredContent"]["sample_count"], 35);

    // 7. Copiloto IA ReAct aciona prever_produtividade_ml + treinar_modelo_produtividade_ml
    let cop_resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/copilot/chat")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "message": "Qual a previsao ML de produtividade em t/ha da P1 com R2 e importancia de variaveis?",
                        "parcel_id": "p1",
                        "provider": "local_router",
                        "offline": true
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cop_resp.status(), StatusCode::OK);
    let cop = read_json(cop_resp).await;
    let tools_exec: Vec<&str> = cop["tools_executed"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert!(
        tools_exec.contains(&"prever_produtividade_ml"),
        "Copiloto nao acionou prever_produtividade_ml: {tools_exec:?}"
    );
    assert!(
        tools_exec.contains(&"treinar_modelo_produtividade_ml"),
        "Copiloto nao acionou treinar_modelo_produtividade_ml: {tools_exec:?}"
    );
}

#[tokio::test]
async fn test_v66_ml_disease_train_predict_calibration_explainability_and_errors() {
    let app = test_app();

    // 1. Observacoes epidemiologicas semeadas (90 registros) + filtros + validacao 400
    let obs_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/ml/disease/observations?crop_type=uva&limit=100")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(obs_resp.status(), StatusCode::OK);
    let obs_body = read_json(obs_resp).await;
    assert_eq!(obs_body["total_in_db"], 90);
    assert!(obs_body["count"].as_u64().unwrap() > 0);
    assert!(obs_body["prevalence"]["mildio"]["prevalence_pct"].is_number());

    let bad_crop = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/ml/disease/observations?crop_type=milho")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_crop.status(), StatusCode::BAD_REQUEST);

    let bad_limit = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/ml/disease/observations?limit=0")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_limit.status(), StatusCode::BAD_REQUEST);

    // 2. Treino da suite L2 + Platt (CV estratificada 5-fold) + erros 400
    let train_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/ml/train-disease")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"l2_lambda": 1.5, "cv_folds": 5, "calibrate_platt": true}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(train_resp.status(), StatusCode::OK);
    let train_body = read_json(train_resp).await;
    assert_eq!(train_body["sample_count"], 90);
    assert!(train_body["macro_roc_auc"].as_f64().unwrap() >= 0.88);
    assert!(train_body["macro_f1"].as_f64().unwrap() >= 0.80);
    assert!(train_body["macro_brier_calibrated"].as_f64().unwrap() <= 0.16);
    let targets = train_body["targets"].as_array().unwrap();
    assert_eq!(targets.len(), 3);
    for t in targets {
        assert_eq!(t["converged"], true);
        assert!(t["cv_metrics"]["roc_auc"].as_f64().unwrap() >= 0.85);
        assert!(t["cv_metrics"]["f1_score"].as_f64().unwrap() >= 0.75);
        assert!(t["cv_metrics"]["roc_curve"].as_array().unwrap().len() >= 3);
        assert_eq!(t["feature_importance"].as_array().unwrap().len(), 12);
    }

    let bad_train_cfg = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/ml/train-disease")
                .header("content-type", "application/json")
                .body(Body::from(json!({"l2_lambda": 0.0}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_train_cfg.status(), StatusCode::BAD_REQUEST);

    let bad_train_json = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/ml/train-disease")
                .header("content-type", "application/json")
                .body(Body::from("{invalido"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_train_json.status(), StatusCode::BAD_REQUEST);

    // 3. GET /api/v1/ml/predict-disease (todas as parcelas + parcela especifica + 404)
    let pred_all_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/ml/predict-disease")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(pred_all_resp.status(), StatusCode::OK);
    let pred_all = read_json(pred_all_resp).await;
    assert_eq!(pred_all["mode"], "all_parcels");
    assert_eq!(pred_all["count"], 5);
    assert!(pred_all["farm_summary"]["highest_probability_pct"].is_number());

    let pred_p3_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/ml/predict-disease?parcel_id=p3")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(pred_p3_resp.status(), StatusCode::OK);
    let pred_p3 = read_json(pred_p3_resp).await;
    assert_eq!(pred_p3["mode"], "single_parcel");
    assert_eq!(pred_p3["prediction"]["parcel_id"], "p3");
    assert_eq!(pred_p3["prediction"]["horizon_hours"], 72);
    for t in pred_p3["prediction"]["targets"].as_array().unwrap() {
        let base_l = t["baseline_logit"].as_f64().unwrap();
        let cal_l = t["calibrated_logit"].as_f64().unwrap();
        let sum_l: f64 = t["contributions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["logit_contribution"].as_f64().unwrap())
            .sum();
        assert!(
            (base_l + sum_l - cal_l).abs() < 0.02,
            "Identidade aditiva em log-odds falhou para {}",
            t["target"]
        );
    }

    let pred_404 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/ml/predict-disease?parcel_id=nao_existe")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(pred_404.status(), StatusCode::NOT_FOUND);

    // 4. POST /api/v1/ml/predict-disease (sensibilidade fisica + custom + 400 + 404)
    let wet_grape = read_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/ml/predict-disease")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "parcel_id": "p3",
                            "temperature_c": 19.5,
                            "relative_humidity_pct": 94.0,
                            "leaf_wetness_hours_72h": 38.0,
                            "precipitation_mm_72h": 44.0,
                            "soil_moisture_pct": 36.0,
                            "prior_disease_pct": 12.0
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let dry_custom = read_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/ml/predict-disease")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "crop_type": "uva",
                            "cultivar": "Syrah",
                            "temperature_c": 32.5,
                            "relative_humidity_pct": 36.0,
                            "leaf_wetness_hours_72h": 0.5,
                            "precipitation_mm_72h": 0.0,
                            "soil_moisture_pct": 11.0,
                            "ndvi_mean": 0.48,
                            "ndre_mean": 0.27,
                            "prior_disease_pct": 1.0
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(wet_grape["mode"], "parcel_with_overrides");
    assert_eq!(dry_custom["mode"], "custom_features");
    let mildio_wet = wet_grape["prediction"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["target"] == "mildio")
        .unwrap()["probability_pct"]
        .as_f64()
        .unwrap();
    let deficit_dry = dry_custom["prediction"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["target"] == "deficit_hidrico")
        .unwrap()["probability_pct"]
        .as_f64()
        .unwrap();
    assert!(mildio_wet > 75.0, "Mildio umido esperado >75%, obtido {mildio_wet}");
    assert!(deficit_dry > 75.0, "Deficit seco esperado >75%, obtido {deficit_dry}");

    let post_400 = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/ml/predict-disease")
                .header("content-type", "application/json")
                .body(Body::from(json!({"parcel_id": "p3", "relative_humidity_pct": 140.0}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(post_400.status(), StatusCode::BAD_REQUEST);

    let post_404 = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/ml/predict-disease")
                .header("content-type", "application/json")
                .body(Body::from(json!({"parcel_id": "inexistente"}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(post_404.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn test_v66_ml_disease_observations_auth_rbac_retrain_prometheus_openapi_mcp_and_copilot() {
    let app = test_app();
    let valid_obs = json!({
        "parcel_id": "p3",
        "crop_type": "uva",
        "cultivar": "Syrah",
        "temperature_c": 19.2,
        "relative_humidity_pct": 92.0,
        "leaf_wetness_hours_72h": 31.0,
        "precipitation_mm_72h": 35.0,
        "soil_moisture_pct": 33.5,
        "ndvi_mean": 0.69,
        "ndre_mean": 0.43,
        "prior_disease_pct": 9.5,
        "mildio_occurred": true,
        "sarna_occurred": false,
        "deficit_hidrico_occurred": false,
        "source": "teste_integracao",
        "notes": "Foco confirmado em inspeção pós-chuva"
    });

    // 1. Sem JWT -> 401
    let no_auth = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/ml/disease/observations")
                .header("content-type", "application/json")
                .body(Body::from(valid_obs.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(no_auth.status(), StatusCode::UNAUTHORIZED);

    // 2. Perfil 'produtor' -> 403
    let reg_prod = read_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/register")
                    .header("content-type", "application/json")
                    .header("x-forwarded-for", "10.66.0.1")
                    .body(Body::from(
                        json!({
                            "email": "produtor_v66@vitifield.local",
                            "name": "Produtor v66",
                            "password": "senha_segura_123",
                            "role": "produtor"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let prod_token = reg_prod["token"].as_str().unwrap().to_string();

    let forb = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/ml/disease/observations")
                .header("authorization", format!("Bearer {prod_token}"))
                .header("content-type", "application/json")
                .body(Body::from(valid_obs.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(forb.status(), StatusCode::FORBIDDEN);

    // 3. Admin JWT + parcela inexistente -> 404, faixa invalida -> 400, valido -> 201 + re-treino
    let admin_token = login_token(&app, "admin@vitifield.local", "vitifield2026", "10.66.0.2").await;

    let mut missing_parcel_obs = valid_obs.clone();
    missing_parcel_obs["parcel_id"] = json!("p999");
    let resp_404 = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/ml/disease/observations")
                .header("authorization", format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(Body::from(missing_parcel_obs.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp_404.status(), StatusCode::NOT_FOUND);

    let mut invalid_obs = valid_obs.clone();
    invalid_obs["leaf_wetness_hours_72h"] = json!(120.0);
    let resp_400 = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/ml/disease/observations")
                .header("authorization", format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(Body::from(invalid_obs.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp_400.status(), StatusCode::BAD_REQUEST);

    let created_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/ml/disease/observations")
                .header("authorization", format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(Body::from(valid_obs.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(created_resp.status(), StatusCode::CREATED);
    let created = read_json(created_resp).await;
    assert_eq!(created["observation"]["parcel_id"], "p3");
    assert_eq!(created["retrained_model"]["sample_count"], 91);
    assert!(created["retrained_model"]["macro_roc_auc"].as_f64().unwrap() >= 0.88);

    // 4. Prometheus e OpenAPI 3.1
    let _ = app
        .clone()
        .oneshot(Request::builder().uri("/api/v1/ml/predict-disease?parcel_id=p3").body(Body::empty()).unwrap())
        .await
        .unwrap();

    let met_resp = app
        .clone()
        .oneshot(Request::builder().uri("/metrics").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let met_text =
        String::from_utf8(met_resp.into_body().collect().await.unwrap().to_bytes().to_vec())
            .unwrap();
    assert!(met_text.contains("vitifield_ml_disease_trains_total 1"));
    assert!(met_text.contains("vitifield_ml_disease_predictions_total 1"));
    assert!(met_text.contains("vitifield_disease_observations_total 91"));
    assert!(met_text.contains("vitifield_ml_disease_macro_f1 0."));
    assert!(met_text.contains("vitifield_ml_disease_macro_roc_auc 0."));

    let oa = read_json(
        app.clone()
            .oneshot(Request::builder().uri("/api/v1/openapi.json").body(Body::empty()).unwrap())
            .await
            .unwrap(),
    )
    .await;
    assert!(oa["paths"]["/api/v1/ml/train-disease"].is_object());
    assert!(oa["paths"]["/api/v1/ml/predict-disease"].is_object());
    assert!(oa["paths"]["/api/v1/ml/disease/observations"].is_object());

    // 5. MCP tools #38 prever_risco_doencas_ml e #39 treinar_modelo_doencas_ml
    let mcp38 = read_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "jsonrpc": "2.0",
                            "id": 138,
                            "method": "tools/call",
                            "params": {
                                "name": "prever_risco_doencas_ml",
                                "arguments": {"parcel_id": "p3"}
                            }
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(mcp38["result"]["isError"], false);
    assert_eq!(mcp38["result"]["structuredContent"]["prediction"]["parcel_id"], "p3");
    assert_eq!(
        mcp38["result"]["structuredContent"]["prediction"]["targets"].as_array().unwrap().len(),
        3
    );

    let mcp39 = read_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "jsonrpc": "2.0",
                            "id": 139,
                            "method": "tools/call",
                            "params": {
                                "name": "treinar_modelo_doencas_ml",
                                "arguments": {"cv_folds": 5, "l2_lambda": 1.5}
                            }
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(mcp39["result"]["isError"], false);
    assert_eq!(mcp39["result"]["structuredContent"]["sample_count"], 91);

    // 6. Copiloto IA ReAct aciona prever_risco_doencas_ml + treinar_modelo_doencas_ml
    let cop_resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/copilot/chat")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "message": "Qual o risco probabilistico 72h de mildio, sarna e deficit hidrico na P3 com ROC-AUC e F1?",
                        "parcel_id": "p3",
                        "provider": "local_router",
                        "offline": true
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cop_resp.status(), StatusCode::OK);
    let cop = read_json(cop_resp).await;
    let tools_exec: Vec<&str> = cop["tools_executed"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert!(
        tools_exec.contains(&"prever_risco_doencas_ml"),
        "Copiloto nao acionou prever_risco_doencas_ml: {tools_exec:?}"
    );
    assert!(
        tools_exec.contains(&"treinar_modelo_doencas_ml"),
        "Copiloto nao acionou treinar_modelo_doencas_ml: {tools_exec:?}"
    );
}
