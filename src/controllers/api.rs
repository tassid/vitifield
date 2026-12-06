use std::convert::Infallible;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use axum::{
    body::Bytes,
    extract::{Path, Query, State},
    http::{header, HeaderMap, HeaderValue, Request, StatusCode},
    middleware::{self, Next},
    response::{
        sse::{Event, KeepAlive, Sse},
        Html, IntoResponse, Response,
    },
    routing::{get, post},
    Json, Router,
};
use chrono::{Duration as ChronoDuration, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio_stream::{wrappers::BroadcastStream, wrappers::ReceiverStream, StreamExt};
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};

use crate::auth::{self, JwtClaims};
use crate::config::AppConfig;
use crate::db::{Database, DeletePropertyOutcome};
use crate::events::EventBus;
use crate::mcp;
use crate::metrics::AppMetrics;
use crate::models::{
    FieldLogIn, IoTApiKeyCreateIn, IoTApiKeyCreatedOut, IoTReadingIn, JsonRpcRequest, LoginRequest,
    OptimizerRequest, ParcelCreateIn, PostgisCheckRequest, PostgisMigrateRequest, PropertyCreateIn,
    PropertyUpdateIn, RegisterRequest,
};
use crate::openapi;
use crate::rate_limit::RateLimiter;
use crate::services::{
    alerts, backup, economics, edge, geo, governance, kml, lorawan, meteo, ml_disease, ml_yield,
    onnx_engine, prescription, report, satellite, season, security, spray, vision, vision_analytics,
    vitigeoss,
};
use crate::storage::{
    postgis::MigrationError, snapshot::ExportStateOptions, StorageManager,
};

#[derive(Clone)]
pub struct AppState {
    pub db: Database,
    pub storage: StorageManager,
    pub http: reqwest::Client,
    pub cfg: AppConfig,
    pub events: EventBus,
    pub metrics: AppMetrics,
    pub auth_limiter: RateLimiter,
    pub iot_limiter: RateLimiter,
    pub ml_yield_model: Arc<RwLock<Option<ml_yield::TrainedYieldModel>>>,
    pub ml_disease_model: Arc<RwLock<Option<ml_disease::TrainedDiseaseSuite>>>,
}

pub(crate) type ApiErr = (StatusCode, Json<Value>);

pub(crate) fn err_resp(code: StatusCode, msg: impl Into<String>) -> ApiErr {
    (code, Json(json!({"detail": msg.into()})))
}

pub(crate) fn client_ip_key(headers: &HeaderMap) -> String {
    headers
        .get("x-forwarded-for")
        .or_else(|| headers.get("x-real-ip"))
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(',').next())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "local".to_string())
}

fn enforce_rate_limit(limiter: &RateLimiter, headers: &HeaderMap, scope: &str) -> Result<(), Response> {
    let key = format!("{scope}:{}", client_ip_key(headers));
    match limiter.check(&key) {
        Ok(_) => Ok(()),
        Err(retry_secs) => {
            let mut resp = (
                StatusCode::TOO_MANY_REQUESTS,
                Json(json!({
                    "detail": format!("Limite de requisicoes excedido para '{scope}'. Tente novamente em {retry_secs}s."),
                    "retry_after_seconds": retry_secs
                })),
            )
                .into_response();
            if let Ok(v) = HeaderValue::from_str(&retry_secs.to_string()) {
                resp.headers_mut().insert(header::RETRY_AFTER, v);
            }
            Err(resp)
        }
    }
}

pub(crate) fn extract_jwt(headers: &HeaderMap, cfg: &AppConfig) -> Result<JwtClaims, ApiErr> {
    let raw = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| err_resp(StatusCode::UNAUTHORIZED, "Header Authorization: Bearer <token> obrigatório."))?;
    let token = raw
        .strip_prefix("Bearer ")
        .or_else(|| raw.strip_prefix("bearer "))
        .ok_or_else(|| err_resp(StatusCode::UNAUTHORIZED, "Formato esperado: Authorization: Bearer <jwt>."))?;
    auth::verify_jwt(token.trim(), &cfg.jwt_secret).map_err(|e| err_resp(StatusCode::UNAUTHORIZED, e))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn record_audit(
    st: &AppState,
    headers: &HeaderMap,
    actor_email: &str,
    actor_role: &str,
    method: &str,
    path: &str,
    action: &str,
    resource_type: &str,
    resource_id: &str,
    status_code: StatusCode,
    summary: &str,
    metadata: Value,
) {
    let ip = client_ip_key(headers);
    if let Ok(entry) = st.db.insert_audit_log(
        actor_email,
        actor_role,
        method,
        path,
        action,
        resource_type,
        resource_id,
        status_code.as_u16() as i32,
        &ip,
        summary,
        metadata,
    ) {
        st.events
            .publish("audit_event", json!({"type": "audit_event", "entry": entry}));
    }
}

async fn timing_and_metrics_middleware(
    State(st): State<AppState>,
    req: Request<axum::body::Body>,
    next: Next,
) -> Response {
    st.metrics.inc_http();
    let t0 = Instant::now();
    let mut resp = next.run(req).await;
    let us = t0.elapsed().as_micros().to_string();
    if let Ok(val) = HeaderValue::from_str(&us) {
        resp.headers_mut().insert("X-Response-Time-Us", val);
    }
    resp.headers_mut()
        .insert("X-Engine", HeaderValue::from_static("vitifield-rs/axum-v6"));
    resp.headers_mut()
        .insert("X-Content-Type-Options", HeaderValue::from_static("nosniff"));
    resp.headers_mut()
        .insert("X-Frame-Options", HeaderValue::from_static("SAMEORIGIN"));
    resp.headers_mut().insert(
        "Referrer-Policy",
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    resp.headers_mut().insert(
        "Permissions-Policy",
        HeaderValue::from_static("geolocation=(self), microphone=(), camera=(self)"),
    );
    resp
}

pub fn build_router(state: AppState) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any)
        .expose_headers([
            header::HeaderName::from_static("x-response-time-us"),
            header::HeaderName::from_static("x-engine"),
            header::HeaderName::from_static("x-clusters-detected"),
            header::HeaderName::from_static("x-lesions-detected"),
            header::HeaderName::from_static("x-snapshot-sha256"),
        ]);

    let frontend_dir = state.cfg.frontend_dir.clone();
    let index_file = frontend_dir.join("index.html");

    let mut router = Router::new()
        .route("/docs", get(openapi_docs_page))
        .route("/metrics", get(prometheus_metrics))
        .route("/api/v1/openapi.json", get(openapi_json))
        .route("/api/v1/health", get(health))
        .route("/api/v1/events/stream", get(events_stream))
        .route("/api/v1/auth/register", post(auth_register))
        .route("/api/v1/auth/login", post(auth_login))
        .route("/api/v1/auth/me", get(auth_me))
        .route("/api/v1/properties", get(list_properties).post(create_property))
        .route(
            "/api/v1/properties/{id}",
            get(get_property).put(update_property).delete(delete_property),
        )
        .route("/api/v1/parcels", get(list_parcels).post(create_parcel))
        .route("/api/v1/parcels/import-spatial", post(import_spatial_parcels))
        .route("/api/v1/parcels/{id}", get(get_parcel).delete(delete_parcel))
        .route("/api/v1/parcels/{id}/report", get(parcel_report_html))
        .route("/api/v1/parcels/{id}/zones", get(parcel_subzones))
        .route("/api/v1/geo/analyze", post(geo_analyze))
        .route("/api/v1/geo/locate", get(geo_locate))
        .route("/api/v1/alerts", get(list_alerts))
        .route("/api/v1/alerts/{id}/resolve", post(resolve_alert))
        .route("/api/v1/field-logs", get(list_field_logs).post(create_field_log))
        .route("/api/v1/economics/simulate", post(simulate_economics))
        .route("/api/v1/meteo/live", get(meteo_live))
        .route("/api/v1/meteo/import-csv", post(meteo_import_csv))
        .route("/api/v1/meteo/season-chill", get(meteo_season_chill))
        .route("/api/v1/meteo/season-chill/compare", get(meteo_season_chill_compare))
        .route("/api/v1/meteo/season-chill/evaluate", post(meteo_season_chill_evaluate))
        .route("/api/v1/satellite/scenes", get(satellite_scenes))
        .route("/api/v1/vision/analyze", post(vision_analyze))
        .route("/api/v1/vision/annotate", post(vision_annotate))
        .route("/api/v1/vision/history", get(vision_history))
        .route("/api/v1/vision/calibration", get(vision_calibration))
        .route("/api/v1/vision/onnx/status", get(vision_onnx_status))
        .route("/api/v1/vision/onnx/decode-test", post(vision_onnx_decode_test))
        .route("/api/v1/optimizer/schedule", post(optimizer_schedule))
        .route("/api/v1/spray/windows", get(spray_windows))
        .route("/api/v1/spray/plan", post(spray_plan))
        .route("/api/v1/spray/plans", get(list_spray_plans))
        .route("/api/v1/prescriptions/{id}/geojson", get(prescription_geojson))
        .route("/api/v1/prescriptions/{id}/kml", get(prescription_kml))
        .route("/api/v1/iot/readings", get(list_iot).post(create_iot))
        .route("/api/v1/iot/export.csv", get(export_iot_csv))
        .route("/api/v1/iot/lorawan", post(ingest_lorawan))
        .route("/api/v1/iot/edge/nodes", get(list_edge_nodes))
        .route("/api/v1/iot/edge/codec", post(edge_codec))
        .route("/api/v1/iot/edge/batch", post(ingest_edge_batch))
        .route("/api/v1/iot/edge/provision", get(edge_provision))
        .route("/api/v1/admin/backup", post(admin_create_backup))
        .route("/api/v1/admin/backups", get(admin_list_backups))
        .route("/api/v1/admin/api-keys", get(admin_list_api_keys).post(admin_create_api_key))
        .route("/api/v1/admin/api-keys/{id}", axum::routing::delete(admin_revoke_api_key))
        .route("/api/v1/admin/api-keys/{id}/revoke", post(admin_revoke_api_key))
        .route("/api/v1/admin/audit-logs", get(admin_list_audit_logs))
        .route("/api/v1/admin/storage/status", get(admin_storage_status))
        .route("/api/v1/admin/storage/postgis/check", post(admin_storage_postgis_check))
        .route("/api/v1/admin/storage/postgis/migrate", post(admin_storage_postgis_migrate))
        .route("/api/v1/admin/export-state", get(admin_export_state))
        .route("/api/v1/admin/security-audit", get(admin_security_audit))
        .route("/api/v1/ai/providers", get(ai_providers))
        .route("/api/v1/copilot/chat", post(copilot_chat))
        .route("/api/v1/copilot/stream", post(copilot_stream))
        .route(
            "/api/v1/copilot/history",
            get(copilot_history).delete(copilot_clear_history),
        )
        .route("/api/v1/ml/yield/history", get(ml_yield_history))
        .route("/api/v1/ml/import-history-csv", post(ml_import_history_csv))
        .route("/api/v1/ml/yield/train", post(ml_yield_train))
        .route(
            "/api/v1/ml/yield/predict",
            get(ml_yield_predict_get).post(ml_yield_predict_post),
        )
        .route("/api/v1/ml/train-disease", post(ml_disease_train))
        .route(
            "/api/v1/ml/predict-disease",
            get(ml_disease_predict_get).post(ml_disease_predict_post),
        )
        .route(
            "/api/v1/ml/disease/observations",
            get(ml_disease_observations_get).post(ml_disease_observations_post),
        )
        .route("/mcp", post(mcp_http_endpoint))
        .merge(crate::controllers::ai_lab::routes())
        .with_state(state.clone());

    if frontend_dir.exists() && index_file.exists() {
        router = router
            .nest_service("/static", ServeDir::new(&frontend_dir))
            .fallback_service(ServeDir::new(&frontend_dir).fallback(ServeFile::new(index_file)));
    }

    router
        .layer(middleware::from_fn_with_state(state, timing_and_metrics_middleware))
        .layer(cors)
}

async fn openapi_json() -> Json<Value> {
    Json(openapi::build_openapi_spec())
}

async fn openapi_docs_page() -> Html<String> {
    Html(openapi::render_docs_html())
}

async fn prometheus_metrics(State(st): State<AppState>) -> Response {
    let parcels_count = st.db.list_parcels().map(|v| v.len()).unwrap_or(0);
    let active_alerts = st.db.list_alerts(true).map(|v| v.len()).unwrap_or(0);
    let field_logs_count = st.db.list_field_logs(None, 500).map(|v| v.len()).unwrap_or(0);
    let properties_count = st.db.list_properties().map(|v| v.len()).unwrap_or(0);
    let active_iot_keys = st.db.count_active_api_keys().unwrap_or(0);
    let audit_logs_count = st.db.count_audit_logs().unwrap_or(0);
    let spray_plans_saved = st.db.count_spray_plans().unwrap_or(0);
    let edge_nodes_count = st.db.count_edge_nodes().unwrap_or(0);
    let vision_logs_count = st.db.count_vision_logs().unwrap_or(0);
    let harvest_history_count = st.db.count_harvest_history().unwrap_or(0);
    let (ml_yield_cv_r2, ml_yield_cv_rmse) = st
        .ml_yield_model
        .read()
        .ok()
        .and_then(|g| g.as_ref().map(|m| (m.cv_metrics.r2, m.cv_metrics.rmse_t_ha)))
        .unwrap_or((0.0, 0.0));
    let disease_observations_count = st.db.count_disease_observations().unwrap_or(0);
    let (ml_disease_macro_f1, ml_disease_macro_roc_auc) = st
        .ml_disease_model
        .read()
        .ok()
        .and_then(|g| g.as_ref().map(|m| (m.macro_f1, m.macro_roc_auc)))
        .unwrap_or((0.0, 0.0));
    let onnx_file = onnx_engine::inspect_onnx_file(&st.cfg.onnx_model_path);
    let mut body = st.metrics.render_prometheus(
        parcels_count,
        active_alerts,
        field_logs_count,
        properties_count,
        active_iot_keys,
        audit_logs_count,
        spray_plans_saved,
        edge_nodes_count,
        vision_logs_count,
        harvest_history_count,
        ml_yield_cv_r2,
        ml_yield_cv_rmse,
        disease_observations_count,
        ml_disease_macro_f1,
        ml_disease_macro_roc_auc,
        st.storage.active_backend().as_str(),
        st.storage.postgis().is_configured(),
        onnx_file.exists,
        onnx_file.header_valid,
    );
    body.push_str(&crate::controllers::ai_lab::render_ai_metrics(&st));
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/plain; version=0.0.4; charset=utf-8")],
        body,
    )
        .into_response()
}

async fn events_stream(
    State(st): State<AppState>,
) -> Sse<impl tokio_stream::Stream<Item = Result<Event, Infallible>>> {
    st.metrics.inc_sse();
    let rx = st.events.subscribe();
    let initial = tokio_stream::once(Ok(Event::default().event("connected").data(
        json!({"status": "connected", "engine": "vitifield-rs/v6", "version": env!("CARGO_PKG_VERSION")}).to_string(),
    )));

    let live = BroadcastStream::new(rx).filter_map(|msg| match msg {
        Ok(ev) => {
            let data = ev.payload.to_string();
            Some(Ok(Event::default().event(ev.event_type).data(data)))
        }
        Err(_) => None,
    });

    Sse::new(initial.chain(live)).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("keepalive"),
    )
}

