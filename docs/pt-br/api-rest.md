---
title: API REST
parent: Português
nav_order: 6
---

> English version: [REST API](../en/rest-api.md)

# API REST

O servidor expõe **93 operações HTTP** em 80 caminhos, todas documentadas na especificação OpenAPI 3.1 servida em `GET /api/v1/openapi.json` e no explorador interativo `GET /docs`. Esta página foi gerada a partir dessa especificação, extraída do binário v7.0.0 rodando.

## Como autenticar

Rotas marcadas como **JWT** exigem o cabeçalho `Authorization: Bearer <token>`, obtido em `POST /api/v1/auth/login` (validade de 24 horas). Rotas de ingestão de sensores aceitam também `X-API-Key: <chave da estação>`. O perfil exigido (admin, agrônomo ou produtor) aparece na descrição quando a rota é restrita. Rotas **Públicas** são de leitura ou cálculo e não gravam dados sensíveis.

```bash
TOKEN=$(curl -s -X POST http://127.0.0.1:8080/api/v1/auth/login \
  -H 'Content-Type: application/json' \
  -d '{"email":"admin@vitifield.local","password":"vitifield2026"}' | jq -r .token)
curl -H "Authorization: Bearer $TOKEN" http://127.0.0.1:8080/api/v1/auth/me
```

Códigos de erro comuns: `400` parâmetro inválido, `401` sem token ou token inválido, `403` perfil sem permissão, `404` recurso inexistente, `409` duplicado, `429` limite de requisições por IP excedido (com `Retry-After`).

## Rotas por área

### Governança & chaves IoT

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `GET` | `/api/v1/admin/api-keys` | JWT | Lista metadados das chaves IoT por estação (nunca expõe hash nem segredo) — requer admin ou agrônomo |
| `POST` | `/api/v1/admin/api-keys` | JWT | Gera chave IoT de alta entropia por estação, persiste apenas hash SHA-256 em SQLite e retorna o segredo uma única vez — requer admin |
| `POST` | `/api/v1/admin/api-keys/{id}/revoke` | JWT | Revoga imediatamente uma chave IoT de estação (também disponível via DELETE /api/v1/admin/api-keys/{id}) — requer admin |

### Governança & auditoria

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `GET` | `/api/v1/admin/audit-logs` | JWT | Consulta a trilha de auditoria imutável (cadeia SHA-256) das operações autenticadas com verificação automática chain_valid — requer admin ou agrônomo |

### Administração & backup

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `POST` | `/api/v1/admin/backup` | JWT | Cria snapshot online atômico do SQLite (VACUUM INTO) — requer perfil admin |
| `GET` | `/api/v1/admin/backups` | JWT | Lista snapshots de backup gravados em disco — requer perfil admin |

### Storage Dual-Backend

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `GET` | `/api/v1/admin/export-state` | JWT | Exporta snapshot JSON completo e sanitizado de todas as tabelas com checksum SHA-256 determinístico e validação da cadeia de auditoria — requer admin |
| `POST` | `/api/v1/admin/storage/postgis/check` | JWT | Verifica conectividade real ao servidor PostgreSQL/PostGIS (handshake wire protocol, versão, extensão PostGIS e tabelas) — requer admin ou agrônomo |
| `POST` | `/api/v1/admin/storage/postgis/migrate` | JWT | Simula (dry_run=true) ou executa de forma idempotente infra/migrations/postgis.sql com rastreamento SHA-256 em schema_migrations — requer admin |
| `GET` | `/api/v1/admin/storage/status` | JWT | Diagnóstico do repositório dual-backend (SQLite embarcado + adaptador PostgreSQL/PostGIS, contagem por tabela e plano SHA-256 de postgis.sql) — requer admin ou agrônomo |

### Segurança & prontidão

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `GET` | `/api/v1/admin/security-audit` | JWT | Executa auditoria de segurança e prontidão de produção (JWT, IoT keys, SQLite WAL/FK/quick_check, cadeia SHA-256, RBAC, headers HTTP, PostGIS e ONNX) — requer admin |

