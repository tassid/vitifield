---
title: Architecture
parent: English
nav_order: 3
---

> Versão em português: [Arquitetura](../pt-br/arquitetura.md)

# Architecture

The diagrams below cover the whole system: the field, the clients, the inside of the binary, the AI, the Copilot, the data, the 44 MCP tools, the WebGIS and deployment.

## In short

```mermaid
flowchart LR
  E["Input<br/>field sensors<br/>weather and satellite<br/>bunch photos<br/>harvest history"]
  V["VitiField Pro<br/>a single program"]
  F["Does<br/>parcel map<br/>frost and disease alerts<br/>yield prediction<br/>spraying plans<br/>Copilot that answers questions"]
  U["Uses<br/>Rust · SQLite or PostGIS<br/>local AI: ML, RAG search, YOLOv8 vision<br/>Ollama on Mac · MCP protocol"]
  E --> V --> F
  U -.-> V
```

## 1. Overview

```mermaid
flowchart LR
  subgraph FIELD["Field"]
    ESPW["ESP32 Wi-Fi<br/>firmware/esp32_meteo_node"]
    ESPL["ESP32 + SX1276 LoRaWAN AU915<br/>firmware/esp32_lorawan_node"]
    GW["LoRaWAN gateway<br/>TTN v3 or ChirpStack v4"]
    MQ["Mosquitto MQTT<br/>tools/mosquitto.conf"]
    BR["MQTT to HTTP bridge<br/>tools/mqtt_bridge.py<br/>offline SQLite WAL buffer"]
  end

  subgraph CLIENTS["Users and clients"]
    WEB["Browser and phone<br/>offline WebGIS PWA"]
    CLD["Claude Desktop and MCP clients"]
    PROM["Prometheus and Grafana"]
    GIS["QGIS and Google Earth"]
  end

  subgraph BIN["Single binary vitifield-rs · Rust · Axum 0.8 · Tokio"]
    STATIC["Static WebGIS<br/>frontend/"]
    API["REST API /api/v1<br/>77 routes · OpenAPI 3.1 at /docs"]
    SSE["SSE events<br/>/api/v1/events/stream"]
    MCPS["MCP JSON-RPC<br/>POST /mcp and --mcp-stdio<br/>44 tools"]
    MET["Metrics<br/>/metrics"]
    IA["Local AI<br/>ML · RAG · anomalies · vision · Copilot"]
  end

  subgraph DATA["Persistence"]
    SQL[("SQLite WAL<br/>data/vitifield_rs.db<br/>18 tables")]
    PG[("PostgreSQL 16 + PostGIS<br/>infra/migrations/postgis.sql")]
    BK[("VACUUM INTO backups<br/>and SHA-256 JSON export")]
  end

  subgraph EXT["Optional external services"]
    OM["Open-Meteo<br/>forecast and history"]
    STAC["Copernicus Data Space<br/>Sentinel-2 STAC"]
    OLL["Local Ollama<br/>127.0.0.1:11434 · Metal"]
    ONNX["ONNX Runtime<br/>CoreML on Apple Silicon"]
    HOOK["Alert webhook"]
  end

  ESPW -->|"HTTPS + X-API-Key"| API
  ESPL -->|"915 MHz radio"| GW
  GW --> MQ --> BR -->|"POST /iot/edge/batch"| API
  GW -->|"webhook /iot/lorawan"| API
  WEB -->|"loads the app"| STATIC
  WEB -->|"JSON + JWT"| API
  WEB -->|"subscribes to alerts"| SSE
  CLD -->|"JSON-RPC"| MCPS
  PROM -->|"scrape"| MET
  GIS -->|"downloads GeoJSON and KML"| API
  API --> IA
  MCPS --> IA
  API --> SQL
  IA --> SQL
  API -.->|"dual mode"| PG
  SQL --> BK
  IA -.-> OM
  IA -.-> STAC
  IA -.-> OLL
  IA -.-> ONNX
  API -.-> HOOK
```

## 2. Inside the binary

