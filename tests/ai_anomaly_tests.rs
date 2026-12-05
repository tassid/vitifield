//! Testes de integracao da Sprint AI-8 (v6.8.0): deteccao nao-supervisionada de anomalias IoT,
//! escore de confiabilidade por estacao, persistencia, alertas, MCP, Copiloto, OpenAPI e Prometheus.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use chrono::{Duration, Utc};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

use vitifield_rs::build_app;
use vitifield_rs::config::AppConfig;
use vitifield_rs::db::Database;

fn test_app() -> axum::Router {
    build_app(Database::open_in_memory().unwrap(), AppConfig::from_env())
}

async fn call(app: &axum::Router, method: &str, uri: &str, body: Option<Value>, token: Option<&str>) -> (StatusCode, Value) {
    let mut b = Request::builder().method(method).uri(uri).header("x-forwarded-for", "10.88.0.1");
    if body.is_some() {
        b = b.header("content-type", "application/json");
    }
    if let Some(t) = token {
        b = b.header("authorization", format!("Bearer {t}"));
    }
    let req = b.body(body.map(|v| Body::from(v.to_string())).unwrap_or_else(Body::empty)).unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let val = serde_json::from_slice(&bytes).unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).to_string()));
    (status, val)
}

async fn login(app: &axum::Router) -> String {
    let (st, v) = call(app, "POST", "/api/v1/auth/login", Some(json!({"email": "admin@vitifield.local", "password": "vitifield2026"})), None).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    v["token"].as_str().unwrap().to_string()
}

async fn produtor_token(app: &axum::Router) -> String {
    let (st, v) = call(
        app,
        "POST",
        "/api/v1/auth/register",
        Some(json!({"email": "produtor.anom@vitifield.local", "name": "Produtor Anom", "password": "secret123", "role": "produtor"})),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{v}");
    v["token"].as_str().unwrap().to_string()
}

/// Serie horaria sintetica de 48 h por estacao com ciclo diario e falhas injetadas.
fn telemetry_batch() -> Value {
    let base = Utc::now() - Duration::hours(49);
    let mut items = Vec::new();
    for (pid, offset) in [("p1", 0.0), ("p2", 0.8), ("p4", -0.6), ("p5", 0.4)] {
        for h in 0..48i64 {
            let ang = (h % 24) as f64 / 24.0 * std::f64::consts::TAU;
            let mut t = 17.0 + offset + 6.0 * ang.sin() + ((h * 7) % 5) as f64 * 0.05;
            let mut rh = 72.0 - 14.0 * ang.sin() + ((h * 3) % 7) as f64 * 0.1;
            let soil = 31.0 - h as f64 * 0.02 + ((h * 5) % 3) as f64 * 0.05;
            match pid {
                "p1" if h == 30 => t += 14.0,                 // pico irreal
                "p2" if (18..30).contains(&h) => rh = 64.4,    // sensor congelado (12 leituras)
                "p5" => t += h as f64 * 0.08,                  // deriva de ~3,8 C em 48 h
                _ => {}
            }
            items.push(json!({
                "parcel_id": pid,
                "device_id": format!("esp32-{pid}"),
                "source": format!("esp32-estacao-{pid}"),
                "recorded_at": (base + Duration::hours(h)).to_rfc3339(),
                "temperature_c": (t * 100.0).round() / 100.0,
                "relative_humidity_pct": (rh * 100.0).round() / 100.0,
                "soil_moisture_pct": (soil * 100.0).round() / 100.0,
                "leaf_wetness_hours": 0.0,
                "precipitation_mm": 0.0
            }));
        }
    }
    json!({"gateway_id": "gw-teste-anomalias", "items": items})
}

fn has(rep: &Value, pid: &str, kind: &str, var: &str) -> bool {
    rep["anomalies"].as_array().unwrap().iter().any(|a| a["parcel_id"] == pid && a["kind"] == kind && a["variable"] == var)
}

fn station<'a>(rep: &'a Value, pid: &str) -> &'a Value {
    rep["stations"].as_array().unwrap().iter().find(|s| s["parcel_id"] == pid && s["readings"].as_u64().unwrap_or(0) >= 40).unwrap()
}