### Copiloto IA & Modelos

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `GET` | `/api/v1/ai/providers` | Pública | Detecta provedores de IA disponíveis (Ollama Apple Silicon, OpenAI-compatível, Router Local MCP e ONNX) |
| `POST` | `/api/v1/copilot/chat` | Pública | Envia pergunta agronômica ao Copiloto IA com orquestração encadeada ReAct multi-ferramenta MCP, cartões de evidências, veredito operacional e persistência no histórico |
| `DELETE` | `/api/v1/copilot/history` | Pública | Limpa o histórico de mensagens da sessão do Copiloto IA |
| `GET` | `/api/v1/copilot/history` | Pública | Lista histórico de mensagens de uma sessão do Copiloto IA |
| `POST` | `/api/v1/copilot/stream` | Pública | Streaming Server-Sent Events (SSE) progressivo do Copiloto IA ReAct: emite eventos session_start, thought, tool_start, tool_result (com cartão de evidência), chain_planned, decision, token e done |

### IA Local

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `GET` | `/api/v1/ai/status` | Pública | Painel de diagnóstico da IA local: plataforma (Apple Silicon), Ollama e modelos baixados, ONNX Runtime/CoreML, acurácia dos modelos ML, índice RAG, última varredura de sensores, MCP e checklist de prontidão 0-100 com próximos passos |

### Alertas automáticos

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `GET` | `/api/v1/alerts` | Pública | Lista alertas agronômicos (geada, míldio, sarna e déficit hídrico) |
| `POST` | `/api/v1/alerts/{id}/resolve` | Pública | Marca alerta como resolvido e notifica via SSE |

### Autenticação JWT

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `POST` | `/api/v1/auth/login` | Pública | Autentica usuário e emite JWT HS256 válido por 24h |
| `GET` | `/api/v1/auth/me` | JWT | Retorna claims da sessão autenticada |
| `POST` | `/api/v1/auth/register` | Pública | Registra novo usuário (admin, agrônomo ou produtor) e retorna token JWT HS256 |

### Simulador econômico & ROI

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `POST` | `/api/v1/economics/simulate` | Pública | Calcula receita estimada, economia de calda VRA, payback e ROI da estação ESP32 + OCI Always Free |

### Tempo Real (SSE)

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `GET` | `/api/v1/events/stream` | Pública | Stream Server-Sent Events (SSE) para alertas críticos ESP32 e atualizações de parcelas em tempo real |

### Caderno de Campo

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `GET` | `/api/v1/field-logs` | Pública | Lista operações de manejo e verifica período de carência (PHI) antes da colheita |
| `POST` | `/api/v1/field-logs` | JWT | Registra nova operação de campo (pulverização, poda, irrigação, colheita) com controle de carência |

### Motor Geoespacial

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `POST` | `/api/v1/geo/analyze` | Pública | Analisa GeoJSON (CAR/QGIS), KML 2.2 ou WKT POLYGON retornando área geodésica (ha), perímetro (m), centroide e sobreposições |
| `GET` | `/api/v1/geo/locate` | Pública | Localiza parcela contendo coordenada GPS (lat, lon) via ray-casting ou retorna a mais próxima e distância Haversine |
| `POST` | `/api/v1/parcels/import-spatial` | JWT | Importa 1 ou mais parcelas a partir de GeoJSON, KML ou WKT com área real calculada e notificação SSE |
| `GET` | `/api/v1/parcels/{id}/zones` | Pública | Subdivide a parcela em grade de subzonas agronômicas VRA (rows x cols) retornando GeoJSON |

### Sistema

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `GET` | `/api/v1/health` | Pública | Healthcheck, versão, status ONNX e contagem de parcelas/alertas |
| `GET` | `/api/v1/openapi.json` | Pública | Especificação OpenAPI 3.1 em JSON |

### Hardware Edge v2

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `POST` | `/api/v1/iot/edge/batch` | X-API-Key ou JWT | Ingestão em lote (1..200 itens) para drenagem de buffer SQLite offline da ponte MQTT-para-HTTP (tools/mqtt_bridge.py) com suporte a LoRaWAN 10B, ChirpStack v4, TTN v3 e JSON estruturado |
| `POST` | `/api/v1/iot/edge/codec` | Pública | Codifica ou decodifica bit-a-bit o payload binário de 10 bytes AU915 (Base64/Hex) com calculadora Semtech Time-on-Air (SF7..SF12) e autonomia de bateria 18650 |
| `GET` | `/api/v1/iot/edge/nodes` | Pública | Lista nos Hardware Edge LoRaWAN AU915 e gateways MQTT locais com RSSI/SNR, qualidade de enlace, bateria 18650, pacotes e replays offline |
| `GET` | `/api/v1/iot/edge/provision` | Pública | Gera kit pronto de provisionamento (AU915 Sub-Band 2, defines C++ esp32_lorawan_node.ino, .env mqtt_bridge.py, codec JS ChirpStack v4 e comando mosquitto_pub) |

