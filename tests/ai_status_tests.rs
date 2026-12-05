//! Testes de integracao da Sprint AI-10 (v6.10.0): diagnostico da IA local (`GET /api/v1/ai/status`),
//! checklist de prontidao, MCP `diagnosticar_ia_local`, roteamento do Copiloto, OpenAPI e Prometheus.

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

async fn call(app: &axum::Router, method: &str, uri: &str, body: Option<Value>, token: Option<&str>) -> (StatusCode, Value) {
    let mut b = Request::builder().method(method).uri(uri).header("x-forwarded-for", "10.99.0.2");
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

#[tokio::test]
async fn test_v610_ai_status_readiness_checklist() {
    let app = test_app();
    let (st, s) = call(&app, "GET", "/api/v1/ai/status?probe=false", None, None).await;
    assert_eq!(st, StatusCode::OK, "{s}");

    // Plataforma
    let pf = &s["platform"];
    assert!(pf["cpu_threads"].as_u64().unwrap() >= 1);
    assert_eq!(pf["binary_version"], env!("CARGO_PKG_VERSION"));
    let apple = std::env::consts::OS == "macos" && std::env::consts::ARCH == "aarch64";
    assert_eq!(pf["apple_silicon"], apple);

    // Checklist ponderado: 7 itens, pesos somam 100
    let checks = s["readiness"]["checks"].as_array().unwrap();
    assert_eq!(checks.len(), 7);
    let ids: Vec<&str> = checks.iter().map(|c| c["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["servidor", "ml", "rag", "ollama", "modelo_llm", "onnx", "sensores"]);
    assert_eq!(checks.iter().map(|c| c["weight"].as_u64().unwrap()).sum::<u64>(), 100);
    let ok_weight: u64 = checks.iter().filter(|c| c["ok"] == true).map(|c| c["weight"].as_u64().unwrap()).sum();
    assert_eq!(s["readiness"]["score"].as_f64().unwrap(), ok_weight as f64);
    // Sem sondagem o Ollama nunca conta como pronto, e servidor/ML/RAG sempre estao prontos
    let by = |id: &str| checks.iter().find(|c| c["id"] == id).unwrap().clone();
    assert_eq!(by("servidor")["ok"], true);
    assert_eq!(by("ml")["ok"], true, "{}", by("ml"));
    assert_eq!(by("rag")["ok"], true, "{}", by("rag"));
    assert_eq!(by("ollama")["ok"], false);
    assert!(by("ollama")["detail"].as_str().unwrap().contains("probe=false"));
    assert_eq!(by("sensores")["ok"], false);
    // Cada item pendente vira um proximo passo com a acao corretiva
    let pend = checks.iter().filter(|c| c["ok"] == false).count();
    let steps = s["readiness"]["next_steps"].as_array().unwrap();
    assert_eq!(steps.len(), pend);
    assert!(steps.iter().all(|n| !n["acao"].as_str().unwrap().is_empty()));
    let level = s["readiness"]["level"].as_str().unwrap();
    assert!(["pronto", "parcial", "basico"].contains(&level));

    // ML, RAG, MCP, LLM
    assert!(s["ml"]["yield_cv_r2"].as_f64().unwrap() > 0.95, "{}", s["ml"]);
    assert!(s["ml"]["disease_macro_roc_auc"].as_f64().unwrap() > 0.85);
    assert!(s["ml"]["grade_a_models"].as_u64().unwrap() >= 4);
    assert!(s["rag"]["index"]["documents"].as_u64().unwrap() >= 30);
    assert_eq!(s["mcp"]["tools"], 44);
    assert_eq!(s["mcp"]["stdio_flag"], "--mcp-stdio");
    assert_eq!(s["llm"]["probed"], false);
    assert_eq!(s["llm"]["copilot_mode"], "roteador_local_fundamentado");
    let rec = s["llm"]["recommended_models"].as_array().unwrap();
    assert_eq!(rec.len(), 3);
    let mems: Vec<u64> = rec.iter().map(|m| m["min_unified_memory_gb"].as_u64().unwrap()).collect();
    assert!(mems.windows(2).all(|w| w[0] < w[1]), "{mems:?}");
    assert!(!s["apple_silicon_tips"].as_array().unwrap().is_empty());

    // Uma varredura de sensores (admin) liga o item "sensores" e sobe a pontuacao
    let before = s["readiness"]["score"].as_f64().unwrap();
    let (st, v) = call(&app, "POST", "/api/v1/auth/login", Some(json!({"email": "admin@vitifield.local", "password": "vitifield2026"})), None).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    let admin = v["token"].as_str().unwrap().to_string();
    let (st, scan) = call(&app, "POST", "/api/v1/ml/anomalies/scan", Some(json!({})), Some(&admin)).await;
    assert_eq!(st, StatusCode::OK, "{scan}");
    let (_, s2) = call(&app, "GET", "/api/v1/ai/status?probe=false", None, None).await;
    let sens = s2["readiness"]["checks"].as_array().unwrap().iter().find(|c| c["id"] == "sensores").unwrap().clone();
    assert_eq!(sens["ok"], true, "{sens}");
    assert_eq!(s2["readiness"]["score"].as_f64().unwrap(), before + 10.0);
    assert!(s2["anomalies"]["scans_stored"].as_u64().unwrap() >= 1);
}

#[tokio::test]
async fn test_v610_ai_status_errors_probe_and_metrics() {
    let app = test_app();
    // 400: parametro probe invalido
    for bad in ["/api/v1/ai/status?probe=talvez", "/api/v1/ai/status?probe=2"] {
        let (st, _) = call(&app, "GET", bad, None, None).await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "{bad}");
    }
    // 404: documento RAG inexistente (o painel conta o indice RAG)
    let (st, v) = call(&app, "POST", "/api/v1/auth/login", Some(json!({"email": "admin@vitifield.local", "password": "vitifield2026"})), None).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    let admin = v["token"].as_str().unwrap().to_string();
    let (st, _) = call(&app, "DELETE", "/api/v1/rag/documents/999999", None, Some(&admin)).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    // 405: metodo nao suportado
    let (st, _) = call(&app, "POST", "/api/v1/ai/status", Some(json!({})), None).await;
    assert_eq!(st, StatusCode::METHOD_NOT_ALLOWED);
    // 401/403 nas rotas protegidas usadas pelo painel: varredura sem token e com produtor
    let (st, _) = call(&app, "POST", "/api/v1/ml/anomalies/scan", Some(json!({})), None).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
    let (st, v) = call(&app, "POST", "/api/v1/auth/register", Some(json!({"email": "produtor.status@vitifield.local", "name": "Produtor Status", "password": "secret123", "role": "produtor"})), None).await;
    assert_eq!(st, StatusCode::CREATED, "{v}");
    let prod = v["token"].as_str().unwrap().to_string();
    let (st, _) = call(&app, "POST", "/api/v1/ml/anomalies/scan", Some(json!({})), Some(&prod)).await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // Sondagem real: sem Ollama acessivel o painel continua 200 e indica o modo roteador
    let (st, s) = call(&app, "GET", "/api/v1/ai/status", None, None).await;
    assert_eq!(st, StatusCode::OK, "{s}");
    assert_eq!(s["llm"]["probed"], true);
    let ollama = s["readiness"]["checks"].as_array().unwrap().iter().find(|c| c["id"] == "ollama").unwrap().clone();
    if ollama["ok"] == false {
        assert!(!ollama["fix"].as_str().unwrap().is_empty());
        assert_eq!(s["llm"]["copilot_mode"], "roteador_local_fundamentado");
    }

    let (_, m) = call(&app, "GET", "/metrics", None, None).await;
    let txt = m.as_str().unwrap();
    assert!(txt.contains("vitifield_ai_status_queries_total 1"), "{txt}");
    assert!(txt.contains("vitifield_ai_ollama_probes_total 1"));
}

#[tokio::test]
async fn test_v610_mcp_copilot_openapi() {
    let app = test_app();
    let (_, list) = call(&app, "POST", "/mcp", Some(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {}})), None).await;
    let names: Vec<String> = list["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
    assert_eq!(names.len(), 44);
    assert!(names.contains(&"diagnosticar_ia_local".to_string()));

    let (_, r) = call(&app, "POST", "/mcp", Some(json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "diagnosticar_ia_local", "arguments": {"probe": false}}})), None).await;
    let r = &r["result"];
    assert_eq!(r["isError"], false, "{r}");
    let sc = &r["structuredContent"];
    assert_eq!(sc["copilot_card"]["title"], "Diagnóstico da IA Local", "{sc}");
    assert!(sc["rag"]["documents"].as_u64().unwrap() >= 30);
    assert!(sc["ml"]["yield_cv_r2"].as_f64().unwrap() > 0.95);
    assert!(!sc["ollama"]["configured_model"].as_str().unwrap().is_empty());
    assert_eq!(sc["recommended_models"].as_array().unwrap().len(), 3);
    assert_eq!(sc["platform"]["binary_version"], env!("CARGO_PKG_VERSION"));

    // Copiloto: pergunta sobre IA local aciona a ferramenta de diagnostico
    let (st, cop) = call(&app, "POST", "/api/v1/copilot/chat", Some(json!({
        "message": "O Ollama está rodando? Qual modelo local devo usar no meu Mac?", "provider": "local_router", "offline": true
    })), None).await;
    assert_eq!(st, StatusCode::OK, "{cop}");
    let tools: Vec<&str> = cop["tools_executed"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert!(tools.contains(&"diagnosticar_ia_local"), "{tools:?}");

    let (_, oa) = call(&app, "GET", "/api/v1/openapi.json", None, None).await;
    assert!(oa["paths"].get("/api/v1/ai/status").is_some(), "/api/v1/ai/status ausente no OpenAPI");
}
