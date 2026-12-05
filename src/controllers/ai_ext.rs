//! Extensoes de IA das Sprints AI-9+ (RAG agronomico e diagnostico de IA local).

use axum::Router;

use crate::controllers::api::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
}

/// Gauges Prometheus adicionais das extensoes de IA.
pub fn extra_gauges(_st: &AppState) -> Vec<(&'static str, &'static str, Vec<String>)> {
    Vec::new()
}