async fn health(State(st): State<AppState>) -> Json<Value> {
    let active_alerts = st.db.list_alerts(true).map(|v| v.len()).unwrap_or(0);
    let parcels_count = st.db.list_parcels().map(|v| v.len()).unwrap_or(0);
    let field_logs_count = st.db.list_field_logs(None, 200).map(|v| v.len()).unwrap_or(0);
    let properties_count = st.db.list_properties().map(|v| v.len()).unwrap_or(0);
    let active_iot_keys_count = st.db.count_active_api_keys().unwrap_or(0);
    let audit_logs_count = st.db.count_audit_logs().unwrap_or(0);
    let spray_plans_count = st.db.count_spray_plans().unwrap_or(0);
    let edge_nodes_count = st.db.count_edge_nodes().unwrap_or(0);
    let vision_logs_count = st.db.count_vision_logs().unwrap_or(0);
    let harvest_history_count = st.db.count_harvest_history().unwrap_or(0);
    let disease_observations_count = st.db.count_disease_observations().unwrap_or(0);
    let onnx_status = onnx_engine::probe_onnx_runtime_status(&st.cfg);
    Json(json!({
        "status": "ok",
        "service": "VitiField Pro (Rust Native Engine)",
        "engine": "Rust + Axum 0.8 + Tokio (padrao arquitetural Loco.rs)",
        "version": env!("CARGO_PKG_VERSION"),
        "target_cloud": "Oracle Cloud Always Free (Ampere A1 ARM · 2 OCPUs / 12 GB RAM)",
        "auth": "JWT HS256 (RBAC: admin, agronomo, produtor) + X-API-Key IoT por estação (SHA-256)",
        "realtime_sse": "/api/v1/events/stream",
        "openapi_docs": "/docs",
        "prometheus_metrics": "/metrics",
        "lorawan_webhook": "/api/v1/iot/lorawan",
        "edge_nodes_api": "/api/v1/iot/edge/nodes",
        "edge_codec_api": "/api/v1/iot/edge/codec",
        "edge_batch_api": "/api/v1/iot/edge/batch",
        "edge_provision_api": "/api/v1/iot/edge/provision",
        "season_chill_tracker": "/api/v1/meteo/season-chill",
        "spray_windows_api": "/api/v1/spray/windows",
        "spray_planner_api": "/api/v1/spray/plan",
        "properties_api": "/api/v1/properties",
        "iot_api_keys_admin": "/api/v1/admin/api-keys",
        "audit_logs_admin": "/api/v1/admin/audit-logs",
        "storage_backend": st.storage.active_backend().as_str(),
        "postgis_configured": st.storage.postgis().is_configured(),
        "storage_status_admin": "/api/v1/admin/storage/status",
        "export_state_admin": "/api/v1/admin/export-state",
        "security_audit_admin": "/api/v1/admin/security-audit",
        "copilot_chat_api": "/api/v1/copilot/chat",
        "copilot_stream_api": "/api/v1/copilot/stream",
        "copilot_engine": "react_multi_tool_sse_v2",
        "ai_providers_api": "/api/v1/ai/providers",
        "rate_limiting": "bounded sliding-window per-IP (auth 20/min, iot 180/min, cap 4096 IPs)",
        "http_security_headers": ["X-Content-Type-Options", "X-Frame-Options", "Referrer-Policy", "Permissions-Policy"],
        "onnx_model_loaded": onnx_status.model_exists && onnx_status.model_onnx_header_valid,
        "onnx_model_path": onnx_status.model_path,
        "onnx_status_api": "/api/v1/vision/onnx/status",
        "onnx_decode_test_api": "/api/v1/vision/onnx/decode-test",
        "vision_history_api": "/api/v1/vision/history",
        "vision_calibration_api": "/api/v1/vision/calibration",
        "vision_analytics_scale": "Horsfall-Barratt (1945) 1-12 + cultivar yield calibration",
        "ml_yield_predict_api": "/api/v1/ml/yield/predict",
        "ml_yield_train_api": "/api/v1/ml/yield/train",
        "ml_yield_history_api": "/api/v1/ml/yield/history",
        "ml_import_history_csv_api": "/api/v1/ml/import-history-csv",
        "ml_yield_engine": "Pure Rust Ridge L2 + Gradient Boosted Decision Stumps (5-fold CV + IC 90% conformal)",
        "ml_disease_predict_api": "/api/v1/ml/predict-disease",
        "ml_disease_train_api": "/api/v1/ml/train-disease",
        "ml_disease_observations_api": "/api/v1/ml/disease/observations",
        "ml_disease_engine": "Pure Rust L2 Logistic Regression (IRLS) + Platt Calibration OOF (Míldio, Sarna, Déficit Hídrico 72h)",
        "onnx_feature_compiled": onnx_status.compiled_with_onnx_feature,
        "onnx_coreml_compiled": onnx_status.compiled_with_coreml_feature,
        "onnx_execution_provider": onnx_status.execution_provider_active,
        "properties_count": properties_count,
        "parcels_count": parcels_count,
        "active_alerts_count": active_alerts,
        "field_logs_count": field_logs_count,
        "active_iot_keys_count": active_iot_keys_count,
        "audit_logs_count": audit_logs_count,
        "spray_plans_count": spray_plans_count,
        "edge_nodes_count": edge_nodes_count,
        "vision_logs_count": vision_logs_count,
        "harvest_history_count": harvest_history_count,
        "disease_observations_count": disease_observations_count,
        "mcp_tools_count": crate::mcp::list_tools_schema()["tools"].as_array().map(|a| a.len()).unwrap_or(0),
        "ai_lab": crate::controllers::ai_lab::health_extension(&st),
        "mcp_transports": ["stdio (--mcp-stdio)", "streamable-http (POST /mcp)"],
        "default_coordinates": {"lat": st.cfg.default_lat, "lon": st.cfg.default_lon, "altitude_m": st.cfg.default_altitude_m}
    }))
}

async fn auth_register(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<RegisterRequest>,
) -> Response {
    if let Err(r) = enforce_rate_limit(&st.auth_limiter, &headers, "auth") {
        return r;
    }
    if !req.email.contains('@') || req.password.len() < 6 {
        return err_resp(
            StatusCode::BAD_REQUEST,
            "Informe um e-mail válido e senha com pelo menos 6 caracteres.",
        )
        .into_response();
    }
    let requested_role = req.role.trim().to_lowercase();
    let role = match requested_role.as_str() {
        "admin" | "agronomo" => {
            let caller_is_admin = extract_jwt(&headers, &st.cfg)
                .map(|c| c.role == "admin")
                .unwrap_or(false);
            if !caller_is_admin {
                return err_resp(
                    StatusCode::FORBIDDEN,
                    "Auto-registro publico permite apenas o perfil 'produtor'. Perfis 'admin' ou 'agronomo' exigem Bearer JWT de administrador.",
                )
                .into_response();
            }
            requested_role.as_str()
        }
        "produtor" | "" => "produtor",
        _ => {
            return err_resp(
                StatusCode::BAD_REQUEST,
                "Perfil inválido. Use 'produtor', 'agronomo' ou 'admin'.",
            )
            .into_response();
        }
    };
    let user = match st.db.create_user(req.email.trim(), req.name.trim(), role, &req.password) {
        Ok(u) => u,
        Err(e) => return err_resp(StatusCode::CONFLICT, e).into_response(),
    };
    let token = match auth::create_jwt(&user.email, &user.name, &user.role, &st.cfg.jwt_secret, 24) {
        Ok(t) => t,
        Err(e) => return err_resp(StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    };
    record_audit(
        &st,
        &headers,
        &user.email,
        &user.role,
        "POST",
        "/api/v1/auth/register",
        "auth.register",
        "user",
        &user.id.to_string(),
        StatusCode::CREATED,
        &format!("Novo usuário registrado: {} ({})", user.email, user.role),
        json!({"name": user.name, "role": user.role}),
    );
    (
        StatusCode::CREATED,
        Json(json!({
            "token": token,
            "user": {"id": user.id, "email": user.email, "name": user.name, "role": user.role}
        })),
    )
        .into_response()
}

async fn auth_login(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<LoginRequest>,
) -> Response {
    if let Err(r) = enforce_rate_limit(&st.auth_limiter, &headers, "auth") {
        return r;
    }
    let user = match st.db.find_user_by_email(req.email.trim()) {
        Ok(Some(u)) => u,
        Ok(None) => return err_resp(StatusCode::UNAUTHORIZED, "Credenciais invalidas.").into_response(),
        Err(e) => return err_resp(StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    };
    if !auth::verify_password(&req.password, &user.password_salt, &user.password_hash) {
        return err_resp(StatusCode::UNAUTHORIZED, "Credenciais invalidas.").into_response();
    }
    let token = match auth::create_jwt(&user.email, &user.name, &user.role, &st.cfg.jwt_secret, 24) {
        Ok(t) => t,
        Err(e) => return err_resp(StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    };
    Json(json!({
        "token": token,
        "user": {"id": user.id, "email": user.email, "name": user.name, "role": user.role}
    }))
    .into_response()
}

async fn auth_me(State(st): State<AppState>, headers: HeaderMap) -> Result<Json<Value>, ApiErr> {
    let claims = extract_jwt(&headers, &st.cfg)?;
    Ok(Json(json!({
        "email": claims.sub,
        "name": claims.name,
        "role": claims.role,
        "exp": claims.exp
    })))
}

#[derive(Deserialize)]
struct ParcelsQuery {
    property_id: Option<String>,
}

async fn list_parcels(
    State(st): State<AppState>,
    Query(q): Query<ParcelsQuery>,
) -> Result<Json<Value>, ApiErr> {
    let prop_filter = q
        .property_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let parcels = st
        .db
        .list_parcels_by_property(prop_filter)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(serde_json::to_value(parcels).unwrap_or_else(|_| json!([]))))
}

async fn create_parcel(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<ParcelCreateIn>,
) -> Result<(StatusCode, Json<Value>), ApiErr> {
    let claims = extract_jwt(&headers, &st.cfg)?;
    if input.code.trim().is_empty() || input.name.trim().is_empty() || input.area_ha <= 0.0 {
        return Err(err_resp(
            StatusCode::BAD_REQUEST,
            "Informe codigo, nome e area_ha > 0 para a nova parcela.",
        ));
    }
    if let Some(ref pid) = input.property_id {
        let trimmed = pid.trim();
        if !trimmed.is_empty()
            && st
                .db
                .get_property(trimmed)
                .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?
                .is_none()
        {
            return Err(err_resp(
                StatusCode::NOT_FOUND,
                format!("Propriedade '{trimmed}' não encontrada."),
            ));
        }
    }
    let parcel = st
        .db
        .create_parcel(input)
        .map_err(|e| err_resp(StatusCode::CONFLICT, e))?;
    let val = serde_json::to_value(&parcel).unwrap_or_else(|_| json!({}));
    st.events
        .publish("parcel_created", json!({"type": "parcel_created", "parcel": val}));
    record_audit(
        &st,
        &headers,
        &claims.sub,
        &claims.role,
        "POST",
        "/api/v1/parcels",
        "parcel.create",
        "parcel",
        &parcel.id,
        StatusCode::CREATED,
        &format!(
            "Parcela {} ({}) criada na propriedade {} ({:.2} ha)",
            parcel.code, parcel.cultivar, parcel.property_id, parcel.area_ha
        ),
        json!({"code": parcel.code, "property_id": parcel.property_id, "area_ha": parcel.area_ha}),
    );
    Ok((StatusCode::CREATED, Json(val)))
}

async fn get_parcel(State(st): State<AppState>, Path(id): Path<String>) -> Result<Json<Value>, ApiErr> {
    let p = st
        .db
        .get_parcel(&id)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    match p {
        Some(parcel) => Ok(Json(serde_json::to_value(parcel).unwrap_or_else(|_| json!({})))),
        None => Err(err_resp(StatusCode::NOT_FOUND, format!("Parcela '{id}' nao encontrada."))),
    }
}

async fn parcel_report_html(State(st): State<AppState>, Path(id): Path<String>) -> Result<Html<String>, ApiErr> {
    let p = st
        .db
        .get_parcel(&id)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?
        .ok_or_else(|| err_resp(StatusCode::NOT_FOUND, format!("Parcela '{id}' não encontrada.")))?;
    let readings = st
        .db
        .list_iot_filtered(Some(&id), 20)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let active_alerts = st
        .db
        .list_alerts(true)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Html(report::render_parcel_report_html(&p, &readings, &active_alerts)))
}

#[derive(Deserialize)]
struct ZoneQuery {
    #[serde(default = "def_2")]
    rows: usize,
    #[serde(default = "def_2")]
    cols: usize,
}
fn def_2() -> usize { 2 }

async fn parcel_subzones(
    State(st): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<ZoneQuery>,
) -> Result<Json<Value>, ApiErr> {
    let p = st
        .db
        .get_parcel(&id)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?
        .ok_or_else(|| err_resp(StatusCode::NOT_FOUND, format!("Parcela '{id}' não encontrada.")))?;
    Ok(Json(geo::build_management_subzones(&p, q.rows, q.cols)))
}

async fn geo_analyze(
    State(st): State<AppState>,
    body: Bytes,
) -> Result<Json<Value>, ApiErr> {
    let req: geo::SpatialAnalyzeRequest = match serde_json::from_slice(&body) {
        Ok(r) => r,
        Err(_) => geo::SpatialAnalyzeRequest {
            content: String::from_utf8_lossy(&body).to_string(),
            format: "auto".into(),
            default_crop_type: "uva".into(),
            default_cultivar: "Pinot Noir".into(),
            default_altitude_m: 975,
            property_id: None,
        },
    };
    let existing = st
        .db
        .list_parcels()
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let (fmt, features) = geo::parse_and_analyze_spatial(&req, &existing)
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;
    let total_area_ha: f64 = (features.iter().map(|f| f.area_ha).sum::<f64>() * 1000.0).round() / 1000.0;
    let total_perimeter_m: f64 = (features.iter().map(|f| f.perimeter_m).sum::<f64>() * 10.0).round() / 10.0;
    Ok(Json(json!({
        "format_detected": fmt,
        "features_count": features.len(),
        "total_area_ha": total_area_ha,
        "total_perimeter_m": total_perimeter_m,
        "features": features
    })))
}

async fn import_spatial_parcels(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<geo::SpatialAnalyzeRequest>,
) -> Result<(StatusCode, Json<Value>), ApiErr> {
    let claims = extract_jwt(&headers, &st.cfg)?;
    let target_prop = req
        .property_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    if let Some(ref pid) = target_prop {
        if st
            .db
            .get_property(pid)
            .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?
            .is_none()
        {
            return Err(err_resp(
                StatusCode::NOT_FOUND,
                format!("Propriedade '{pid}' não encontrada."),
            ));
        }
    }
    let existing = st
        .db
        .list_parcels()
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let (fmt, features) = geo::parse_and_analyze_spatial(&req, &existing)
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;

    let mut imported = Vec::new();
    let mut skipped = Vec::new();
    for feat in features {
        let code_copy = feat.code.clone();
        match st.db.create_parcel(feat.into_parcel_create(target_prop.clone())) {
            Ok(p) => {
                let val = serde_json::to_value(&p).unwrap_or_else(|_| json!({}));
                st.events
                    .publish("parcel_created", json!({"type": "parcel_created", "parcel": val}));
                imported.push(p);
            }
            Err(e) => skipped.push(json!({"code": code_copy, "reason": e})),
        }
    }
    record_audit(
        &st,
        &headers,
        &claims.sub,
        &claims.role,
        "POST",
        "/api/v1/parcels/import-spatial",
        "parcel.import_spatial",
        "parcel",
        &imported.iter().map(|p| p.id.as_str()).collect::<Vec<_>>().join(","),
        StatusCode::CREATED,
        &format!("Importacao espacial ({fmt}): {} parcela(s) gravadas", imported.len()),
        json!({"format": fmt, "imported_count": imported.len(), "skipped_count": skipped.len()}),
    );
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "format_detected": fmt,
            "imported_count": imported.len(),
            "parcels": imported,
            "skipped": skipped
        })),
    ))
}

