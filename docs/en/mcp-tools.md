---
title: MCP tools
parent: English
nav_order: 7
---

> Versão em português: [Ferramentas MCP](../pt-br/ferramentas-mcp.md)

# MCP tools

MCP (Model Context Protocol) is the open standard that lets AI assistants call a system's tools. VitiField Pro ships a native MCP server with **44 tools**, available in two ways:

- **HTTP:** `POST /mcp` with JSON-RPC 2.0 (`tools/list` and `tools/call`).
- **Standard input/output:** `vitifield-rs --mcp-stdio`, used by Claude Desktop and other local clients. In this mode standard output carries protocol messages only; logs go to standard error.

The built-in Copilot uses these same tools to answer questions. Tool names are in Portuguese because they are part of the protocol contract.

## Example

```bash
curl -s -X POST http://127.0.0.1:8080/mcp -H 'Content-Type: application/json' -d '{
  "jsonrpc": "2.0", "id": 1, "method": "tools/call",
  "params": {"name": "prever_risco_doencas_ml", "arguments": {"parcel_id": "p3"}}
}'
```

## Client configuration

Ready-made files live in `infra/mcp_configs/`: `claude_desktop_config.json` (Windows and Linux), `macos_claude_desktop_config.json` (Mac, direct binary or through `start_mac.sh --mcp-stdio`) and `openbot_mcp_config.json`. Copy the content into the client's configuration file, adjust the paths and restart the client.

## Full list

### Parcels and geo (7)

| Tool | What it does | Parameters |
|---|---|---|
| `listar_parcelas` | Lists all grape and apple parcels with NDVI, health, required chill hours and 3D estimate. | none |
| `criar_parcela` | Creates a new grape or apple parcel with automatic geometry. | `altitude_m`, `area_ha`*, `chilling_hours_req`, `code`*, `crop_type`*, `cultivar`*, `name`* |
| `listar_propriedades` | Lists farms with municipality, state, altitude, area, parcel count and active IoT keys; pass property_id for details. | `property_id` |
| `analisar_geometria_espacial` | Analyzes GeoJSON, KML 2.2 or WKT POLYGON: geodesic area (ha), perimeter (m), centroid, bbox and overlaps. | `content`*, `format` |
| `localizar_parcela_gps` | Finds which parcel contains a GPS point or the nearest parcel with Haversine distance in meters. | `lat`*, `lon`* |
| `gerar_prescricao_geojson` | Generates an RFC 7946 GeoJSON variable-rate FeatureCollection (spraying, irrigation, selective harvest). | `parcel_id` |
| `gerar_relatorio_parcela` | Generates a full agronomic dossier (structured summary + printable HTML) with vigor, health, VRA prescription, alerts and readings. | `parcel_id` |

### Weather and satellite (6)

| Tool | What it does | Parameters |
|---|---|---|
| `consultar_clima_ao_vivo` | Live Open-Meteo query (default location or given coordinates) computing chill hours, Utah, cold-night index, GDD, frost, downy mildew and scab. | `forecast_days`, `lat`, `lon`, `past_days` |
| `analisar_csv_estacao` | Imports a CSV series from your own weather station and returns chill hours, cold nights, GDD, frost, downy mildew and scab. | `csv_text`* |
| `rastrear_frio_sazonal` | Seasonal chill tracker (May to September) with Weinberger, Utah and Dynamic model, per cultivar and altitude-adjusted. | `altitude_m`, `lat`, `lon`, `offline`, `refresh`, `year` |
| `comparar_safras_frio` | Compares winter chill accumulation across 2 to 5 seasons, highlighting winter anomalies and dormancy fulfillment. | `altitude_m`, `lat`, `lon`, `offline`, `years` |
| `buscar_cenas_sentinel2` | Searches real Sentinel-2 L2A scenes via the Copernicus Data Space STAC API for the parcel. | `days_back`, `max_cloud`, `parcel_id` |
| `gerar_script_gee` | Generates a ready-to-run Google Earth Engine Python script (NDVI/NDRE/NDWI) for the parcel polygon. | `parcel_id` |

### IoT and edge (6)

