//! Controladores REST do Laboratorio de IA (Sprints AI-7+): catalogo de modelos ML, re-treino em lote,
//! simulador What-If de cenarios climaticos e historico de simulacoes.

use std::time::Instant;

use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::controllers::api::{
    ensure_trained_disease_suite, ensure_trained_yield_model, err_resp, extract_jwt, record_audit,
    train_and_cache_disease_suite, train_and_cache_yield_model, ApiErr, AppState,
};
use crate::services::{ml_anomaly, ml_disease, ml_lab, ml_yield, onnx_engine};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/ml/models", get(ml_models_catalog))
        .route("/api/v1/ml/models/retrain", post(ml_models_retrain))
        .route("/api/v1/ml/what-if", post(ml_what_if))
        .route("/api/v1/ml/what-if/presets", get(ml_what_if_presets))
        .route("/api/v1/ml/what-if/runs", get(ml_what_if_runs))
        .route("/api/v1/ml/anomalies", get(ml_anomalies))
        .route("/api/v1/ml/anomalies/scan", post(ml_anomalies_scan))
        .route("/api/v1/ml/anomalies/scans", get(ml_anomaly_scans))
        .merge(crate::controllers::ai_ext::routes())
}

/// Campos extras do /api/v1/health referentes ao Laboratorio de IA.
pub fn health_extension(st: &AppState) -> Value {
    let mut v = json!({
        "ml_models_api": "/api/v1/ml/models",
        "ml_models_retrain_api": "/api/v1/ml/models/retrain",
        "ml_what_if_api": "/api/v1/ml/what-if",
        "ml_what_if_presets_api": "/api/v1/ml/what-if/presets",
        "ml_what_if_runs_api": "/api/v1/ml/what-if/runs",
        "ml_what_if_presets": ml_lab::scenario_presets().len(),
        "ml_whatif_runs_count": st.db.count_whatif_runs().unwrap_or(0),
        "ml_anomalies_api": "/api/v1/ml/anomalies",
        "ml_anomalies_scan_api": "/api/v1/ml/anomalies/scan",
        "ml_anomaly_scans_count": st.db.count_anomaly_scans().unwrap_or(0),
        "ml_anomaly_detectors": ["fora_faixa_plausivel", "outlier_mad", "pico_irreal", "salto_degrau", "sensor_congelado", "deriva", "lacuna_transmissao"],
    });
    if let (Some(obj), Value::Object(ext)) = (v.as_object_mut(), crate::controllers::ai_ext::health_extension(st)) {
        obj.extend(ext);
    }
    v
}

/// Bloco Prometheus do Laboratorio de IA.
pub fn render_ai_metrics(st: &AppState) -> String {
    let mut out = st
        .metrics
        .render_ai_lab(st.db.count_whatif_runs().unwrap_or(0));
    out.push_str(&st.metrics.render_ai_generic(&ai_gauges(st)));
    out
}

/// Gauges de IA calculados sob demanda (ultima varredura de anomalias, indice RAG etc.).
pub fn ai_gauges(st: &AppState) -> Vec<(&'static str, &'static str, Vec<String>)> {
    let mut g = Vec::new();
    g.push((
        "vitifield_ml_anomaly_scans_stored",
        "Numero de varreduras de anomalias persistidas em ml_anomaly_scans.",
        vec![format!(
            "vitifield_ml_anomaly_scans_stored {}",
            st.db.count_anomaly_scans().unwrap_or(0)
        )],
    ));
    let mut station_lines = Vec::new();
    if let Some(last) = st.db.list_anomaly_scans(1).ok().and_then(|v| v.into_iter().next()) {
        if let Some(arr) = last.stations.as_array() {
            for s in arr {
                let sid = s.get("station_id").and_then(|v| v.as_str()).unwrap_or("?");
                let score = s.get("reliability_score").and_then(|v| v.as_f64()).unwrap_or(0.0);
                station_lines.push(format!(
                    "vitifield_iot_station_reliability_score{{station=\"{}\"}} {}",
                    sid.replace('"', "'"),
                    score
                ));
            }
        }
    }
    g.push((
        "vitifield_iot_station_reliability_score",
        "Escore de confiabilidade 0-100 por estacao IoT na ultima varredura de anomalias.",
        station_lines,
    ));
    g.extend(crate::controllers::ai_ext::extra_gauges(st));
    g
}

fn onnx_catalog_info(st: &AppState) -> ml_lab::OnnxCatalogInfo {
    let s = onnx_engine::probe_onnx_runtime_status(&st.cfg);
    ml_lab::OnnxCatalogInfo {
        compiled_with_onnx: s.compiled_with_onnx_feature,
        model_present: s.model_exists,
        model_valid: s.model_onnx_header_valid,
        model_path: s.model_path,
        execution_provider: s.execution_provider_active,
    }
}

