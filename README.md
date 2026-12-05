# VitiField Pro v7.0 AI — Motor Rust + IA Local (ML, RAG, Anomalias IoT, Visão ONNX/CoreML) + Copiloto Agronômico (`vitifield-rs`)

Plataforma **100% propria e independente** de alta performance escrita em **Rust (Axum 0.8 + Tokio + Tower, organizada no padrao MVC/Service do Loco.rs)** para fruticultura de clima temperado (uva e maca), pronta para rodar em um unico binario leve na **Oracle Cloud Always Free (2026: Ampere A1 ARM — 2 OCPUs / 12 GB RAM)**.

## O que roda em um unico binario Rust (~10–25 MB RAM)

- **Tempo Real via SSE (`GET /api/v1/events/stream`):** barramento assincrono `tokio::sync::broadcast` transmitindo alertas criticos ESP32, atualizacoes de parcelas e lancamentos do caderno de campo instantaneamente para todos os navegadores conectados.
- **Observabilidade Prometheus (`GET /metrics`):** metricas nativas (`vitifield_http_requests_total`, `vitifield_iot_readings_ingested_total`, `vitifield_alerts_active`, `vitifield_mcp_calls_total`, `vitifield_sse_connections_total`) prontas para raspagem pelo Prometheus/Grafana na OCI.
- **Documentacao Interativa OpenAPI 3.1 Embutida (`GET /docs` e `GET /api/v1/openapi.json`):** explorador interativo servido diretamente pelo binario Rust sem dependencias externas.
- **Caderno de Campo Digital & Controle de Carencia (`GET/POST /api/v1/field-logs`):** registro autenticado por JWT de pulverizacoes, irrigacoes, podas, raleios e colheitas com calculo automatico da data de liberacao de colheita (`harvest_safe_after`) e flag `phi_active` (periodo de carencia fitossanitaria).
- **Simulador Economico & ROI (`POST /api/v1/economics/simulate`):** estimativa parametrizavel de receita bruta da safra, economia de calda por taxa variavel (VRA), perdas climaticas/fitossanitarias evitadas, payback em dias e ROI do hardware ESP32 (~R$ 439/no) sobre nuvem OCI Always Free (`R$ 0/mes`).
- **Autenticacao JWT HS256 + RBAC + Chave IoT (`src/auth.rs`):** contas demo (`admin@vitifield.local` / `vitifield2026`, `agronomo@vitifield.local` / `campo2026`) e `X-API-Key` (`vf_iot_demo_key_2026`).
- **Prescricoes VRA em GeoJSON RFC 7946 e KML 2.2 (Google Earth / QGIS):** `GET /api/v1/prescriptions/{id}/geojson` e `GET /api/v1/prescriptions/{id}/kml`.
- **Dossie Agronomico Imprimivel e Exportacao IoT CSV:** `GET /api/v1/parcels/{id}/report` e `GET /api/v1/iot/export.csv`.
- **Motor Agrometeorologico Nativo + Alertas Automaticos (`src/services/meteo.rs`, `src/services/alerts.rs`):** Open-Meteo ao vivo + importacao CSV de estacao propria + alertas automaticos para geada, mildio (Regra 3-10), sarna (Tabela de Mills) e deficit hidrico com webhook opcional (`VITIFIELD_ALERT_WEBHOOK_URL`).
- **Satelite Sentinel-2 STAC + Gerador Script GEE:** busca real no Copernicus Data Space e geracao de script Google Earth Engine.
- **Motor Neural ONNX Runtime / CoreML + Visao Computacional Nativa (`src/services/onnx_engine.rs`, `src/services/vision.rs`):** feature opcional `onnx` usando crate `ort` (`--features onnx` ou `--features onnx-coreml` no Apple Silicon ANE/GPU), decodificador completo de tensores YOLOv8 `[1, 5, 8400]` / `[1, 4+C, N]` / `[1, N, 4+C]` com reversao de *letterbox* 640x640 e `nms_iou` por classe, validador protobuf `onnx.ModelProto` + SHA-256, fallback deterministico transparente quando o `.onnx` nao existe, rotas `GET /api/v1/vision/onnx/status`, `POST /api/v1/vision/onnx/decode-test`, `POST /api/v1/vision/analyze` e `POST /api/v1/vision/annotate`, gerador de smoke-test ONNX (`ml_training/export_smoke_onnx.py`) e treino GPU gratuito Kaggle/Colab (`ml_training/train_wgisd_yolov8_onnx.py`).
- **Otimizador VitiGEOSS em Rust:** *First Fit + Local Search* em microssegundos.
- **Decodificador LoRaWAN / TTN v3 / ChirpStack (`POST /api/v1/iot/lorawan`):** recebe webhooks JSON ou payloads binarios compactos de 10 bytes (AU915 Brasil) em Base64, grava a telemetria, dispara alertas automaticos e transmite via SSE.
- **Rate Limiter Deslizante por IP (`src/rate_limit.rs`) e Backup Online Atomico (`POST /api/v1/admin/backup`):** protecao contra forca bruta (`429 Too Many Requests` + `Retry-After`) e snapshots consistentes do SQLite via `VACUUM INTO` sem parar o servidor.
- **Motor Geoespacial Esferico Nativo (`src/services/geo.rs`):** calculo geodesico de area (ha, com subtracao de furos internos), perimetro Haversine (m), centroide ponderado, deteccao de sobreposicao entre parcelas, localizacao GPS ponto-em-poligono (`GET /api/v1/geo/locate`), subdivisao em subzonas VRA (`GET /api/v1/parcels/{id}/zones?rows=2&cols=2`) e importacao direta de arquivos GeoJSON/CAR, KML 2.2 e WKT (`POST /api/v1/geo/analyze` e `POST /api/v1/parcels/import-spatial`).
- **Rastreador Sazonal de Horas de Frio & Dormencia (`src/services/season.rs`):** consulta historica de inverno (maio-setembro) via Open-Meteo Archive API com cache persistente SQLite (`season_chill_cache`) e fallback sintetico calibrado rotulado para modo offline; calcula Weinberger (`<= 7,2 C`), Utah Liquido/Modificado e Modelo Dinamico (`Chill Portions`, Fishman/Erez), quebra mensal, curva cumulativa, progresso percentual de dormencia por cultivar (`Chardonnay 250 HF`, `Syrah 300 HF`, `Cabernet Sauvignon 350 HF`, `Gala 600 HF`, `Fuji 750 HF`) e por parcela com ajuste adiabatico de altitude (`-0,65 C / 100 m`), alem de comparacao interanual (`GET /api/v1/meteo/season-chill/compare`) e avaliacao de serie propria (`POST /api/v1/meteo/season-chill/evaluate`).
- **Multi-Propriedade (`GET/POST/PUT/DELETE /api/v1/properties`), Gestao de Chaves IoT por Estacao com Hash SHA-256 (`GET/POST /api/v1/admin/api-keys`, `POST /api/v1/admin/api-keys/{id}/revoke`) e Trilha de Auditoria Imutavel (`GET /api/v1/admin/audit-logs`):** governanca completa com isolamento de parcelas por propriedade (`?property_id=...`), chaves de estacao ESP32/LoRaWAN com escopo opcional por parcela, expiracao e revogacao instantanea sem armazenamento de segredo em texto claro, e trilha de auditoria encadeada com verificacao criptografica SHA-256 (`chain_valid`).
- **Camada de Repositorio Dual-Backend (`src/storage/`) & Exportacao Completa de Estado JSON (`GET /api/v1/admin/export-state`):** abstrai SQLite embarcado (padrao) e adaptador PostgreSQL/PostGIS (`tokio-postgres`) com mascaramento automatico de credenciais na DSN, verificador real de conectividade (`POST /api/v1/admin/storage/postgis/check`), runner idempotente/dry-run de `infra/migrations/postgis.sql` com rastreamento SHA-256 em `schema_migrations` (`POST /api/v1/admin/storage/postgis/migrate`), diagnostico completo (`GET /api/v1/admin/storage/status`) e exportacao JSON sanitizada (zero hashes de senha ou segredos IoT) com checksum `X-Snapshot-Sha256`.
- **Calculadora Agronomica de Calda & Janela Climatica de Pulverizacao sem Deriva (`src/services/spray.rs`, `GET /api/v1/spray/windows`, `POST /api/v1/spray/plan`, `GET /api/v1/spray/plans`):** cruza subzonas VRA 2x2 (ou TRV de copa / taxa uniforme), capacidade util do tanque (descontando volume morto e margem de seguranca), receita de produtos (`per_ha`, `per_100l`, `% v/v`), separacao exata entre tanques cheios e tanque parcial final (evitando superdosagem), ordem fisico-quimica de mistura WALES/ABNT, carencia maxima (PHI) e previsao horaria de 72h via Open-Meteo (vento `< 10 km/h`, rajadas `< 15 km/h`, UR `> 55%`, temperatura `4-28 C`, chuva `< 0,1 mm`, Delta-T `<= 8 C` via Stull, ponto de orvalho e VPD) classificando cada hora em verde, amarela ou vermelha com bico recomendado e persistencia auditada (`save_plan: true` + JWT).
- **Pacote Hardware Edge v2 (`src/services/edge.rs`, `firmware/esp32_lorawan_node/`, `tools/mqtt_bridge.py`, `tools/docker-compose.edge.yml`):** firmware LoRaWAN 915 MHz AU915 Brasil Sub-Band 2 (916,8–918,2 MHz ANATEL, ESP32 + SX1276, codificador binario 10B big-endian bit-a-bit identico ao Rust + extensao opcional de bateria 12B), ponte MQTT-para-HTTP em Python com buffer persistente offline SQLite WAL (ChirpStack v4, TTN v3, Mosquitto), e 4 rotas dedicadas (`GET /api/v1/iot/edge/nodes`, `POST /api/v1/iot/edge/codec`, `POST /api/v1/iot/edge/batch`, `GET /api/v1/iot/edge/provision`) com calculadora Semtech Time-on-Air (SF7–SF12) e autonomia 18650.
- **Auditoria de Seguranca & Hardening de Producao (`src/services/security.rs`, `GET /api/v1/admin/security-audit`):** inspecao em tempo real de segredos JWT/IoT, integridade SQLite (`PRAGMA quick_check`, `journal_mode=WAL`, `foreign_keys=ON`), cadeia SHA-256 da trilha de auditoria, bloqueio de escalonamento de privilegio no auto-registro (`admin`/`agronomo` exigem JWT admin), validacao estrita de cabecalho JWT `alg: HS256`, rate limiters deslizantes limitados em memoria (cap 4.096 IPs), cabecalhos HTTP (`X-Content-Type-Options`, `X-Frame-Options`, `Referrer-Policy`, `Permissions-Policy`), paridade PostGIS e prontidao ONNX.
- **Copiloto Agronomico IA ReAct & Streaming SSE (`src/services/copilot.rs`, `POST /api/v1/copilot/chat`, `POST /api/v1/copilot/stream`, `GET/DELETE /api/v1/copilot/history`, `GET /api/v1/ai/providers`):** chat em linguagem natural direto no WebGIS conectado as 33 ferramentas MCP, com orquestracao encadeada ReAct multi-ferramenta, cartoes de evidencias, streaming progressivo SSE, deteccao automatica de **Ollama local no Apple Silicon** e **Router Agronomico Local Zero-Dep**.
- **Servidor MCP Nativo (44 ferramentas):** `--mcp-stdio` e `POST /mcp` (incluindo `diagnosticar_motor_onnx`, `perguntar_copiloto_agronomico`, `auditar_seguranca_sistema`, `prever_produtividade_ml`, `prever_risco_doencas_ml`, `simular_cenario_what_if`, `detectar_anomalias_sensores`, `buscar_conhecimento_agronomico` e `diagnosticar_ia_local`).
- **IA v7.0 em Rust puro, sem nuvem:**
  - *Produtividade (`src/services/ml_yield.rs`):* Ridge L2 + Gradient Boosted Decision Stumps, validação cruzada em 5 dobras (R² 0,9955, MAE 0,89 t/ha), intervalo conformal de 90% e importação de CSV de safras (`POST /api/v1/ml/import-history-csv`).
  - *Doenças e estresse (`src/services/ml_disease.rs`):* regressão logística L2 (IRLS) com calibração de Platt para míldio, sarna e déficit hídrico 72 h (ROC-AUC macro 0,9955).
  - *Laboratório de ML e what-if (`GET /api/v1/ml/models`, `POST /api/v1/ml/what-if`):* re-treino em milissegundos, presets climáticos e sensibilidade por variável.
  - *Anomalias IoT (`POST /api/v1/ml/anomalies/scan`):* Z-score MAD estilo Hampel, pico, degrau, sensor congelado, deriva Theil-Sen e lacunas, com escore de confiabilidade por estação.
  - *RAG agronômico BM25 (`POST /api/v1/rag/search`, `/api/v1/rag/documents`):* base técnica própria + registros vivos da fazenda, com citações automáticas no Copiloto.
  - *Diagnóstico de IA local (`GET /api/v1/ai/status`):* Apple Silicon, Ollama, ONNX/CoreML, ML, RAG, sensores e checklist de prontidão 0–100.