### Telemetria IoT ESP32

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `GET` | `/api/v1/iot/export.csv` | Pública | Exporta série histórica de telemetria IoT em CSV compatível com Excel/LibreOffice |
| `GET` | `/api/v1/iot/readings` | Pública | Lista leituras históricas IoT (com filtro opcional ?parcel_id=p1&limit=50) |
| `POST` | `/api/v1/iot/readings` | X-API-Key ou JWT | Ingere leitura ESP32, dispara alertas automáticos e transmite via SSE em tempo real |

### Telemetria IoT LoRaWAN

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `POST` | `/api/v1/iot/lorawan` | X-API-Key ou JWT | Decodifica webhook LoRaWAN (TTN v3, ChirpStack v4 ou payload binário Base64/Hex de 10 bytes AU915), persiste leitura, atualiza edge_nodes e aciona alertas + SSE |

### Agrometeorologia

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `POST` | `/api/v1/meteo/import-csv` | Pública | Importa CSV de estação meteorológica própria e calcula todos os indices |
| `GET` | `/api/v1/meteo/live` | Pública | Consulta Open-Meteo ao vivo e calcula Horas de Frio, Utah, IF, GDD, Geada, Míldio e Sarna |

### Agrometeorologia sazonal

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `GET` | `/api/v1/meteo/season-chill` | Pública | Rastreador sazonal de Horas de Frio (maio-setembro) via Open-Meteo Archive API + cache SQLite + fallback sintético rotulado, com Weinberger <=7.2C, Utah Modificado, Modelo Dinâmico (Chill Portions) e progresso de dormência por cultivar e parcela |
| `GET` | `/api/v1/meteo/season-chill/compare` | Pública | Compara o acúmulo de frio de inverno (maio-setembro) entre 2 e 5 safras (ex.: ?years=2024,2025) |
| `POST` | `/api/v1/meteo/season-chill/evaluate` | Pública | Calcula o rastreador sazonal de dormência diretamente a partir de série horária ou CSV da estação própria da fazenda |

### Laboratório de IA

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `GET` | `/api/v1/ml/anomalies` | Pública | Anomalias não-supervisionadas dos sensores IoT (Z-score robusto MAD/Hampel, pico irreal, salto em degrau, sensor congelado, deriva Theil-Sen contra o consenso, valor implausível, lacuna) e escore de confiabilidade 0-100 por estação (somente leitura) |
| `POST` | `/api/v1/ml/anomalies/scan` | JWT | Executa varredura de anomalias sobre o histórico iot_readings (persiste em ml_anomaly_scans e cria alertas de sensor não confiável) ou sobre leituras inline (verificação de qualidade pre-ingestão, sem persistência). Requer admin ou agrônomo |
| `GET` | `/api/v1/ml/anomalies/scans` | Pública | Histórico de varreduras de anomalias persistidas (ml_anomaly_scans) |
| `GET` | `/api/v1/ml/models` | Pública | Catálogo de modelos de IA (produtividade Ridge/GBDS/Hibrido, classificadores de Mildio/Sarna/Deficit Hídrico e visão YOLOv8 ONNX) com métricas de validação cruzada, nota de qualidade A-D, variáveis principais, endpoints e ferramentas MCP |
| `POST` | `/api/v1/ml/models/retrain` | JWT | Re-treina em lote todos os modelos ML (produtividade 5-fold + 3 classificadores L2+Platt) e devolve tempos de treino em milissegundos (requer admin ou agrônomo) |
| `POST` | `/api/v1/ml/what-if` | Pública | Simulador What-If de cenários climáticos e agronômicos sobre dados ao vivo dos talhões (GDD e VPD acoplados fisicamente), com variação de produtividade, toneladas, receita, probabilidades 72h, curva de sensibilidade térmica, diagrama tornado e recomendações |
| `GET` | `/api/v1/ml/what-if/presets` | Pública | Lista cenários pre-definidos, limites de cada alavanca e acoplamentos físicos usados no simulador |
| `GET` | `/api/v1/ml/what-if/runs` | Pública | Histórico de simulações What-If persistidas (ml_whatif_runs) |

