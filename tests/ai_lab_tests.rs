//! Testes de integracao do Laboratorio de IA (Sprints AI-7+): catalogo de modelos, re-treino em lote,
//! simulador What-If, historico, MCP, Copiloto, OpenAPI e Prometheus.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

use vitifield_rs::build_app;
use vitifield_rs::config::AppConfig;
use vitifield_rs::db::Database;

fn test_app() -> axum::Router {
    build_app(Database::open_in_memory().unwrap(), AppConfig::from_env())
}

/// Executa uma requisicao e devolve (status, corpo JSON ou texto em Value::String).
async fn call(
    app: &axum::Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
    token: Option<&str>,
) -> (StatusCode, Value) {
    let mut b = Request::builder()
        .method(method)
        .uri(uri)
        .header("x-forwarded-for", "10.77.0.1");
    if body.is_some() {
        b = b.header("content-type", "application/json");
    }
    if let Some(t) = token {
        b = b.header("authorization", format!("Bearer {t}"));
    }
    let req = b
        .body(body.map(|v| Body::from(v.to_string())).unwrap_or_else(Body::empty))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let val = serde_json::from_slice(&bytes)
        .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).to_string()));
    (status, val)
}

async fn login(app: &axum::Router, email: &str, password: &str) -> String {
    let (st, v) = call(app, "POST", "/api/v1/auth/login", Some(json!({"email": email, "password": password})), None).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    v["token"].as_str().unwrap().to_string()
}