```mermaid
flowchart TB
  MAIN["src/main.rs<br/>HTTP server or --mcp-stdio"] --> LIB["src/lib.rs · build_app"]
  LIB --> ROUTER["controllers/api.rs · build_router"]
  CFG["config.rs<br/>environment variables"] --> LIB

  subgraph MW["Tower middleware"]
    CORS["CORS"]
    TIM["timing and metrics<br/>X-Response-Time-Us"]
    SEC["security headers<br/>X-Frame-Options and others"]
    RL["rate_limit.rs<br/>sliding window per IP"]
    AUTH["auth.rs<br/>JWT HS256 + RBAC<br/>X-API-Key SHA-256"]
  end

  subgraph CTRL["Controllers"]
    C1["api.rs · core<br/>auth · farms · parcels · geo · weather · seasonal chill<br/>satellite · vision · ONNX · optimizer · tank mix · prescriptions<br/>IoT · LoRaWAN · edge · admin · backup · audit<br/>Copilot · yield and disease ML"]
    C2["ai_lab.rs<br/>/ml/models · retrain · what-if<br/>/ml/anomalies · scan · scans"]
    C3["ai_ext.rs<br/>/rag/search · index · documents"]
    C4["ai_status.rs<br/>/ai/status"]
    C5["mcp/mod.rs + mcp/ai_tools.rs<br/>44 tools"]
    C6["openapi.rs + openapi_ai.rs<br/>/api/v1/openapi.json and /docs"]
  end

  subgraph SVC["Services · src/services · 27 modules"]
    S1["Geo and maps<br/>geo · kml · prescription · report"]
    S2["Weather<br/>meteo · season · satellite · alerts"]
    S3["IoT<br/>lorawan · edge"]
    S4["Operations<br/>spray · vitigeoss · economics"]
    S5["Vision<br/>vision · vision_analytics · onnx_engine"]
    S6["Machine learning<br/>ml_yield · ml_disease · ml_lab · ml_anomaly"]
    S7["Knowledge<br/>rag · rag_kb"]
    S8["Copilot<br/>copilot · copilot_ext"]
    S9["Governance<br/>governance · security · backup"]
  end

  subgraph CORE["Base"]
    DB["db.rs · rusqlite"]
    STO["storage/<br/>sqlite · postgis · snapshot"]
    EV["events.rs<br/>broadcast to SSE"]
    MT["metrics.rs<br/>Prometheus"]
    MOD["models.rs<br/>serde types"]
  end

  ROUTER --> CORS --> TIM --> SEC --> RL --> AUTH
  AUTH --> C1 & C2 & C3 & C4 & C5 & C6
  C1 --> S1 & S2 & S3 & S4 & S5 & S9
  C1 --> S6 & S8
  C2 --> S6
  C3 --> S7
  C4 --> S6 & S7 & S5
  C5 --> S8
  S8 --> S7
  S1 & S2 & S3 & S4 & S5 & S6 & S7 & S8 & S9 --> DB
  DB --- STO
  S2 --> EV
  CTRL ~~~ MT
  LIB ~~~ MOD
```

## 3. AI engines

```mermaid
flowchart LR
  subgraph SOURCES["Input data"]
    HH["harvest_history<br/>harvest CSV"]
    DO["disease_observations"]
    IOT["iot_readings"]
    KB["rag_kb.rs<br/>32 original technical texts"]
    FARM["parcel sheets · alerts · field log<br/>harvests · scans"]
    UD["rag_documents<br/>user documents"]
    IMG["JPEG and PNG photos"]
  end

  subgraph ENGINES["Pure Rust engines"]
    Y["ml_yield<br/>Ridge L2 + GBDS<br/>5-fold CV · 90% conformal interval"]
    D["ml_disease<br/>L2 logistic IRLS + Platt<br/>downy mildew · scab · 72 h deficit"]
    L["ml_lab<br/>catalog · grades A–D<br/>what-if · sensitivity"]
    A["ml_anomaly<br/>Hampel MAD · spike · step<br/>frozen · Theil-Sen drift · gaps"]
    R["rag<br/>BM25 k1 1.2 b 0.75<br/>accent folding · PT stemmer"]
    V["vision + onnx_engine<br/>YOLOv8 · letterbox · NMS<br/>Horsfall-Barratt"]
  end

  subgraph OUTPUTS["Routes"]
    O1["/ml/yield/*"]
    O2["/ml/predict-disease<br/>/ml/train-disease"]
    O3["/ml/models · /ml/what-if"]
    O4["/ml/anomalies · scan"]
    O5["/rag/search · documents"]
    O6["/vision/analyze · annotate<br/>/vision/onnx/*"]
    O7["/ai/status"]
  end

  HH --> Y --> O1
  DO --> D --> O2
  Y --> L
  D --> L --> O3
  IOT --> A --> O4
  KB --> R
  FARM --> R
  UD --> R --> O5
  IMG --> V --> O6
  L --> O7
  R --> O7
  A --> O7
  V --> O7
```

