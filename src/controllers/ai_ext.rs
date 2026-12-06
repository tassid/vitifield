//! Extensoes de IA das Sprints AI-9+: RAG agronomico local (BM25) e diagnostico de IA local.

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    routing::{delete, get, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::controllers::api::{err_resp, extract_jwt, record_audit, ApiErr, AppState};
use crate::services::rag;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/rag/search", post(rag_search))
        .route("/api/v1/rag/index", get(rag_index))
        .route("/api/v1/rag/documents", get(rag_list_documents).post(rag_add_document))
        .route("/api/v1/rag/documents/{id}", delete(rag_delete_document))
        .merge(crate::controllers::ai_status::routes())
}

/// Gauges Prometheus adicionais das extensoes de IA.
pub fn extra_gauges(st: &AppState) -> Vec<(&'static str, &'static str, Vec<String>)> {
    let (ix, _) = rag::index_for(&st.db);
    let s = ix.stats();
    let mut by_source: Vec<String> = s
        .by_source
        .iter()
        .map(|(k, v)| format!("vitifield_rag_index_documents{{source=\"{k}\"}} {v}"))
        .collect();
    by_source.sort();
    vec![
        ("vitifield_rag_index_documents", "Documentos no índice BM25 do RAG por origem.", by_source),
        (
            "vitifield_rag_index_chunks",
            "Fragmentos indexados no RAG BM25.",
            vec![format!("vitifield_rag_index_chunks {}", s.chunks)],
        ),
        (
            "vitifield_rag_index_vocabulary",
            "Termos distintos (após stemmer) no índice BM25.",
            vec![format!("vitifield_rag_index_vocabulary {}", s.vocabulary)],
        ),
    ]
}

/// Campos extras do /api/v1/health referentes ao RAG.
pub fn health_extension(st: &AppState) -> Value {
    json!({
        "rag_search_api": "/api/v1/rag/search",
        "rag_documents_api": "/api/v1/rag/documents",
        "rag_user_documents": st.db.count_rag_documents().unwrap_or(0),
        "rag_kb_version": crate::services::rag_kb::KB_VERSION,
        "ai_status_api": "/api/v1/ai/status",
    })
}

async fn rag_search(
    State(st): State<AppState>,
    Json(q): Json<rag::SearchQuery>,
) -> Result<Json<Value>, ApiErr> {
    q.validate().map_err(|m| err_resp(StatusCode::BAD_REQUEST, m))?;
    if let Some(p) = q.parcel_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        match st.db.get_parcel(p) {
            Ok(Some(_)) => {}
            Ok(None) => return Err(err_resp(StatusCode::NOT_FOUND, format!("Parcela '{p}' nao encontrada."))),
            Err(e) => return Err(err_resp(StatusCode::INTERNAL_SERVER_ERROR, e)),
        }
    }
    let resp = rag::search(&st.db, &q);
    st.metrics.add_ai("vitifield_rag_searches_total", 1);
    if !resp.index_cached {
        st.metrics.add_ai("vitifield_rag_index_rebuilds_total", 1);
    }
    Ok(Json(serde_json::to_value(resp).unwrap_or_else(|_| json!({}))))
}

async fn rag_index(State(st): State<AppState>) -> Json<Value> {
    let (ix, cached) = rag::index_for(&st.db);
    if !cached {
        st.metrics.add_ai("vitifield_rag_index_rebuilds_total", 1);
    }
    Json(json!({
        "index": ix.stats(),
        "index_cached": cached,
        "sources": rag::SOURCES,
        "pipeline": "normalizacao sem acentos -> stopwords PT-BR -> stemmer leve -> fragmentos de ate 90 palavras -> BM25 Okapi (k1=1,2; b=0,75; titulo x2) -> 1 resultado por documento",
        "kb_documents": crate::services::rag_kb::KB.len(),
        "user_documents": st.db.count_rag_documents().unwrap_or(0)
    }))
}

#[derive(Deserialize)]
struct DocsQuery {
    limit: Option<usize>,
}