#[tokio::test]
async fn test_v68_anomaly_detection_on_ingested_telemetry() {
    let app = test_app();
    let admin = login(&app).await;
    let (st, b) = call(&app, "POST", "/api/v1/iot/edge/batch", Some(telemetry_batch()), Some(&admin)).await;
    assert!(st.is_success(), "{b}");
    assert_eq!(b["accepted"].as_u64().unwrap_or(192), 192, "{b}");

    let (st, rep) = call(&app, "GET", "/api/v1/ml/anomalies", None, None).await;
    assert_eq!(st, StatusCode::OK, "{rep}");
    assert!(rep["summary"]["stations"].as_u64().unwrap() >= 4);
    assert!(rep["summary"]["readings_analyzed"].as_u64().unwrap() >= 192);
    assert!(has(&rep, "p1", "pico_irreal", "temperature_c"), "{}", rep["anomalies"]);
    assert!(has(&rep, "p2", "sensor_congelado", "relative_humidity_pct"));
    assert!(has(&rep, "p5", "deriva", "temperature_c"));
    // estacoes saudaveis sem falsos positivos de deriva/congelamento
    assert!(!has(&rep, "p4", "deriva", "temperature_c"));
    assert!(!has(&rep, "p1", "sensor_congelado", "relative_humidity_pct"));
    let s4 = station(&rep, "p4")["reliability_score"].as_f64().unwrap();
    let s2 = station(&rep, "p2")["reliability_score"].as_f64().unwrap();
    let s5 = station(&rep, "p5")["reliability_score"].as_f64().unwrap();
    assert!(s4 >= 90.0, "p4 {s4}");
    assert!(s2 < 70.0, "p2 {s2}");
    assert!(s5 < 90.0, "p5 {s5}");
    assert_eq!(station(&rep, "p2")["reliability_label"], "nao_confiavel");
    assert_eq!(station(&rep, "p4")["confidence"], "alta");
    // estacao semente de P3 com 1 leitura: confianca baixa
    let p3 = rep["stations"].as_array().unwrap().iter().find(|s| s["parcel_id"] == "p3").unwrap();
    assert_eq!(p3["confidence"], "baixa");
    assert!(rep["detectors"].as_array().unwrap().len() >= 7);

    // Filtros
    let (_, f) = call(&app, "GET", "/api/v1/ml/anomalies?kind=deriva", None, None).await;
    assert!(f["anomalies"].as_array().unwrap().iter().all(|a| a["kind"] == "deriva"));
    let (_, f2) = call(&app, "GET", "/api/v1/ml/anomalies?parcel_id=p2&severity=alta", None, None).await;
    assert!(f2["anomalies"].as_array().unwrap().iter().all(|a| a["parcel_id"] == "p2" && (a["severity"] == "alta" || a["severity"] == "critica")));
    assert!(f2["stations"].as_array().unwrap().iter().all(|s| s["parcel_id"] == "p2"));
    let (_, f3) = call(&app, "GET", "/api/v1/ml/anomalies?hours=6", None, None).await;
    assert!(f3["summary"]["readings_analyzed"].as_u64().unwrap() < 40);

    // Erros 400 / 404
    for uri in ["/api/v1/ml/anomalies?kind=ovni", "/api/v1/ml/anomalies?severity=extrema", "/api/v1/ml/anomalies?limit=0", "/api/v1/ml/anomalies?hours=0"] {
        let (st, _) = call(&app, "GET", uri, None, None).await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "{uri}");
    }
    let (st, _) = call(&app, "GET", "/api/v1/ml/anomalies?parcel_id=p99", None, None).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn test_v68_scan_rbac_persistence_alerts_and_inline() {
    let app = test_app();
    let admin = login(&app).await;
    let prod = produtor_token(&app).await;
    let (st, _) = call(&app, "POST", "/api/v1/iot/edge/batch", Some(telemetry_batch()), Some(&admin)).await;
    assert!(st.is_success());

    let (st, _) = call(&app, "POST", "/api/v1/ml/anomalies/scan", Some(json!({})), None).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
    let (st, _) = call(&app, "POST", "/api/v1/ml/anomalies/scan", Some(json!({})), Some("token.invalido.x")).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
    let (st, _) = call(&app, "POST", "/api/v1/ml/anomalies/scan", Some(json!({})), Some(&prod)).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    for bad in [json!({"mad_threshold": 1.0}), json!({"frozen_min_run": 1}), json!({"hours": 5000}), json!({"readings": []})] {
        let (st, v) = call(&app, "POST", "/api/v1/ml/anomalies/scan", Some(bad.clone()), Some(&admin)).await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "{bad} -> {v}");
    }
    let (st, _) = call(&app, "POST", "/api/v1/ml/anomalies/scan", Some(json!({"parcel_id": "p404"})), Some(&admin)).await;
    assert_eq!(st, StatusCode::NOT_FOUND);

    let (st, scan) = call(&app, "POST", "/api/v1/ml/anomalies/scan", Some(json!({})), Some(&admin)).await;
    assert_eq!(st, StatusCode::OK, "{scan}");
    assert_eq!(scan["scan_id"], 1);
    assert_eq!(scan["source"], "iot_readings");
    assert!(scan["alerts_created"].as_u64().unwrap() >= 1, "{}", scan["summary"]);
    let (_, alerts) = call(&app, "GET", "/api/v1/alerts", None, None).await;
    let list = alerts.as_array().cloned().or_else(|| alerts["alerts"].as_array().cloned()).unwrap_or_default();
    assert!(list.iter().any(|a| a["category"] == "sensor" && a["parcel_id"] == "p2"), "{alerts}");

    // Segunda varredura nao duplica alertas
    let (_, scan2) = call(&app, "POST", "/api/v1/ml/anomalies/scan", Some(json!({"mad_threshold": 4.0})), Some(&admin)).await;
    assert_eq!(scan2["scan_id"], 2);
    assert_eq!(scan2["alerts_created"], 0);
    let (_, scans) = call(&app, "GET", "/api/v1/ml/anomalies/scans?limit=5", None, None).await;
    assert_eq!(scans["total_in_db"], 2);
    assert!(scans["scans"][0]["stations"].as_array().unwrap().len() >= 4);
    let (st, _) = call(&app, "GET", "/api/v1/ml/anomalies/scans?limit=0", None, None).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (_, last) = call(&app, "GET", "/api/v1/ml/anomalies?parcel_id=p4", None, None).await;
    assert_eq!(last["last_scan"]["id"], 2);

    // Leituras inline: verificacao pre-ingestao sem persistencia
    let base = Utc::now();
    let mut readings: Vec<Value> = (0..12)
        .map(|h| json!({"parcel_id": "p1", "recorded_at": (base + Duration::hours(h)).to_rfc3339(), "temperature_c": 15.0 + h as f64 * 0.3, "relative_humidity_pct": 80.0, "soil_moisture_pct": 30.0 + (h % 3) as f64 * 0.2}))
        .collect();
    readings[5]["relative_humidity_pct"] = json!(130.0);
    let (st, inl) = call(&app, "POST", "/api/v1/ml/anomalies/scan", Some(json!({"readings": readings})), Some(&admin)).await;
    assert_eq!(st, StatusCode::OK, "{inl}");
    assert_eq!(inl["source"], "inline");
    assert!(inl["scan_id"].is_null());
    assert!(has(&inl, "p1", "fora_faixa_plausivel", "relative_humidity_pct"));
    assert!(has(&inl, "p1", "sensor_congelado", "relative_humidity_pct"));
    let (_, scans) = call(&app, "GET", "/api/v1/ml/anomalies/scans", None, None).await;
    assert_eq!(scans["total_in_db"], 2);
    let (st, _) = call(&app, "POST", "/api/v1/ml/anomalies/scan", Some(json!({"readings": [{"parcel_id": "p1", "recorded_at": "ontem", "temperature_c": 1, "relative_humidity_pct": 1, "soil_moisture_pct": 1}]})), Some(&admin)).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // Prometheus
    let (_, m) = call(&app, "GET", "/metrics", None, None).await;
    let txt = m.as_str().unwrap();
    assert!(txt.contains("vitifield_ml_anomaly_scans_total 3"), "{txt}");
    assert!(txt.contains("vitifield_ml_anomaly_scans_stored 2"));
    assert!(txt.contains("vitifield_iot_station_reliability_score{station=\"p2:esp32-estacao-p2\"}"));
    assert!(txt.contains("vitifield_ml_anomaly_alerts_total"));
}