### Machine learning preditivo

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `GET` | `/api/v1/ml/disease/observations` | Pública | Lista observações epidemiológicas rotuladas (disease_observations) e prevalências por alvo |
| `POST` | `/api/v1/ml/disease/observations` | JWT | Registra nova observação epidemiológica rotulada de campo e re-treina automaticamente a suíte Logística L2 + Platt (requer admin ou agrônomo) |
| `POST` | `/api/v1/ml/import-history-csv` | JWT | Importa CSV de safras reais (delimitador ';' ou ',', suporta vírgula decimal PT-BR) para harvest_history e re-treina automaticamente o modelo Ridge + GBDS (requer admin ou agrônomo) |
| `GET` | `/api/v1/ml/predict-disease` | Pública | Prevê probabilidades calibradas 72h de Míldio, Sarna e Déficit Hídrico com explicabilidade aditiva (log-odds e pontos percentuais) para uma parcela (?parcel_id=p3) ou todas as parcelas |
| `POST` | `/api/v1/ml/predict-disease` | Pública | Prevê risco probabilístico 72h de doenças e estresse com sobrescritas climáticas sobre uma parcela ou vetor customizado livre |
| `POST` | `/api/v1/ml/train-disease` | Pública | Treina e valida em CV estratificada K-fold os 3 classificadores probabilísticos de doenças foliares e estresse 72h (Míldio, Sarna e Déficit Hídrico) usando Regressão Logística L2 (IRLS) + Calibração Platt OOF |
| `GET` | `/api/v1/ml/yield/history` | Pública | Lista registros históricos de safras (harvest_history) com filtros por parcela e cultura, resumo por safra e modelo de CSV |
| `GET` | `/api/v1/ml/yield/predict` | Pública | Prevê produtividade (t/ha, toneladas totais e intervalo de confiança conformal 90% + explicabilidade aditiva) para uma parcela (?parcel_id=p1) ou para todas as parcelas cadastradas |
| `POST` | `/api/v1/ml/yield/predict` | Pública | Prevê produtividade (t/ha + IC 90% + decomposição aditiva) a partir de vetor de variáveis customizado ou overrides sobre uma parcela |
| `POST` | `/api/v1/ml/yield/train` | Pública | Treina e valida em 5-fold CV o motor de previsão de produtividade em Rust puro (Regressão Ridge L2 + Gradient Boosted Decision Stumps), retornando R2, MAE, RMSE, comparativo de modelos e importância de variáveis |

### Otimizador VitiGEOSS

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `POST` | `/api/v1/optimizer/schedule` | Pública | Executa First Fit + Local Search em Rust balanceando prazo, custo e impacto ambiental |

### Parcelas WebGIS

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `GET` | `/api/v1/parcels` | Pública | Lista parcelas (com filtro opcional ?property_id=...) incluindo geometria GeoJSON, NDVI/NDRE, frio exigido e estimativa 3D |
| `POST` | `/api/v1/parcels` | JWT | Cadastra nova parcela e transmite evento SSE parcel_created |
| `DELETE` | `/api/v1/parcels/{id}` | JWT | Remove parcela (requer perfil admin ou agrônomo) |
| `GET` | `/api/v1/parcels/{id}` | Pública | Consulta detalhes completos de uma parcela |

### Relatórios

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `GET` | `/api/v1/parcels/{id}/report` | Pública | Gera dossiê agronômico HTML pronto para impressao/PDF com indicadores, prescrição e telemetria |

### Prescrição VRA

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `GET` | `/api/v1/prescriptions/{id}/geojson` | Pública | Exporta mapa de taxa variável em GeoJSON RFC 7946 |
| `GET` | `/api/v1/prescriptions/{id}/kml` | Pública | Exporta prescrição VRA em KML 2.2 para Google Earth Pro e QGIS |

### Multi-Propriedade

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `GET` | `/api/v1/properties` | Pública | Lista todas as propriedades rurais cadastradas com contagem de parcelas, área cultivada e chaves IoT ativas |
| `POST` | `/api/v1/properties` | JWT | Cadastra nova propriedade rural (requer admin ou agrônomo) e grava na trilha de auditoria |
| `DELETE` | `/api/v1/properties/{id}` | JWT | Remove propriedade rural sem parcelas vinculadas (requer admin) |
| `GET` | `/api/v1/properties/{id}` | Pública | Detalha propriedade rural e suas parcelas vinculadas |
| `PUT` | `/api/v1/properties/{id}` | JWT | Atualiza dados cadastrais de uma propriedade rural (requer admin ou agrônomo) |

