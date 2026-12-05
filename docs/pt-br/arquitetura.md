---
title: Arquitetura
parent: Português
nav_order: 3
---

> English version: [Architecture](../en/architecture.md)

# Arquitetura

Os diagramas abaixo cobrem o sistema inteiro: campo, clientes, o binário por dentro, a IA, o Copiloto, os dados, as 44 ferramentas MCP, o WebGIS e a implantação.

## Em resumo

```mermaid
flowchart LR
  E["Entra<br/>sensores do campo<br/>clima e satélite<br/>fotos dos cachos<br/>histórico de safras"]
  V["VitiField Pro<br/>um único programa"]
  F["Faz<br/>mapa dos talhões<br/>alertas de geada e doenças<br/>previsão de safra<br/>planos de pulverização<br/>Copiloto que responde perguntas"]
  U["Usa<br/>Rust · SQLite ou PostGIS<br/>IA local: ML, busca RAG, visão YOLOv8<br/>Ollama no Mac · protocolo MCP"]
  E --> V --> F
  U -.-> V
```

## 1. Visão geral

```mermaid
flowchart LR
  subgraph CAMPO["Campo"]
    ESPW["ESP32 Wi-Fi<br/>firmware/esp32_meteo_node"]
    ESPL["ESP32 + SX1276 LoRaWAN AU915<br/>firmware/esp32_lorawan_node"]
    GW["Gateway LoRaWAN<br/>TTN v3 ou ChirpStack v4"]
    MQ["Mosquitto MQTT<br/>tools/mosquitto.conf"]
    BR["Ponte MQTT para HTTP<br/>tools/mqtt_bridge.py<br/>buffer offline SQLite WAL"]
  end

  subgraph CLIENTES["Usuários e clientes"]
    WEB["Navegador e celular<br/>WebGIS PWA offline"]
    CLD["Claude Desktop e clientes MCP"]
    PROM["Prometheus e Grafana"]
    GIS["QGIS e Google Earth"]
  end

  subgraph BIN["Binário único vitifield-rs · Rust · Axum 0.8 · Tokio"]
    STATIC["WebGIS estático<br/>frontend/"]
    API["API REST /api/v1<br/>77 rotas · OpenAPI 3.1 em /docs"]
    SSE["Eventos SSE<br/>/api/v1/events/stream"]
    MCPS["MCP JSON-RPC<br/>POST /mcp e --mcp-stdio<br/>44 ferramentas"]
    MET["Métricas<br/>/metrics"]
    IA["IA local<br/>ML · RAG · anomalias · visão · Copiloto"]
  end

  subgraph DADOS["Persistência"]
    SQL[("SQLite WAL<br/>data/vitifield_rs.db<br/>18 tabelas")]
    PG[("PostgreSQL 16 + PostGIS<br/>infra/migrations/postgis.sql")]
    BK[("Backups VACUUM INTO<br/>e export JSON SHA-256")]
  end

  subgraph EXT["Serviços externos opcionais"]
    OM["Open-Meteo<br/>previsão e histórico"]
    STAC["Copernicus Data Space<br/>Sentinel-2 STAC"]
    OLL["Ollama local<br/>127.0.0.1:11434 · Metal"]
    ONNX["ONNX Runtime<br/>CoreML no Apple Silicon"]
    HOOK["Webhook de alertas"]
  end

  ESPW -->|"HTTPS + X-API-Key"| API
  ESPL -->|"rádio 915 MHz"| GW
  GW --> MQ --> BR -->|"POST /iot/edge/batch"| API
  GW -->|"webhook /iot/lorawan"| API
  WEB -->|"carrega o app"| STATIC
  WEB -->|"JSON + JWT"| API
  WEB -->|"assina alertas"| SSE
  CLD -->|"JSON-RPC"| MCPS
  PROM -->|"raspagem"| MET
  GIS -->|"baixa GeoJSON e KML"| API
  API --> IA
  MCPS --> IA
  API --> SQL
  IA --> SQL
  API -.->|"modo dual"| PG
  SQL --> BK
  IA -.-> OM
  IA -.-> STAC
  IA -.-> OLL
  IA -.-> ONNX
  API -.-> HOOK
```

