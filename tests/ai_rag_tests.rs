//! Testes de integracao da Sprint AI-9 (v6.9.0): RAG agronomico local BM25, documentos do usuario,
//! registros vivos da fazenda, citacoes no Copiloto, MCP, OpenAPI e Prometheus.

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
    let mut b = Request::builder().method(method).uri(uri).header("x-forwarded-for", "10.99.0.1");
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

async fn token(app: &axum::Router, email: &str, password: &str) -> String {
    let (st, v) = call(app, "POST", "/api/v1/auth/login", Some(json!({"email": email, "password": password})), None).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    v["token"].as_str().unwrap().to_string()
}

async fn produtor(app: &axum::Router) -> String {
    let (st, v) = call(app, "POST", "/api/v1/auth/register", Some(json!({"email": "produtor.rag@vitifield.local", "name": "Produtor RAG", "password": "secret123", "role": "produtor"})), None).await;
    assert_eq!(st, StatusCode::CREATED, "{v}");
    v["token"].as_str().unwrap().to_string()
}

fn ids(v: &Value) -> Vec<String> {
    v["results"].as_array().unwrap().iter().map(|r| r["doc_id"].as_str().unwrap().to_string()).collect()
}

#[tokio::test]
async fn test_v69_rag_search_kb_and_live_farm_records() {
    let app = test_app();
    let (st, r) = call(&app, "POST", "/api/v1/rag/search", Some(json!({"query": "Quantas horas de molhamento a sarna da macieira precisa? tabela de Mills"})), None).await;
    assert_eq!(st, StatusCode::OK, "{r}");
    assert_eq!(r["results"][0]["doc_id"], "kb-sarna-mills", "{r}");
    assert_eq!(r["results"][0]["rank"], 1);
    assert!(r["results"][0]["citation"].as_str().unwrap().starts_with("[1] "));
    assert!(r["results"][0]["snippet"].as_str().unwrap().to_lowercase().contains("mills"));
    assert!(r["index"]["documents"].as_u64().unwrap() >= 40);
    assert!(r["index"]["by_source"]["base"].as_u64().unwrap() >= 30);
    assert!(r["index"]["by_source"]["fazenda"].as_u64().unwrap() >= 5);

    // Registros vivos: alerta semente de P3 e caderno de campo com calda bordalesa
    let (_, r) = call(&app, "POST", "/api/v1/rag/search", Some(json!({"query": "calda bordalesa aplicada no talhão p3 carência", "sources": ["fazenda"]})), None).await;
    let got = ids(&r);
    assert!(got.iter().any(|d| d.starts_with("caderno:")), "{got:?}");
    assert!(r["results"].as_array().unwrap().iter().all(|h| h["source_type"] == "fazenda"));
    let (_, r) = call(&app, "POST", "/api/v1/rag/search", Some(json!({"query": "alerta risco alto de míldio", "parcel_id": "p3"})), None).await;
    assert!(ids(&r).iter().take(3).any(|d| d.starts_with("alerta:") || d == "kb-mildio-epidemiologia"), "{:?}", ids(&r));

    // Filtro de cultura
    let (_, r) = call(&app, "POST", "/api/v1/rag/search", Some(json!({"query": "doença fúngica favorecida por chuva", "crop": "maca", "top_k": 20})), None).await;
    assert!(r["results"].as_array().unwrap().iter().all(|h| h["crop"] != "uva"));

    // Erros 400 / 404
    for bad in [json!({"query": " "}), json!({"query": "o que é"}), json!({"query": "mildio", "top_k": 0}), json!({"query": "mildio", "top_k": 50}), json!({"query": "mildio", "sources": ["internet"]}), json!({"query": "mildio", "crop": "soja"})] {
        let (st, _) = call(&app, "POST", "/api/v1/rag/search", Some(bad.clone()), None).await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "{bad}");
    }
    let (st, _) = call(&app, "POST", "/api/v1/rag/search", Some(json!({"query": "mildio", "parcel_id": "p77"})), None).await;
    assert_eq!(st, StatusCode::NOT_FOUND);

    // Indice em cache na segunda consulta
    let (_, a) = call(&app, "POST", "/api/v1/rag/search", Some(json!({"query": "geada tardia"})), None).await;
    let (_, b) = call(&app, "POST", "/api/v1/rag/search", Some(json!({"query": "geada tardia"})), None).await;
    assert_eq!(b["index_cached"], true, "{a}");
    assert_eq!(b["results"][0]["doc_id"], "kb-geada");
    let (_, ix) = call(&app, "GET", "/api/v1/rag/index", None, None).await;
    assert!(ix["index"]["vocabulary"].as_u64().unwrap() > 500);
}