### RAG agronômico

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `GET` | `/api/v1/rag/documents` | Pública | Lista documentos adicionados pelo usuário a base de conhecimento |
| `POST` | `/api/v1/rag/documents` | JWT | Adiciona documento (protocolo, laudo, recomendação técnica) ao índice RAG; reindexação imediata (admin ou agrônomo) |
| `DELETE` | `/api/v1/rag/documents/{id}` | JWT | Remove documento do índice RAG (admin) |
| `GET` | `/api/v1/rag/index` | Pública | Estatísticas do índice BM25 (documentos por origem, fragmentos, vocabulário, tempo de construção e parâmetros) |
| `POST` | `/api/v1/rag/search` | Pública | Busca BM25 local sobre a base de conhecimento de viticultura e fruticultura, registros vivos da fazenda (alertas, caderno de campo, fichas, safras, varreduras de sensores) e documentos do usuário, com trechos e citações numeradas |

### Satélite

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `GET` | `/api/v1/satellite/scenes` | Pública | Busca cenas Sentinel-2 L2A na API STAC Copernicus Data Space e gera script GEE |

### Pulverização & calda

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `POST` | `/api/v1/spray/plan` | Pública | Calcula plano agronômico de calda (VRA subzonas, TRV ou uniforme), tanques cheios/parcial, ordem WALES/ABNT, PHI, custo e cruzamento com janelas 72h; save_plan=true persiste em SQLite com JWT + auditoria |
| `GET` | `/api/v1/spray/plans` | Pública | Lista planos de calda salvos no banco (com filtro opcional ?parcel_id=) |
| `GET` | `/api/v1/spray/windows` | Pública | Classifica janelas climáticas horárias de pulverização sem deriva (72h Open-Meteo + Delta-T + Ponto de Orvalho + VPD + fallback offline) em verde/amarela/vermelha |

### Visão computacional

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `POST` | `/api/v1/vision/analyze` | Pública | Detecta cachos/frutos e lesões foliares via ONNX Runtime (YOLOv8 + CoreML Apple Silicon) ou fallback Rust, convertendo em produtividade calibrada por cultivar (cachos/planta, kg/planta, t/ha) e severidade foliar na escala Horsfall-Barratt (1-12) |
| `POST` | `/api/v1/vision/annotate` | Pública | Retorna imagem PNG anotada no servidor Rust (ONNX YOLOv8 ou fallback) com bounding boxes e cabeçalhos X-Vision-Backend, X-Yield-Est-T-Ha e X-HB-Grade |
| `GET` | `/api/v1/vision/calibration` | Pública | Retorna tabela de calibração agronômica por cultivar (uva e maçã), fatores por sistema de condução e escala completa de 12 graus de Horsfall-Barratt (1945) |
| `GET` | `/api/v1/vision/history` | Pública | Retorna histórico temporal de inspeções de visão computacional por parcela/propriedade com tendências de produtividade (t/ha), evolução na escala Horsfall-Barratt (1-12), sparklines e ranking comparativo |
| `POST` | `/api/v1/vision/onnx/decode-test` | Pública | Executa o decodificador completo de tensores YOLOv8 ([1,5,8400], [1,4+C,N] ou [1,N,4+C]) com reversão de letterbox 640x640 e supressão NMS IoU |
| `GET` | `/api/v1/vision/onnx/status` | Pública | Diagnostica o motor neural ONNX Runtime (feature ort, suporte CoreML Apple Silicon, validação protobuf ModelProto do .onnx, SHA-256, dylib e status de fallback) |

### Servidor MCP Nativo

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `POST` | `/mcp` | Pública | Endpoint JSON-RPC 2.0 Streamable HTTP expondo as ferramentas agronômicas (lista dinâmica em tools/list), Laboratório de IA (catálogo de modelos e simulador What-If), Classificador Probabilístico ML de Doenças 72h (Logística L2 + Platt), ML Preditivo de Produtividade (Ridge + GBDS), Visão Avançada (Horsfall-Barratt), Motor Neural ONNX/CoreML, Copiloto IA ReAct, Hardware Edge AU915, calda antideriva, segurança, governança e storage para agentes de IA |

### Observabilidade Prometheus

| Método | Caminho | Acesso | Descrição |
|---|---|---|---|
| `GET` | `/metrics` | Pública | Métricas operacionais no formato padrão Prometheus/Grafana |
