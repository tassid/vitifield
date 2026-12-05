---
title: Artificial intelligence
parent: English
nav_order: 4
---

> Versão em português: [Inteligência artificial](../pt-br/inteligencia-artificial.md)

# Artificial intelligence

All of VitiField Pro's AI runs inside the server itself, in Rust, with no external machine-learning libraries and no data sent to the cloud. Models train in a few milliseconds from the local database. Only two components are optional and outside the binary: **Ollama** (language model, used by the [Copilot](copilot.md) to write answers) and **ONNX Runtime** (vision neural network).

| Engine | File | What it answers |
|---|---|---|
| Yield prediction | `src/services/ml_yield.rs` | How many t/ha each parcel should harvest, with a 90% interval |
| Disease and stress risk | `src/services/ml_disease.rs` | Probability of downy mildew, apple scab and water deficit in the next 72 h |
| Lab and what-if | `src/services/ml_lab.rs` | Quality of each model and what happens under a weather scenario |
| Sensor anomalies | `src/services/ml_anomaly.rs` | Which stations are faulty and how far to trust each one |
| Cited search (RAG) | `src/services/rag.rs`, `rag_kb.rs` | Passages from the knowledge base and farm records that answer a question |
| Computer vision | `src/services/vision.rs`, `onnx_engine.rs`, `vision_analytics.rs` | Bunches and lesions in a photo, estimated yield and severity |
| Diagnostic | `src/controllers/ai_status.rs` | Whether local AI is ready and what is missing |

## Yield prediction

**How it works.** Combines a Ridge regression (linear regression with a penalty that prevents overreaction) with shallow decision trees trained in sequence (gradient boosting). Features include growing degree days, chill hours versus the cultivar requirement, NDVI, soil moisture, rain and disease severity. 5-fold cross-validation always tests the model on seasons it has not seen, and the 90% interval is conformal (calibrated on the real validation errors). Outside the range of the training data the result is flagged as an extrapolation.

**Data.** Table `harvest_history`. Import real harvests with `POST /api/v1/ml/import-history-csv` (separator `;` or `,`, decimal comma accepted); the model retrains immediately.

**Usage.**

```bash
curl "http://127.0.0.1:8080/api/v1/ml/yield/predict?parcel_id=p1"
```

**Measured on v7.0.0:** R² 0.9955 and mean error 0.89 t/ha in 5 folds, on the 30 sample seasons.

## 72-hour disease and stress risk

**How it works.** Three L2-penalized logistic regressions fitted by IRLS, one per target (grape downy mildew, apple scab, water deficit). Probabilities are calibrated with Platt's method, so a 70% risk really happens in about 7 out of 10 similar cases. Each prediction comes with the contribution of every feature (additive explanation).

**Data.** Table `disease_observations` (90 sample observations). New labeled observations go in through `POST /api/v1/ml/disease/observations` and trigger retraining.

```bash
curl "http://127.0.0.1:8080/api/v1/ml/predict-disease?parcel_id=p3"
```

**Measured:** macro ROC-AUC 0.9955 (the chance that the model scores a positive case above a negative one).

## ML lab and what-if simulator

`GET /api/v1/ml/models` lists every model with metrics and a quality grade (A to D). `POST /api/v1/ml/models/retrain` retrains everything (admin or agronomist role).

The simulator applies weather and management changes to the current parcel data and returns the change in yield, tonnes, revenue and disease risk. Temperature changes growing degree days and vapor pressure deficit in a physically coupled way. Presets: `baseline`, `onda_calor` (heat wave), `primavera_chuvosa` (rainy spring), `seca_prolongada` (long drought), `inverno_ameno` (mild winter), `geada_tardia` (late frost). Free levers: `temperature_delta_c`, `humidity_delta_pct`, `rainfall_delta_pct`, `leaf_wetness_delta_h`, `soil_moisture_delta_pct`, `chilling_hours_delta`, `ndvi_delta`, `disease_severity_delta_pct`.

```bash
curl -X POST http://127.0.0.1:8080/api/v1/ml/what-if \
  -H 'Content-Type: application/json' \
  -d '{"preset":"onda_calor"}'
```

Without `parcel_id` it simulates the whole farm. Example measured on the demo farm: heat wave −5.33% yield; long drought −13.24%.

## Sensor anomalies

Before trusting an alert you need to trust the sensor. Without needing labels, the detector looks for:

| Type | How it is detected |
|---|---|
| `fora_faixa_plausivel` | Physically impossible value (e.g. 97% soil moisture) |
| `outlier_mad` | Robust deviation from the median (MAD) in a moving window (Hampel), removing the signal shared by the other stations |
| `pico_irreal` | Goes up and down too fast to be real |
| `salto_degrau` | Level shift that is neither rain nor a cold front (compared with the other stations) |
| `sensor_congelado` | Identical readings for too long (frozen sensor) |
| `deriva` | Slow trend against the consensus (Theil-Sen slope + Kendall tau, consistent in both halves) |
| `lacuna_transmissao` | Interval with no data (transmission gap) |

Each station gets a 0 to 100 score: `confiavel` (reliable, 90 or more), `atencao` (attention, 70 to 89) or `nao_confiavel` (unreliable). Stations below reliable raise an alert, without duplicates.

```bash
# scans the stored history (admin or agronomist)
curl -X POST http://127.0.0.1:8080/api/v1/ml/anomalies/scan \
  -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' -d '{}'
```

It also accepts up to 5,000 readings in the body (`"readings": [...]`, `"persist": false`) to check data before importing it. **Measured:** 5 of 5 injected faults found, no false alarms on clean stations, 3.9 ms for 660 readings.

## Cited search (RAG)

RAG (retrieval-augmented generation) means fetching relevant passages before answering, so the answer has sources. The index combines three origins (`sources`):

- `base`: 32 original technical texts on diseases, weather, management, nutrition and sensors (in Portuguese);
- `fazenda` (farm): parcel sheets, alerts, field log, harvests and sensor scans, always up to date;
- `documento` (document): texts added by users (`POST /api/v1/rag/documents`, admin or agronomist).

Search uses BM25 (the classic relevance formula that rewards rare terms) after removing accents and Portuguese stop words and reducing words to their stem. Texts are split into chunks of up to 90 words with overlap. Filters: `crop` (`uva` grape or `maca` apple), `parcel_id`, `top_k` (1 to 20).

```bash
curl -X POST http://127.0.0.1:8080/api/v1/rag/search -H 'Content-Type: application/json' \
  -d '{"query":"quantas horas de molhamento a sarna precisa","top_k":3}'
```

**Measured:** on 20 questions with known answers, the right document ranked 1st in 90% and in the top 3 in 100%; 115 µs per search.

## Computer vision

`POST /api/v1/vision/analyze?parcel_id=p1` receives the bytes of a JPEG or PNG photo (or `use_sample=true` for a synthetic image) and returns detections, bunches or fruits per plant, kg/plant, cultivar-calibrated t/ha and leaf severity on the Horsfall-Barratt scale (12 grades). `POST /api/v1/vision/annotate` returns the photo with the boxes drawn.

With `--features onnx` and the file `models/vitifield_wgisd.onnx`, detection uses the YOLOv8 network (accelerated by CoreML on a Mac). The decoder accepts the `[1, 4+C, N]` and `[1, N, 4+C]` layouts, reverses the letterbox (bands added to make the photo square) and removes duplicate boxes with NMS. Without the model, a Rust fallback engine keeps the route working and the result states which engine was used. **Measured:** 0-pixel error when rebuilding boxes and 0.03 ms to decode 8,400 anchors.

## Local AI diagnostic

`GET /api/v1/ai/status` shows platform, Ollama and downloaded models, ONNX/CoreML, model metrics, RAG index, last sensor scan and the number of MCP tools, with a weighted readiness score:

| Item | Weight |
|---|---|
| Server and database | 10 |
| ML models graded A | 20 |
| RAG index | 15 |
| Ollama reachable | 20 |
| Language model downloaded | 15 |
| ONNX vision model | 10 |
| Sensor scan done | 10 |

90 or more = `pronto` (ready), 60 or more = `parcial` (partial), below = `basico` (basic). Each pending item comes with the action to fix it. Use `?probe=false` to skip the network probe of Ollama (answers in under 1 ms). In the map, the same panel appears in the **IA & Modelos ML** tab.

## Limitations

- Sample data (harvests, observations, readings) is for demonstration; real metrics for each farm appear after importing its own history.
- The knowledge base and Copilot answers are in Portuguese.
- The figures above were measured on Windows without Ollama; the local language-model path was not measured.