#[derive(Deserialize)]
struct LocateQuery {
    lat: f64,
    lon: f64,
}

async fn geo_locate(
    State(st): State<AppState>,
    Query(q): Query<LocateQuery>,
) -> Result<Json<Value>, ApiErr> {
    let parcels = st
        .db
        .list_parcels()
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(geo::locate_gps_point(&parcels, q.lat, q.lon)))
}

async fn delete_parcel(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiErr> {
    let claims = extract_jwt(&headers, &st.cfg)?;
    if claims.role != "admin" && claims.role != "agronomo" {
        return Err(err_resp(
            StatusCode::FORBIDDEN,
            "Somente perfis 'admin' ou 'agronomo' podem remover parcelas.",
        ));
    }
    let deleted = st
        .db
        .delete_parcel(&id)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    if !deleted {
        return Err(err_resp(StatusCode::NOT_FOUND, format!("Parcela '{id}' não encontrada.")));
    }
    st.events
        .publish("parcel_deleted", json!({"type": "parcel_deleted", "id": id}));
    record_audit(
        &st,
        &headers,
        &claims.sub,
        &claims.role,
        "DELETE",
        &format!("/api/v1/parcels/{id}"),
        "parcel.delete",
        "parcel",
        &id,
        StatusCode::OK,
        &format!("Parcela '{id}' removida por {}", claims.sub),
        json!({"parcel_id": id}),
    );
    Ok(Json(json!({"deleted": true, "id": id})))
}

#[derive(Deserialize)]
struct AlertQuery {
    #[serde(default = "def_true")]
    only_active: bool,
}
fn def_true() -> bool { true }

async fn list_alerts(
    State(st): State<AppState>,
    Query(q): Query<AlertQuery>,
) -> Result<Json<Value>, ApiErr> {
    let items = st
        .db
        .list_alerts(q.only_active)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(serde_json::to_value(items).unwrap_or_else(|_| json!([]))))
}

async fn resolve_alert(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiErr> {
    let ok = st
        .db
        .resolve_alert(id)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    if !ok {
        return Err(err_resp(StatusCode::NOT_FOUND, format!("Alerta {id} não encontrado.")));
    }
    st.events
        .publish("alert_resolved", json!({"type": "alert_resolved", "id": id}));
    if let Ok(claims) = extract_jwt(&headers, &st.cfg) {
        record_audit(
            &st,
            &headers,
            &claims.sub,
            &claims.role,
            "POST",
            &format!("/api/v1/alerts/{id}/resolve"),
            "alert.resolve",
            "alert",
            &id.to_string(),
            StatusCode::OK,
            &format!("Alerta #{id} marcado como resolvido"),
            json!({"alert_id": id}),
        );
    }
    Ok(Json(json!({"resolved": true, "id": id})))
}

#[derive(Deserialize)]
struct FieldLogQuery {
    parcel_id: Option<String>,
    #[serde(default = "def_50")]
    limit: usize,
}

async fn list_field_logs(
    State(st): State<AppState>,
    Query(q): Query<FieldLogQuery>,
) -> Result<Json<Value>, ApiErr> {
    let logs = st
        .db
        .list_field_logs(q.parcel_id.as_deref(), q.limit.clamp(1, 200))
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(serde_json::to_value(logs).unwrap_or_else(|_| json!([]))))
}

async fn create_field_log(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<FieldLogIn>,
) -> Result<(StatusCode, Json<Value>), ApiErr> {
    let claims = extract_jwt(&headers, &st.cfg)?;
    if st
        .db
        .get_parcel(&input.parcel_id)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?
        .is_none()
    {
        return Err(err_resp(StatusCode::NOT_FOUND, "Parcela nao encontrada."));
    }
    if input.product_name.trim().is_empty() {
        return Err(err_resp(StatusCode::BAD_REQUEST, "Informe produto ou atividade realizada."));
    }
    let saved = st
        .db
        .insert_field_log(&input, &claims.sub)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let val = serde_json::to_value(&saved).unwrap_or_else(|_| json!({}));
    st.events
        .publish("field_log_created", json!({"type": "field_log_created", "log": val}));
    record_audit(
        &st,
        &headers,
        &claims.sub,
        &claims.role,
        "POST",
        "/api/v1/field-logs",
        "field_log.create",
        "field_log",
        &saved.id.to_string(),
        StatusCode::CREATED,
        &format!(
            "Manejo '{}' ({}) registrado em {} (PHI {}d)",
            saved.operation_type, saved.product_name, saved.parcel_id, saved.phi_days
        ),
        json!({"parcel_id": saved.parcel_id, "operation_type": saved.operation_type, "phi_days": saved.phi_days}),
    );
    Ok((StatusCode::CREATED, Json(val)))
}

async fn simulate_economics(
    State(st): State<AppState>,
    Json(req): Json<economics::EconomicsRequest>,
) -> Result<Json<Value>, ApiErr> {
    let parcels = st
        .db
        .list_parcels()
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(economics::simulate_economics(&parcels, &req)))
}

#[derive(Deserialize)]
struct MeteoQuery {
    lat: Option<f64>,
    lon: Option<f64>,
    #[serde(default = "def_7")]
    past_days: u32,
    #[serde(default = "def_7")]
    forecast_days: u32,
}
fn def_7() -> u32 { 7 }

async fn meteo_live(
    State(st): State<AppState>,
    Query(q): Query<MeteoQuery>,
) -> Result<Json<Value>, ApiErr> {
    let parcels = st
        .db
        .list_parcels()
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let data = meteo::fetch_live_meteo(
        &st.http,
        &st.cfg,
        &parcels,
        q.lat,
        q.lon,
        q.past_days.clamp(1, 30),
        q.forecast_days.clamp(1, 16),
    )
    .await;
    Ok(Json(data))
}

async fn meteo_import_csv(body: Bytes) -> Result<Json<Value>, ApiErr> {
    let text = String::from_utf8_lossy(&body).to_string();
    meteo::parse_station_csv(&text)
        .map(Json)
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))
}

#[derive(Deserialize)]
struct SeasonChillQuery {
    year: Option<i32>,
    lat: Option<f64>,
    lon: Option<f64>,
    altitude_m: Option<i32>,
    start_date: Option<String>,
    end_date: Option<String>,
    #[serde(default)]
    refresh: bool,
    #[serde(default)]
    offline: bool,
}

async fn meteo_season_chill(
    State(st): State<AppState>,
    Query(q): Query<SeasonChillQuery>,
) -> Result<Json<Value>, ApiErr> {
    let params = season::validate_params(
        q.year,
        q.lat,
        q.lon,
        q.altitude_m,
        q.start_date,
        q.end_date,
        q.refresh,
        q.offline,
        &st.cfg,
    )
    .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;

    let parcels = st
        .db
        .list_parcels()
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let report = season::get_season_chill_report(&st.db, &st.http, &st.cfg, &parcels, &params)
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    Ok(Json(serde_json::to_value(report).unwrap_or_else(|_| json!({}))))
}

#[derive(Deserialize)]
struct SeasonCompareQuery {
    years: Option<String>,
    lat: Option<f64>,
    lon: Option<f64>,
    altitude_m: Option<i32>,
    #[serde(default)]
    offline: bool,
}

async fn meteo_season_chill_compare(
    State(st): State<AppState>,
    Query(q): Query<SeasonCompareQuery>,
) -> Result<Json<Value>, ApiErr> {
    let years: Vec<i32> = match q.years {
        Some(raw) if !raw.trim().is_empty() => {
            let mut parsed = Vec::new();
            for part in raw.split(',') {
                let trimmed = part.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let y = trimmed.parse::<i32>().map_err(|_| {
                    err_resp(
                        StatusCode::BAD_REQUEST,
                        format!("Ano inválido em 'years': '{trimmed}'. Use inteiros separados por virgula (ex.: 2024,2025)."),
                    )
                })?;
                if !parsed.contains(&y) {
                    parsed.push(y);
                }
            }
            parsed
        }
        _ => vec![2024, 2025],
    };

    if years.is_empty() || years.len() > 5 {
        return Err(err_resp(
            StatusCode::BAD_REQUEST,
            "Informe entre 1 e 5 safras distintas em 'years' (ex.: years=2023,2024,2025).",
        ));
    }

    let parcels = st
        .db
        .list_parcels()
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let res = season::compare_seasons(
        &st.db,
        &st.http,
        &st.cfg,
        &parcels,
        &years,
        q.lat,
        q.lon,
        q.altitude_m,
        q.offline,
    )
    .await
    .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;

    Ok(Json(res))
}

async fn meteo_season_chill_evaluate(
    State(st): State<AppState>,
    Json(req): Json<season::CustomSeasonEvaluateRequest>,
) -> Result<Json<Value>, ApiErr> {
    let parcels = st
        .db
        .list_parcels()
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let report = season::evaluate_custom_series(&req, &st.cfg, &parcels)
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;

    Ok(Json(serde_json::to_value(report).unwrap_or_else(|_| json!({}))))
}

#[derive(Deserialize)]
struct SatQuery {
    #[serde(default = "def_p1")]
    parcel_id: String,
    #[serde(default = "def_120")]
    days_back: i64,
    #[serde(default = "def_25")]
    max_cloud: f64,
}
fn def_p1() -> String { "p1".into() }
fn def_120() -> i64 { 120 }
fn def_25() -> f64 { 25.0 }

async fn satellite_scenes(
    State(st): State<AppState>,
    Query(q): Query<SatQuery>,
) -> Result<Json<Value>, ApiErr> {
    let p = st
        .db
        .get_parcel(&q.parcel_id)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?
        .ok_or_else(|| err_resp(StatusCode::NOT_FOUND, "Parcela nao encontrada."))?;
    let data = satellite::search_sentinel2_scenes(&st.http, &st.cfg, &p, q.days_back.clamp(7, 365), q.max_cloud).await;
    Ok(Json(data))
}

#[derive(Deserialize)]
struct VisionQuery {
    #[serde(default = "def_p1")]
    parcel_id: String,
    #[serde(default = "def_mode")]
    mode: String,
    #[serde(default)]
    use_sample: bool,
    #[serde(default)]
    conf: Option<f32>,
    #[serde(default)]
    iou: Option<f32>,
    #[serde(default)]
    plants_in_frame: Option<f64>,
    #[serde(default)]
    occlusion_factor: Option<f64>,
    #[serde(default)]
    plants_per_ha: Option<f64>,
    #[serde(default)]
    unit_weight_g: Option<f64>,
}
fn def_mode() -> String { "clusters_3d".into() }

#[derive(Deserialize)]
struct VisionHistoryQuery {
    parcel_id: Option<String>,
    property_id: Option<String>,
    #[serde(default = "def_vision_history_limit")]
    limit: usize,
}
fn def_vision_history_limit() -> usize { 60 }

async fn vision_analyze(
    State(st): State<AppState>,
    Query(q): Query<VisionQuery>,
    body: Bytes,
) -> Result<Json<Value>, ApiErr> {
    let parcel = st
        .db
        .get_parcel(&q.parcel_id)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?
        .ok_or_else(|| err_resp(StatusCode::NOT_FOUND, format!("Parcela '{}' não encontrada.", q.parcel_id)))?;

    let overrides = vision_analytics::VisionCalibrationOverrides {
        plants_in_frame: q.plants_in_frame,
        occlusion_factor: q.occlusion_factor,
        plants_per_ha: q.plants_per_ha,
        unit_weight_g: q.unit_weight_g,
    };
    vision_analytics::validate_calibration_overrides(&overrides)
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;

    st.metrics.inc_vision();
    let img_bytes = if !body.is_empty() && !q.use_sample {
        body.to_vec()
    } else if q.use_sample {
        vision::generate_sample_vineyard_png()
    } else {
        return Err(err_resp(
            StatusCode::BAD_REQUEST,
            "Envie os bytes da imagem (PNG/JPG) no corpo ou passe ?use_sample=true.",
        ));
    };

    let outcome = onnx_engine::analyze_with_onnx_or_fallback(
        &img_bytes,
        &q.parcel_id,
        &q.mode,
        &st.cfg,
        q.conf,
        q.iou,
    )
    .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;

    if outcome.onnx_used {
        st.metrics.inc_vision_onnx();
        st.metrics.inc_vision_yolov8_decode();
    } else {
        st.metrics.inc_vision_fallback();
    }

    let mut res = outcome.payload;
    let analytics = vision_analytics::compute_analytics_from_vision_payload(
        &parcel,
        &res,
        outcome.onnx_used,
        &overrides,
    )
    .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;
    st.metrics.inc_vision_analytics();

    let clusters = res.get("clusters_or_fruits_detected").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let lesion_pct = res
        .get("coverage_pct")
        .and_then(|c| c.get("foliar_lesions"))
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let elapsed_ms = res.get("elapsed_ms").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let engine = res
        .get("engine")
        .and_then(|v| v.as_str())
        .unwrap_or("rust_native")
        .to_string();

    if let Ok(log_id) = st.db.log_vision_enriched(
        &q.parcel_id,
        &engine,
        clusters,
        lesion_pct,
        elapsed_ms,
        &outcome.execution_provider,
        &analytics,
    ) {
        if let Some(obj) = res.as_object_mut() {
            obj.insert("log_id".into(), json!(log_id));
            obj.insert("onnx_model_loaded".into(), json!(st.cfg.onnx_model_path.exists()));
            obj.insert(
                "agronomic_analytics".into(),
                serde_json::to_value(&analytics).unwrap_or_else(|_| json!({})),
            );
        }
        st.events.publish(
            "vision_inspection",
            json!({
                "log_id": log_id,
                "parcel_id": q.parcel_id,
                "cultivar": parcel.cultivar,
                "estimated_yield_t_ha": analytics.yield_estimate.estimated_yield_t_ha,
                "horsfall_barratt_grade": analytics.foliar_severity.grade,
                "severity_class": analytics.foliar_severity.severity_class
            }),
        );
    } else if let Some(obj) = res.as_object_mut() {
        obj.insert(
            "agronomic_analytics".into(),
            serde_json::to_value(&analytics).unwrap_or_else(|_| json!({})),
        );
    }
    Ok(Json(res))
}

