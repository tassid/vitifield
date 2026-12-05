#![recursion_limit = "512"]

pub mod auth;
pub mod config;
pub mod controllers;
pub mod db;
pub mod events;
pub mod mcp;
pub mod metrics;
pub mod models;
pub mod openapi;
pub mod openapi_ai;
pub mod rate_limit;
pub mod services;
pub mod storage;

use std::sync::{Arc, RwLock};
use std::time::Duration;

use axum::Router;

use crate::config::AppConfig;
use crate::controllers::api::{build_router, AppState};
use crate::db::Database;
use crate::events::EventBus;
use crate::metrics::AppMetrics;
use crate::rate_limit::RateLimiter;
use crate::storage::StorageManager;

pub fn build_http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .user_agent(concat!("VitiFieldPro-Rust/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("Falha ao inicializar reqwest client")
}

pub fn build_app(db: Database, cfg: AppConfig) -> Router {
    let storage = StorageManager::new(db.clone(), &cfg);
    let state = AppState {
        db,
        storage,
        http: build_http_client(),
        cfg,
        events: EventBus::default(),
        metrics: AppMetrics::default(),
        auth_limiter: RateLimiter::new(60, 20),   // 20 tentativas de auth/min por IP
        iot_limiter: RateLimiter::new(60, 180),   // 180 leituras IoT/min por IP
        ml_yield_model: Arc::new(RwLock::new(None)),
        ml_disease_model: Arc::new(RwLock::new(None)),
    };
    build_router(state)
}