| Tool | What it does | Parameters |
|---|---|---|
| `registrar_leitura_iot` | Stores an IoT sensor reading and triggers the automatic alert engine (frost, downy mildew, scab, water deficit). | `leaf_wetness_hours`, `parcel_id`*, `precipitation_mm`, `relative_humidity_pct`*, `soil_moisture_pct`*, `temperature_c`* |
| `exportar_iot_csv` | Exports the ESP32 station reading history as CSV. | `limit`, `parcel_id` |
| `decodificar_uplink_lorawan` | Decodes a LoRaWAN uplink (TTN v3, ChirpStack or 10-byte AU915 Base64), stores telemetry and triggers alerts. | `decoded_payload`, `device_id`, `frm_payload`, `parcel_id` |
| `codificar_decodificar_lorawan_10b` | Encodes/decodes the 10-byte AU915 frame bit by bit, with time-on-air and battery life. | `bandwidth_khz`, `battery_mah`, `frm_payload`, `hex_payload`, `leaf_wetness_hours`, `mode`, `precipitation_mm`, `relative_humidity_pct`, `rssi_dbm`, `snr_db`, `soil_moisture_pct`, `spreading_factor`, `temperature_c`, `tx_interval_sec` |
| `diagnosticar_nos_edge` | Lists edge nodes and MQTT gateways with RSSI/SNR link quality, 18650 battery voltage, packets and offline replays. | `gateway_id`, `include_provision`, `parcel_id`, `stale_after_min` |
| `gerenciar_chaves_iot` | Manages per-station IoT keys stored as SHA-256 (action list, create or revoke); create returns the plain key once. | `action`, `expires_in_days`, `include_revoked`, `key_id`, `name`, `parcel_id`, `property_id`, `station_id` |

### Field management (7)

| Tool | What it does | Parameters |
|---|---|---|
| `listar_alertas_ativos` | Lists active agronomic alerts triggered by IoT telemetry. | `only_active` |
| `registrar_manejo_campo` | Records a field operation with product, dose/ha, cost and pre-harvest interval (PHI days). | `cost_brl_ha`, `dose_per_ha`, `notes`, `operation_type`*, `parcel_id`*, `phi_days`, `product_name`*, `unit` |
| `listar_manejo_campo` | Lists Digital Field Log records with automatic pre-harvest interval status. | `limit`, `parcel_id` |
| `consultar_janelas_pulverizacao` | Classifies each of the next 72 hours as green, yellow or red for drift-free spraying (wind, RH, temperature, Delta-T, rain). | `altitude_m`, `hours`, `lat`, `lon`, `offline`, `parcel_id` |
| `planejar_calda_pulverizacao` | Computes a full tank-mix plan: VRA/TRV/uniform rate, full and partial tanks, dose per tank, mixing order, PHI and cost. | `dead_volume_l`, `include_weather_windows`, `offline`, `parcel_id`, `products`, `refill_time_min`, `safety_margin_pct`, `tank_capacity_l`, `volume_mode`, `work_rate_ha_h` |
| `otimizar_operacoes_vitigeoss` | Runs the native First Fit + Local Search optimizer balancing deadline, cost and environmental impact. | `priority` |
| `simular_margem_safra` | Simulates gross revenue, VRA tank-mix savings, losses avoided by alerts, payback and ROI of the ESP32 hardware. | `apple_price_brl_kg`, `avoided_loss_pct`, `conventional_spray_cost_brl_ha`, `esp32_nodes_count`, `grape_price_brl_kg`, `parcel_id` |

### Vision (3)

| Tool | What it does | Parameters |
|---|---|---|
| `diagnosticar_motor_onnx` | Diagnoses the ONNX Runtime engine (ort + CoreML), validates the .onnx protobuf header and optionally self-tests the decoder. | `conf_threshold`, `iou_threshold`, `parcel_id`, `run_decode_self_test` |
| `analisar_produtividade_e_severidade_visao` | Turns vision detections into a yield estimate (bunches or fruits per plant, kg/plant, t/ha) and Horsfall-Barratt severity. | `detected_units`, `green_canopy_coverage_pct`, `image_lesion_coverage_pct`, `lesion_spots_detected`, `occlusion_factor`, `parcel_id`, `persist_log`, `plants_in_frame`, `plants_per_ha`, `unit_weight_g` |
| `historico_comparativo_visao` | Time history of vision inspections per parcel or farm with yield and Horsfall-Barratt trends. | `limit`, `parcel_id`, `property_id` |

