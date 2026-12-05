---
title: REST API
parent: English
nav_order: 6
---

> Versão em português: [API REST](../pt-br/api-rest.md)

# REST API

The server exposes **93 HTTP operations** on 80 paths, all described in the OpenAPI 3.1 specification served at `GET /api/v1/openapi.json` and in the interactive explorer at `GET /docs`. This page was generated from that specification, extracted from the running v7.0.0 binary.

## Authentication

Routes marked **JWT** require the header `Authorization: Bearer <token>`, obtained from `POST /api/v1/auth/login` (valid for 24 hours). Sensor ingestion routes also accept `X-API-Key: <station key>`. The required role (admin, agronomist or grower) is stated in the description when a route is restricted. **Public** routes are read or compute-only and do not write sensitive data.

```bash
TOKEN=$(curl -s -X POST http://127.0.0.1:8080/api/v1/auth/login \
  -H 'Content-Type: application/json' \
  -d '{"email":"admin@vitifield.local","password":"vitifield2026"}' | jq -r .token)
curl -H "Authorization: Bearer $TOKEN" http://127.0.0.1:8080/api/v1/auth/me
```

Common error codes: `400` invalid parameter, `401` missing or invalid token, `403` role not allowed, `404` not found, `409` duplicate, `429` per-IP rate limit exceeded (with `Retry-After`).

## Routes by area

### Governance & IoT keys

| Method | Path | Access | Description |
|---|---|---|---|
| `GET` | `/api/v1/admin/api-keys` | JWT | Lists per-station IoT key metadata, never the hash or secret (admin or agronomist) |
| `POST` | `/api/v1/admin/api-keys` | JWT | Creates a high-entropy station key, stores only its SHA-256 and returns the secret once (admin) |
| `POST` | `/api/v1/admin/api-keys/{id}/revoke` | JWT | Revokes a station key immediately (also DELETE /api/v1/admin/api-keys/{id}) (admin) |

### Governance & audit

| Method | Path | Access | Description |
|---|---|---|---|
| `GET` | `/api/v1/admin/audit-logs` | JWT | Immutable audit trail (SHA-256 chain) with automatic chain_valid check (admin or agronomist) |

### Administration & backup

| Method | Path | Access | Description |
|---|---|---|---|
| `POST` | `/api/v1/admin/backup` | JWT | Atomic online SQLite snapshot (VACUUM INTO) (admin) |
| `GET` | `/api/v1/admin/backups` | JWT | Lists backup snapshots on disk (admin) |

### Dual-backend storage

| Method | Path | Access | Description |
|---|---|---|---|
| `GET` | `/api/v1/admin/export-state` | JWT | Exports a full sanitized JSON snapshot with deterministic SHA-256 checksum (admin) |
| `POST` | `/api/v1/admin/storage/postgis/check` | JWT | Checks real connectivity to PostgreSQL/PostGIS (handshake, version, PostGIS extension, tables) |
| `POST` | `/api/v1/admin/storage/postgis/migrate` | JWT | Dry-runs or idempotently applies infra/migrations/postgis.sql tracked by SHA-256 in schema_migrations (admin) |
| `GET` | `/api/v1/admin/storage/status` | JWT | Dual-backend repository diagnosis (SQLite + PostgreSQL/PostGIS adapter, table counts, migration plan) |

### Security & readiness

| Method | Path | Access | Description |
|---|---|---|---|
| `GET` | `/api/v1/admin/security-audit` | JWT | Security and production-readiness audit (JWT, IoT keys, SQLite integrity, audit chain, RBAC, headers, PostGIS, ONNX) |

### AI Copilot & models

| Method | Path | Access | Description |
|---|---|---|---|
| `GET` | `/api/v1/ai/providers` | Public | Detects available AI providers (Ollama, OpenAI-compatible, local MCP router, ONNX) |
| `POST` | `/api/v1/copilot/chat` | Public | Sends a question to the AI Copilot (ReAct multi-tool orchestration, evidence cards, citations) and stores it |
| `DELETE` | `/api/v1/copilot/history` | Public | Clears the messages of a Copilot session |
| `GET` | `/api/v1/copilot/history` | Public | Lists the messages of a Copilot session |
| `POST` | `/api/v1/copilot/stream` | Public | Server-Sent Events stream of the Copilot: session_start, thought, tool_start, tool_result, citations, final |

### Local AI

| Method | Path | Access | Description |
|---|---|---|---|
| `GET` | `/api/v1/ai/status` | Public | Local AI diagnostic panel: platform, Ollama and models, ONNX/CoreML, ML accuracy, RAG index, last sensor scan, readiness 0-100 |