async fn ml_models_catalog(State(st): State<AppState>) -> Result<Json<Value>, ApiErr> {
    let ym = ensure_trained_yield_model(&st)?;
    let ds = ensure_trained_disease_suite(&st)?;
    let onnx = onnx_catalog_info(&st);
    let catalog = ml_lab::build_model_catalog(&ym, &ds, Some(&onnx));
    st.metrics.inc_ml_catalog();
    Ok(Json(serde_json::to_value(catalog).unwrap_or_else(|_| json!({}))))
}

async fn ml_models_retrain(
    State(st): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiErr> {
    let claims = extract_jwt(&headers, &st.cfg)?;
    if claims.role != "admin" && claims.role != "agronomo" {
        return Err(err_resp(
            StatusCode::FORBIDDEN,
            "Apenas admin ou agronomo podem re-treinar todos os modelos ML.",
        ));
    }
    let t0 = Instant::now();
    let ty = Instant::now();
    let ym = train_and_cache_yield_model(&st, &ml_yield::YieldTrainingConfig::default())?;
    let yield_wall_ms = ty.elapsed().as_secs_f64() * 1000.0;
    let td = Instant::now();
    let ds = train_and_cache_disease_suite(&st, &ml_disease::DiseaseTrainingConfig::default())?;
    let disease_wall_ms = td.elapsed().as_secs_f64() * 1000.0;
    let total_ms = t0.elapsed().as_secs_f64() * 1000.0;
    st.metrics.inc_ml_models_retrain();

    let onnx = onnx_catalog_info(&st);
    let catalog = ml_lab::build_model_catalog(&ym, &ds, Some(&onnx));

    st.events.publish(
        "ml_models_retrained",
        json!({
            "type": "ml_models_retrained",
            "yield_cv_r2": ym.cv_metrics.r2,
            "disease_macro_roc_auc": ds.macro_roc_auc,
            "total_ms": ml_lab::round4(total_ms)
        }),
    );
    record_audit(
        &st,
        &headers,
        &claims.sub,
        &claims.role,
        "POST",
        "/api/v1/ml/models/retrain",
        "ml.retrain_all",
        "ml_models",
        &ym.model_id,
        StatusCode::OK,
        &format!(
            "Re-treino em lote: produtividade R2={:.4} ({} safras) e doencas macro AUC={:.4} ({} obs.) em {:.2} ms",
            ym.cv_metrics.r2, ym.sample_count, ds.macro_roc_auc, ds.sample_count, total_ms
        ),
        json!({"yield_cv_r2": ym.cv_metrics.r2, "disease_macro_roc_auc": ds.macro_roc_auc}),
    );

    Ok(Json(json!({
        "retrained": ["produtividade_ridge_gbds", "doencas_logistica_l2_platt"],
        "timings_ms": {
            "yield_engine": ml_lab::round4(ym.train_elapsed_ms),
            "yield_wall": ml_lab::round4(yield_wall_ms),
            "disease_engine": ml_lab::round4(ds.train_elapsed_ms),
            "disease_wall": ml_lab::round4(disease_wall_ms),
            "total_wall": ml_lab::round4(total_ms)
        },
        "catalog": catalog
    })))
}

async fn ml_what_if_presets() -> Json<Value> {
    Json(json!({
        "count": ml_lab::scenario_presets().len(),
        "presets": ml_lab::scenario_presets(),
        "couplings": {
            "gdd": format!("GDD += delta_T x season_days x {:.2}", ml_lab::GDD_EFFECTIVE_DAY_FACTOR),
            "vpd": "VPD recalculado por Tetens preservando fator de calibracao do sensor",
            "ndre": format!("NDRE += {:.1} x delta_NDVI", ml_lab::NDRE_NDVI_COUPLING),
            "chuva": "precipitation_mm_72h x (1 + delta%/100); rainfall_mm da safra x (1 + fracao x delta%/100)",
            "fracao_evento": format!("min(1, season_days / {:.0}) aplicada a chuva, solo e NDVI medios da safra; o modelo 72h recebe o delta integral", ml_lab::SEASON_REFERENCE_DAYS),
            "dominio_treino": format!("variaveis do modelo de safra limitadas a media +/- {} desvios do historico", ml_lab::TRAINING_DOMAIN_SIGMAS)
        },
        "limits": {
            "temperature_delta_c": [-8, 8],
            "humidity_delta_pct": [-50, 50],
            "rainfall_delta_pct": [-95, 300],
            "leaf_wetness_delta_h": [-72, 72],
            "soil_moisture_delta_pct": [-40, 40],
            "chilling_hours_delta": [-1500, 1500],
            "ndvi_delta": [-0.5, 0.5],
            "disease_severity_delta_pct": [-100, 100],
            "season_days": [1, 365]
        }
    }))
}

async fn ml_what_if(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ml_lab::WhatIfRequest>,
) -> Result<Json<Value>, ApiErr> {
    // JWT opcional: se enviado precisa ser valido (identifica o autor da simulacao no historico)
    let actor = if headers.contains_key(axum::http::header::AUTHORIZATION) {
        extract_jwt(&headers, &st.cfg)?.sub
    } else {
        "anonimo".to_string()
    };
    let ym = ensure_trained_yield_model(&st)?;
    let ds = ensure_trained_disease_suite(&st)?;
    let mut resp = ml_lab::run_what_if(&st.db, &ym, &ds, &req).map_err(|e| match e {
        ml_lab::WhatIfError::BadRequest(m) => err_resp(StatusCode::BAD_REQUEST, m),
        ml_lab::WhatIfError::NotFound(m) => err_resp(StatusCode::NOT_FOUND, m),
        ml_lab::WhatIfError::Internal(m) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, m),
    })?;
    st.metrics.inc_ml_whatif();

    if req.persist.unwrap_or(true) {
        let scope = req
            .parcel_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("fazenda")
            .to_string();
        match st.db.insert_whatif_run(&resp, &scope, &actor) {
            Ok(id) => resp.run_id = Some(id),
            Err(e) => tracing::warn!("Falha ao persistir simulacao what-if: {e}"),
        }
    }

    st.events.publish(
        "ml_what_if_simulated",
        json!({
            "type": "ml_what_if_simulated",
            "scenario_key": resp.scenario_key,
            "delta_pct": resp.farm.delta_pct,
            "new_alerts": resp.farm.new_alerts,
            "run_id": resp.run_id
        }),
    );

    Ok(Json(serde_json::to_value(resp).unwrap_or_else(|_| json!({}))))
}

