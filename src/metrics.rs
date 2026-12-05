use std::sync::atomic::{AtomicU64, Ordering};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Clone)]
pub struct AppMetrics {
    pub started_at: Instant,
    pub http_requests_total: Arc<AtomicU64>,
    pub iot_readings_ingested: Arc<AtomicU64>,
    pub alerts_triggered_total: Arc<AtomicU64>,
    pub vision_inferences_total: Arc<AtomicU64>,
    pub mcp_calls_total: Arc<AtomicU64>,
    pub sse_connections_total: Arc<AtomicU64>,
    pub state_exports_total: Arc<AtomicU64>,
    pub spray_plans_computed_total: Arc<AtomicU64>,
    pub spray_windows_queries_total: Arc<AtomicU64>,
    pub edge_batches_ingested_total: Arc<AtomicU64>,
    pub security_audits_total: Arc<AtomicU64>,
    pub copilot_queries_total: Arc<AtomicU64>,
    pub copilot_streams_total: Arc<AtomicU64>,
    pub copilot_react_steps_total: Arc<AtomicU64>,
    pub vision_onnx_inferences_total: Arc<AtomicU64>,
    pub vision_fallback_inferences_total: Arc<AtomicU64>,
    pub vision_yolov8_decodes_total: Arc<AtomicU64>,
    pub vision_analytics_computed_total: Arc<AtomicU64>,
    pub vision_history_queries_total: Arc<AtomicU64>,
    pub ml_yield_trains_total: Arc<AtomicU64>,
    pub ml_yield_predictions_total: Arc<AtomicU64>,
    pub ml_csv_imports_total: Arc<AtomicU64>,
    pub ml_disease_trains_total: Arc<AtomicU64>,
    pub ml_disease_predictions_total: Arc<AtomicU64>,
    pub ml_whatif_simulations_total: Arc<AtomicU64>,
    pub ml_models_catalog_queries_total: Arc<AtomicU64>,
    pub ml_models_retrains_total: Arc<AtomicU64>,
    /// Contadores genericos das rotas de IA (Sprints AI-8+): nome Prometheus -> valor
    pub ai_counters: Arc<Mutex<BTreeMap<&'static str, u64>>>,
}

/// Contadores de IA registrados (nome, descricao) — sempre exportados, mesmo zerados.
pub const AI_COUNTERS: [(&str, &str); 9] = [
    ("vitifield_ml_anomaly_scans_total", "Total de varreduras de anomalias IoT (MAD, pico, congelamento, deriva)."),
    ("vitifield_ml_anomalies_detected_total", "Total de anomalias de sensores detectadas em varreduras."),
    ("vitifield_ml_anomaly_alerts_total", "Total de alertas de sensor nao confiavel gerados pelas varreduras."),
    ("vitifield_rag_searches_total", "Total de buscas BM25 no RAG agronomico local."),
    ("vitifield_rag_documents_ingested_total", "Total de documentos adicionados ao indice RAG."),
    ("vitifield_rag_index_rebuilds_total", "Total de reconstrucoes do indice BM25."),
    ("vitifield_copilot_rag_citations_total", "Total de citacoes RAG injetadas no Copiloto IA."),
    ("vitifield_ai_status_queries_total", "Total de consultas ao painel de diagnostico de IA (/api/v1/ai/status)."),
    ("vitifield_ai_ollama_probes_total", "Total de sondagens do servidor Ollama local."),
];