#[tokio::test]
async fn test_v69_rag_documents_rbac_reindex_and_delete() {
    let app = test_app();
    let admin = token(&app, "admin@vitifield.local", "vitifield2026").await;
    let agro = token(&app, "agronomo@vitifield.local", "campo2026").await;
    let prod = produtor(&app).await;
    let doc = json!({
        "title": "Protocolo interno de raleio químico da Fuji",
        "body": "Na Fuji do talhão P5 o raleio químico com metamitron é aplicado quando os frutilhos centrais atingem cerca de 10 mm, evitando dias com temperatura acima de 28 graus. Repetir a avaliação de frutificação efetiva sete dias depois.",
        "crop": "maca",
        "tags": "raleio quimico metamitron fuji frutilho",
        "source": "protocolo da fazenda"
    });
    let (st, _) = call(&app, "POST", "/api/v1/rag/documents", Some(doc.clone()), None).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
    let (st, _) = call(&app, "POST", "/api/v1/rag/documents", Some(doc.clone()), Some("x.y.z")).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
    let (st, _) = call(&app, "POST", "/api/v1/rag/documents", Some(doc.clone()), Some(&prod)).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    for bad in [json!({"title": "ab", "body": "x".repeat(60)}), json!({"title": "Titulo valido", "body": "curto"}), json!({"title": "Titulo valido", "body": "y".repeat(60), "crop": "soja"})] {
        let (st, _) = call(&app, "POST", "/api/v1/rag/documents", Some(bad.clone()), Some(&agro)).await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "{bad}");
    }

    // Antes da insercao o termo nao existe
    let (_, before) = call(&app, "POST", "/api/v1/rag/search", Some(json!({"query": "metamitron frutilhos"})), None).await;
    assert_eq!(before["count"], 0, "{before}");

    let (st, created) = call(&app, "POST", "/api/v1/rag/documents", Some(doc.clone()), Some(&agro)).await;
    assert_eq!(st, StatusCode::CREATED, "{created}");
    let id = created["id"].as_i64().unwrap();
    assert!(created["chunks"].as_u64().unwrap() >= 1);
    let (st, _) = call(&app, "POST", "/api/v1/rag/documents", Some(doc.clone()), Some(&admin)).await;
    assert_eq!(st, StatusCode::CONFLICT);

    let (_, after) = call(&app, "POST", "/api/v1/rag/search", Some(json!({"query": "metamitron no raleio dos frutilhos"})), None).await;
    assert_eq!(after["results"][0]["doc_id"], format!("doc:{id}"), "{after}");
    assert_eq!(after["results"][0]["source_type"], "documento");
    let (_, list) = call(&app, "GET", "/api/v1/rag/documents", None, None).await;
    assert_eq!(list["total_in_db"], 1);
    let (st, _) = call(&app, "GET", "/api/v1/rag/documents?limit=0", None, None).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // Remocao: so admin; 404 para inexistente
    let (st, _) = call(&app, "DELETE", &format!("/api/v1/rag/documents/{id}"), None, None).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
    let (st, _) = call(&app, "DELETE", &format!("/api/v1/rag/documents/{id}"), None, Some(&agro)).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = call(&app, "DELETE", &format!("/api/v1/rag/documents/{id}"), None, Some(&admin)).await;
    assert_eq!(st, StatusCode::OK);
    let (st, _) = call(&app, "DELETE", &format!("/api/v1/rag/documents/{id}"), None, Some(&admin)).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let (_, gone) = call(&app, "POST", "/api/v1/rag/search", Some(json!({"query": "metamitron frutilhos"})), None).await;
    assert_eq!(gone["count"], 0);

    // Novo alerta entra no indice automaticamente (impressao digital muda)
    let (_, m) = call(&app, "GET", "/metrics", None, None).await;
    let txt = m.as_str().unwrap();
    assert!(txt.contains("vitifield_rag_documents_ingested_total 1"));
    assert!(txt.contains("vitifield_rag_searches_total 3"), "{txt}");
    assert!(txt.contains("vitifield_rag_index_documents{source=\"base\"}"));
}