async fn rag_list_documents(
    State(st): State<AppState>,
    Query(q): Query<DocsQuery>,
) -> Result<Json<Value>, ApiErr> {
    let limit = q.limit.unwrap_or(50);
    if limit == 0 || limit > 500 {
        return Err(err_resp(StatusCode::BAD_REQUEST, "Parametro limit deve estar entre 1 e 500."));
    }
    let docs = st
        .db
        .list_rag_documents(limit)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let items: Vec<Value> = docs
        .iter()
        .map(|d| {
            json!({
                "id": d.id, "title": d.title, "crop": d.crop, "tags": d.tags, "source": d.source,
                "created_by": d.created_by, "created_at": d.created_at,
                "words": d.body.split_whitespace().count(),
                "chunks": rag::chunk_text(&d.body).len(),
                "preview": d.body.chars().take(220).collect::<String>()
            })
        })
        .collect();
    Ok(Json(json!({
        "count": items.len(),
        "total_in_db": st.db.count_rag_documents().unwrap_or(0),
        "documents": items
    })))
}

async fn rag_add_document(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(d): Json<rag::RagDocumentIn>,
) -> Result<(StatusCode, Json<Value>), ApiErr> {
    let claims = extract_jwt(&headers, &st.cfg)?;
    if claims.role != "admin" && claims.role != "agronomo" {
        return Err(err_resp(
            StatusCode::FORBIDDEN,
            "Apenas admin ou agronomo podem adicionar documentos a base de conhecimento.",
        ));
    }
    d.validate().map_err(|m| err_resp(StatusCode::BAD_REQUEST, m))?;
    let saved = st.db.insert_rag_document(&d, &claims.sub).map_err(|e| {
        if e == "DUPLICADO" {
            err_resp(StatusCode::CONFLICT, format!("Ja existe documento com o titulo '{}'.", d.title.trim()))
        } else {
            err_resp(StatusCode::INTERNAL_SERVER_ERROR, e)
        }
    })?;
    rag::invalidate(&st.db);
    let (ix, _) = rag::index_for(&st.db);
    st.metrics.add_ai("vitifield_rag_documents_ingested_total", 1);
    st.metrics.add_ai("vitifield_rag_index_rebuilds_total", 1);
    let chunks = rag::chunk_text(&saved.body).len();
    st.events.publish(
        "rag_document_added",
        json!({"type": "rag_document_added", "id": saved.id, "title": saved.title, "chunks": chunks}),
    );
    record_audit(
        &st,
        &headers,
        &claims.sub,
        &claims.role,
        "POST",
        "/api/v1/rag/documents",
        "rag.document_add",
        "rag_documents",
        &saved.id.to_string(),
        StatusCode::CREATED,
        &format!("Documento RAG '{}' adicionado ({} fragmentos)", saved.title, chunks),
        json!({"chunks": chunks, "crop": saved.crop}),
    );
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "id": saved.id,
            "title": saved.title,
            "crop": saved.crop,
            "chunks": chunks,
            "words": saved.body.split_whitespace().count(),
            "index": ix.stats()
        })),
    ))
}

async fn rag_delete_document(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiErr> {
    let claims = extract_jwt(&headers, &st.cfg)?;
    if claims.role != "admin" {
        return Err(err_resp(StatusCode::FORBIDDEN, "Apenas admin pode remover documentos da base de conhecimento."));
    }
    let removed = st
        .db
        .delete_rag_document(id)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    if !removed {
        return Err(err_resp(StatusCode::NOT_FOUND, format!("Documento RAG {id} não encontrado.")));
    }
    rag::invalidate(&st.db);
    record_audit(
        &st,
        &headers,
        &claims.sub,
        &claims.role,
        "DELETE",
        "/api/v1/rag/documents",
        "rag.document_delete",
        "rag_documents",
        &id.to_string(),
        StatusCode::OK,
        &format!("Documento RAG {id} removido"),
        json!({}),
    );
    Ok(Json(json!({"deleted": id})))
}