async fn vision_annotate(
    State(st): State<AppState>,
    Query(q): Query<VisionQuery>,
    body: Bytes,
) -> Result<Response, ApiErr> {
    let parcel = st
        .db
        .get_parcel(&q.parcel_id)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?
        .ok_or_else(|| err_resp(StatusCode::NOT_FOUND, format!("Parcela '{}' não encontrada.", q.parcel_id)))?;

    let overrides = vision_analytics::VisionCalibrationOverrides {
        plants_in_frame: q.plants_in_frame,
        occlusion_factor: q.occlusion_factor,
        plants_per_ha: q.plants_per_ha,
        unit_weight_g: q.unit_weight_g,
    };
    vision_analytics::validate_calibration_overrides(&overrides)
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;

    st.metrics.inc_vision();
    let img_bytes = if !body.is_empty() && !q.use_sample {
        body.to_vec()
    } else {
        vision::generate_sample_vineyard_png()
    };

    let (png_bytes, outcome) = onnx_engine::annotate_with_onnx_or_fallback(
        &img_bytes,
        &q.parcel_id,
        &st.cfg,
        q.conf,
        q.iou,
    )
    .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;

    if outcome.onnx_used {
        st.metrics.inc_vision_onnx();
        st.metrics.inc_vision_yolov8_decode();
    } else {
        st.metrics.inc_vision_fallback();
    }

    let analysis = &outcome.payload;
    let analytics = vision_analytics::compute_analytics_from_vision_payload(
        &parcel,
        analysis,
        outcome.onnx_used,
        &overrides,
    )
    .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;
    st.metrics.inc_vision_analytics();

    let clusters = analysis.get("clusters_or_fruits_detected").and_then(|v| v.as_u64()).unwrap_or(0);
    let lesions = analysis.get("lesion_spots_detected").and_then(|v| v.as_u64()).unwrap_or(0);
    let lesion_pct = analysis
        .get("coverage_pct")
        .and_then(|c| c.get("foliar_lesions"))
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let elapsed_ms = analysis.get("elapsed_ms").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let log_engine = if outcome.onnx_used {
        "ort_yolov8_annotate_png"
    } else {
        "rust_native_annotate_png"
    };
    let _ = st.db.log_vision_enriched(
        &q.parcel_id,
        log_engine,
        clusters as usize,
        lesion_pct,
        elapsed_ms,
        &outcome.execution_provider,
        &analytics,
    );

    let mut resp = (StatusCode::OK, [(header::CONTENT_TYPE, "image/png")], png_bytes).into_response();
    if let Ok(v) = HeaderValue::from_str(&clusters.to_string()) {
        resp.headers_mut().insert("X-Clusters-Detected", v);
    }
    if let Ok(v) = HeaderValue::from_str(&lesions.to_string()) {
        resp.headers_mut().insert("X-Lesions-Detected", v);
    }
    if let Ok(v) = HeaderValue::from_str(&outcome.execution_provider) {
        resp.headers_mut().insert("X-Vision-Backend", v);
    }
    if let Ok(v) = HeaderValue::from_str(&format!("{:.2}", analytics.yield_estimate.estimated_yield_t_ha)) {
        resp.headers_mut().insert("X-Yield-Est-T-Ha", v);
    }
    if let Ok(v) = HeaderValue::from_str(&analytics.foliar_severity.grade.to_string()) {
        resp.headers_mut().insert("X-HB-Grade", v);
    }
    Ok(resp)
}

async fn vision_history(
    State(st): State<AppState>,
    Query(q): Query<VisionHistoryQuery>,
) -> Result<Json<Value>, ApiErr> {
    if q.limit == 0 || q.limit > 500 {
        return Err(err_resp(
            StatusCode::BAD_REQUEST,
            "Parametro limit deve estar entre 1 e 500.",
        ));
    }

    let parcel_filter = q
        .parcel_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let property_filter = q
        .property_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    if let Some(ref pid) = parcel_filter {
        if st
            .db
            .get_parcel(pid)
            .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?
            .is_none()
        {
            return Err(err_resp(
                StatusCode::NOT_FOUND,
                format!("Parcela '{}' não encontrada.", pid),
            ));
        }
    }

    if let Some(ref prop_id) = property_filter {
        if st
            .db
            .get_property(prop_id)
            .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?
            .is_none()
        {
            return Err(err_resp(
                StatusCode::NOT_FOUND,
                format!("Propriedade '{}' não encontrada.", prop_id),
            ));
        }
    }

    let parcels = st
        .db
        .list_parcels_by_property(property_filter.as_deref())
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let mut logs = st
        .db
        .list_vision_logs_filtered(parcel_filter.as_deref(), q.limit)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    if property_filter.is_some() {
        let allowed: std::collections::HashSet<&str> = parcels.iter().map(|p| p.id.as_str()).collect();
        logs.retain(|l| allowed.contains(l.parcel_id.as_str()));
    }

    st.metrics.inc_vision_history();
    let report = vision_analytics::build_vision_history_report(
        logs,
        &parcels,
        parcel_filter,
        property_filter,
        q.limit,
    );
    Ok(Json(serde_json::to_value(report).unwrap_or_else(|_| json!({}))))
}

async fn vision_calibration() -> Json<Value> {
    Json(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "cultivar_profiles": vision_analytics::cultivar_calibration_catalog(),
        "horsfall_barratt_scale": vision_analytics::horsfall_barratt_scale_table(),
        "training_system_factors": [
            {"system": "Espaldeira vertical (VSP)", "density_multiplier": 1.00, "occlusion_multiplier": 1.00},
            {"system": "Latada / Pergola", "density_multiplier": 0.70, "occlusion_multiplier": 0.92},
            {"system": "Lira / Sistema Y", "density_multiplier": 0.90, "occlusion_multiplier": 1.08},
            {"system": "Lider central adensado", "density_multiplier": 1.00, "occlusion_multiplier": 1.00}
        ],
        "formulas": {
            "clusters_per_plant": "(detected_units / plants_in_frame) * effective_occlusion_factor",
            "kg_per_plant": "(clusters_per_plant * avg_unit_weight_g) / 1000",
            "estimated_yield_t_ha": "(kg_per_plant * plants_per_ha) / 1000",
            "canopy_severity_pct": "100 * foliar_lesions_pct / (foliar_lesions_pct + green_canopy_pct)"
        }
    }))
}

async fn vision_onnx_status(State(st): State<AppState>) -> Json<Value> {
    let status = onnx_engine::probe_onnx_runtime_status(&st.cfg);
    Json(serde_json::to_value(status).unwrap_or_else(|_| json!({})))
}

async fn vision_onnx_decode_test(
    State(st): State<AppState>,
    Json(req): Json<onnx_engine::OnnxDecodeTestRequest>,
) -> Result<Json<Value>, ApiErr> {
    let decoded = onnx_engine::run_decode_test(&st.cfg, &req)
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;
    st.metrics.inc_vision_yolov8_decode();
    Ok(Json(serde_json::to_value(decoded).unwrap_or_else(|_| json!({}))))
}

async fn optimizer_schedule(
    State(st): State<AppState>,
    Json(req): Json<OptimizerRequest>,
) -> Result<Json<Value>, ApiErr> {
    let mut parcels = st
        .db
        .list_parcels()
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    if let Some(ids) = req.parcel_ids {
        parcels.retain(|p| ids.contains(&p.id));
        if parcels.is_empty() {
            return Err(err_resp(StatusCode::NOT_FOUND, "Nenhuma parcela válida encontrada."));
        }
    }
    Ok(Json(vitigeoss::optimize_schedule(&parcels, &req.priority)))
}

async fn prescription_geojson(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> Result<Response, ApiErr> {
    let p = st
        .db
        .get_parcel(&id)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?
        .ok_or_else(|| err_resp(StatusCode::NOT_FOUND, "Parcela nao encontrada."))?;
    let fc = prescription::build_variable_rate_geojson(&p);
    let mut resp = Json(fc).into_response();
    if let Ok(cd) = HeaderValue::from_str(&format!("attachment; filename=\"prescricao_{}.geojson\"", p.code)) {
        resp.headers_mut().insert(header::CONTENT_DISPOSITION, cd);
    }
    Ok(resp)
}

async fn prescription_kml(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> Result<Response, ApiErr> {
    let p = st
        .db
        .get_parcel(&id)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?
        .ok_or_else(|| err_resp(StatusCode::NOT_FOUND, "Parcela nao encontrada."))?;
    let kml_xml = kml::build_prescription_kml(&p);
    let mut resp = (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/vnd.google-earth.kml+xml; charset=utf-8")],
        kml_xml,
    )
        .into_response();
    if let Ok(cd) = HeaderValue::from_str(&format!("attachment; filename=\"prescricao_{}.kml\"", p.code)) {
        resp.headers_mut().insert(header::CONTENT_DISPOSITION, cd);
    }
    Ok(resp)
}

#[derive(Deserialize)]
struct IotQuery {
    parcel_id: Option<String>,
    #[serde(default = "def_50")]
    limit: usize,
}
fn def_50() -> usize { 50 }

async fn list_iot(
    State(st): State<AppState>,
    Query(q): Query<IotQuery>,
) -> Result<Json<Value>, ApiErr> {
    let items = st
        .db
        .list_iot_filtered(q.parcel_id.as_deref(), q.limit.clamp(1, 500))
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(serde_json::to_value(items).unwrap_or_else(|_| json!([]))))
}

async fn export_iot_csv(
    State(st): State<AppState>,
    Query(q): Query<IotQuery>,
) -> Result<Response, ApiErr> {
    let items = st
        .db
        .list_iot_filtered(q.parcel_id.as_deref(), q.limit.clamp(1, 1000))
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let csv = report::render_iot_csv(&items);
    let mut resp = (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/csv; charset=utf-8")],
        csv,
    )
        .into_response();
    resp.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"vitifield_iot_readings.csv\""),
    );
    Ok(resp)
}