#[tokio::test]
async fn test_v69_copilot_citations_mcp_openapi_health() {
    let app = test_app();
    let (_, list) = call(&app, "POST", "/mcp", Some(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {}})), None).await;
    let names: Vec<String> = list["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
    assert!(names.contains(&"buscar_conhecimento_agronomico".to_string()));

    let (_, r) = call(&app, "POST", "/mcp", Some(json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "buscar_conhecimento_agronomico", "arguments": {"query": "Delta T e vento ideal para pulverizar", "top_k": 3}}})), None).await;
    let r = &r["result"];
    assert_eq!(r["isError"], false, "{r}");
    assert_eq!(r["structuredContent"]["results"][0]["doc_id"], "kb-deriva");
    assert!(r["structuredContent"]["citations"][0].as_str().unwrap().starts_with("[1]"));
    let (_, bad) = call(&app, "POST", "/mcp", Some(json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "buscar_conhecimento_agronomico", "arguments": {"query": ""}}})), None).await;
    assert_eq!(bad["result"]["isError"], true);

    // Copiloto: citacoes injetadas automaticamente na resposta
    let (st, cop) = call(&app, "POST", "/api/v1/copilot/chat", Some(json!({
        "message": "Qual o risco de míldio na P3 e como controlar com calda bordalesa?", "parcel_id": "p3", "provider": "local_router", "offline": true
    })), None).await;
    assert_eq!(st, StatusCode::OK, "{cop}");
    let cits = cop["citations"].as_array().unwrap();
    assert!(!cits.is_empty(), "{cop}");
    assert!(cits.iter().any(|c| c["title"].as_str().unwrap().to_lowercase().contains("míldio") || c["source_type"] == "fazenda"), "{cits:?}");
    assert!(cop["reply"].as_str().unwrap().contains("Fontes consultadas (RAG local BM25)"));
    let (_, cop3) = call(&app, "POST", "/api/v1/copilot/chat", Some(json!({
        "message": "Pesquise na base de conhecimento as boas praticas para o cobre nao acumular no solo", "provider": "local_router", "offline": true
    })), None).await;
    let tools: Vec<&str> = cop3["tools_executed"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert!(tools.contains(&"buscar_conhecimento_agronomico"), "{tools:?}");
    let cards = cop3["evidence_cards"].as_array().cloned().unwrap_or_default();
    assert!(cards.iter().any(|c| c["tool_name"] == "buscar_conhecimento_agronomico" && c["category"] == "conhecimento"), "{cards:?}");
    assert!(cop3["citations"].as_array().unwrap().iter().any(|c| c["title"].as_str().unwrap().contains("cobre")), "{}", cop3["citations"]);
    // Pergunta sem relacao com o corpus: nenhuma citacao forcada
    let (_, cop2) = call(&app, "POST", "/api/v1/copilot/chat", Some(json!({"message": "xyzzy quux", "provider": "local_router", "offline": true})), None).await;
    assert_eq!(cop2["citations"].as_array().map(|a| a.len()).unwrap_or(0), 0);

    let (_, oa) = call(&app, "GET", "/api/v1/openapi.json", None, None).await;
    for p in ["/api/v1/rag/search", "/api/v1/rag/index", "/api/v1/rag/documents", "/api/v1/rag/documents/{id}"] {
        assert!(oa["paths"].get(p).is_some(), "{p} ausente no OpenAPI");
    }
    let (_, h) = call(&app, "GET", "/api/v1/health", None, None).await;
    assert_eq!(h["ai_lab"]["rag_search_api"], "/api/v1/rag/search");
    assert_eq!(h["ai_lab"]["rag_kb_version"], "vitifield-kb-2026.12");
}
