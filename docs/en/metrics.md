---
title: Prometheus metrics
parent: English
nav_order: 13
---

> Versão em português: [Métricas Prometheus](../pt-br/metricas.md)

# Prometheus metrics

`GET /metrics` publishes **61 metrics** in the Prometheus text format. Counters only increase since the server started; gauges show the current value. Example scrape configuration:

```yaml
scrape_configs:
  - job_name: vitifield
    metrics_path: /metrics
    static_configs:
      - targets: ['127.0.0.1:8080']
```

| Metric | Type | Meaning |
|---|---|---|
| `vitifield_uptime_seconds` | gauge | Continuous uptime of the Rust server. |
| `vitifield_http_requests_total` | counter | HTTP requests served. |
| `vitifield_iot_readings_ingested_total` | counter | ESP32 IoT readings ingested. |
| `vitifield_alerts_triggered_total` | counter | Agronomic alerts triggered. |
| `vitifield_vision_inferences_total` | counter | Computer vision analyses. |
| `vitifield_mcp_calls_total` | counter | JSON-RPC calls to the MCP server. |
| `vitifield_sse_connections_total` | counter | Real-time SSE connections opened. |
| `vitifield_state_exports_total` | counter | Full JSON state exports. |
| `vitifield_spray_plans_computed_total` | counter | Tank-mix plans computed. |
| `vitifield_spray_windows_queries_total` | counter | 72 h anti-drift window queries. |
| `vitifield_edge_batches_ingested_total` | counter | Offline MQTT/LoRaWAN batches ingested from the edge bridge. |
| `vitifield_security_audits_total` | counter | Security audits run. |
| `vitifield_copilot_queries_total` | counter | Queries answered by the AI Copilot. |
| `vitifield_copilot_streams_total` | counter | Copilot SSE streaming sessions opened. |
| `vitifield_copilot_react_steps_total` | counter | ReAct steps (chained MCP tools) run by the Copilot. |
| `vitifield_vision_onnx_inferences_total` | counter | Neural inferences run through ONNX Runtime. |
| `vitifield_vision_fallback_inferences_total` | counter | Vision analyses run in the deterministic Rust fallback. |
| `vitifield_vision_yolov8_decodes_total` | counter | YOLOv8 tensor decodes (unletterbox + NMS). |
| `vitifield_vision_analytics_computed_total` | counter | Yield and Horsfall-Barratt computations. |
| `vitifield_vision_history_queries_total` | counter | Vision history queries. |
| `vitifield_ml_yield_trains_total` | counter | 5-fold trainings of the yield model. |
| `vitifield_ml_yield_predictions_total` | counter | Yield predictions (t/ha + 90% interval). |
| `vitifield_ml_csv_imports_total` | counter | Harvest history CSV imports. |
| `vitifield_ml_disease_trains_total` | counter | Disease classifier trainings. |
| `vitifield_ml_disease_predictions_total` | counter | 72 h disease/stress predictions. |
| `vitifield_onnx_engine_info` | gauge | ONNX Runtime engine and CoreML build metadata. |
| `vitifield_build_info` | gauge | Native Rust build metadata. |
| `vitifield_storage_backend_info` | gauge | Active dual-backend repository information. |
| `vitifield_parcels_total` | gauge | Current number of parcels. |
| `vitifield_alerts_active` | gauge | Active unresolved agronomic alerts. |
| `vitifield_field_logs_total` | gauge | Field log operations recorded. |
| `vitifield_properties_total` | gauge | Current number of farms. |
| `vitifield_iot_keys_active` | gauge | Active IoT API keys (SHA-256). |
| `vitifield_audit_logs_total` | gauge | Audit trail events. |
| `vitifield_spray_plans_saved` | gauge | Tank-mix plans stored. |
| `vitifield_edge_nodes_total` | gauge | Monitored edge nodes (LoRaWAN AU915 / MQTT). |
| `vitifield_vision_logs_total` | gauge | Stored vision inspections. |
| `vitifield_harvest_history_total` | gauge | Harvest history records. |
| `vitifield_ml_yield_cv_r2` | gauge | 5-fold cross-validated R2 of the yield model. |
| `vitifield_ml_yield_cv_rmse_t_ha` | gauge | 5-fold cross-validated RMSE (t/ha) of the yield model. |
| `vitifield_disease_observations_total` | gauge | Labeled disease observations. |
| `vitifield_ml_disease_macro_f1` | gauge | Macro F1 of the 3 disease/stress classifiers in cross-validation. |
| `vitifield_ml_disease_macro_roc_auc` | gauge | Macro ROC-AUC of the 3 disease/stress classifiers in cross-validation. |
| `vitifield_ml_whatif_simulations_total` | counter | What-if simulations run. |
| `vitifield_ml_models_catalog_queries_total` | counter | Model catalog queries (/api/v1/ml/models). |
| `vitifield_ml_models_retrains_total` | counter | Batch retrains of all ML models. |
| `vitifield_ml_whatif_runs_stored` | gauge | What-if simulations stored. |
| `vitifield_ml_anomaly_scans_total` | counter | IoT anomaly scans. |
| `vitifield_ml_anomalies_detected_total` | counter | Sensor anomalies detected. |
| `vitifield_ml_anomaly_alerts_total` | counter | Unreliable-sensor alerts generated. |
| `vitifield_rag_searches_total` | counter | BM25 searches in the local RAG. |
| `vitifield_rag_documents_ingested_total` | counter | Documents added to the RAG index. |
| `vitifield_rag_index_rebuilds_total` | counter | BM25 index rebuilds. |
| `vitifield_copilot_rag_citations_total` | counter | RAG citations injected into Copilot answers. |
| `vitifield_ai_status_queries_total` | counter | AI diagnostic panel queries (/api/v1/ai/status). |
| `vitifield_ai_ollama_probes_total` | counter | Probes of the local Ollama server. |
| `vitifield_ml_anomaly_scans_stored` | gauge | Anomaly scans stored. |
| `vitifield_iot_station_reliability_score` | gauge | 0-100 reliability score per IoT station in the last scan. |
| `vitifield_rag_index_documents` | gauge | Documents in the BM25 index per source. |
| `vitifield_rag_index_chunks` | gauge | Chunks indexed in the BM25 RAG. |
| `vitifield_rag_index_vocabulary` | gauge | Distinct terms (after stemming) in the BM25 index. |
