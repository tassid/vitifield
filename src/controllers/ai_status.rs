//! Painel de diagnostico de IA local (Sprint AI-10).

use axum::Router;

use crate::controllers::api::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
}