async fn create_iot(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<IoTReadingIn>,
) -> Response {
    if let Err(r) = enforce_rate_limit(&st.iot_limiter, &headers, "iot") {
        return r;
    }
    let mut auth_info = json!({"mode": "open"});
    if let Some(provided) = headers.get("x-api-key").and_then(|v| v.to_str().ok()) {
        match governance::verify_iot_api_key(
            &st.db,
            &st.cfg.iot_api_key,
            provided,
            &input.parcel_id,
            "iot:write",
        ) {
            Ok(id) => {
                auth_info = json!({
                    "mode": id.kind,
                    "key_id": id.key_id,
                    "station_id": id.station_id,
                    "key_prefix": id.key_prefix
                });
            }
            Err((code, msg)) => return err_resp(code, msg).into_response(),
        }
    } else if headers.contains_key(header::AUTHORIZATION) {
        match extract_jwt(&headers, &st.cfg) {
            Ok(claims) => {
                auth_info = json!({"mode": "jwt", "actor": claims.sub, "role": claims.role});
            }
            Err(e) => return e.into_response(),
        }
    }

    let parcel = match st.db.get_parcel(&input.parcel_id) {
        Ok(Some(p)) => p,
        Ok(None) => return err_resp(StatusCode::NOT_FOUND, "Parcela nao encontrada.").into_response(),
        Err(e) => return err_resp(StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    };

    let saved = match st.db.insert_iot(&input) {
        Ok(s) => s,
        Err(e) => return err_resp(StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    };
    st.metrics.inc_iot();

    st.events
        .publish("iot_reading", json!({"type": "iot_reading", "reading": saved}));

    let triggered = alerts::evaluate_iot_and_create_alerts(&st.db, &st.http, &st.cfg, &parcel, &input).await;
    st.metrics.add_alerts(triggered.len() as u64);
    for alert in &triggered {
        st.events
            .publish("alert", json!({"type": "alert", "alert": alert}));
    }

    Json(json!({
        "reading": saved,
        "alerts_triggered": triggered,
        "auth": auth_info
    }))
    .into_response()
}

async fn ingest_lorawan(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(uplink): Json<lorawan::LoRaWanUplink>,
) -> Response {
    if let Err(r) = enforce_rate_limit(&st.iot_limiter, &headers, "lorawan") {
        return r;
    }
    let decoded_res = lorawan::decode_lorawan_uplink(&uplink);
    let target_parcel = decoded_res
        .as_ref()
        .map(|p| p.reading.parcel_id.as_str())
        .unwrap_or("");

    let mut auth_info = json!({"mode": "open"});
    if let Some(provided) = headers.get("x-api-key").and_then(|v| v.to_str().ok()) {
        match governance::verify_iot_api_key(
            &st.db,
            &st.cfg.iot_api_key,
            provided,
            target_parcel,
            "lorawan:write",
        ) {
            Ok(id) => {
                auth_info = json!({
                    "mode": id.kind,
                    "key_id": id.key_id,
                    "station_id": id.station_id,
                    "key_prefix": id.key_prefix
                });
            }
            Err((code, msg)) => return err_resp(code, msg).into_response(),
        }
    } else if headers.contains_key(header::AUTHORIZATION) {
        match extract_jwt(&headers, &st.cfg) {
            Ok(claims) => {
                auth_info = json!({"mode": "jwt", "actor": claims.sub, "role": claims.role});
            }
            Err(e) => return e.into_response(),
        }
    }

    let packet = match decoded_res {
        Ok(p) => p,
        Err(e) => return err_resp(StatusCode::BAD_REQUEST, e).into_response(),
    };

    let parcel = match st.db.get_parcel(&packet.reading.parcel_id) {
        Ok(Some(p)) => p,
        Ok(None) => return err_resp(StatusCode::NOT_FOUND, "Parcela nao encontrada.").into_response(),
        Err(e) => return err_resp(StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    };

    let saved = match st.db.insert_iot(&packet.reading) {
        Ok(s) => s,
        Err(e) => return err_resp(StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    };
    let node_saved = st
        .db
        .upsert_edge_node(&edge::EdgeNodeUpsert {
            device_id: packet.device_id.clone(),
            parcel_id: packet.reading.parcel_id.clone(),
            gateway_id: packet
                .gateway_id
                .clone()
                .unwrap_or_else(|| "gw-lorawan-au915".to_string()),
            protocol: "lorawan_au915".to_string(),
            dev_eui: packet.dev_eui.clone().unwrap_or_default(),
            sub_band: "AU915-SB2".to_string(),
            spreading_factor: packet.spreading_factor,
            frequency_mhz: packet.frequency_mhz,
            last_rssi_dbm: packet.rssi_dbm,
            last_snr_db: packet.snr_db,
            battery_v: packet.battery_v,
            buffered_offline: false,
            last_payload_b64: packet.raw_payload_b64.clone().unwrap_or_default(),
            seen_at: saved.recorded_at.clone(),
        })
        .ok();
    st.metrics.inc_iot();
    st.events
        .publish("iot_reading", json!({"type": "iot_reading", "reading": saved}));
    if let Some(ref node) = node_saved {
        st.events
            .publish("edge_node_seen", json!({"type": "edge_node_seen", "node": node}));
    }

    let triggered = alerts::evaluate_iot_and_create_alerts(&st.db, &st.http, &st.cfg, &parcel, &packet.reading).await;
    st.metrics.add_alerts(triggered.len() as u64);
    for alert in &triggered {
        st.events
            .publish("alert", json!({"type": "alert", "alert": alert}));
    }

    Json(json!({
        "packet": packet,
        "reading": saved,
        "node": node_saved,
        "alerts_triggered": triggered,
        "auth": auth_info
    }))
    .into_response()
}

// --- Sprint 7 (v5.6.0): Hardware Edge v2 (LoRaWAN AU915, Codec 10B & Ponte MQTT-HTTP Batch) ---

#[derive(Deserialize)]
struct EdgeNodesQuery {
    parcel_id: Option<String>,
    gateway_id: Option<String>,
    stale_after_min: Option<i64>,
    limit: Option<usize>,
}

async fn list_edge_nodes(
    State(st): State<AppState>,
    Query(q): Query<EdgeNodesQuery>,
) -> Result<Json<Value>, ApiErr> {
    let parcel_filter = q
        .parcel_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let gw_filter = q
        .gateway_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let stale_after = q.stale_after_min.unwrap_or(60).clamp(5, 1440);
    let limit = q.limit.unwrap_or(50).clamp(1, 200);

    let rows = st
        .db
        .list_edge_nodes(parcel_filter, gw_filter, limit)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let mut online_count = 0usize;
    let mut delayed_count = 0usize;
    let mut offline_count = 0usize;
    let mut total_packets = 0i64;
    let mut total_buffered_replays = 0i64;

    let views: Vec<edge::EdgeNodeView> = rows
        .into_iter()
        .map(|row| {
            total_packets += row.packets_total;
            total_buffered_replays += row.buffered_replays_total;
            let v = edge::decorate_edge_node(row, stale_after);
            match v.status.as_str() {
                "online" => online_count += 1,
                "atrasado" => delayed_count += 1,
                _ => offline_count += 1,
            }
            v
        })
        .collect();

    Ok(Json(json!({
        "count": views.len(),
        "online_count": online_count,
        "delayed_count": delayed_count,
        "offline_count": offline_count,
        "total_packets": total_packets,
        "total_buffered_replays": total_buffered_replays,
        "stale_after_min": stale_after,
        "au915_sub_band_2_mhz": edge::AU915_SB2_FREQUENCIES_MHZ,
        "nodes": views
    })))
}

async fn edge_codec(Json(req): Json<edge::EdgeCodecRequest>) -> Result<Json<Value>, ApiErr> {
    let out = edge::run_edge_codec(&req).map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;
    Ok(Json(serde_json::to_value(out).unwrap_or_else(|_| json!({}))))
}

async fn ingest_edge_batch(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<edge::EdgeBatchRequest>,
) -> Response {
    if let Err(r) = enforce_rate_limit(&st.iot_limiter, &headers, "edge_batch") {
        return r;
    }

    enum BatchAuth {
        ApiKey(String),
        Jwt(JwtClaims),
    }

    let (batch_auth, auth_info) = if let Some(provided) = headers
        .get("x-api-key")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        // Valida credencial da chave IoT imediatamente (escopo por parcela verificado por item)
        match governance::verify_iot_api_key(&st.db, &st.cfg.iot_api_key, provided, "", "iot:write")
        {
            Ok(id) => (
                BatchAuth::ApiKey(provided.to_string()),
                json!({
                    "mode": id.kind,
                    "key_id": id.key_id,
                    "station_id": id.station_id,
                    "key_prefix": id.key_prefix
                }),
            ),
            Err((StatusCode::FORBIDDEN, _)) => {
                // Chave valida mas com escopo restrito a parcela especifica: verifica item a item
                (
                    BatchAuth::ApiKey(provided.to_string()),
                    json!({"mode": "station_scoped_key"}),
                )
            }
            Err((code, msg)) => return err_resp(code, msg).into_response(),
        }
    } else if headers.contains_key(header::AUTHORIZATION) {
        match extract_jwt(&headers, &st.cfg) {
            Ok(claims) => {
                if claims.role != "admin" && claims.role != "agronomo" {
                    return err_resp(
                        StatusCode::FORBIDDEN,
                        "Somente perfis 'admin' ou 'agronomo' (ou X-API-Key IoT) podem sincronizar lotes Edge.",
                    )
                    .into_response();
                }
                let info = json!({"mode": "jwt", "actor": claims.sub, "role": claims.role});
                (BatchAuth::Jwt(claims), info)
            }
            Err(e) => return e.into_response(),
        }
    } else {
        return err_resp(
            StatusCode::UNAUTHORIZED,
            "Autenticação obrigatória para lote Edge: informe X-API-Key (chave IoT) ou Authorization: Bearer <jwt>.",
        )
        .into_response();
    };

    if req.items.is_empty() || req.items.len() > 200 {
        return err_resp(
            StatusCode::BAD_REQUEST,
            "O lote Edge deve conter entre 1 e 200 itens em 'items'.",
        )
        .into_response();
    }

    let default_gw = req
        .gateway_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("gw-fazenda-mqtt-01")
        .to_string();

    let mut accepted_count = 0usize;
    let mut rejected_count = 0usize;
    let mut alerts_triggered_count = 0usize;
    let mut buffered_replays_count = 0usize;
    let mut saw_forbidden = false;
    let mut results: Vec<edge::EdgeBatchItemOutcome> = Vec::with_capacity(req.items.len());

    for (idx, item) in req.items.iter().enumerate() {
        let resolved = match edge::resolve_batch_item(item, &default_gw) {
            Ok(r) => r,
            Err(e) => {
                rejected_count += 1;
                results.push(edge::EdgeBatchItemOutcome {
                    index: idx,
                    event_id: item.event_id.clone(),
                    status: "rejected",
                    device_id: item.device_id.clone(),
                    parcel_id: item.parcel_id.clone(),
                    format: None,
                    reading_id: None,
                    alerts_triggered: 0,
                    buffered_offline: item.buffered_offline,
                    error: Some(e),
                });
                continue;
            }
        };

        if let BatchAuth::ApiKey(ref key_str) = batch_auth {
            let scope_needed = if resolved.node_upsert.protocol.contains("lora") {
                "lorawan:write"
            } else {
                "iot:write"
            };
            if let Err((code, msg)) = governance::verify_iot_api_key(
                &st.db,
                &st.cfg.iot_api_key,
                key_str,
                &resolved.reading.parcel_id,
                scope_needed,
            ) {
                if code == StatusCode::FORBIDDEN {
                    saw_forbidden = true;
                }
                rejected_count += 1;
                results.push(edge::EdgeBatchItemOutcome {
                    index: idx,
                    event_id: resolved.event_id,
                    status: "rejected",
                    device_id: Some(resolved.node_upsert.device_id),
                    parcel_id: Some(resolved.reading.parcel_id),
                    format: Some(resolved.format),
                    reading_id: None,
                    alerts_triggered: 0,
                    buffered_offline: item.buffered_offline,
                    error: Some(msg),
                });
                continue;
            }
        }

        let parcel = match st.db.get_parcel(&resolved.reading.parcel_id) {
            Ok(Some(p)) => p,
            Ok(None) => {
                rejected_count += 1;
                results.push(edge::EdgeBatchItemOutcome {
                    index: idx,
                    event_id: resolved.event_id,
                    status: "rejected",
                    device_id: Some(resolved.node_upsert.device_id),
                    parcel_id: Some(resolved.reading.parcel_id.clone()),
                    format: Some(resolved.format),
                    reading_id: None,
                    alerts_triggered: 0,
                    buffered_offline: item.buffered_offline,
                    error: Some(format!("Parcela '{}' não encontrada.", resolved.reading.parcel_id)),
                });
                continue;
            }
            Err(e) => {
                rejected_count += 1;
                results.push(edge::EdgeBatchItemOutcome {
                    index: idx,
                    event_id: resolved.event_id,
                    status: "rejected",
                    device_id: Some(resolved.node_upsert.device_id),
                    parcel_id: Some(resolved.reading.parcel_id),
                    format: Some(resolved.format),
                    reading_id: None,
                    alerts_triggered: 0,
                    buffered_offline: item.buffered_offline,
                    error: Some(e),
                });
                continue;
            }
        };

        let saved = match st
            .db
            .insert_iot_at(&resolved.reading, resolved.recorded_at.as_deref())
        {
            Ok(s) => s,
            Err(e) => {
                rejected_count += 1;
                results.push(edge::EdgeBatchItemOutcome {
                    index: idx,
                    event_id: resolved.event_id,
                    status: "rejected",
                    device_id: Some(resolved.node_upsert.device_id),
                    parcel_id: Some(resolved.reading.parcel_id),
                    format: Some(resolved.format),
                    reading_id: None,
                    alerts_triggered: 0,
                    buffered_offline: item.buffered_offline,
                    error: Some(e),
                });
                continue;
            }
        };

        let _ = st.db.upsert_edge_node(&resolved.node_upsert);
        st.metrics.inc_iot();
        st.events
            .publish("iot_reading", json!({"type": "iot_reading", "reading": saved}));

        let triggered = alerts::evaluate_iot_and_create_alerts(
            &st.db,
            &st.http,
            &st.cfg,
            &parcel,
            &resolved.reading,
        )
        .await;
        st.metrics.add_alerts(triggered.len() as u64);
        alerts_triggered_count += triggered.len();
        for alert in &triggered {
            st.events
                .publish("alert", json!({"type": "alert", "alert": alert}));
        }

        if item.buffered_offline {
            buffered_replays_count += 1;
        }
        accepted_count += 1;
        results.push(edge::EdgeBatchItemOutcome {
            index: idx,
            event_id: resolved.event_id,
            status: "accepted",
            device_id: Some(resolved.node_upsert.device_id),
            parcel_id: Some(resolved.reading.parcel_id),
            format: Some(resolved.format),
            reading_id: Some(saved.id),
            alerts_triggered: triggered.len(),
            buffered_offline: item.buffered_offline,
            error: None,
        });
    }

    if accepted_count > 0 {
        st.metrics.inc_edge_batches();
        st.events.publish(
            "edge_batch_ingested",
            json!({
                "type": "edge_batch_ingested",
                "gateway_id": default_gw,
                "accepted_count": accepted_count,
                "buffered_replays_count": buffered_replays_count,
                "alerts_triggered_count": alerts_triggered_count
            }),
        );
    }

    if let BatchAuth::Jwt(ref claims) = batch_auth {
        record_audit(
            &st,
            &headers,
            &claims.sub,
            &claims.role,
            "POST",
            "/api/v1/iot/edge/batch",
            "edge_batch.ingest",
            "edge_gateway",
            &default_gw,
            if accepted_count > 0 {
                StatusCode::CREATED
            } else {
                StatusCode::BAD_REQUEST
            },
            &format!(
                "Lote Edge gateway '{default_gw}': {accepted_count} aceitos, {rejected_count} rejeitados ({buffered_replays_count} replays offline, {alerts_triggered_count} alertas)"
            ),
            json!({
                "gateway_id": default_gw,
                "bridge_version": req.bridge_version,
                "accepted_count": accepted_count,
                "rejected_count": rejected_count,
                "buffered_replays_count": buffered_replays_count
            }),
        );
    }

    let status_code = if accepted_count > 0 {
        StatusCode::CREATED
    } else if saw_forbidden {
        StatusCode::FORBIDDEN
    } else {
        StatusCode::BAD_REQUEST
    };

    (
        status_code,
        Json(json!({
            "gateway_id": default_gw,
            "bridge_version": req.bridge_version,
            "total_items": req.items.len(),
            "accepted_count": accepted_count,
            "rejected_count": rejected_count,
            "buffered_replays_count": buffered_replays_count,
            "alerts_triggered_count": alerts_triggered_count,
            "auth": auth_info,
            "results": results
        })),
    )
        .into_response()
}

#[derive(Deserialize)]
struct EdgeProvisionQuery {
    parcel_id: Option<String>,
    device_id: Option<String>,
    gateway_id: Option<String>,
    server_url: Option<String>,
}

async fn edge_provision(
    State(st): State<AppState>,
    Query(q): Query<EdgeProvisionQuery>,
) -> Result<Json<Value>, ApiErr> {
    let pid = q
        .parcel_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("p1");
    let parcel = st
        .db
        .get_parcel(pid)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?
        .ok_or_else(|| err_resp(StatusCode::NOT_FOUND, format!("Parcela '{pid}' não encontrada.")))?;
    let dev = q.device_id.as_deref().unwrap_or("");
    let gw = q.gateway_id.as_deref().unwrap_or("gw-fazenda-vacaria-01");
    let srv = q.server_url.as_deref().unwrap_or("http://127.0.0.1:8080");
    Ok(Json(edge::build_provision_bundle(&parcel, dev, gw, srv)))
}

// --- Sprint 4 (v5.3.0): Multi-Propriedade CRUD ---

async fn list_properties(State(st): State<AppState>) -> Result<Json<Value>, ApiErr> {
    let props = st
        .db
        .list_properties()
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(serde_json::to_value(props).unwrap_or_else(|_| json!([]))))
}

async fn get_property(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiErr> {
    let prop = st
        .db
        .get_property(&id)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?
        .ok_or_else(|| err_resp(StatusCode::NOT_FOUND, format!("Propriedade '{id}' não encontrada.")))?;
    let parcels = st
        .db
        .list_parcels_by_property(Some(&id))
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(json!({
        "property": prop,
        "parcels": parcels
    })))
}

async fn create_property(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<PropertyCreateIn>,
) -> Result<(StatusCode, Json<Value>), ApiErr> {
    let claims = extract_jwt(&headers, &st.cfg)?;
    if claims.role != "admin" && claims.role != "agronomo" {
        return Err(err_resp(
            StatusCode::FORBIDDEN,
            "Somente perfis 'admin' ou 'agronomo' podem cadastrar propriedades.",
        ));
    }
    let norm = governance::validate_property_create(&input)
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;
    let created = st
        .db
        .create_property(&norm)
        .map_err(|e| err_resp(StatusCode::CONFLICT, e))?;
    let val = serde_json::to_value(&created).unwrap_or_else(|_| json!({}));
    st.events
        .publish("property_created", json!({"type": "property_created", "property": val}));
    record_audit(
        &st,
        &headers,
        &claims.sub,
        &claims.role,
        "POST",
        "/api/v1/properties",
        "property.create",
        "property",
        &created.id,
        StatusCode::CREATED,
        &format!(
            "Propriedade {} ({} - {}/{}) criada ({:.2} ha)",
            created.code, created.name, created.municipality, created.state_code, created.total_area_ha
        ),
        json!({"code": created.code, "municipality": created.municipality, "state_code": created.state_code}),
    );
    Ok((StatusCode::CREATED, Json(val)))
}

async fn update_property(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(input): Json<PropertyUpdateIn>,
) -> Result<Json<Value>, ApiErr> {
    let claims = extract_jwt(&headers, &st.cfg)?;
    if claims.role != "admin" && claims.role != "agronomo" {
        return Err(err_resp(
            StatusCode::FORBIDDEN,
            "Somente perfis 'admin' ou 'agronomo' podem atualizar propriedades.",
        ));
    }
    let upd = governance::validate_property_update(&input)
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;
    let updated = st
        .db
        .update_property(&id, &upd)
        .map_err(|e| err_resp(StatusCode::CONFLICT, e))?
        .ok_or_else(|| err_resp(StatusCode::NOT_FOUND, format!("Propriedade '{id}' não encontrada.")))?;
    let val = serde_json::to_value(&updated).unwrap_or_else(|_| json!({}));
    st.events
        .publish("property_updated", json!({"type": "property_updated", "property": val}));
    record_audit(
        &st,
        &headers,
        &claims.sub,
        &claims.role,
        "PUT",
        &format!("/api/v1/properties/{id}"),
        "property.update",
        "property",
        &id,
        StatusCode::OK,
        &format!("Propriedade '{}' ({}) atualizada", updated.name, updated.code),
        json!({"code": updated.code, "total_area_ha": updated.total_area_ha}),
    );
    Ok(Json(val))
}

async fn delete_property(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiErr> {
    let claims = extract_jwt(&headers, &st.cfg)?;
    if claims.role != "admin" {
        return Err(err_resp(
            StatusCode::FORBIDDEN,
            "Somente o perfil 'admin' pode remover propriedades.",
        ));
    }
    match st
        .db
        .delete_property(&id)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?
    {
        DeletePropertyOutcome::NotFound => Err(err_resp(
            StatusCode::NOT_FOUND,
            format!("Propriedade '{id}' não encontrada."),
        )),
        DeletePropertyOutcome::HasLinkedParcels(n) => Err(err_resp(
            StatusCode::CONFLICT,
            format!("Não e possível remover a propriedade '{id}': existem {n} parcela(s) vinculada(s). Remova ou reatribua as parcelas primeiro."),
        )),
        DeletePropertyOutcome::Deleted => {
            st.events
                .publish("property_deleted", json!({"type": "property_deleted", "id": id}));
            record_audit(
                &st,
                &headers,
                &claims.sub,
                &claims.role,
                "DELETE",
                &format!("/api/v1/properties/{id}"),
                "property.delete",
                "property",
                &id,
                StatusCode::OK,
                &format!("Propriedade '{id}' removida por {}", claims.sub),
                json!({"property_id": id}),
            );
            Ok(Json(json!({"deleted": true, "id": id})))
        }
    }
}

// --- Sprint 4 (v5.3.0): Gestao de Chaves IoT por Estacao (SHA-256) ---

#[derive(Deserialize)]
struct ApiKeysQuery {
    property_id: Option<String>,
    #[serde(default = "def_true")]
    include_revoked: bool,
}

async fn admin_list_api_keys(
    State(st): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<ApiKeysQuery>,
) -> Result<Json<Value>, ApiErr> {
    let claims = extract_jwt(&headers, &st.cfg)?;
    if claims.role != "admin" && claims.role != "agronomo" {
        return Err(err_resp(
            StatusCode::FORBIDDEN,
            "Somente perfis 'admin' ou 'agronomo' podem listar chaves IoT.",
        ));
    }
    let prop_filter = q
        .property_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let keys = st
        .db
        .list_api_keys(prop_filter, q.include_revoked)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(serde_json::to_value(keys).unwrap_or_else(|_| json!([]))))
}

async fn admin_create_api_key(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<IoTApiKeyCreateIn>,
) -> Result<(StatusCode, Json<Value>), ApiErr> {
    let claims = extract_jwt(&headers, &st.cfg)?;
    if claims.role != "admin" {
        return Err(err_resp(
            StatusCode::FORBIDDEN,
            "Somente o perfil 'admin' pode gerar chaves IoT de estação.",
        ));
    }
    governance::validate_api_key_create(&input).map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;

    if st
        .db
        .get_property(input.property_id.trim())
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?
        .is_none()
    {
        return Err(err_resp(
            StatusCode::NOT_FOUND,
            format!("Propriedade '{}' não encontrada.", input.property_id),
        ));
    }
    if let Some(ref pid) = input.parcel_id {
        let trimmed = pid.trim();
        if !trimmed.is_empty()
            && st
                .db
                .get_parcel(trimmed)
                .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?
                .is_none()
        {
            return Err(err_resp(
                StatusCode::NOT_FOUND,
                format!("Parcela '{trimmed}' não encontrada."),
            ));
        }
    }

    let (raw_key, key_prefix, key_hash) =
        governance::generate_station_api_key(input.station_id.trim(), &st.cfg.jwt_secret);
    let expires_at = input
        .expires_in_days
        .map(|d| (Utc::now() + ChronoDuration::days(d)).to_rfc3339());

    let saved = st
        .db
        .create_api_key(
            &input.name,
            &input.station_id,
            &input.property_id,
            input.parcel_id.as_deref(),
            &key_prefix,
            &key_hash,
            &input.scopes,
            &claims.sub,
            expires_at.as_deref(),
        )
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    st.events
        .publish("api_key_created", json!({"type": "api_key_created", "key": saved}));
    record_audit(
        &st,
        &headers,
        &claims.sub,
        &claims.role,
        "POST",
        "/api/v1/admin/api-keys",
        "api_key.create",
        "api_key",
        &saved.id.to_string(),
        StatusCode::CREATED,
        &format!(
            "Chave IoT SHA-256 gerada para estação '{}' (prefixo {}, propriedade {})",
            saved.station_id, saved.key_prefix, saved.property_id
        ),
        json!({
            "station_id": saved.station_id,
            "property_id": saved.property_id,
            "parcel_id": saved.parcel_id,
            "key_prefix": saved.key_prefix
        }),
    );

    let out = IoTApiKeyCreatedOut {
        api_key: raw_key,
        warning: "Copie esta chave agora. Apenas o hash SHA-256 foi salvo no SQLite; ela não podera ser exibida novamente.".into(),
        key: saved,
    };
    Ok((
        StatusCode::CREATED,
        Json(serde_json::to_value(out).unwrap_or_else(|_| json!({}))),
    ))
}

async fn admin_revoke_api_key(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiErr> {
    let claims = extract_jwt(&headers, &st.cfg)?;
    if claims.role != "admin" {
        return Err(err_resp(
            StatusCode::FORBIDDEN,
            "Somente o perfil 'admin' pode revogar chaves IoT.",
        ));
    }
    let revoked = st
        .db
        .revoke_api_key(id, &claims.sub)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?
        .ok_or_else(|| err_resp(StatusCode::NOT_FOUND, format!("Chave IoT #{id} não encontrada.")))?;
    st.events
        .publish("api_key_revoked", json!({"type": "api_key_revoked", "key": revoked}));
    record_audit(
        &st,
        &headers,
        &claims.sub,
        &claims.role,
        "POST",
        &format!("/api/v1/admin/api-keys/{id}/revoke"),
        "api_key.revoke",
        "api_key",
        &id.to_string(),
        StatusCode::OK,
        &format!(
            "Chave IoT #{id} da estação '{}' ({}) revogada",
            revoked.station_id, revoked.key_prefix
        ),
        json!({"station_id": revoked.station_id, "key_prefix": revoked.key_prefix}),
    );
    Ok(Json(json!({"revoked": true, "key": revoked})))
}

// --- Sprint 4 (v5.3.0): Trilha de Auditoria Imutavel ---

#[derive(Deserialize)]
struct AuditLogsQuery {
    actor: Option<String>,
    action: Option<String>,
    resource_type: Option<String>,
    #[serde(default = "def_50")]
    limit: usize,
}

async fn admin_list_audit_logs(
    State(st): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<AuditLogsQuery>,
) -> Result<Json<Value>, ApiErr> {
    let claims = extract_jwt(&headers, &st.cfg)?;
    if claims.role != "admin" && claims.role != "agronomo" {
        return Err(err_resp(
            StatusCode::FORBIDDEN,
            "Somente perfis 'admin' ou 'agronomo' podem consultar a trilha de auditoria.",
        ));
    }
    let actor = q.actor.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let action = q.action.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let res_type = q
        .resource_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let logs = st
        .db
        .list_audit_logs(actor, action, res_type, q.limit.clamp(1, 500))
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let (chain_valid, broken_entry_id, total_entries) = st
        .db
        .verify_all_audit_chain()
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    Ok(Json(json!({
        "total_entries": total_entries,
        "returned_count": logs.len(),
        "chain_valid": chain_valid,
        "broken_entry_id": broken_entry_id,
        "logs": logs
    })))
}

async fn admin_create_backup(State(st): State<AppState>, headers: HeaderMap) -> Result<(StatusCode, Json<Value>), ApiErr> {
    let claims = extract_jwt(&headers, &st.cfg)?;
    if claims.role != "admin" {
        return Err(err_resp(StatusCode::FORBIDDEN, "Somente o perfil 'admin' pode gerar backups."));
    }
    let info = backup::create_snapshot(&st.db, &st.cfg.db_path)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    record_audit(
        &st,
        &headers,
        &claims.sub,
        &claims.role,
        "POST",
        "/api/v1/admin/backup",
        "backup.create",
        "backup",
        &info.filename,
        StatusCode::CREATED,
        &format!("Snapshot online SQLite criado: {} ({} bytes)", info.filename, info.size_bytes),
        json!({"filename": info.filename, "size_bytes": info.size_bytes}),
    );
    Ok((StatusCode::CREATED, Json(serde_json::to_value(info).unwrap_or_else(|_| json!({})))))
}

async fn admin_list_backups(State(st): State<AppState>, headers: HeaderMap) -> Result<Json<Value>, ApiErr> {
    let claims = extract_jwt(&headers, &st.cfg)?;
    if claims.role != "admin" {
        return Err(err_resp(StatusCode::FORBIDDEN, "Somente o perfil 'admin' pode listar backups."));
    }
    let list = backup::list_snapshots(&st.cfg.db_path)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(serde_json::to_value(list).unwrap_or_else(|_| json!([]))))
}

// --- Sprint 5 (v5.4.0): Repositorio Dual-Backend (SQLite / PostGIS) & Exportacao de Estado JSON ---

async fn admin_storage_status(
    State(st): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiErr> {
    let claims = extract_jwt(&headers, &st.cfg)?;
    if claims.role != "admin" && claims.role != "agronomo" {
        return Err(err_resp(
            StatusCode::FORBIDDEN,
            "Somente perfis 'admin' ou 'agronomo' podem consultar o status da camada de storage.",
        ));
    }
    let status = st
        .storage
        .status()
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(serde_json::to_value(status).unwrap_or_else(|_| json!({}))))
}

async fn admin_storage_postgis_check(
    State(st): State<AppState>,
    headers: HeaderMap,
    payload: Option<Json<PostgisCheckRequest>>,
) -> Result<Json<Value>, ApiErr> {
    let claims = extract_jwt(&headers, &st.cfg)?;
    if claims.role != "admin" && claims.role != "agronomo" {
        return Err(err_resp(
            StatusCode::FORBIDDEN,
            "Somente perfis 'admin' ou 'agronomo' podem verificar conectividade PostGIS.",
        ));
    }
    let req = payload.map(|Json(p)| p).unwrap_or_default();
    let result = st
        .storage
        .check_postgis(req.database_url.as_deref(), req.timeout_ms)
        .await
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;

    record_audit(
        &st,
        &headers,
        &claims.sub,
        &claims.role,
        "POST",
        "/api/v1/admin/storage/postgis/check",
        "storage.postgis_check",
        "storage",
        result.sanitized_dsn.as_deref().unwrap_or("unconfigured"),
        StatusCode::OK,
        &format!(
            "Verificacao PostGIS executada (reachable={}, latency={} ms)",
            result.reachable, result.latency_ms
        ),
        json!({
            "reachable": result.reachable,
            "postgis_available": result.postgis_available,
            "error_kind": result.error_kind
        }),
    );

    Ok(Json(serde_json::to_value(result).unwrap_or_else(|_| json!({}))))
}

async fn admin_storage_postgis_migrate(
    State(st): State<AppState>,
    headers: HeaderMap,
    payload: Option<Json<PostgisMigrateRequest>>,
) -> Result<Json<Value>, ApiErr> {
    let claims = extract_jwt(&headers, &st.cfg)?;
    if claims.role != "admin" {
        return Err(err_resp(
            StatusCode::FORBIDDEN,
            "Somente o perfil 'admin' pode executar ou simular migracoes PostGIS.",
        ));
    }
    let req = payload.map(|Json(p)| p).unwrap_or_default();
    let outcome = st
        .storage
        .run_postgis_migrations(
            req.database_url.as_deref(),
            req.dry_run,
            req.force,
            req.timeout_ms,
        )
        .await;

    match outcome {
        Ok(res) => {
            record_audit(
                &st,
                &headers,
                &claims.sub,
                &claims.role,
                "POST",
                "/api/v1/admin/storage/postgis/migrate",
                if res.dry_run {
                    "storage.postgis_migrate_dry_run"
                } else {
                    "storage.postgis_migrate"
                },
                "storage",
                &res.plan.version,
                StatusCode::OK,
                &res.detail,
                json!({
                    "dry_run": res.dry_run,
                    "applied": res.applied,
                    "already_applied": res.already_applied,
                    "statements_count": res.plan.statements_count,
                    "checksum_sha256": res.plan.checksum_sha256
                }),
            );
            Ok(Json(serde_json::to_value(res).unwrap_or_else(|_| json!({}))))
        }
        Err(MigrationError::BadRequest(msg)) => Err(err_resp(StatusCode::BAD_REQUEST, msg)),
        Err(MigrationError::UpstreamUnavailable(msg)) => {
            Err(err_resp(StatusCode::BAD_GATEWAY, msg))
        }
        Err(MigrationError::ExecutionFailed(msg)) => {
            Err(err_resp(StatusCode::INTERNAL_SERVER_ERROR, msg))
        }
    }
}

#[derive(Deserialize)]
struct ExportStateQuery {
    property_id: Option<String>,
    #[serde(default)]
    include_season_series: bool,
    #[serde(default)]
    download: bool,
}

async fn admin_export_state(
    State(st): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<ExportStateQuery>,
) -> Result<Response, ApiErr> {
    let claims = extract_jwt(&headers, &st.cfg)?;
    if claims.role != "admin" {
        return Err(err_resp(
            StatusCode::FORBIDDEN,
            "Somente o perfil 'admin' pode exportar o snapshot completo de estado JSON.",
        ));
    }

    let opts = ExportStateOptions {
        property_id: q.property_id.clone(),
        include_season_series: q.include_season_series,
    };
    let snapshot = st.storage.export_full_state(&opts).map_err(|e| {
        if let Some(msg) = e.strip_prefix("NOT_FOUND:") {
            err_resp(StatusCode::NOT_FOUND, msg)
        } else {
            err_resp(StatusCode::INTERNAL_SERVER_ERROR, e)
        }
    })?;

    st.metrics.inc_state_exports();
    record_audit(
        &st,
        &headers,
        &claims.sub,
        &claims.role,
        "GET",
        "/api/v1/admin/export-state",
        "storage.export_state",
        "storage",
        snapshot.scope_property_id.as_deref().unwrap_or("all"),
        StatusCode::OK,
        &format!(
            "Snapshot JSON completo exportado ({} registros, SHA-256 {}...)",
            snapshot.counts.total_records,
            &snapshot.integrity.snapshot_sha256[..12]
        ),
        json!({
            "total_records": snapshot.counts.total_records,
            "snapshot_sha256": snapshot.integrity.snapshot_sha256,
            "scope_property_id": snapshot.scope_property_id,
            "include_season_series": snapshot.include_season_series
        }),
    );

    let sha_header = snapshot.integrity.snapshot_sha256.clone();
    let body = serde_json::to_string_pretty(&snapshot)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let mut resp = (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        body,
    )
        .into_response();

    if let Ok(v) = HeaderValue::from_str(&sha_header) {
        resp.headers_mut()
            .insert(header::HeaderName::from_static("x-snapshot-sha256"), v);
    }
    if q.download {
        let stamp = Utc::now().format("%Y%m%d_%H%M%S");
        let disp = format!("attachment; filename=\"vitifield_state_{stamp}.json\"");
        if let Ok(v) = HeaderValue::from_str(&disp) {
            resp.headers_mut().insert(header::CONTENT_DISPOSITION, v);
        }
    }
    Ok(resp)
}

// --- Sprint 6 (v5.5.0): Calculadora Agronomica de Calda & Janelas Climaticas sem Deriva ---

async fn spray_windows(
    State(st): State<AppState>,
    Query(q): Query<spray::SprayWindowQuery>,
) -> Result<Json<Value>, ApiErr> {
    let parcel = if let Some(ref pid) = q.parcel_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let p = st
            .db
            .get_parcel(pid)
            .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?
            .ok_or_else(|| err_resp(StatusCode::NOT_FOUND, format!("Parcela '{pid}' não encontrada.")))?;
        Some(p)
    } else {
        None
    };

    let report = spray::fetch_spray_windows(&st.http, &st.cfg, parcel.as_ref(), &q)
        .await
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;
    st.metrics.inc_spray_windows();
    Ok(Json(serde_json::to_value(report).unwrap_or_else(|_| json!({}))))
}

async fn spray_plan(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<spray::SprayPlanRequest>,
) -> Result<Response, ApiErr> {
    let claims_opt = if req.save_plan {
        Some(extract_jwt(&headers, &st.cfg)?)
    } else {
        None
    };

    let parcel = if let Some(ref pid) = req.parcel_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let p = st
            .db
            .get_parcel(pid)
            .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?
            .ok_or_else(|| err_resp(StatusCode::NOT_FOUND, format!("Parcela '{pid}' não encontrada.")))?;
        Some(p)
    } else if req.custom_area_ha.is_none() {
        st.db
            .get_parcel("p1")
            .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?
    } else {
        None
    };

    let mut plan = spray::compute_spray_plan(&st.http, &st.cfg, parcel.as_ref(), &req)
        .await
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;
    st.metrics.inc_spray_plan();
    if req.include_weather_windows {
        st.metrics.inc_spray_windows();
    }

    if let Some(claims) = claims_opt {
        let saved = st
            .db
            .insert_spray_plan(&plan, &claims.sub, &req.notes)
            .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
        plan.saved_plan_id = Some(saved.id);

        st.events.publish(
            "spray_plan_created",
            json!({
                "type": "spray_plan_created",
                "id": saved.id,
                "parcel_id": saved.parcel_id,
                "gross_mix_volume_l": saved.gross_mix_volume_l,
                "total_tanks_count": saved.total_tanks_count,
                "operational_verdict": saved.operational_verdict
            }),
        );

        record_audit(
            &st,
            &headers,
            &claims.sub,
            &claims.role,
            "POST",
            "/api/v1/spray/plan",
            "spray_plan.create",
            "spray_plan",
            &saved.id.to_string(),
            StatusCode::CREATED,
            &format!(
                "Plano de calda #{} salvo ({}, {:.1} L em {} tanques, veredito {})",
                saved.id,
                saved.parcel_id,
                saved.gross_mix_volume_l,
                saved.total_tanks_count,
                saved.operational_verdict
            ),
            json!({
                "parcel_id": saved.parcel_id,
                "volume_mode": saved.volume_mode,
                "gross_mix_volume_l": saved.gross_mix_volume_l,
                "total_tanks_count": saved.total_tanks_count,
                "operational_verdict": saved.operational_verdict
            }),
        );

        return Ok((StatusCode::CREATED, Json(serde_json::to_value(plan).unwrap_or_else(|_| json!({})))).into_response());
    }

    Ok((StatusCode::OK, Json(serde_json::to_value(plan).unwrap_or_else(|_| json!({})))).into_response())
}