## 4. How a Copilot question flows

```mermaid
sequenceDiagram
  autonumber
  actor U as User in the WebGIS
  participant API as /copilot/chat or /copilot/stream
  participant CP as copilot.rs + copilot_ext.rs
  participant T as MCP tools
  participant S as Services and database
  participant R as rag.rs
  participant O as Local Ollama

  U->>API: question
  API->>CP: ReAct plan
  loop each tool in the plan
    CP->>T: calls tool
    T->>S: queries, predicts or simulates
    S-->>T: result
    T-->>CP: evidence card
    CP-->>U: SSE event for the step
  end
  CP->>R: BM25 source search
  R-->>CP: numbered citations
  alt Ollama running with the configured model
    CP->>O: prompt with evidence and citations
    O-->>CP: written text
  else no Ollama
    CP->>CP: grounded local router
  end
  CP->>S: stores in copilot_messages
  CP-->>U: answer, cards and sources
```

## 5. Sensor data path

```mermaid
flowchart LR
  N["ESP32 node"] --> IN["/iot/readings<br/>/iot/lorawan<br/>/iot/edge/batch"]
  IN --> K{"Valid X-API-Key<br/>and within the limit?"}
  K -->|no| E["401 or 429"]
  K -->|yes| DEC["lorawan.rs · edge.rs<br/>decodes 10 bytes"]
  DEC --> DB[("iot_readings")]
  DB --> AL["alerts.rs<br/>frost · downy mildew 3-10<br/>Mills scab · water"]
  DB --> AN["ml_anomaly<br/>reliability 0 to 100"]
  AN --> SC[("ml_anomaly_scans")]
  AN --> AL
  AL --> AT[("alerts")]
  AT --> EV["events.rs"] --> SSE["SSE in the WebGIS"]
  AT --> WH["optional webhook"]
  DB --> CSV["/iot/export.csv"]
```

## 6. Data model

```mermaid
erDiagram
  properties ||--o{ parcels : "contains"
  parcels ||--o{ iot_readings : "measures"
  parcels ||--o{ alerts : "raises"
  parcels ||--o{ field_logs : "records"
  parcels ||--o{ vision_logs : "inspects"
  parcels ||--o{ spray_plans : "plans"
  parcels ||--o{ harvest_history : "harvests"
  parcels ||--o{ disease_observations : "labels"
  parcels ||--o{ edge_nodes : "hosts"
  properties ||--o{ api_keys : "scope"
  parcels ||--o{ api_keys : "scope"
  users ||--o{ spray_plans : "creates"
  users ||--o{ api_keys : "creates"
  users ||--o{ rag_documents : "adds"
  users ||--o{ audit_logs : "triggers"
  users ||--o{ copilot_messages : "chats"
  season_chill_cache }o--|| parcels : "chill per location"
  ml_whatif_runs }o--o| parcels : "simulates"
  ml_anomaly_scans }o--o{ iot_readings : "analyzes"
```

## 7. The 44 MCP tools