## 2. O binário por dentro

```mermaid
flowchart TB
  MAIN["src/main.rs<br/>servidor HTTP ou --mcp-stdio"] --> LIB["src/lib.rs · build_app"]
  LIB --> ROUTER["controllers/api.rs · build_router"]
  CFG["config.rs<br/>variáveis de ambiente"] --> LIB

  subgraph MW["Middleware Tower"]
    CORS["CORS"]
    TIM["tempo e métricas<br/>X-Response-Time-Us"]
    SEC["cabeçalhos de segurança<br/>X-Frame-Options e outros"]
    RL["rate_limit.rs<br/>janela deslizante por IP"]
    AUTH["auth.rs<br/>JWT HS256 + RBAC<br/>X-API-Key SHA-256"]
  end

  subgraph CTRL["Controllers"]
    C1["api.rs · núcleo<br/>auth · propriedades · parcelas · geo · clima · frio sazonal<br/>satélite · visão · ONNX · otimizador · calda · prescrições<br/>IoT · LoRaWAN · edge · admin · backup · auditoria<br/>Copiloto · ML produtividade e doenças"]
    C2["ai_lab.rs<br/>/ml/models · retrain · what-if<br/>/ml/anomalies · scan · scans"]
    C3["ai_ext.rs<br/>/rag/search · index · documents"]
    C4["ai_status.rs<br/>/ai/status"]
    C5["mcp/mod.rs + mcp/ai_tools.rs<br/>44 ferramentas"]
    C6["openapi.rs + openapi_ai.rs<br/>/api/v1/openapi.json e /docs"]
  end

  subgraph SVC["Serviços · src/services · 27 módulos"]
    S1["Geo e mapas<br/>geo · kml · prescription · report"]
    S2["Clima<br/>meteo · season · satellite · alerts"]
    S3["IoT<br/>lorawan · edge"]
    S4["Operações<br/>spray · vitigeoss · economics"]
    S5["Visão<br/>vision · vision_analytics · onnx_engine"]
    S6["Machine learning<br/>ml_yield · ml_disease · ml_lab · ml_anomaly"]
    S7["Conhecimento<br/>rag · rag_kb"]
    S8["Copiloto<br/>copilot · copilot_ext"]
    S9["Governança<br/>governance · security · backup"]
  end

  subgraph CORE["Base"]
    DB["db.rs · rusqlite"]
    STO["storage/<br/>sqlite · postgis · snapshot"]
    EV["events.rs<br/>broadcast para SSE"]
    MT["metrics.rs<br/>Prometheus"]
    MOD["models.rs<br/>tipos serde"]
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

## 3. Motores de IA

```mermaid
flowchart LR
  subgraph FONTES["Dados de entrada"]
    HH["harvest_history<br/>CSV de safras"]
    DO["disease_observations"]
    IOT["iot_readings"]
    KB["rag_kb.rs<br/>32 textos técnicos próprios"]
    FARM["fichas · alertas · caderno<br/>safras · varreduras"]
    UD["rag_documents<br/>documentos do usuário"]
    IMG["fotos JPEG e PNG"]
  end

  subgraph MOTORES["Motores em Rust puro"]
    Y["ml_yield<br/>Ridge L2 + GBDS<br/>CV 5 dobras · IC 90% conformal"]
    D["ml_disease<br/>logística L2 IRLS + Platt<br/>míldio · sarna · déficit 72 h"]
    L["ml_lab<br/>catálogo · notas A–D<br/>what-if · sensibilidade"]
    A["ml_anomaly<br/>Hampel MAD · pico · degrau<br/>congelado · deriva Theil-Sen · lacunas"]
    R["rag<br/>BM25 k1 1,2 b 0,75<br/>sem acentos · stemmer PT"]
    V["vision + onnx_engine<br/>YOLOv8 · letterbox · NMS<br/>Horsfall-Barratt"]
  end

  subgraph SAIDAS["Rotas"]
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