#[derive(Deserialize)]
struct RunsQuery {
    limit: Option<usize>,
}

async fn ml_what_if_runs(
    State(st): State<AppState>,
    Query(q): Query<RunsQuery>,
) -> Result<Json<Value>, ApiErr> {
    let limit = q.limit.unwrap_or(20);
    if limit == 0 || limit > 500 {
        return Err(err_resp(
            StatusCode::BAD_REQUEST,
            "Parametro limit deve estar entre 1 e 500.",
        ));
    }
    let runs = st
        .db
        .list_whatif_runs(limit)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let total = st.db.count_whatif_runs().unwrap_or(0);
    Ok(Json(json!({"count": runs.len(), "total_in_db": total, "runs": runs})))
}

// ---------------------------------------------------------------------------
// Sprint AI-8 (v6.8.0): Anomalias IoT
// ---------------------------------------------------------------------------

fn scan_err(e: ml_anomaly::ScanError) -> ApiErr {
    match e {
        ml_anomaly::ScanError::BadRequest(m) => err_resp(StatusCode::BAD_REQUEST, m),
        ml_anomaly::ScanError::NotFound(m) => err_resp(StatusCode::NOT_FOUND, m),
        ml_anomaly::ScanError::Internal(m) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, m),
    }
}

#[derive(Deserialize)]
struct AnomaliesQuery {
    parcel_id: Option<String>,
    kind: Option<String>,
    severity: Option<String>,
    hours: Option<f64>,
    limit: Option<usize>,
}

async fn ml_anomalies(
    State(st): State<AppState>,
    Query(q): Query<AnomaliesQuery>,
) -> Result<Json<Value>, ApiErr> {
    let limit = q.limit.unwrap_or(200);
    if limit == 0 || limit > 2000 {
        return Err(err_resp(StatusCode::BAD_REQUEST, "Parametro limit deve estar entre 1 e 2000."));
    }
    let kind = q.kind.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if let Some(k) = kind {
        if !ml_anomaly::is_valid_kind(k) {
            return Err(err_resp(StatusCode::BAD_REQUEST, format!("kind invalido '{k}'.")));
        }
    }
    let severity = q.severity.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if let Some(s) = severity {
        if !ml_anomaly::SEVERITIES.contains(&s) {
            return Err(err_resp(StatusCode::BAD_REQUEST, "severity deve ser baixa, media, alta ou critica."));
        }
    }
    let cfg = ml_anomaly::ScanRequest { hours: q.hours, ..Default::default() }
        .to_config()
        .map_err(|m| err_resp(StatusCode::BAD_REQUEST, m))?;
    let pid = q.parcel_id.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let mut rep = ml_anomaly::scan_database(&st.db, pid, &cfg).map_err(scan_err)?;
    ml_anomaly::filter_report(&mut rep, pid, kind, severity, limit);
    let last_scan = st.db.list_anomaly_scans(1).ok().and_then(|v| v.into_iter().next());
    let mut v = serde_json::to_value(&rep).unwrap_or_else(|_| json!({}));
    v["last_scan"] = serde_json::to_value(last_scan).unwrap_or(Value::Null);
    v["detectors"] = json!(ml_anomaly::KINDS.iter().chain(std::iter::once(&ml_anomaly::KIND_GAP)).map(|(k, l)| json!({"kind": k, "label": l})).collect::<Vec<_>>());
    Ok(Json(v))
}