```mermaid
mindmap
  root((MCP<br/>44 tools))
    Parcels and geo
      listar_parcelas
      criar_parcela
      listar_propriedades
      analisar_geometria_espacial
      localizar_parcela_gps
      gerar_prescricao_geojson
      gerar_relatorio_parcela
    Weather and satellite
      consultar_clima_ao_vivo
      analisar_csv_estacao
      rastrear_frio_sazonal
      comparar_safras_frio
      buscar_cenas_sentinel2
      gerar_script_gee
    IoT and edge
      registrar_leitura_iot
      exportar_iot_csv
      decodificar_uplink_lorawan
      codificar_decodificar_lorawan_10b
      diagnosticar_nos_edge
      gerenciar_chaves_iot
    Field management
      listar_alertas_ativos
      registrar_manejo_campo
      listar_manejo_campo
      consultar_janelas_pulverizacao
      planejar_calda_pulverizacao
      otimizar_operacoes_vitigeoss
      simular_margem_safra
    Vision
      diagnosticar_motor_onnx
      analisar_produtividade_e_severidade_visao
      historico_comparativo_visao
    ML and AI
      prever_produtividade_ml
      treinar_modelo_produtividade_ml
      prever_risco_doencas_ml
      treinar_modelo_doencas_ml
      listar_modelos_ml
      simular_cenario_what_if
      detectar_anomalias_sensores
      buscar_conhecimento_agronomico
      perguntar_copiloto_agronomico
      diagnosticar_ia_local
    Administration
      auditar_seguranca_sistema
      consultar_trilha_auditoria
      criar_backup_banco
      diagnosticar_storage_dual
      exportar_estado_json
```

Tool names stay in Portuguese because they are part of the protocol contract; see [MCP tools](mcp-tools.md) for English descriptions.

## 8. WebGIS

```mermaid
flowchart TB
  subgraph PWA["frontend/ · installable PWA"]
    IDX["index.html + styles.css<br/>dark cartographic and light stone themes"]
    SW["sw.js<br/>offline cache of the app and data"]
    MAN["manifest.json + icon.svg"]
    APP["app.js<br/>map, tabs, SSE, window.VitiFieldCore bridge"]
    J1["ai_lab.js<br/>ML lab and what-if"]
    J2["ai_anomaly.js<br/>station reliability"]
    J3["ai_rag.js<br/>search and documents"]
    J4["ai_status.js<br/>local AI diagnostic"]
  end

  subgraph TABS["12 tabs"]
    direction LR
    T1["Weather and alerts"]
    T2["AI Copilot"]
    T3["STAC satellite"]
    T4["AI vision"]
    T5["Predictive ML"]
    T6["AI and ML models"]
    T7["Optimizer"]
    T8["Tank mix and drift"]
    T9["Hardware edge"]
    T10["MCP JSON-RPC"]
    T11["Field log and ROI"]
    T12["Admin and governance"]
  end

  IDX --> APP
  APP --> TABS
  APP --> J1 --> T6
  APP --> J2 --> T6
  APP --> J3 --> T6
  APP --> J4 --> T6
  SW --> IDX
```

## 9. Deployment, tooling and quality

```mermaid
flowchart LR
  subgraph DEV["Development"]
    SRC["Rust code<br/>Cargo.toml · onnx and onnx-coreml features"]
    TST["tests/<br/>integration · ai_lab · anomalies · RAG<br/>diagnostic · scientific suite"]
    BEN["scripts/benchmark_ai_v7.py<br/>ground truths and 24 workers"]
    MLT["ml_training/<br/>YOLOv8 training and ONNX smoke test"]
  end

  subgraph MAC["Apple Silicon Mac"]
    SM["start_mac.sh"]
    SO["scripts/setup_mac_ollama_ai.sh"]
    CD["infra/mcp_configs/<br/>Claude Desktop and OpenBot"]
    GUIA["docs/GUIA_APPLE_SILICON_IA_LOCAL.md"]
  end

  subgraph CLOUD["Oracle Cloud Always Free · ARM"]
    TF["infra/oci/terraform<br/>Ampere A1 2 OCPU 12 GB"]
    CI["cloud-init + deploy_oci_arm.sh"]
    DC["infra/docker-compose.yml<br/>vitifield-rs · PostGIS 16 · Caddy HTTPS"]
    DF["infra/Dockerfile ARM64"]
  end

  subgraph EDGE["Local edge"]
    DE["tools/docker-compose.edge.yml<br/>Mosquitto · MQTT bridge · local node"]
  end

  GHA["GitHub Actions<br/>ci-release-arm64.yml"]

  SRC --> TST --> BEN
  MLT -->|".onnx model"| SRC
  SRC --> SM
  SO --> SM
  CD --> SM
  SRC --> GHA --> DF --> DC
  TF --> CI --> DC
  DE --> DC
```