impl AppMetrics {
    pub fn new() -> Self {
        Self {
            started_at: Instant::now(),
            http_requests_total: Arc::new(AtomicU64::new(0)),
            iot_readings_ingested: Arc::new(AtomicU64::new(0)),
            alerts_triggered_total: Arc::new(AtomicU64::new(0)),
            vision_inferences_total: Arc::new(AtomicU64::new(0)),
            mcp_calls_total: Arc::new(AtomicU64::new(0)),
            sse_connections_total: Arc::new(AtomicU64::new(0)),
            state_exports_total: Arc::new(AtomicU64::new(0)),
            spray_plans_computed_total: Arc::new(AtomicU64::new(0)),
            spray_windows_queries_total: Arc::new(AtomicU64::new(0)),
            edge_batches_ingested_total: Arc::new(AtomicU64::new(0)),
            security_audits_total: Arc::new(AtomicU64::new(0)),
            copilot_queries_total: Arc::new(AtomicU64::new(0)),
            copilot_streams_total: Arc::new(AtomicU64::new(0)),
            copilot_react_steps_total: Arc::new(AtomicU64::new(0)),
            vision_onnx_inferences_total: Arc::new(AtomicU64::new(0)),
            vision_fallback_inferences_total: Arc::new(AtomicU64::new(0)),
            vision_yolov8_decodes_total: Arc::new(AtomicU64::new(0)),
            vision_analytics_computed_total: Arc::new(AtomicU64::new(0)),
            vision_history_queries_total: Arc::new(AtomicU64::new(0)),
            ml_yield_trains_total: Arc::new(AtomicU64::new(0)),
            ml_yield_predictions_total: Arc::new(AtomicU64::new(0)),
            ml_csv_imports_total: Arc::new(AtomicU64::new(0)),
            ml_disease_trains_total: Arc::new(AtomicU64::new(0)),
            ml_disease_predictions_total: Arc::new(AtomicU64::new(0)),
            ml_whatif_simulations_total: Arc::new(AtomicU64::new(0)),
            ml_models_catalog_queries_total: Arc::new(AtomicU64::new(0)),
            ml_models_retrains_total: Arc::new(AtomicU64::new(0)),
            ai_counters: Arc::new(Mutex::new(BTreeMap::new())),
        }
    }