### Automatic alerts

| Method | Path | Access | Description |
|---|---|---|---|
| `GET` | `/api/v1/alerts` | Public | Lists agronomic alerts (frost, downy mildew, apple scab, water deficit) |
| `POST` | `/api/v1/alerts/{id}/resolve` | Public | Marks an alert as resolved and notifies via SSE |

### JWT authentication

| Method | Path | Access | Description |
|---|---|---|---|
| `POST` | `/api/v1/auth/login` | Public | Authenticates a user and issues an HS256 JWT valid for 24 h |
| `GET` | `/api/v1/auth/me` | JWT | Returns the claims of the authenticated session |
| `POST` | `/api/v1/auth/register` | Public | Registers a user (admin, agronomist or grower) and returns an HS256 JWT; creating admin or agronomist requires an admin JWT |

### Economics & ROI simulator

| Method | Path | Access | Description |
|---|---|---|---|
| `POST` | `/api/v1/economics/simulate` | Public | Estimates revenue, VRA tank-mix savings, payback and ROI of the ESP32 station on a free cloud tier |

### Real time (SSE)

| Method | Path | Access | Description |
|---|---|---|---|
| `GET` | `/api/v1/events/stream` | Public | Server-Sent Events stream with critical alerts and parcel updates in real time |

### Field log

| Method | Path | Access | Description |
|---|---|---|---|
| `GET` | `/api/v1/field-logs` | Public | Lists field operations and checks the pre-harvest interval (PHI) |
| `POST` | `/api/v1/field-logs` | JWT | Records a field operation (spraying, pruning, irrigation, harvest) with PHI control |

### Geospatial engine

| Method | Path | Access | Description |
|---|---|---|---|
| `POST` | `/api/v1/geo/analyze` | Public | Analyzes GeoJSON, KML 2.2 or WKT POLYGON: geodesic area (ha), perimeter (m), centroid and overlaps |
| `GET` | `/api/v1/geo/locate` | Public | Finds the parcel that contains a GPS point (ray casting) or the nearest one with Haversine distance |
| `POST` | `/api/v1/parcels/import-spatial` | JWT | Imports one or more parcels from GeoJSON, KML or WKT with real area and SSE notification |
| `GET` | `/api/v1/parcels/{id}/zones` | Public | Splits the parcel into a grid of VRA sub-zones (rows x cols) as GeoJSON |

### System

| Method | Path | Access | Description |
|---|---|---|---|
| `GET` | `/api/v1/health` | Public | Health check, version, ONNX status and parcel/alert counts |
| `GET` | `/api/v1/openapi.json` | Public | OpenAPI 3.1 specification in JSON |

### Hardware Edge v2

| Method | Path | Access | Description |
|---|---|---|---|
| `POST` | `/api/v1/iot/edge/batch` | X-API-Key or JWT | Batch ingestion (1..200 items) to drain the offline buffer of the MQTT-to-HTTP bridge |
| `POST` | `/api/v1/iot/edge/codec` | Public | Encodes/decodes the 10-byte AU915 payload bit by bit with Semtech time-on-air (SF7..SF12) and battery life |
| `GET` | `/api/v1/iot/edge/nodes` | Public | Lists LoRaWAN AU915 edge nodes and MQTT gateways with RSSI/SNR, link quality, 18650 battery and offline replays |
| `GET` | `/api/v1/iot/edge/provision` | Public | Generates a provisioning kit (AU915 sub-band 2, firmware defines, bridge .env, ChirpStack codec, Mosquitto command) |

### ESP32 IoT telemetry

| Method | Path | Access | Description |
|---|---|---|---|
| `GET` | `/api/v1/iot/export.csv` | Public | Exports the IoT telemetry history as CSV for Excel/LibreOffice |
| `GET` | `/api/v1/iot/readings` | Public | Lists historical IoT readings (optional ?parcel_id=p1&limit=50) |
| `POST` | `/api/v1/iot/readings` | X-API-Key or JWT | Ingests an ESP32 reading, triggers automatic alerts and broadcasts via SSE |

### LoRaWAN IoT telemetry

| Method | Path | Access | Description |
|---|---|---|---|
| `POST` | `/api/v1/iot/lorawan` | X-API-Key or JWT | Decodes a LoRaWAN webhook (TTN v3, ChirpStack v4 or 10-byte AU915 Base64/Hex), stores it and triggers alerts |

### Agrometeorology