async fn ml_anomalies_scan(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ml_anomaly::ScanRequest>,
) -> Result<Json<Value>, ApiErr> {
    let claims = extract_jwt(&headers, &st.cfg)?;
    if claims.role != "admin" && claims.role != "agronomo" {
        return Err(err_resp(
            StatusCode::FORBIDDEN,
            "Apenas admin ou agronomo podem executar varreduras de anomalias IoT.",
        ));
    }
    let cfg = req.to_config().map_err(|m| err_resp(StatusCode::BAD_REQUEST, m))?;
    let inline = req.readings.is_some();
    let pid = req.parcel_id.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let mut rep = if let Some(items) = &req.readings {
        let mut rows = ml_anomaly::inline_to_readings(items);
        if let Some(p) = pid {
            rows.retain(|r| r.parcel_id == p);
        }
        ml_anomaly::scan_readings(&rows, &cfg)
    } else {
        ml_anomaly::scan_database(&st.db, pid, &cfg).map_err(scan_err)?
    };
    st.metrics.add_ai("vitifield_ml_anomaly_scans_total", 1);
    st.metrics
        .add_ai("vitifield_ml_anomalies_detected_total", rep.anomalies.len() as u64);

    // Leituras inline sao verificacao de qualidade pre-ingestao: nao geram historico nem alertas.
    if !inline && req.persist.unwrap_or(true) {
        let scope = pid.unwrap_or("fazenda");
        match st.db.insert_anomaly_scan(&rep, scope, &claims.sub) {
            Ok(id) => rep.scan_id = Some(id),
            Err(e) => tracing::warn!("Falha ao persistir varredura de anomalias: {e}"),
        }
        if req.create_alerts.unwrap_or(true) {
            let created = ml_anomaly::create_station_alerts(&st.db, &rep);
            rep.alerts_created = created.len();
            st.metrics.add_alerts(created.len() as u64);
            st.metrics
                .add_ai("vitifield_ml_anomaly_alerts_total", created.len() as u64);
            for a in &created {
                st.events.publish("alert", json!({"type": "alert", "alert": a}));
            }
        }
    }

    st.events.publish(
        "ml_anomalies_detected",
        json!({
            "type": "ml_anomalies_detected",
            "scan_id": rep.scan_id,
            "anomalies": rep.summary.anomalies_total,
            "stations": rep.summary.stations,
            "mean_reliability": rep.summary.mean_reliability,
            "worst_station": rep.summary.worst_station,
            "alerts_created": rep.alerts_created,
            "inline": inline
        }),
    );
    if !inline {
        record_audit(
            &st,
            &headers,
            &claims.sub,
            &claims.role,
            "POST",
            "/api/v1/ml/anomalies/scan",
            "ml.anomaly_scan",
            "ml_anomaly_scans",
            &rep.scan_id.map(|i| i.to_string()).unwrap_or_default(),
            StatusCode::OK,
            &format!(
                "Varredura de anomalias: {} leituras, {} estacoes, {} anomalias, confiabilidade media {:.1}",
                rep.summary.readings_analyzed,
                rep.summary.stations,
                rep.summary.anomalies_total,
                rep.summary.mean_reliability
            ),
            json!({"anomalies": rep.summary.anomalies_total, "alerts_created": rep.alerts_created}),
        );
    }
    let mut v = serde_json::to_value(&rep).unwrap_or_else(|_| json!({}));
    v["source"] = json!(if inline { "inline" } else { "iot_readings" });
    Ok(Json(v))
}

async fn ml_anomaly_scans(
    State(st): State<AppState>,
    Query(q): Query<RunsQuery>,
) -> Result<Json<Value>, ApiErr> {
    let limit = q.limit.unwrap_or(20);
    if limit == 0 || limit > 500 {
        return Err(err_resp(StatusCode::BAD_REQUEST, "Parametro limit deve estar entre 1 e 500."));
    }
    let scans = st
        .db
        .list_anomaly_scans(limit)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(json!({
        "count": scans.len(),
        "total_in_db": st.db.count_anomaly_scans().unwrap_or(0),
        "scans": scans
    })))
}