## 4. Fluxo de uma pergunta ao Copiloto

```mermaid
sequenceDiagram
  autonumber
  actor U as Usuário no WebGIS
  participant API as /copilot/chat ou /copilot/stream
  participant CP as copilot.rs + copilot_ext.rs
  participant T as Ferramentas MCP
  participant S as Serviços e banco
  participant R as rag.rs
  participant O as Ollama local

  U->>API: pergunta em português
  API->>CP: plano ReAct
  loop cada ferramenta do plano
    CP->>T: chama ferramenta
    T->>S: consulta, prevê ou simula
    S-->>T: resultado
    T-->>CP: cartão de evidência
    CP-->>U: evento SSE da etapa
  end
  CP->>R: busca fontes BM25
  R-->>CP: citações numeradas
  alt Ollama ativo com o modelo configurado
    CP->>O: prompt com evidências e citações
    O-->>CP: texto redigido
  else sem Ollama
    CP->>CP: roteador local fundamentado
  end
  CP->>S: salva em copilot_messages
  CP-->>U: resposta, cartões e fontes
```

## 5. Caminho dos dados de sensores

```mermaid
flowchart LR
  N["Nó ESP32"] --> IN["/iot/readings<br/>/iot/lorawan<br/>/iot/edge/batch"]
  IN --> K{"X-API-Key válida<br/>e dentro do limite?"}
  K -->|não| E["401 ou 429"]
  K -->|sim| DEC["lorawan.rs · edge.rs<br/>decodifica 10 bytes"]
  DEC --> DB[("iot_readings")]
  DB --> AL["alerts.rs<br/>geada · míldio 3-10<br/>sarna Mills · hídrico"]
  DB --> AN["ml_anomaly<br/>confiabilidade 0 a 100"]
  AN --> SC[("ml_anomaly_scans")]
  AN --> AL
  AL --> AT[("alerts")]
  AT --> EV["events.rs"] --> SSE["SSE no WebGIS"]
  AT --> WH["webhook opcional"]
  DB --> CSV["/iot/export.csv"]
```

## 6. Modelo de dados

```mermaid
erDiagram
  properties ||--o{ parcels : "contém"
  parcels ||--o{ iot_readings : "mede"
  parcels ||--o{ alerts : "gera"
  parcels ||--o{ field_logs : "registra"
  parcels ||--o{ vision_logs : "inspeciona"
  parcels ||--o{ spray_plans : "planeja"
  parcels ||--o{ harvest_history : "colhe"
  parcels ||--o{ disease_observations : "rotula"
  parcels ||--o{ edge_nodes : "hospeda"
  properties ||--o{ api_keys : "escopo"
  parcels ||--o{ api_keys : "escopo"
  users ||--o{ spray_plans : "cria"
  users ||--o{ api_keys : "cria"
  users ||--o{ rag_documents : "cadastra"
  users ||--o{ audit_logs : "aciona"
  users ||--o{ copilot_messages : "conversa"
  season_chill_cache }o--|| parcels : "frio por local"
  ml_whatif_runs }o--o| parcels : "simula"
  ml_anomaly_scans }o--o{ iot_readings : "analisa"
```

## 7. As 44 ferramentas MCP