- **Pacote Apple Silicon:** `./start_mac.sh` (compila, sobe e abre o WebGIS; `--coreml`, `--mcp-stdio`), `scripts/setup_mac_ollama_ai.sh` (Ollama + modelo pela memória unificada), `infra/mcp_configs/macos_claude_desktop_config.json` e guia `docs/GUIA_APPLE_SILICON_IA_LOCAL.md`.
- **Suíte científica (`tests/ai_tests.rs`) e benchmark (`scripts/benchmark_ai_v7.py`):** gabaritos matemáticos para R², ROC-AUC, anomalias injetadas, BM25 e YOLOv8, mais carga de 24 workers concorrentes.
- **WebGIS v6.0 Final PWA Offline (`frontend/`):** instalavel no celular (`manifest.json` + `sw.js v6.0`), SSE ao vivo, aba `Admin & Gov` com bloco de Auditoria de Seguranca & Prontidao v6.0, aba dedicada `Hardware Edge` (monitor de nos AU915/MQTT com RSSI/SNR, laboratorio codec 10B + RF Semtech e kit de provisionamento copiavel), aba dedicada `Calda & Deriva`, filtro de propriedades no mapa, Rastreador Sazonal de Horas de Frio, Spatial Studio GeoJSON/KML/WKT, aba Caderno & ROI, exportacao KML/GeoJSON/CSV/Relatorio e MCP Playground com 31 ferramentas.
- **Firmware ESP32 Wi-Fi + LoRaWAN AU915 (`firmware/`) e Infra OCI Always Free (`infra/` + `tools/` + `.github/workflows/`):** Docker ARM64, Compose (`vitifield-rs` + PostGIS 16 + Caddy HTTPS + stack Edge Mosquitto/Bridge), Terraform OCI Ampere A1 (2 OCPU / 12 GB RAM) e GitHub Actions ARM64.

## Como compilar, testar e rodar

```bash
cd vitifield-rs
cargo test
cargo build --release
# Com inferencia neural ONNX Runtime (Linux/Windows) ou Apple Silicon CoreML:
# cargo build --release --features onnx
# cargo build --release --features onnx-coreml
.\target\release\vitifield-rs.exe
```

## Mac com Apple Silicon (M1/M2/M3/M4)

```bash
git clone https://github.com/tassid/vitifield.git ~/vitifield && cd ~/vitifield
scripts/setup_mac_ollama_ai.sh     # Ollama + modelo LLM adequado à memória
./start_mac.sh                     # compila em release, sobe o servidor e abre o WebGIS
```

## Verificação da IA

```bash
cargo test                                  # inclui a suíte científica tests/ai_tests.rs
python3 scripts/benchmark_ai_v7.py          # benchmark ao vivo; sai com código 1 se algum critério falhar
```