#[tokio::test]
async fn test_v68_mcp_copilot_openapi_health() {
    let app = test_app();
    let admin = login(&app).await;
    let (st, _) = call(&app, "POST", "/api/v1/iot/edge/batch", Some(telemetry_batch()), Some(&admin)).await;
    assert!(st.is_success());

    let (_, list) = call(&app, "POST", "/mcp", Some(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {}})), None).await;
    let names: Vec<String> = list["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
    assert!(names.contains(&"detectar_anomalias_sensores".to_string()));

    let (_, r) = call(&app, "POST", "/mcp", Some(json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "detectar_anomalias_sensores", "arguments": {"parcel_id": "p2"}}})), None).await;
    let r = &r["result"];
    assert_eq!(r["isError"], false, "{r}");
    assert!(has(&r["structuredContent"], "p2", "sensor_congelado", "relative_humidity_pct"));
    assert_eq!(r["structuredContent"]["copilot_card"]["status"], "critical");
    let (_, bad) = call(&app, "POST", "/mcp", Some(json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "detectar_anomalias_sensores", "arguments": {"severity_min": "maxima"}}})), None).await;
    assert_eq!(bad["result"]["isError"], true);
    // MCP e somente leitura
    let (_, scans) = call(&app, "GET", "/api/v1/ml/anomalies/scans", None, None).await;
    assert_eq!(scans["total_in_db"], 0);

    let (st, cop) = call(&app, "POST", "/api/v1/copilot/chat", Some(json!({
        "message": "Algum sensor com anomalia ou deriva? Quero saber a confiabilidade das estacoes", "provider": "local_router", "offline": true
    })), None).await;
    assert_eq!(st, StatusCode::OK, "{cop}");
    let tools: Vec<&str> = cop["tools_executed"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert!(tools.contains(&"detectar_anomalias_sensores"), "{tools:?}");
    let cards = cop["evidence_cards"].as_array().cloned().unwrap_or_default();
    assert!(cards.iter().any(|c| c["tool_name"] == "detectar_anomalias_sensores" && c["category"] == "iot"), "{cards:?}");

    let (_, oa) = call(&app, "GET", "/api/v1/openapi.json", None, None).await;
    for p in ["/api/v1/ml/anomalies", "/api/v1/ml/anomalies/scan", "/api/v1/ml/anomalies/scans"] {
        assert!(oa["paths"].get(p).is_some(), "{p} ausente no OpenAPI");
    }
    let (_, h) = call(&app, "GET", "/api/v1/health", None, None).await;
    assert_eq!(h["ai_lab"]["ml_anomalies_api"], "/api/v1/ml/anomalies");
    assert_eq!(h["ai_lab"]["ml_anomaly_detectors"].as_array().unwrap().len(), 7);
}