    pub fn inc_http(&self) {
        self.http_requests_total.fetch_add(1, Ordering::Relaxed);
    }
    pub fn inc_iot(&self) {
        self.iot_readings_ingested.fetch_add(1, Ordering::Relaxed);
    }
    pub fn add_alerts(&self, n: u64) {
        self.alerts_triggered_total.fetch_add(n, Ordering::Relaxed);
    }
    pub fn inc_vision(&self) {
        self.vision_inferences_total.fetch_add(1, Ordering::Relaxed);
    }
    pub fn inc_mcp(&self) {
        self.mcp_calls_total.fetch_add(1, Ordering::Relaxed);
    }
    pub fn inc_sse(&self) {
        self.sse_connections_total.fetch_add(1, Ordering::Relaxed);
    }
    pub fn inc_state_exports(&self) {
        self.state_exports_total.fetch_add(1, Ordering::Relaxed);
    }
    pub fn inc_spray_plan(&self) {
        self.spray_plans_computed_total.fetch_add(1, Ordering::Relaxed);
    }
    pub fn inc_spray_windows(&self) {
        self.spray_windows_queries_total.fetch_add(1, Ordering::Relaxed);
    }
    pub fn inc_edge_batches(&self) {
        self.edge_batches_ingested_total.fetch_add(1, Ordering::Relaxed);
    }
    pub fn inc_security_audits(&self) {
        self.security_audits_total.fetch_add(1, Ordering::Relaxed);
    }
    pub fn inc_copilot(&self) {
        self.copilot_queries_total.fetch_add(1, Ordering::Relaxed);
    }
    pub fn inc_copilot_stream(&self) {
        self.copilot_streams_total.fetch_add(1, Ordering::Relaxed);
    }
    pub fn add_copilot_react_steps(&self, n: u64) {
        self.copilot_react_steps_total.fetch_add(n, Ordering::Relaxed);
    }
    pub fn inc_vision_onnx(&self) {
        self.vision_onnx_inferences_total.fetch_add(1, Ordering::Relaxed);
    }
    pub fn inc_vision_fallback(&self) {
        self.vision_fallback_inferences_total.fetch_add(1, Ordering::Relaxed);
    }
    pub fn inc_vision_yolov8_decode(&self) {
        self.vision_yolov8_decodes_total.fetch_add(1, Ordering::Relaxed);
    }
    pub fn inc_vision_analytics(&self) {
        self.vision_analytics_computed_total.fetch_add(1, Ordering::Relaxed);
    }
    pub fn inc_vision_history(&self) {
        self.vision_history_queries_total.fetch_add(1, Ordering::Relaxed);
    }
    pub fn inc_ml_yield_train(&self) {
        self.ml_yield_trains_total.fetch_add(1, Ordering::Relaxed);
    }
    pub fn inc_ml_yield_predict(&self) {
        self.ml_yield_predictions_total.fetch_add(1, Ordering::Relaxed);
    }
    pub fn inc_ml_csv_import(&self) {
        self.ml_csv_imports_total.fetch_add(1, Ordering::Relaxed);
    }
    pub fn inc_ml_disease_train(&self) {
        self.ml_disease_trains_total.fetch_add(1, Ordering::Relaxed);
    }
    pub fn inc_ml_disease_predict(&self) {
        self.ml_disease_predictions_total.fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_ml_whatif(&self) {
        self.ml_whatif_simulations_total.fetch_add(1, Ordering::Relaxed);
    }
    pub fn inc_ml_catalog(&self) {
        self.ml_models_catalog_queries_total.fetch_add(1, Ordering::Relaxed);
    }
    pub fn inc_ml_models_retrain(&self) {
        self.ml_models_retrains_total.fetch_add(1, Ordering::Relaxed);
    }

    /// Incrementa um contador generico de IA registrado em `AI_COUNTERS`.
    pub fn add_ai(&self, name: &'static str, n: u64) {
        if let Ok(mut m) = self.ai_counters.lock() {
            *m.entry(name).or_insert(0) += n;
        }
    }

    pub fn ai_counter(&self, name: &str) -> u64 {
        self.ai_counters
            .lock()
            .ok()
            .and_then(|m| m.get(name).copied())
            .unwrap_or(0)
    }

    /// Bloco Prometheus dos contadores genericos de IA + gauges adicionais `(nome, help, linhas)`.
    pub fn render_ai_generic(&self, gauges: &[(&str, &str, Vec<String>)]) -> String {
        let mut out = String::new();
        for (name, help) in AI_COUNTERS.iter() {
            out.push_str(&format!(
                "# HELP {name} {help}\n# TYPE {name} counter\n{name} {}\n",
                self.ai_counter(name)
            ));
        }
        for (name, help, lines) in gauges {
            out.push_str(&format!("# HELP {name} {help}\n# TYPE {name} gauge\n"));
            for l in lines {
                out.push_str(l);
                out.push('\n');
            }
        }
        out
    }

    /// Bloco Prometheus adicional do Laboratorio de IA (Sprints AI-7+), anexado ao /metrics.
    pub fn render_ai_lab(&self, whatif_runs_count: usize) -> String {
        format!(
            concat!(
                "# HELP vitifield_ml_whatif_simulations_total Total de simulacoes What-If (cenarios climaticos) executadas no Laboratorio de ML.\n",
                "# TYPE vitifield_ml_whatif_simulations_total counter\n",
                "vitifield_ml_whatif_simulations_total {}\n",
                "# HELP vitifield_ml_models_catalog_queries_total Total de consultas ao catalogo de modelos ML (/api/v1/ml/models).\n",
                "# TYPE vitifield_ml_models_catalog_queries_total counter\n",
                "vitifield_ml_models_catalog_queries_total {}\n",
                "# HELP vitifield_ml_models_retrains_total Total de re-treinos em lote de todos os modelos ML (/api/v1/ml/models/retrain).\n",
                "# TYPE vitifield_ml_models_retrains_total counter\n",
                "vitifield_ml_models_retrains_total {}\n",
                "# HELP vitifield_ml_whatif_runs_stored Numero de simulacoes What-If persistidas em ml_whatif_runs.\n",
                "# TYPE vitifield_ml_whatif_runs_stored gauge\n",
                "vitifield_ml_whatif_runs_stored {}\n"
            ),
            self.ml_whatif_simulations_total.load(Ordering::Relaxed),
            self.ml_models_catalog_queries_total.load(Ordering::Relaxed),
            self.ml_models_retrains_total.load(Ordering::Relaxed),
            whatif_runs_count
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_prometheus(
        &self,
        parcels_count: usize,
        active_alerts: usize,
        field_logs_count: usize,
        properties_count: usize,
        active_iot_keys: usize,
        audit_logs_count: usize,
        spray_plans_saved: usize,
        edge_nodes_count: usize,
        vision_logs_count: usize,
        harvest_history_count: usize,
        ml_yield_cv_r2: f64,
        ml_yield_cv_rmse: f64,
        disease_observations_count: usize,
        ml_disease_macro_f1: f64,
        ml_disease_macro_roc_auc: f64,
        active_backend: &str,
        postgis_configured: bool,
        onnx_model_present: bool,
        onnx_model_valid: bool,
    ) -> String {
        let uptime_s = self.started_at.elapsed().as_secs();
        format!(
            concat!(
                "# HELP vitifield_uptime_seconds Tempo de execucao continuo do servidor Rust.\n",
                "# TYPE vitifield_uptime_seconds gauge\n",
                "vitifield_uptime_seconds {}\n",
                "# HELP vitifield_http_requests_total Total de requisicoes HTTP atendidas.\n",
                "# TYPE vitifield_http_requests_total counter\n",
                "vitifield_http_requests_total {}\n",
                "# HELP vitifield_iot_readings_ingested_total Total de leituras IoT ESP32 ingeridas.\n",
                "# TYPE vitifield_iot_readings_ingested_total counter\n",
                "vitifield_iot_readings_ingested_total {}\n",
                "# HELP vitifield_alerts_triggered_total Total de alertas agronomicos disparados.\n",
                "# TYPE vitifield_alerts_triggered_total counter\n",
                "vitifield_alerts_triggered_total {}\n",
                "# HELP vitifield_vision_inferences_total Total de analises de visao computacional.\n",
                "# TYPE vitifield_vision_inferences_total counter\n",
                "vitifield_vision_inferences_total {}\n",
                "# HELP vitifield_mcp_calls_total Total de chamadas JSON-RPC ao servidor MCP.\n",
                "# TYPE vitifield_mcp_calls_total counter\n",
                "vitifield_mcp_calls_total {}\n",
                "# HELP vitifield_sse_connections_total Total de conexoes SSE em tempo real abertas.\n",
                "# TYPE vitifield_sse_connections_total counter\n",
                "vitifield_sse_connections_total {}\n",
                "# HELP vitifield_state_exports_total Total de exportacoes completas de estado JSON.\n",
                "# TYPE vitifield_state_exports_total counter\n",
                "vitifield_state_exports_total {}\n",
                "# HELP vitifield_spray_plans_computed_total Total de planos de calda calculados.\n",
                "# TYPE vitifield_spray_plans_computed_total counter\n",
                "vitifield_spray_plans_computed_total {}\n",
                "# HELP vitifield_spray_windows_queries_total Total de consultas de janelas climaticas antideriva 72h.\n",
                "# TYPE vitifield_spray_windows_queries_total counter\n",
                "vitifield_spray_windows_queries_total {}\n",
                "# HELP vitifield_edge_batches_ingested_total Total de lotes offline MQTT/LoRaWAN ingeridos pela ponte Edge.\n",
                "# TYPE vitifield_edge_batches_ingested_total counter\n",
                "vitifield_edge_batches_ingested_total {}\n",
                "# HELP vitifield_security_audits_total Total de auditorias de seguranca executadas.\n",
                "# TYPE vitifield_security_audits_total counter\n",
                "vitifield_security_audits_total {}\n",
                "# HELP vitifield_copilot_queries_total Total de consultas respondidas pelo Copiloto Agronomico IA.\n",
                "# TYPE vitifield_copilot_queries_total counter\n",
                "vitifield_copilot_queries_total {}\n",
                "# HELP vitifield_copilot_streams_total Total de sessoes de streaming SSE abertas no Copiloto Agronomico IA.\n",
                "# TYPE vitifield_copilot_streams_total counter\n",
                "vitifield_copilot_streams_total {}\n",
                "# HELP vitifield_copilot_react_steps_total Total de passos ReAct (ferramentas MCP encadeadas) executados pelo Copiloto IA.\n",
                "# TYPE vitifield_copilot_react_steps_total counter\n",
                "vitifield_copilot_react_steps_total {}\n",
                "# HELP vitifield_vision_onnx_inferences_total Total de inferencias neurais executadas via ONNX Runtime (crate ort).\n",
                "# TYPE vitifield_vision_onnx_inferences_total counter\n",
                "vitifield_vision_onnx_inferences_total {}\n",
                "# HELP vitifield_vision_fallback_inferences_total Total de analises de visao executadas em fallback deterministico Rust.\n",
                "# TYPE vitifield_vision_fallback_inferences_total counter\n",
                "vitifield_vision_fallback_inferences_total {}\n",
                "# HELP vitifield_vision_yolov8_decodes_total Total de decodificacoes de tensores YOLOv8 (unletterbox + NMS IoU).\n",
                "# TYPE vitifield_vision_yolov8_decodes_total counter\n",
                "vitifield_vision_yolov8_decodes_total {}\n",
                "# HELP vitifield_vision_analytics_computed_total Total de calculos agronomicos de produtividade e escala Horsfall-Barratt executados.\n",
                "# TYPE vitifield_vision_analytics_computed_total counter\n",
                "vitifield_vision_analytics_computed_total {}\n",
                "# HELP vitifield_vision_history_queries_total Total de consultas ao historico temporal comparativo de visao computacional.\n",
                "# TYPE vitifield_vision_history_queries_total counter\n",
                "vitifield_vision_history_queries_total {}\n",
                "# HELP vitifield_ml_yield_trains_total Total de treinos/validacoes cruzadas 5-fold do motor ML de produtividade (Ridge + GBDS).\n",
                "# TYPE vitifield_ml_yield_trains_total counter\n",
                "vitifield_ml_yield_trains_total {}\n",
                "# HELP vitifield_ml_yield_predictions_total Total de previsoes de produtividade (t/ha + IC 90%) executadas pelo motor ML.\n",
                "# TYPE vitifield_ml_yield_predictions_total counter\n",
                "vitifield_ml_yield_predictions_total {}\n",
                "# HELP vitifield_ml_csv_imports_total Total de importacoes CSV de safras historicas (harvest_history).\n",
                "# TYPE vitifield_ml_csv_imports_total counter\n",
                "vitifield_ml_csv_imports_total {}\n",
                "# HELP vitifield_ml_disease_trains_total Total de treinos/validacoes CV do classificador probabilistico ML de doencas (Logistica L2 + Platt).\n",
                "# TYPE vitifield_ml_disease_trains_total counter\n",
                "vitifield_ml_disease_trains_total {}\n",
                "# HELP vitifield_ml_disease_predictions_total Total de previsoes probabilisticas 72h de mildio, sarna e deficit hidrico executadas.\n",
                "# TYPE vitifield_ml_disease_predictions_total counter\n",
                "vitifield_ml_disease_predictions_total {}\n",
                "# HELP vitifield_onnx_engine_info Metadados do motor neural ONNX Runtime e suporte CoreML compilados.\n",
                "# TYPE vitifield_onnx_engine_info gauge\n",
                "vitifield_onnx_engine_info{{feature_onnx=\"{}\",feature_coreml=\"{}\",model_present=\"{}\",model_valid=\"{}\"}} 1\n",
                "# HELP vitifield_build_info Metadados da compilacao nativa Rust do VitiField Pro.\n",
                "# TYPE vitifield_build_info gauge\n",
                "vitifield_build_info{{version=\"{}\",engine=\"axum-0.8\"}} 1\n",
                "# HELP vitifield_storage_backend_info Informacoes do repositorio dual-backend ativo.\n",
                "# TYPE vitifield_storage_backend_info gauge\n",
                "vitifield_storage_backend_info{{backend=\"{}\",postgis_configured=\"{}\"}} 1\n",
                "# HELP vitifield_parcels_total Numero atual de parcelas cadastradas.\n",
                "# TYPE vitifield_parcels_total gauge\n",
                "vitifield_parcels_total {}\n",
                "# HELP vitifield_alerts_active Numero de alertas agronomicos ativos nao resolvidos.\n",
                "# TYPE vitifield_alerts_active gauge\n",
                "vitifield_alerts_active {}\n",
                "# HELP vitifield_field_logs_total Total de operacoes registradas no caderno de campo.\n",
                "# TYPE vitifield_field_logs_total gauge\n",
                "vitifield_field_logs_total {}\n",
                "# HELP vitifield_properties_total Numero atual de propriedades rurais cadastradas.\n",
                "# TYPE vitifield_properties_total gauge\n",
                "vitifield_properties_total {}\n",
                "# HELP vitifield_iot_keys_active Numero de chaves de API IoT ativas (SHA-256).\n",
                "# TYPE vitifield_iot_keys_active gauge\n",
                "vitifield_iot_keys_active {}\n",
                "# HELP vitifield_audit_logs_total Total de eventos registrados na trilha de auditoria.\n",
                "# TYPE vitifield_audit_logs_total gauge\n",
                "vitifield_audit_logs_total {}\n",
                "# HELP vitifield_spray_plans_saved Numero de planos de calda persistidos no banco.\n",
                "# TYPE vitifield_spray_plans_saved gauge\n",
                "vitifield_spray_plans_saved {}\n",
                "# HELP vitifield_edge_nodes_total Numero de nos Hardware Edge (LoRaWAN AU915 / MQTT) monitorados.\n",
                "# TYPE vitifield_edge_nodes_total gauge\n",
                "vitifield_edge_nodes_total {}\n",
                "# HELP vitifield_vision_logs_total Numero total de inspecoes de visao computacional armazenadas no historico.\n",
                "# TYPE vitifield_vision_logs_total gauge\n",
                "vitifield_vision_logs_total {}\n",
                "# HELP vitifield_harvest_history_total Numero total de registros historicos de safra armazenados em harvest_history.\n",
                "# TYPE vitifield_harvest_history_total gauge\n",
                "vitifield_harvest_history_total {}\n",
                "# HELP vitifield_ml_yield_cv_r2 Coeficiente de determinacao R2 obtido na validacao cruzada 5-fold do modelo ML de produtividade.\n",
                "# TYPE vitifield_ml_yield_cv_r2 gauge\n",
                "vitifield_ml_yield_cv_r2 {:.4}\n",
                "# HELP vitifield_ml_yield_cv_rmse_t_ha Erro quadratico medio RMSE (t/ha) na validacao cruzada 5-fold do modelo ML de produtividade.\n",
                "# TYPE vitifield_ml_yield_cv_rmse_t_ha gauge\n",
                "vitifield_ml_yield_cv_rmse_t_ha {:.2}\n",
                "# HELP vitifield_disease_observations_total Total de observacoes epidemiologicas rotuladas em disease_observations.\n",
                "# TYPE vitifield_disease_observations_total gauge\n",
                "vitifield_disease_observations_total {}\n",
                "# HELP vitifield_ml_disease_macro_f1 F1-Score medio (macro) em validacao cruzada estratificada dos 3 classificadores de doencas e estresse.\n",
                "# TYPE vitifield_ml_disease_macro_f1 gauge\n",
                "vitifield_ml_disease_macro_f1 {:.4}\n",
                "# HELP vitifield_ml_disease_macro_roc_auc Area sob a curva ROC (macro ROC-AUC) em validacao cruzada dos 3 classificadores de doencas e estresse.\n",
                "# TYPE vitifield_ml_disease_macro_roc_auc gauge\n",
                "vitifield_ml_disease_macro_roc_auc {:.4}\n"
            ),
            uptime_s,
            self.http_requests_total.load(Ordering::Relaxed),
            self.iot_readings_ingested.load(Ordering::Relaxed),
            self.alerts_triggered_total.load(Ordering::Relaxed),
            self.vision_inferences_total.load(Ordering::Relaxed),
            self.mcp_calls_total.load(Ordering::Relaxed),
            self.sse_connections_total.load(Ordering::Relaxed),
            self.state_exports_total.load(Ordering::Relaxed),
            self.spray_plans_computed_total.load(Ordering::Relaxed),
            self.spray_windows_queries_total.load(Ordering::Relaxed),
            self.edge_batches_ingested_total.load(Ordering::Relaxed),
            self.security_audits_total.load(Ordering::Relaxed),
            self.copilot_queries_total.load(Ordering::Relaxed),
            self.copilot_streams_total.load(Ordering::Relaxed),
            self.copilot_react_steps_total.load(Ordering::Relaxed),
            self.vision_onnx_inferences_total.load(Ordering::Relaxed),
            self.vision_fallback_inferences_total.load(Ordering::Relaxed),
            self.vision_yolov8_decodes_total.load(Ordering::Relaxed),
            self.vision_analytics_computed_total.load(Ordering::Relaxed),
            self.vision_history_queries_total.load(Ordering::Relaxed),
            self.ml_yield_trains_total.load(Ordering::Relaxed),
            self.ml_yield_predictions_total.load(Ordering::Relaxed),
            self.ml_csv_imports_total.load(Ordering::Relaxed),
            self.ml_disease_trains_total.load(Ordering::Relaxed),
            self.ml_disease_predictions_total.load(Ordering::Relaxed),
            cfg!(feature = "onnx"),
            cfg!(feature = "onnx-coreml"),
            onnx_model_present,
            onnx_model_valid,
            env!("CARGO_PKG_VERSION"),
            active_backend,
            postgis_configured,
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
            ml_disease_macro_roc_auc
        )
    }
}

impl Default for AppMetrics {
    fn default() -> Self {
        Self::new()
    }
}