| Method | Path | Access | Description |
|---|---|---|---|
| `POST` | `/api/v1/meteo/import-csv` | Public | Imports a CSV from your own weather station and computes all indices |
| `GET` | `/api/v1/meteo/live` | Public | Live Open-Meteo query with chill hours, Utah, cold-night index, GDD, frost, downy mildew and scab |

### Seasonal agrometeorology

| Method | Path | Access | Description |
|---|---|---|---|
| `GET` | `/api/v1/meteo/season-chill` | Public | Seasonal chill tracker (May to September) via Open-Meteo Archive + SQLite cache + labeled synthetic fallback |
| `GET` | `/api/v1/meteo/season-chill/compare` | Public | Compares winter chill accumulation across 2 to 5 seasons (e.g. ?years=2024,2025) |
| `POST` | `/api/v1/meteo/season-chill/evaluate` | Public | Computes the dormancy tracker from an hourly series or CSV of your own station |

### AI lab

| Method | Path | Access | Description |
|---|---|---|---|
| `GET` | `/api/v1/ml/anomalies` | Public | Unsupervised IoT sensor anomalies (robust MAD/Hampel, spike, step, frozen sensor, Theil-Sen drift, gaps) and reliability per station |
| `POST` | `/api/v1/ml/anomalies/scan` | JWT | Runs an anomaly scan over stored readings (persists and creates alerts) or over up to 5000 inline readings (admin or agronomist) |
| `GET` | `/api/v1/ml/anomalies/scans` | Public | History of stored anomaly scans |
| `GET` | `/api/v1/ml/models` | Public | Catalog of AI models with validation metrics, quality grade and training time |
| `POST` | `/api/v1/ml/models/retrain` | JWT | Retrains all ML models and returns training times in ms (admin or agronomist) |
| `POST` | `/api/v1/ml/what-if` | Public | What-if simulator of weather and agronomic scenarios on live parcel data (GDD and VPD physically coupled) |
| `GET` | `/api/v1/ml/what-if/presets` | Public | Lists preset scenarios, lever limits and physical couplings |
| `GET` | `/api/v1/ml/what-if/runs` | Public | History of stored what-if simulations (ml_whatif_runs) |

### Predictive machine learning

| Method | Path | Access | Description |
|---|---|---|---|
| `GET` | `/api/v1/ml/disease/observations` | Public | Lists labeled field observations and prevalence per target |
| `POST` | `/api/v1/ml/disease/observations` | JWT | Records a labeled observation and retrains the classifier suite (admin or agronomist) |
| `POST` | `/api/v1/ml/import-history-csv` | JWT | Imports a harvest CSV (';' or ',' and decimal comma) and retrains the yield model |
| `GET` | `/api/v1/ml/predict-disease` | Public | Calibrated 72 h probabilities of downy mildew, scab and water deficit with additive explanation for a parcel |
| `POST` | `/api/v1/ml/predict-disease` | Public | 72 h disease/stress risk with weather overrides on a parcel or a free feature vector |
| `POST` | `/api/v1/ml/train-disease` | Public | Trains and stratified K-fold validates the 3 disease/stress classifiers (downy mildew, scab, water deficit) |
| `GET` | `/api/v1/ml/yield/history` | Public | Lists harvest records (harvest_history) with filters, per-season summary and CSV template |
| `GET` | `/api/v1/ml/yield/predict` | Public | Predicts yield (t/ha, tonnes, 90% conformal interval, additive explanation) for one parcel or all |
| `POST` | `/api/v1/ml/yield/predict` | Public | Predicts yield from a custom feature vector or overrides on a parcel |
| `POST` | `/api/v1/ml/yield/train` | Public | Trains and 5-fold validates the yield engine (Ridge L2 + Gradient Boosted Decision Stumps): R2, MAE, RMSE, importance |

### VitiGEOSS optimizer

| Method | Path | Access | Description |
|---|---|---|---|
| `POST` | `/api/v1/optimizer/schedule` | Public | First Fit + Local Search in Rust balancing deadline, cost and environmental impact |

### WebGIS parcels

| Method | Path | Access | Description |
|---|---|---|---|
| `GET` | `/api/v1/parcels` | Public | Lists parcels (optional ?property_id=) with GeoJSON geometry, NDVI/NDRE, chill requirement and 3D estimate |
| `POST` | `/api/v1/parcels` | JWT | Creates a parcel and broadcasts the SSE event parcel_created |
| `DELETE` | `/api/v1/parcels/{id}` | JWT | Deletes a parcel (admin or agronomist) |
| `GET` | `/api/v1/parcels/{id}` | Public | Full details of one parcel |

