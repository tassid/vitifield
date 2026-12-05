---
title: Métricas Prometheus
parent: Português
nav_order: 13
---

> English version: [Prometheus metrics](../en/metrics.md)

# Métricas Prometheus

`GET /metrics` publica **61 métricas** no formato texto do Prometheus. Contadores (`counter`) só aumentam desde que o servidor subiu; medidores (`gauge`) mostram o valor atual. Exemplo de configuração de raspagem:

```yaml
scrape_configs:
  - job_name: vitifield
    metrics_path: /metrics
    static_configs:
      - targets: ['127.0.0.1:8080']
```

| Métrica | Tipo | Significado |
|---|---|---|
| `vitifield_uptime_seconds` | gauge | Tempo de execução contínuo do servidor Rust. |
| `vitifield_http_requests_total` | counter | Total de requisições HTTP atendidas. |
| `vitifield_iot_readings_ingested_total` | counter | Total de leituras IoT ESP32 ingeridas. |
| `vitifield_alerts_triggered_total` | counter | Total de alertas agronômicos disparados. |
| `vitifield_vision_inferences_total` | counter | Total de análises de visão computacional. |
| `vitifield_mcp_calls_total` | counter | Total de chamadas JSON-RPC ao servidor MCP. |
| `vitifield_sse_connections_total` | counter | Total de conexões SSE em tempo real abertas. |
| `vitifield_state_exports_total` | counter | Total de exportações completas de estado JSON. |
| `vitifield_spray_plans_computed_total` | counter | Total de planos de calda calculados. |
| `vitifield_spray_windows_queries_total` | counter | Total de consultas de janelas climáticas antideriva 72h. |
| `vitifield_edge_batches_ingested_total` | counter | Total de lotes offline MQTT/LoRaWAN ingeridos pela ponte Edge. |
| `vitifield_security_audits_total` | counter | Total de auditorias de segurança executadas. |
| `vitifield_copilot_queries_total` | counter | Total de consultas respondidas pelo Copiloto Agronômico IA. |
| `vitifield_copilot_streams_total` | counter | Total de sessões de streaming SSE abertas no Copiloto Agronômico IA. |
| `vitifield_copilot_react_steps_total` | counter | Total de passos ReAct (ferramentas MCP encadeadas) executados pelo Copiloto IA. |
| `vitifield_vision_onnx_inferences_total` | counter | Total de inferências neurais executadas via ONNX Runtime (crate ort). |
| `vitifield_vision_fallback_inferences_total` | counter | Total de análises de visão executadas em fallback determinístico Rust. |
| `vitifield_vision_yolov8_decodes_total` | counter | Total de decodificações de tensores YOLOv8 (unletterbox + NMS IoU). |
| `vitifield_vision_analytics_computed_total` | counter | Total de cálculos agronômicos de produtividade e escala Horsfall-Barratt executados. |
| `vitifield_vision_history_queries_total` | counter | Total de consultas ao histórico temporal comparativo de visão computacional. |
| `vitifield_ml_yield_trains_total` | counter | Total de treinos/validacoes cruzadas 5-fold do motor ML de produtividade (Ridge + GBDS). |
| `vitifield_ml_yield_predictions_total` | counter | Total de previsões de produtividade (t/ha + IC 90%) executadas pelo motor ML. |
| `vitifield_ml_csv_imports_total` | counter | Total de importações CSV de safras históricas (harvest_history). |
| `vitifield_ml_disease_trains_total` | counter | Total de treinos/validacoes CV do classificador probabilístico ML de doenças (Logística L2 + Platt). |
| `vitifield_ml_disease_predictions_total` | counter | Total de previsões probabilísticas 72h de míldio, sarna e déficit hídrico executadas. |
| `vitifield_onnx_engine_info` | gauge | Metadados do motor neural ONNX Runtime e suporte CoreML compilados. |
| `vitifield_build_info` | gauge | Metadados da compilação nativa Rust do VitiField Pro. |
| `vitifield_storage_backend_info` | gauge | Informações do repositório dual-backend ativo. |
| `vitifield_parcels_total` | gauge | Número atual de parcelas cadastradas. |
| `vitifield_alerts_active` | gauge | Número de alertas agronômicos ativos não resolvidos. |
| `vitifield_field_logs_total` | gauge | Total de operações registradas no caderno de campo. |
| `vitifield_properties_total` | gauge | Número atual de propriedades rurais cadastradas. |
| `vitifield_iot_keys_active` | gauge | Número de chaves de API IoT ativas (SHA-256). |
| `vitifield_audit_logs_total` | gauge | Total de eventos registrados na trilha de auditoria. |
| `vitifield_spray_plans_saved` | gauge | Número de planos de calda persistidos no banco. |
| `vitifield_edge_nodes_total` | gauge | Número de nos Hardware Edge (LoRaWAN AU915 / MQTT) monitorados. |
| `vitifield_vision_logs_total` | gauge | Número total de inspeções de visão computacional armazenadas no histórico. |
| `vitifield_harvest_history_total` | gauge | Número total de registros históricos de safra armazenados em harvest_history. |
| `vitifield_ml_yield_cv_r2` | gauge | Coeficiente de determinação R2 obtido na validação cruzada 5-fold do modelo ML de produtividade. |
| `vitifield_ml_yield_cv_rmse_t_ha` | gauge | Erro quadrático médio RMSE (t/ha) na validação cruzada 5-fold do modelo ML de produtividade. |
| `vitifield_disease_observations_total` | gauge | Total de observações epidemiológicas rotuladas em disease_observations. |
| `vitifield_ml_disease_macro_f1` | gauge | F1-Score médio (macro) em validação cruzada estratificada dos 3 classificadores de doenças e estresse. |
| `vitifield_ml_disease_macro_roc_auc` | gauge | Área sob a curva ROC (macro ROC-AUC) em validação cruzada dos 3 classificadores de doenças e estresse. |
| `vitifield_ml_whatif_simulations_total` | counter | Total de simulações What-If (cenários climáticos) executadas no Laboratório de ML. |
| `vitifield_ml_models_catalog_queries_total` | counter | Total de consultas ao catálogo de modelos ML (/api/v1/ml/models). |
| `vitifield_ml_models_retrains_total` | counter | Total de re-treinos em lote de todos os modelos ML (/api/v1/ml/models/retrain). |
| `vitifield_ml_whatif_runs_stored` | gauge | Número de simulações What-If persistidas em ml_whatif_runs. |
| `vitifield_ml_anomaly_scans_total` | counter | Total de varreduras de anomalias IoT (MAD, pico, congelamento, deriva). |
| `vitifield_ml_anomalies_detected_total` | counter | Total de anomalias de sensores detectadas em varreduras. |
| `vitifield_ml_anomaly_alerts_total` | counter | Total de alertas de sensor não confiável gerados pelas varreduras. |
| `vitifield_rag_searches_total` | counter | Total de buscas BM25 no RAG agronômico local. |
| `vitifield_rag_documents_ingested_total` | counter | Total de documentos adicionados ao índice RAG. |
| `vitifield_rag_index_rebuilds_total` | counter | Total de reconstruções do índice BM25. |
| `vitifield_copilot_rag_citations_total` | counter | Total de citações RAG injetadas no Copiloto IA. |
| `vitifield_ai_status_queries_total` | counter | Total de consultas ao painel de diagnóstico de IA (/api/v1/ai/status). |
| `vitifield_ai_ollama_probes_total` | counter | Total de sondagens do servidor Ollama local. |
| `vitifield_ml_anomaly_scans_stored` | gauge | Número de varreduras de anomalias persistidas em ml_anomaly_scans. |
| `vitifield_iot_station_reliability_score` | gauge | Escore de confiabilidade 0-100 por estação IoT na última varredura de anomalias. |
| `vitifield_rag_index_documents` | gauge | Documentos no índice BM25 do RAG por origem. |
| `vitifield_rag_index_chunks` | gauge | Fragmentos indexados no RAG BM25. |
| `vitifield_rag_index_vocabulary` | gauge | Termos distintos (após stemmer) no índice BM25. |