#[derive(Deserialize)]
struct ListSprayPlansQuery {
    parcel_id: Option<String>,
    limit: Option<usize>,
}

async fn list_spray_plans(
    State(st): State<AppState>,
    Query(q): Query<ListSprayPlansQuery>,
) -> Result<Json<Value>, ApiErr> {
    let limit = q.limit.unwrap_or(20).clamp(1, 200);
    let items = st
        .db
        .list_spray_plans(q.parcel_id.as_deref(), limit)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(json!({
        "count": items.len(),
        "plans": items
    })))
}

async fn admin_security_audit(
    State(st): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiErr> {
    let claims = extract_jwt(&headers, &st.cfg)?;
    if claims.role != "admin" {
        return Err(err_resp(
            StatusCode::FORBIDDEN,
            "Apenas perfil 'admin' pode executar a auditoria de seguranca e prontidao de produção.",
        ));
    }
    st.metrics.inc_security_audits();
    let report = security::run_security_audit(
        &st.db,
        &st.storage,
        &st.cfg,
        st.auth_limiter.stats(),
        st.iot_limiter.stats(),
    )
    .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(serde_json::to_value(report).unwrap_or_else(|_| json!({}))))
}

async fn ai_providers(State(st): State<AppState>) -> Json<Value> {
    Json(crate::services::copilot::detect_ai_providers(&st.http, &st.cfg).await)
}