### ML and AI (10)

| Tool | What it does | Parameters |
|---|---|---|
| `prever_produtividade_ml` | Predicts yield (t/ha, tonnes, 90% interval, additive explanation) with the pure-Rust Ridge + GBDS engine. | `chilling_hours`, `clusters_per_plant`, `disease_severity_pct`, `gdd_accumulated`, `ndre_mean`, `ndvi_mean`, `parcel_id`, `rainfall_mm`, `soil_moisture_pct` |
| `treinar_modelo_produtividade_ml` | Trains and 5-fold validates the yield engine on harvest_history and returns R2, MAE, RMSE and feature importance. | `cv_folds`, `learning_rate`, `n_estimators`, `ridge_lambda` |
| `prever_risco_doencas_ml` | Estimates 72 h risk of grape downy mildew, apple scab and water deficit with calibrated logistic regression and explanation. | `leaf_wetness_hours_72h`, `ndre_mean`, `ndvi_mean`, `parcel_id`, `precipitation_mm_72h`, `prior_disease_pct`, `relative_humidity_pct`, `soil_moisture_pct`, `temperature_c` |
| `treinar_modelo_doencas_ml` | Trains and stratified K-fold validates the 3 disease/stress classifiers and returns F1, ROC-AUC, Brier and calibration. | `calibrate_platt`, `cv_folds`, `l2_lambda`, `max_iter` |
| `listar_modelos_ml` | Lists the farm's AI model catalog with validation metrics, quality grades and training time. | `family` |
| `simular_cenario_what_if` | Simulates weather and agronomic what-if scenarios on live parcel data: yield, tonnes, revenue and disease risk deltas. | `chilling_hours_delta`, `disease_severity_delta_pct`, `humidity_delta_pct`, `include_sensitivity`, `leaf_wetness_delta_h`, `ndvi_delta`, `parcel_id`, `preset`, `rainfall_delta_pct`, `season_days`, `soil_moisture_delta_pct`, `temperature_delta_c` |
| `detectar_anomalias_sensores` | Detects unsupervised IoT sensor anomalies (MAD/Hampel, spike, step, frozen, Theil-Sen drift, gaps) and station reliability. | `hours`, `limit`, `parcel_id`, `severity_min` |
| `buscar_conhecimento_agronomico` | BM25 search over the local agronomic RAG: knowledge base, live farm records and user documents, with citations. | `crop`, `parcel_id`, `query`*, `sources`, `top_k` |
| `perguntar_copiloto_agronomico` | Sends a simple or compound question to the multi-tool ReAct AI Copilot (Ollama, OpenAI-compatible or grounded local router). | `max_steps`, `message`*, `offline`, `parcel_id`, `provider`, `session_id` |
| `diagnosticar_ia_local` | Diagnoses the local AI stack: Apple Silicon, Ollama and models, ONNX/CoreML, ML accuracy, RAG index and next steps. | `probe_ollama` |

### Administration (5)

| Tool | What it does | Parameters |
|---|---|---|
| `auditar_seguranca_sistema` | Full security and production-readiness audit (JWT/IoT secrets, SQLite integrity, audit chain, RBAC, headers, PostGIS, ONNX). | none |
| `consultar_trilha_auditoria` | Queries the immutable audit trail (SHA-256 chain), checking chain_valid and filtering by actor, action or resource. | `action`, `actor`, `limit`, `resource_type` |
| `criar_backup_banco` | Runs an atomic online SQLite snapshot (VACUUM INTO) and returns name, path and size. | none |
| `diagnosticar_storage_dual` | Inspects the dual-backend repository (SQLite + PostgreSQL/PostGIS), table counts, migration plan and optional connectivity check. | `check_postgis`, `database_url`, `timeout_ms` |
| `exportar_estado_json` | Exports a full sanitized JSON snapshot (no password hashes or secrets) with deterministic SHA-256 checksum. | `include_season_series`, `property_id` |

Parameters marked `*` are required.