```mermaid
mindmap
  root((MCP<br/>44 ferramentas))
    Parcelas e geo
      listar_parcelas
      criar_parcela
      listar_propriedades
      analisar_geometria_espacial
      localizar_parcela_gps
      gerar_prescricao_geojson
      gerar_relatorio_parcela
    Clima e satélite
      consultar_clima_ao_vivo
      analisar_csv_estacao
      rastrear_frio_sazonal
      comparar_safras_frio
      buscar_cenas_sentinel2
      gerar_script_gee
    IoT e edge
      registrar_leitura_iot
      exportar_iot_csv
      decodificar_uplink_lorawan
      codificar_decodificar_lorawan_10b
      diagnosticar_nos_edge
      gerenciar_chaves_iot
    Manejo e operação
      listar_alertas_ativos
      registrar_manejo_campo
      listar_manejo_campo
      consultar_janelas_pulverizacao
      planejar_calda_pulverizacao
      otimizar_operacoes_vitigeoss
      simular_margem_safra
    Visão
      diagnosticar_motor_onnx
      analisar_produtividade_e_severidade_visao
      historico_comparativo_visao
    ML e IA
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
    Administração
      auditar_seguranca_sistema
      consultar_trilha_auditoria
      criar_backup_banco
      diagnosticar_storage_dual
      exportar_estado_json
```

## 8. WebGIS

```mermaid
flowchart TB
  subgraph PWA["frontend/ · PWA instalável"]
    IDX["index.html + styles.css<br/>tema cartográfico escuro e pedra claro"]
    SW["sw.js<br/>cache offline do app e dos dados"]
    MAN["manifest.json + icon.svg"]
    APP["app.js<br/>mapa, abas, SSE, ponte window.VitiFieldCore"]
    J1["ai_lab.js<br/>laboratório ML e what-if"]
    J2["ai_anomaly.js<br/>confiabilidade das estações"]
    J3["ai_rag.js<br/>busca e documentos"]
    J4["ai_status.js<br/>diagnóstico da IA local"]
  end

  subgraph ABAS["12 abas"]
    direction LR
    T1["Clima e Alertas"]
    T2["Copiloto IA"]
    T3["Satélite STAC"]
    T4["Visão IA"]
    T5["ML Preditivo"]
    T6["IA e Modelos ML"]
    T7["Otimizador"]
    T8["Calda e Deriva"]
    T9["Hardware Edge"]
    T10["MCP JSON-RPC"]
    T11["Caderno e ROI"]
    T12["Admin e Gov"]
  end

  IDX --> APP
  APP --> ABAS
  APP --> J1 --> T6
  APP --> J2 --> T6
  APP --> J3 --> T6
  APP --> J4 --> T6
  SW --> IDX
```

## 9. Implantação, ferramentas e qualidade

```mermaid
flowchart LR
  subgraph DEV["Desenvolvimento"]
    SRC["Código Rust<br/>Cargo.toml · features onnx e onnx-coreml"]
    TST["tests/<br/>integração · ai_lab · anomalias · RAG<br/>diagnóstico · suíte científica"]
    BEN["scripts/benchmark_ai_v7.py<br/>gabaritos e 24 workers"]
    MLT["ml_training/<br/>treino YOLOv8 e smoke ONNX"]
  end

  subgraph MAC["Mac Apple Silicon"]
    SM["start_mac.sh"]
    SO["scripts/setup_mac_ollama_ai.sh"]
    CD["infra/mcp_configs/<br/>Claude Desktop e OpenBot"]
    GUIA["docs/GUIA_APPLE_SILICON_IA_LOCAL.md"]
  end

  subgraph NUVEM["Oracle Cloud Always Free · ARM"]
    TF["infra/oci/terraform<br/>Ampere A1 2 OCPU 12 GB"]
    CI["cloud-init + deploy_oci_arm.sh"]
    DC["infra/docker-compose.yml<br/>vitifield-rs · PostGIS 16 · Caddy HTTPS"]
    DF["infra/Dockerfile ARM64"]
  end

  subgraph EDGE["Edge local"]
    DE["tools/docker-compose.edge.yml<br/>Mosquitto · ponte MQTT · nó local"]
  end

  GHA["GitHub Actions<br/>ci-release-arm64.yml"]

  SRC --> TST --> BEN
  MLT -->|"modelo .onnx"| SRC
  SRC --> SM
  SO --> SM
  CD --> SM
  SRC --> GHA --> DF --> DC
  TF --> CI --> DC
  DE --> DC
```