async fn copilot_chat(
    State(st): State<AppState>,
    Json(req): Json<crate::models::CopilotChatRequest>,
) -> Result<Json<Value>, ApiErr> {
    st.metrics.inc_copilot();
    let resp = crate::services::copilot::run_copilot_chat(&st.db, &st.http, &st.cfg, &req)
        .await
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;
    st.metrics.add_copilot_react_steps(resp.react_steps.len() as u64);
    st.metrics
        .add_ai("vitifield_copilot_rag_citations_total", resp.citations.len() as u64);
    Ok(Json(serde_json::to_value(resp).unwrap_or_else(|_| json!({}))))
}

async fn copilot_stream(
    State(st): State<AppState>,
    Json(req): Json<crate::models::CopilotChatRequest>,
) -> Result<Sse<impl tokio_stream::Stream<Item = Result<Event, Infallible>>>, ApiErr> {
    if req.message.trim().is_empty() {
        return Err(err_resp(
            StatusCode::BAD_REQUEST,
            "Escreva uma pergunta agronomica para o Copiloto IA.",
        ));
    }
    st.metrics.inc_copilot();
    st.metrics.inc_copilot_stream();

    let (tx, rx) = tokio::sync::mpsc::channel(64);
    let db = st.db.clone();
    let http = st.http.clone();
    let cfg = st.cfg.clone();
    let metrics = st.metrics.clone();

    tokio::spawn(async move {
        let steps =
            crate::services::copilot::run_copilot_stream_task(db, http, cfg, req, tx).await;
        if steps > 0 {
            metrics.add_copilot_react_steps(steps as u64);
        }
    });

    let stream = ReceiverStream::new(rx).map(|ev| {
        Ok::<Event, Infallible>(Event::default().event(ev.event).data(ev.data.to_string()))
    });

    Ok(Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("keepalive"),
    ))
}

#[derive(Deserialize)]
struct CopilotHistoryQuery {
    #[serde(default = "def_copilot_session")]
    session_id: String,
    #[serde(default = "def_40")]
    limit: usize,
}
fn def_copilot_session() -> String {
    "webgis-main".into()
}
fn def_40() -> usize {
    40
}

async fn copilot_history(
    State(st): State<AppState>,
    Query(q): Query<CopilotHistoryQuery>,
) -> Result<Json<Value>, ApiErr> {
    let msgs = st
        .db
        .list_copilot_messages(&q.session_id, q.limit.clamp(1, 200))
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(serde_json::to_value(msgs).unwrap_or_else(|_| json!([]))))
}

async fn copilot_clear_history(
    State(st): State<AppState>,
    Query(q): Query<CopilotHistoryQuery>,
) -> Result<Json<Value>, ApiErr> {
    let deleted = st
        .db
        .clear_copilot_messages(&q.session_id)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(json!({
        "cleared": true,
        "session_id": q.session_id,
        "deleted_rows": deleted
    })))
}

// --- Sprint AI-5 (v6.5.0): Motor de Machine Learning Preditivo de Produtividade (Rust Puro) ---

pub(crate) fn train_and_cache_yield_model(
    st: &AppState,
    cfg: &ml_yield::YieldTrainingConfig,
) -> Result<ml_yield::TrainedYieldModel, ApiErr> {
    cfg.validate()
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;
    let records = st
        .db
        .list_harvest_history(None, None, 2000)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let parcels = st
        .db
        .list_parcels()
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let model = ml_yield::train_yield_model(&records, &parcels, cfg)
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;
    if let Ok(mut guard) = st.ml_yield_model.write() {
        *guard = Some(model.clone());
    }
    st.metrics.inc_ml_yield_train();
    Ok(model)
}

pub(crate) fn ensure_trained_yield_model(st: &AppState) -> Result<ml_yield::TrainedYieldModel, ApiErr> {
    if let Ok(guard) = st.ml_yield_model.read() {
        if let Some(ref model) = *guard {
            return Ok(model.clone());
        }
    }
    train_and_cache_yield_model(st, &ml_yield::YieldTrainingConfig::default())
}

#[derive(Deserialize)]
struct MlHistoryQuery {
    parcel_id: Option<String>,
    crop_type: Option<String>,
    #[serde(default = "def_ml_history_limit")]
    limit: usize,
}
fn def_ml_history_limit() -> usize {
    200
}

async fn ml_yield_history(
    State(st): State<AppState>,
    Query(q): Query<MlHistoryQuery>,
) -> Result<Json<Value>, ApiErr> {
    if q.limit == 0 || q.limit > 2000 {
        return Err(err_resp(
            StatusCode::BAD_REQUEST,
            "Parametro limit deve estar entre 1 e 2000.",
        ));
    }
    let parcel_filter = q
        .parcel_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    if let Some(ref pid) = parcel_filter {
        if st
            .db
            .get_parcel(pid)
            .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?
            .is_none()
        {
            return Err(err_resp(
                StatusCode::NOT_FOUND,
                format!("Parcela '{pid}' não encontrada."),
            ));
        }
    }
    let crop_filter = match q.crop_type.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => Some(
            ml_yield::normalize_crop_type(raw)
                .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?,
        ),
        None => None,
    };

    let records = st
        .db
        .list_harvest_history(parcel_filter.as_deref(), crop_filter.as_deref(), q.limit)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let total_all = st
        .db
        .count_harvest_history()
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let uva_vals: Vec<f64> = records
        .iter()
        .filter(|r| r.crop_type == "uva")
        .map(|r| r.actual_yield_t_ha)
        .collect();
    let maca_vals: Vec<f64> = records
        .iter()
        .filter(|r| r.crop_type == "maca")
        .map(|r| r.actual_yield_t_ha)
        .collect();
    let mean_of = |vals: &[f64]| -> f64 {
        if vals.is_empty() {
            0.0
        } else {
            ml_yield::round2(vals.iter().sum::<f64>() / vals.len() as f64)
        }
    };

    Ok(Json(json!({
        "count": records.len(),
        "total_in_database": total_all,
        "parcel_filter": parcel_filter,
        "crop_filter": crop_filter,
        "summary": {
            "uva_records": uva_vals.len(),
            "uva_mean_yield_t_ha": mean_of(&uva_vals),
            "maca_records": maca_vals.len(),
            "maca_mean_yield_t_ha": mean_of(&maca_vals)
        },
        "sample_csv": ml_yield::sample_harvest_csv(),
        "records": records
    })))
}

#[derive(Deserialize)]
struct MlCsvImportQuery {
    #[serde(default)]
    replace_existing: bool,
}

#[derive(Deserialize)]
struct MlCsvImportJsonBody {
    csv_text: String,
    #[serde(default)]
    replace_existing: Option<bool>,
}

async fn ml_import_history_csv(
    State(st): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<MlCsvImportQuery>,
    body: Bytes,
) -> Result<(StatusCode, Json<Value>), ApiErr> {
    let claims = extract_jwt(&headers, &st.cfg)?;
    if claims.role != "admin" && claims.role != "agronomo" {
        return Err(err_resp(
            StatusCode::FORBIDDEN,
            "Importacao de CSV de safras reais exige perfil 'admin' ou 'agronomo'.",
        ));
    }

    let raw_str = String::from_utf8_lossy(&body).to_string();
    let trimmed = raw_str.trim();
    if trimmed.is_empty() {
        return Err(err_resp(
            StatusCode::BAD_REQUEST,
            "Corpo CSV vazio. Envie text/csv ou JSON {\"csv_text\": \"...\"}.",
        ));
    }

    let (csv_text, replace_existing) = if trimmed.starts_with('{') {
        let parsed: MlCsvImportJsonBody = serde_json::from_str(trimmed).map_err(|e| {
            err_resp(
                StatusCode::BAD_REQUEST,
                format!("JSON inválido para importacao de CSV: {e}"),
            )
        })?;
        (
            parsed.csv_text,
            parsed.replace_existing.unwrap_or(q.replace_existing),
        )
    } else {
        (raw_str, q.replace_existing)
    };

    let parcels = st
        .db
        .list_parcels()
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let outcome = ml_yield::parse_harvest_history_csv(&csv_text, &parcels)
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;

    if replace_existing && outcome.valid_records.len() < 5 {
        return Err(err_resp(
            StatusCode::BAD_REQUEST,
            format!(
                "replace_existing=true exige pelo menos 5 registros validos no CSV para manter validacao cruzada 5-fold (recebidos: {}).",
                outcome.valid_records.len()
            ),
        ));
    }

    let imported_count = st
        .db
        .insert_harvest_records(&outcome.valid_records, replace_existing)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let total_history_records = st
        .db
        .count_harvest_history()
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    st.metrics.inc_ml_csv_import();

    let model = train_and_cache_yield_model(&st, &ml_yield::YieldTrainingConfig::default())?;
    let report = ml_yield::CsvImportReport {
        imported_count,
        rejected_count: outcome.rejected_rows.len(),
        replace_existing,
        delimiter_detected: outcome.delimiter.to_string(),
        total_history_records,
        rejected_rows: outcome.rejected_rows,
        retrained_model: model.to_report(),
    };

    st.events.publish(
        "ml_yield_retrained",
        json!({
            "type": "ml_yield_retrained",
            "trigger": "csv_import",
            "imported_count": imported_count,
            "total_history_records": total_history_records,
            "cv_r2": model.cv_metrics.r2,
            "cv_rmse_t_ha": model.cv_metrics.rmse_t_ha
        }),
    );

    record_audit(
        &st,
        &headers,
        &claims.sub,
        &claims.role,
        "POST",
        "/api/v1/ml/import-history-csv",
        "ml.import_harvest_csv",
        "harvest_history",
        &model.model_id,
        StatusCode::CREATED,
        &format!(
            "Importados {} registros de safra (replace={}) e modelo Ridge+GBDS re-treinado (CV R2={:.4}, RMSE={:.2} t/ha)",
            imported_count, replace_existing, model.cv_metrics.r2, model.cv_metrics.rmse_t_ha
        ),
        json!({
            "imported_count": imported_count,
            "rejected_count": report.rejected_count,
            "total_history_records": total_history_records,
            "cv_r2": model.cv_metrics.r2,
            "cv_rmse_t_ha": model.cv_metrics.rmse_t_ha
        }),
    );

    Ok((
        StatusCode::CREATED,
        Json(serde_json::to_value(report).unwrap_or_else(|_| json!({}))),
    ))
}

async fn ml_yield_train(State(st): State<AppState>, body: Bytes) -> Result<Json<Value>, ApiErr> {
    let trimmed = String::from_utf8_lossy(&body).trim().to_string();
    let cfg: ml_yield::YieldTrainingConfig = if trimmed.is_empty() || trimmed == "{}" {
        ml_yield::YieldTrainingConfig::default()
    } else {
        serde_json::from_str(&trimmed).map_err(|e| {
            err_resp(
                StatusCode::BAD_REQUEST,
                format!("JSON de configuração ML inválido: {e}"),
            )
        })?
    };

    let model = train_and_cache_yield_model(&st, &cfg)?;
    let report = model.to_report();

    st.events.publish(
        "ml_yield_retrained",
        json!({
            "type": "ml_yield_retrained",
            "trigger": "manual_train",
            "model_id": report.model_id,
            "sample_count": report.sample_count,
            "cv_r2": report.cv_metrics.r2,
            "cv_rmse_t_ha": report.cv_metrics.rmse_t_ha
        }),
    );

    Ok(Json(serde_json::to_value(report).unwrap_or_else(|_| json!({}))))
}

#[derive(Deserialize)]
struct MlPredictQuery {
    parcel_id: Option<String>,
}

fn build_parcel_prediction_live(
    st: &AppState,
    model: &ml_yield::TrainedYieldModel,
    parcel: &crate::models::Parcel,
    overrides: Option<&ml_yield::YieldPredictRequest>,
) -> Result<ml_yield::YieldPredictionOut, ApiErr> {
    let latest_vision_clusters = st
        .db
        .list_vision_logs_filtered(Some(&parcel.id), 1)
        .ok()
        .and_then(|v| v.into_iter().next())
        .map(|l| l.clusters_per_plant)
        .filter(|&c| c > 0.5);
    let latest_soil = st
        .db
        .list_iot(50)
        .ok()
        .and_then(|v| v.into_iter().find(|r| r.parcel_id == parcel.id))
        .map(|r| r.soil_moisture_pct);
    let latest_hist = st
        .db
        .list_harvest_history(Some(&parcel.id), None, 1)
        .ok()
        .and_then(|v| v.into_iter().next());

    let feat_input = ml_yield::build_live_feature_input_for_parcel(
        parcel,
        latest_vision_clusters,
        latest_soil,
        latest_hist.as_ref(),
        overrides,
    )
    .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;

    model
        .predict(&feat_input, Some(parcel))
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))
}