async fn produtor_token(app: &axum::Router) -> String {
    let (st, v) = call(
        app,
        "POST",
        "/api/v1/auth/register",
        Some(json!({"email": "produtor.lab@vitifield.local", "name": "Produtor Lab", "password": "secret123", "role": "produtor"})),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{v}");
    v["token"].as_str().unwrap().to_string()
}

async fn mcp_call(app: &axum::Router, name: &str, args: Value) -> Value {
    let (st, v) = call(
        app,
        "POST",
        "/mcp",
        Some(json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": {"name": name, "arguments": args}})),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    v["result"].clone()
}

// ------------------------------------------------------------------------------------------
// Sprint AI-7 (v6.7.0): Laboratorio de ML & Simulador What-If
// ------------------------------------------------------------------------------------------

#[tokio::test]
async fn test_v67_model_catalog_grades_and_presets() {
    let app = test_app();
    let (st, cat) = call(&app, "GET", "/api/v1/ml/models", None, None).await;
    assert_eq!(st, StatusCode::OK);
    let models = cat["models"].as_array().unwrap();
    assert_eq!(models.len(), 3 + 3 + 1, "3 regressao + 3 classificacao + visao");
    assert!(models.iter().any(|m| m["key"] == "produtividade_hibrido" && m["status"] == "em_producao"));
    for key in ["doenca_mildio", "doenca_sarna", "doenca_deficit_hidrico"] {
        let m = models.iter().find(|m| m["key"] == key).unwrap();
        assert_eq!(m["family"], "classificacao");
        let auc = m["primary_value"].as_f64().unwrap();
        assert!(auc > 0.9 && auc <= 1.0, "{key} auc={auc}");
        assert_eq!(m["quality_grade"], "A");
        assert!(!m["top_features"].as_array().unwrap().is_empty());
    }
    let summary = &cat["summary"];
    assert!(summary["best_regression_r2"].as_f64().unwrap() > 0.9);
    assert_eq!(summary["total_training_samples"], 30 + 90);
    assert_eq!(cat["presets"].as_array().unwrap().len(), 6);

    let (st, presets) = call(&app, "GET", "/api/v1/ml/what-if/presets", None, None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(presets["count"], 6);
    assert!(presets["couplings"]["gdd"].as_str().unwrap().contains("0.85"));
}

#[tokio::test]
async fn test_v67_what_if_neutral_presets_physics_and_persistence() {
    let app = test_app();

    // Cenario neutro reproduz o baseline (delta zero exato)
    let (st, neutral) = call(&app, "POST", "/api/v1/ml/what-if", Some(json!({"parcel_id": "p1", "preset": "baseline"})), None).await;
    assert_eq!(st, StatusCode::OK, "{neutral}");
    let p = &neutral["parcels"][0];
    assert_eq!(p["yield"]["delta_t_ha"].as_f64().unwrap(), 0.0);
    assert_eq!(p["sensitivity"].as_array().unwrap().len(), 9);
    assert_eq!(p["tornado"].as_array().unwrap().len(), 8);
    assert!(neutral["run_id"].as_i64().unwrap() >= 1);

    // Primavera chuvosa eleva o risco de mildio na uva; seca eleva deficit hidrico
    let (_, rainy) = call(&app, "POST", "/api/v1/ml/what-if", Some(json!({"parcel_id": "p1", "preset": "primavera_chuvosa", "include_sensitivity": false})), None).await;
    let (_, dry) = call(&app, "POST", "/api/v1/ml/what-if", Some(json!({"parcel_id": "p1", "preset": "seca_prolongada", "include_sensitivity": false})), None).await;
    let pick = |v: &Value, k: &str| -> f64 {
        v["parcels"][0]["disease"].as_array().unwrap().iter().find(|d| d["target"] == k).unwrap()["delta_pp"].as_f64().unwrap()
    };
    assert!(pick(&rainy, "mildio") > 0.0);
    assert!(pick(&dry, "deficit_hidrico") > 0.0);
    assert!(rainy["parcels"][0]["sensitivity"].as_array().unwrap().is_empty());

    // Acoplamento fisico: +2 C em 150 dias => GDD +255 e VPD maior
    let (_, warm) = call(&app, "POST", "/api/v1/ml/what-if", Some(json!({"parcel_id": "p2", "temperature_delta_c": 2.0, "include_sensitivity": false})), None).await;
    let inp = &warm["parcels"][0]["inputs"];
    let gdd_diff = inp["yield_scenario"]["gdd_accumulated"].as_f64().unwrap() - inp["yield_baseline"]["gdd_accumulated"].as_f64().unwrap();
    assert!((gdd_diff - 255.0).abs() < 0.02, "gdd_diff={gdd_diff}");
    assert!(inp["disease_scenario"]["vpd_kpa"].as_f64().unwrap() > inp["disease_baseline"]["vpd_kpa"].as_f64().unwrap());
    assert_eq!(warm["scenario_key"], "personalizado");

    // Fazenda inteira: consistencia de agregados
    let (_, farm) = call(&app, "POST", "/api/v1/ml/what-if", Some(json!({"preset": "onda_calor", "include_sensitivity": false, "persist": false})), None).await;
    assert_eq!(farm["farm"]["parcels_simulated"], 5);
    let sum: f64 = farm["parcels"].as_array().unwrap().iter().map(|p| p["yield"]["delta_tons"].as_f64().unwrap()).sum();
    assert!((sum - farm["farm"]["delta_tons"].as_f64().unwrap()).abs() < 0.06);
    assert!(farm["run_id"].is_null());

    // Historico persistido (4 simulacoes com persist padrao = true)
    let (st, runs) = call(&app, "GET", "/api/v1/ml/what-if/runs?limit=10", None, None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(runs["total_in_db"], 4);
    assert_eq!(runs["runs"][0]["scenario_key"], "personalizado");
    assert_eq!(runs["runs"][0]["parcel_scope"], "p2");
}

#[tokio::test]
async fn test_v67_what_if_errors_400_401_404_and_retrain_rbac() {
    let app = test_app();
    let (s1, _) = call(&app, "POST", "/api/v1/ml/what-if", Some(json!({"temperature_delta_c": 20})), None).await;
    let (s2, e2) = call(&app, "POST", "/api/v1/ml/what-if", Some(json!({"preset": "furacao"})), None).await;
    let (s3, _) = call(&app, "POST", "/api/v1/ml/what-if", Some(json!({"parcel_id": "zz"})), None).await;
    let (s4, _) = call(&app, "POST", "/api/v1/ml/what-if", Some(json!({"price_brl_per_ton": 0})), None).await;
    let (s5, _) = call(&app, "POST", "/api/v1/ml/what-if", Some(json!({"preset": "baseline"})), Some("jwt-invalido")).await;
    let (s6, _) = call(&app, "GET", "/api/v1/ml/what-if/runs?limit=0", None, None).await;
    assert_eq!((s1, s2, s3, s4, s5, s6), (
        StatusCode::BAD_REQUEST, StatusCode::BAD_REQUEST, StatusCode::NOT_FOUND,
        StatusCode::BAD_REQUEST, StatusCode::UNAUTHORIZED, StatusCode::BAD_REQUEST,
    ));
    assert!(e2["detail"].as_str().unwrap().contains("desconhecido"));

    // Re-treino em lote: 401 sem JWT, 403 produtor, 200 agronomo com tempos e auditoria
    let (r401, _) = call(&app, "POST", "/api/v1/ml/models/retrain", None, None).await;
    assert_eq!(r401, StatusCode::UNAUTHORIZED);
    let prod = produtor_token(&app).await;
    let (r403, _) = call(&app, "POST", "/api/v1/ml/models/retrain", None, Some(&prod)).await;
    assert_eq!(r403, StatusCode::FORBIDDEN);
    let agro = login(&app, "agronomo@vitifield.local", "campo2026").await;
    let (r200, body) = call(&app, "POST", "/api/v1/ml/models/retrain", None, Some(&agro)).await;
    assert_eq!(r200, StatusCode::OK, "{body}");
    assert!(body["timings_ms"]["total_wall"].as_f64().unwrap() > 0.0);
    assert_eq!(body["retrained"].as_array().unwrap().len(), 2);

    // Simulacao autenticada registra o autor
    let (_, _) = call(&app, "POST", "/api/v1/ml/what-if", Some(json!({"parcel_id": "p4", "preset": "inverno_ameno", "include_sensitivity": false})), Some(&agro)).await;
    let (_, runs) = call(&app, "GET", "/api/v1/ml/what-if/runs", None, None).await;
    assert_eq!(runs["runs"][0]["actor"], "agronomo@vitifield.local");

    // Trilha de auditoria contem o re-treino
    let admin = login(&app, "admin@vitifield.local", "vitifield2026").await;
    let (_, audit) = call(&app, "GET", "/api/v1/admin/audit-logs?limit=50", None, Some(&admin)).await;
    let txt = audit.to_string();
    assert!(txt.contains("ml.retrain_all"), "auditoria sem ml.retrain_all");
}

#[tokio::test]
async fn test_v67_mcp_tools_copilot_openapi_and_prometheus() {
    let app = test_app();
    let (_, list) = call(&app, "POST", "/mcp", Some(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {}})), None).await;
    let names: Vec<String> = list["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
    assert!(names.contains(&"listar_modelos_ml".to_string()));
    assert!(names.contains(&"simular_cenario_what_if".to_string()));

    let r = mcp_call(&app, "listar_modelos_ml", json!({"family": "classificacao"})).await;
    assert_eq!(r["isError"], false);
    assert_eq!(r["structuredContent"]["models"].as_array().unwrap().len(), 3);
    assert!(r["structuredContent"]["copilot_card"]["summary"].is_string());
    let bad = mcp_call(&app, "listar_modelos_ml", json!({"family": "astrologia"})).await;
    assert_eq!(bad["isError"], true);

    let w = mcp_call(&app, "simular_cenario_what_if", json!({"parcel_id": "p3", "preset": "seca_prolongada"})).await;
    assert_eq!(w["isError"], false);
    assert_eq!(w["structuredContent"]["parcels"].as_array().unwrap().len(), 1);
    // MCP nao persiste simulacoes
    let (_, runs) = call(&app, "GET", "/api/v1/ml/what-if/runs", None, None).await;
    assert_eq!(runs["total_in_db"], 0);

    let (st, cop) = call(&app, "POST", "/api/v1/copilot/chat", Some(json!({
        "message": "E se tivermos uma onda de calor na P1? Simule o cenario", "parcel_id": "p1", "provider": "local_router", "offline": true
    })), None).await;
    assert_eq!(st, StatusCode::OK, "{cop}");
    let tools: Vec<&str> = cop["tools_executed"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert!(tools.contains(&"simular_cenario_what_if"), "{tools:?}");
    let cards = cop["evidence_cards"].as_array().cloned().unwrap_or_default();
    assert!(cards.iter().any(|c| c["tool_name"] == "simular_cenario_what_if" && c["category"] == "ml"), "{cards:?}");

    let (_, oa) = call(&app, "GET", "/api/v1/openapi.json", None, None).await;
    for p in ["/api/v1/ml/models", "/api/v1/ml/models/retrain", "/api/v1/ml/what-if", "/api/v1/ml/what-if/presets", "/api/v1/ml/what-if/runs"] {
        assert!(oa["paths"].get(p).is_some(), "{p} ausente no OpenAPI");
    }
    let (_, h) = call(&app, "GET", "/api/v1/health", None, None).await;
    assert_eq!(h["ai_lab"]["ml_what_if_api"], "/api/v1/ml/what-if");

    let _ = call(&app, "POST", "/api/v1/ml/what-if", Some(json!({"preset": "baseline", "include_sensitivity": false})), None).await;
    let _ = call(&app, "GET", "/api/v1/ml/models", None, None).await;
    let (_, m) = call(&app, "GET", "/metrics", None, None).await;
    let txt = m.as_str().unwrap();
    assert!(txt.contains("vitifield_ml_whatif_simulations_total 1"));
    assert!(txt.contains("vitifield_ml_models_catalog_queries_total 1"));
    assert!(txt.contains("vitifield_ml_whatif_runs_stored 1"));
}