### Reports

| Method | Path | Access | Description |
|---|---|---|---|
| `GET` | `/api/v1/parcels/{id}/report` | Public | Printable HTML agronomic dossier with indicators, prescription and telemetry |

### VRA prescription

| Method | Path | Access | Description |
|---|---|---|---|
| `GET` | `/api/v1/prescriptions/{id}/geojson` | Public | Exports the variable-rate map as RFC 7946 GeoJSON |
| `GET` | `/api/v1/prescriptions/{id}/kml` | Public | Exports the VRA prescription as KML 2.2 for Google Earth Pro and QGIS |

### Multi-property

| Method | Path | Access | Description |
|---|---|---|---|
| `GET` | `/api/v1/properties` | Public | Lists farms with parcel count, cultivated area and active IoT keys |
| `POST` | `/api/v1/properties` | JWT | Creates a farm (admin or agronomist) and writes it to the audit trail |
| `DELETE` | `/api/v1/properties/{id}` | JWT | Deletes a farm with no linked parcels (admin) |
| `GET` | `/api/v1/properties/{id}` | Public | Farm details and its parcels |
| `PUT` | `/api/v1/properties/{id}` | JWT | Updates farm data (admin or agronomist) |

### Agronomic RAG

| Method | Path | Access | Description |
|---|---|---|---|
| `GET` | `/api/v1/rag/documents` | Public | Lists documents added by users to the knowledge base |
| `POST` | `/api/v1/rag/documents` | JWT | Adds a document (protocol, report, recommendation) to the RAG index with immediate reindexing (admin or agronomist) |
| `DELETE` | `/api/v1/rag/documents/{id}` | JWT | Removes a document from the RAG index (admin) |
| `GET` | `/api/v1/rag/index` | Public | BM25 index statistics (documents per source, chunks, vocabulary, build time, parameters) |
| `POST` | `/api/v1/rag/search` | Public | Local BM25 search over the knowledge base and live farm records, with citations |

### Satellite

| Method | Path | Access | Description |
|---|---|---|---|
| `GET` | `/api/v1/satellite/scenes` | Public | Searches Sentinel-2 L2A scenes in the Copernicus Data Space STAC API and generates a GEE script |

### Spraying & tank mix

| Method | Path | Access | Description |
|---|---|---|---|
| `POST` | `/api/v1/spray/plan` | Public | Computes a tank-mix plan (VRA sub-zones, TRV or uniform), full/partial tanks, mixing order, PHI, cost and 72 h windows |
| `GET` | `/api/v1/spray/plans` | Public | Lists saved tank-mix plans (optional ?parcel_id=) |
| `GET` | `/api/v1/spray/windows` | Public | Classifies hourly drift-free spraying windows (72 h forecast, Delta-T, dew point, VPD, offline fallback) as green/yellow/red |

### Computer vision

| Method | Path | Access | Description |
|---|---|---|---|
| `POST` | `/api/v1/vision/analyze` | Public | Detects bunches/fruits and leaf lesions via ONNX Runtime (YOLOv8, CoreML on Apple Silicon) or Rust fallback, converting to yield |
| `POST` | `/api/v1/vision/annotate` | Public | Returns an annotated PNG with bounding boxes and X-Vision-Backend, X-Yield-Est-T-Ha and X-HB-Grade headers |
| `GET` | `/api/v1/vision/calibration` | Public | Agronomic calibration table per cultivar, training-system factors and the 12-grade Horsfall-Barratt scale |
| `GET` | `/api/v1/vision/history` | Public | Time history of vision inspections per parcel/farm with yield and Horsfall-Barratt trends |
| `POST` | `/api/v1/vision/onnx/decode-test` | Public | Runs the full YOLOv8 tensor decoder ([1,5,8400], [1,4+C,N] or [1,N,4+C]) with letterbox reversal and NMS |
| `GET` | `/api/v1/vision/onnx/status` | Public | Diagnoses the ONNX Runtime engine (ort feature, CoreML, ModelProto validation, SHA-256, dylib, session) |

### Native MCP server

| Method | Path | Access | Description |
|---|---|---|---|
| `POST` | `/mcp` | Public | JSON-RPC 2.0 endpoint exposing the MCP tools (tools/list, tools/call) |

### Prometheus observability

| Method | Path | Access | Description |
|---|---|---|---|
| `GET` | `/metrics` | Public | Operational metrics in Prometheus format |