async fn ml_yield_predict_get(
    State(st): State<AppState>,
    Query(q): Query<MlPredictQuery>,
) -> Result<Json<Value>, ApiErr> {
    let model = ensure_trained_yield_model(&st)?;
    let pid_opt = q
        .parcel_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if let Some(pid) = pid_opt {
        let parcel = st
            .db
            .get_parcel(pid)
            .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?
            .ok_or_else(|| {
                err_resp(
                    StatusCode::NOT_FOUND,
                    format!("Parcela '{pid}' não encontrada."),
                )
            })?;
        let pred = build_parcel_prediction_live(&st, &model, &parcel, None)?;
        st.metrics.inc_ml_yield_predict();
        return Ok(Json(json!({
            "mode": "single_parcel",
            "model": model.to_report(),
            "prediction": pred
        })));
    }

    let parcels = st
        .db
        .list_parcels()
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let mut predictions = Vec::with_capacity(parcels.len());
    let mut total_tons_est = 0.0_f64;
    let mut total_tons_low = 0.0_f64;
    let mut total_tons_high = 0.0_f64;
    let mut total_area = 0.0_f64;

    for p in &parcels {
        let pred = build_parcel_prediction_live(&st, &model, p, None)?;
        total_tons_est += pred.predicted_total_tons.unwrap_or(0.0);
        total_tons_low += pred.ci90_total_tons_low.unwrap_or(0.0);
        total_tons_high += pred.ci90_total_tons_high.unwrap_or(0.0);
        total_area += p.area_ha;
        predictions.push(pred);
    }
    st.metrics.inc_ml_yield_predict();

    Ok(Json(json!({
        "mode": "all_parcels",
        "count": predictions.len(),
        "farm_totals": {
            "total_area_ha": ml_yield::round2(total_area),
            "predicted_total_tons": ml_yield::round2(total_tons_est),
            "ci90_total_tons_low": ml_yield::round2(total_tons_low),
            "ci90_total_tons_high": ml_yield::round2(total_tons_high)
        },
        "model": model.to_report(),
        "predictions": predictions
    })))
}

async fn ml_yield_predict_post(
    State(st): State<AppState>,
    Json(req): Json<ml_yield::YieldPredictRequest>,
) -> Result<Json<Value>, ApiErr> {
    let model = ensure_trained_yield_model(&st)?;

    if let Some(ref pid) = req.parcel_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let parcel = st
            .db
            .get_parcel(pid)
            .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?
            .ok_or_else(|| {
                err_resp(
                    StatusCode::NOT_FOUND,
                    format!("Parcela '{pid}' não encontrada."),
                )
            })?;
        let pred = build_parcel_prediction_live(&st, &model, &parcel, Some(&req))?;
        st.metrics.inc_ml_yield_predict();
        return Ok(Json(json!({
            "mode": "parcel_with_overrides",
            "model": model.to_report(),
            "prediction": pred
        })));
    }

    // Vetor customizado sem parcela associada
    let crop_type = ml_yield::normalize_crop_type(req.crop_type.as_deref().unwrap_or("uva"))
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;
    let cultivar = req
        .cultivar
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            if crop_type == "maca" {
                "Gala".to_string()
            } else {
                "Chardonnay".to_string()
            }
        });
    let chill_req = req
        .chilling_hours_req
        .unwrap_or_else(|| ml_yield::default_chill_req_for(&crop_type, &cultivar));

    let inp = ml_yield::YieldFeatureInput {
        crop_type: crop_type.clone(),
        cultivar,
        ndvi_mean: req.ndvi_mean.unwrap_or(0.75),
        ndre_mean: req.ndre_mean.unwrap_or(0.47),
        chilling_hours: req.chilling_hours.unwrap_or(chill_req),
        chilling_hours_req: chill_req,
        gdd_accumulated: req
            .gdd_accumulated
            .unwrap_or(if crop_type == "maca" { 1380.0 } else { 1540.0 }),
        rainfall_mm: req.rainfall_mm.unwrap_or(680.0),
        disease_severity_pct: req.disease_severity_pct.unwrap_or(3.0),
        clusters_per_plant: req
            .clusters_per_plant
            .unwrap_or(if crop_type == "maca" { 122.0 } else { 18.0 }),
        soil_moisture_pct: req.soil_moisture_pct.unwrap_or(28.5),
        altitude_m: req.altitude_m.unwrap_or(975),
    };

    let pred = model
        .predict(&inp, None)
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;
    st.metrics.inc_ml_yield_predict();

    Ok(Json(json!({
        "mode": "custom_features",
        "model": model.to_report(),
        "prediction": pred
    })))
}

// --- Sprint AI-6 (v6.6.0): Classificador Probabilistico ML de Doencas & Estresse 72h ---

pub(crate) fn train_and_cache_disease_suite(
    st: &AppState,
    cfg: &ml_disease::DiseaseTrainingConfig,
) -> Result<ml_disease::TrainedDiseaseSuite, ApiErr> {
    cfg.validate()
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;
    let obs = st
        .db
        .list_disease_observations(None, None, 3000)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let suite = ml_disease::train_disease_suite(&obs, cfg)
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;
    if let Ok(mut guard) = st.ml_disease_model.write() {
        *guard = Some(suite.clone());
    }
    st.metrics.inc_ml_disease_train();
    Ok(suite)
}

pub(crate) fn ensure_trained_disease_suite(st: &AppState) -> Result<ml_disease::TrainedDiseaseSuite, ApiErr> {
    if let Ok(guard) = st.ml_disease_model.read() {
        if let Some(ref existing) = *guard {
            return Ok(existing.clone());
        }
    }
    train_and_cache_disease_suite(st, &ml_disease::DiseaseTrainingConfig::default())
}

async fn ml_disease_train(State(st): State<AppState>, body: Bytes) -> Result<Json<Value>, ApiErr> {
    let trimmed = String::from_utf8_lossy(&body).trim().to_string();
    let cfg: ml_disease::DiseaseTrainingConfig = if trimmed.is_empty() || trimmed == "{}" {
        ml_disease::DiseaseTrainingConfig::default()
    } else {
        serde_json::from_str(&trimmed).map_err(|e| {
            err_resp(
                StatusCode::BAD_REQUEST,
                format!("JSON de configuração ML de doencas inválido: {e}"),
            )
        })?
    };

    let suite = train_and_cache_disease_suite(&st, &cfg)?;
    let report = suite.to_report();

    st.events.publish(
        "ml_disease_retrained",
        json!({
            "type": "ml_disease_retrained",
            "trigger": "manual_train",
            "model_id": report.model_id,
            "sample_count": report.sample_count,
            "macro_f1": report.macro_f1,
            "macro_roc_auc": report.macro_roc_auc,
            "macro_brier_calibrated": report.macro_brier_calibrated
        }),
    );

    Ok(Json(serde_json::to_value(report).unwrap_or_else(|_| json!({}))))
}

fn build_parcel_disease_prediction_live(
    st: &AppState,
    suite: &ml_disease::TrainedDiseaseSuite,
    parcel: &crate::models::Parcel,
    recent_iot: &[crate::models::IoTReadingOut],
    overrides: Option<&ml_disease::DiseasePredictRequest>,
) -> Result<ml_disease::ParcelDiseasePredictionOut, ApiErr> {
    let latest_vis = st
        .db
        .list_vision_logs_filtered(Some(&parcel.id), 1)
        .ok()
        .and_then(|v| v.into_iter().next())
        .map(|l| l.canopy_severity_pct);

    let inp = ml_disease::build_live_disease_input_for_parcel(
        parcel,
        recent_iot,
        latest_vis,
        overrides,
    )
    .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;

    suite
        .predict(&inp, Some(parcel))
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))
}

async fn ml_disease_predict_get(
    State(st): State<AppState>,
    Query(q): Query<MlPredictQuery>,
) -> Result<Json<Value>, ApiErr> {
    let suite = ensure_trained_disease_suite(&st)?;
    let recent_iot = st.db.list_iot(100).unwrap_or_default();
    let pid_opt = q
        .parcel_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if let Some(pid) = pid_opt {
        let parcel = st
            .db
            .get_parcel(pid)
            .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?
            .ok_or_else(|| {
                err_resp(
                    StatusCode::NOT_FOUND,
                    format!("Parcela '{pid}' não encontrada."),
                )
            })?;
        let pred = build_parcel_disease_prediction_live(&st, &suite, &parcel, &recent_iot, None)?;
        st.metrics.inc_ml_disease_predict();
        return Ok(Json(json!({
            "mode": "single_parcel",
            "model": suite.to_report(),
            "prediction": pred
        })));
    }

    let parcels = st
        .db
        .list_parcels()
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let mut predictions = Vec::with_capacity(parcels.len());
    let mut high_risk_parcels = 0usize;
    let mut max_prob = 0.0_f64;
    let mut top_alert_parcel: Option<String> = None;

    for p in &parcels {
        let pred = build_parcel_disease_prediction_live(&st, &suite, p, &recent_iot, None)?;
        if pred.overall_risk_level == "alto" || pred.overall_risk_level == "critico" {
            high_risk_parcels += 1;
        }
        if pred.highest_probability_pct > max_prob {
            max_prob = pred.highest_probability_pct;
            top_alert_parcel = Some(format!(
                "{} ({} {:.1}%)",
                p.id.to_uppercase(),
                pred.highest_risk_target,
                pred.highest_probability_pct
            ));
        }
        predictions.push(pred);
    }
    st.metrics.inc_ml_disease_predict();

    Ok(Json(json!({
        "mode": "all_parcels",
        "count": predictions.len(),
        "farm_summary": {
            "high_risk_parcels": high_risk_parcels,
            "highest_probability_pct": ml_disease::round2(max_prob),
            "top_priority_parcel": top_alert_parcel
        },
        "model": suite.to_report(),
        "predictions": predictions
    })))
}

async fn ml_disease_predict_post(
    State(st): State<AppState>,
    Json(req): Json<ml_disease::DiseasePredictRequest>,
) -> Result<Json<Value>, ApiErr> {
    let suite = ensure_trained_disease_suite(&st)?;
    let recent_iot = st.db.list_iot(100).unwrap_or_default();

    if let Some(ref pid) = req.parcel_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let parcel = st
            .db
            .get_parcel(pid)
            .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?
            .ok_or_else(|| {
                err_resp(
                    StatusCode::NOT_FOUND,
                    format!("Parcela '{pid}' não encontrada."),
                )
            })?;
        let pred =
            build_parcel_disease_prediction_live(&st, &suite, &parcel, &recent_iot, Some(&req))?;
        st.metrics.inc_ml_disease_predict();
        return Ok(Json(json!({
            "mode": "parcel_with_overrides",
            "model": suite.to_report(),
            "prediction": pred
        })));
    }

    let crop_type = ml_disease::normalize_crop_type(req.crop_type.as_deref().unwrap_or("uva"))
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;
    let cultivar = req
        .cultivar
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            if crop_type == "maca" {
                "Gala".to_string()
            } else {
                "Syrah".to_string()
            }
        });
    let temp = req.temperature_c.unwrap_or(19.5);
    let rh = req.relative_humidity_pct.unwrap_or(82.0);
    let vpd = req
        .vpd_kpa
        .unwrap_or_else(|| ml_disease::round4(ml_disease::compute_vpd_kpa(temp, rh)));

    let inp = ml_disease::DiseaseFeatureInput {
        crop_type,
        cultivar,
        temperature_c: temp,
        relative_humidity_pct: rh,
        leaf_wetness_hours_72h: req.leaf_wetness_hours_72h.unwrap_or(16.0),
        precipitation_mm_72h: req.precipitation_mm_72h.unwrap_or(14.0),
        soil_moisture_pct: req.soil_moisture_pct.unwrap_or(27.0),
        vpd_kpa: vpd,
        ndvi_mean: req.ndvi_mean.unwrap_or(0.70),
        ndre_mean: req.ndre_mean.unwrap_or(0.45),
        prior_disease_pct: req.prior_disease_pct.unwrap_or(4.0),
    };

    let pred = suite
        .predict(&inp, None)
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;
    st.metrics.inc_ml_disease_predict();

    Ok(Json(json!({
        "mode": "custom_features",
        "model": suite.to_report(),
        "prediction": pred
    })))
}

#[derive(Deserialize)]
struct DiseaseObsQuery {
    parcel_id: Option<String>,
    crop_type: Option<String>,
    #[serde(default = "default_obs_limit")]
    limit: usize,
}

fn default_obs_limit() -> usize {
    120
}

async fn ml_disease_observations_get(
    State(st): State<AppState>,
    Query(q): Query<DiseaseObsQuery>,
) -> Result<Json<Value>, ApiErr> {
    if q.limit == 0 || q.limit > 5000 {
        return Err(err_resp(
            StatusCode::BAD_REQUEST,
            "Parametro limit deve estar entre 1 e 5000.",
        ));
    }
    let parcel_filter = q
        .parcel_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let crop_filter = match q
        .crop_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => Some(
            ml_disease::normalize_crop_type(raw)
                .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?,
        ),
        None => None,
    };

    let obs = st
        .db
        .list_disease_observations(parcel_filter.as_deref(), crop_filter.as_deref(), q.limit)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let total_in_db = st
        .db
        .count_disease_observations()
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let prevalence = ml_disease::summarize_observations(&obs);

    Ok(Json(json!({
        "count": obs.len(),
        "total_in_db": total_in_db,
        "prevalence": prevalence,
        "observations": obs
    })))
}

async fn ml_disease_observations_post(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ml_disease::DiseaseObservationIn>,
) -> Result<(StatusCode, Json<Value>), ApiErr> {
    let claims = extract_jwt(&headers, &st.cfg)?;
    if claims.role != "admin" && claims.role != "agronomo" {
        return Err(err_resp(
            StatusCode::FORBIDDEN,
            "Apenas admin ou agronomo podem registrar observacoes epidemiologicas rotuladas.",
        ));
    }

    req.validate()
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;
    let pid = req.parcel_id.trim();
    if st
        .db
        .get_parcel(pid)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?
        .is_none()
    {
        return Err(err_resp(
            StatusCode::NOT_FOUND,
            format!("Parcela '{pid}' não encontrada."),
        ));
    }
    let saved = st
        .db
        .insert_disease_observation(&req)
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e))?;
    let suite = train_and_cache_disease_suite(&st, &ml_disease::DiseaseTrainingConfig::default())?;
    let report = suite.to_report();

    st.events.publish(
        "ml_disease_retrained",
        json!({
            "type": "ml_disease_retrained",
            "trigger": "observation_created",
            "observation_id": saved.id,
            "sample_count": report.sample_count,
            "macro_f1": report.macro_f1,
            "macro_roc_auc": report.macro_roc_auc
        }),
    );

    record_audit(
        &st,
        &headers,
        &claims.sub,
        &claims.role,
        "POST",
        "/api/v1/ml/disease/observations",
        "create_disease_observation",
        "disease_observations",
        &saved.id.to_string(),
        StatusCode::CREATED,
        &format!(
            "Observacao epidemiologica #{} registrada em {} e classificador L2+Platt re-treinado (macro AUC={:.4}).",
            saved.id, saved.parcel_id, report.macro_roc_auc
        ),
        json!({
            "observation_id": saved.id,
            "parcel_id": saved.parcel_id,
            "macro_f1": report.macro_f1,
            "macro_roc_auc": report.macro_roc_auc
        }),
    );

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "observation": saved,
            "retrained_model": report
        })),
    ))
}

async fn mcp_http_endpoint(
    State(st): State<AppState>,
    Json(req): Json<JsonRpcRequest>,
) -> Response {
    st.metrics.inc_mcp();
    match mcp::handle_rpc(req, &st.db, &st.http, &st.cfg).await {
        Some(resp) => Json(resp).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    }
}
