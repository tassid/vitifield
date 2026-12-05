---
title: Ferramentas MCP
parent: Português
nav_order: 7
---

> English version: [MCP tools](../en/mcp-tools.md)

# Ferramentas MCP

O MCP (Model Context Protocol) é o padrão aberto que permite a assistentes de IA chamarem ferramentas de um sistema. O VitiField Pro tem um servidor MCP nativo com **44 ferramentas**, disponível de duas formas:

- **HTTP:** `POST /mcp` com JSON-RPC 2.0 (`tools/list` e `tools/call`).
- **Entrada e saída padrão:** `vitifield-rs --mcp-stdio`, usado pelo Claude Desktop e outros clientes locais. Nesse modo a saída padrão contém apenas mensagens do protocolo; os logs vão para a saída de erro.

O Copiloto do próprio sistema usa essas mesmas ferramentas para responder perguntas.

## Exemplo

```bash
curl -s -X POST http://127.0.0.1:8080/mcp -H 'Content-Type: application/json' -d '{
  "jsonrpc": "2.0", "id": 1, "method": "tools/call",
  "params": {"name": "prever_risco_doencas_ml", "arguments": {"parcel_id": "p3"}}
}'
```

## Configuração em clientes

Os arquivos prontos ficam em `infra/mcp_configs/`: `claude_desktop_config.json` (Windows e Linux), `macos_claude_desktop_config.json` (Mac, binário direto ou via `start_mac.sh --mcp-stdio`) e `openbot_mcp_config.json`. Copie o conteúdo para o arquivo de configuração do cliente, ajuste os caminhos e reinicie o cliente.

## Lista completa

### Parcelas e geo (7)

| Ferramenta | O que faz | Parâmetros |
|---|---|---|
| `listar_parcelas` | Lista todas as parcelas de uva e maçã cadastradas com NDVI, sanidade, horas de frio exigidas e estimativa 3D. | nenhum |
| `criar_parcela` | Cadastra uma nova parcela de uva ou maçã na plataforma independente com geometria automática. | `altitude_m`, `area_ha`*, `chilling_hours_req`, `code`*, `crop_type`*, `cultivar`*, `name`* |
| `listar_propriedades` | Lista propriedades rurais cadastradas (multi-propriedade) com município, UF, altitude, área total, contagem de parcelas e chaves IoT ativas; informe property_id para detalhar parcelas vinculadas. | `property_id` |
| `analisar_geometria_espacial` | Analisa geometria GeoJSON (CAR/QGIS), KML 2.2 (Google Earth) ou WKT POLYGON e calcula área geodésica em hectares, perímetro em metros, centroide, bbox e detecção de sobreposição com parcelas cadastradas. | `content`*, `format` |
| `localizar_parcela_gps` | Identifica em qual parcela o ponto GPS (latitude, longitude) esta contido via ray-casting ou retorna a parcela mais próxima e distância Haversine em metros. | `lat`*, `lon`* |
| `gerar_prescricao_geojson` | Gera FeatureCollection GeoJSON RFC 7946 de taxa variável (pulverização, irrigação e colheita seletiva). | `parcel_id` |
| `gerar_relatorio_parcela` | Gera dossiê agronômico completo (resumo estruturado + HTML imprimível) com vigor, sanidade, prescrição VRA, alertas e leituras IoT da parcela. | `parcel_id` |

### Clima e satélite (6)

| Ferramenta | O que faz | Parâmetros |
|---|---|---|
| `consultar_clima_ao_vivo` | Consulta Open-Meteo ao vivo (Vacaria/RS ou coordenadas informadas) e calcula Horas de Frio <=7,2C, Utah, Índice de Frio Noturno, GDD, Geada, Míldio e Sarna. | `forecast_days`, `lat`, `lon`, `past_days` |
| `analisar_csv_estacao` | Importa série CSV de qualquer estação meteorológica própria e retorna Horas de Frio, Frio Noturno, GDD, Geada, Míldio e Sarna. | `csv_text`* |
| `rastrear_frio_sazonal` | Consulta e calcula o rastreador sazonal de Horas de Frio (maio-setembro) via Open-Meteo Archive API + cache SQLite + fallback sintético rotulado, retornando Weinberger <=7,2C, Utah Modificado, Modelo Dinâmico (Chill Portions), quebra mensal e progresso de dormência para Chardonnay (250 HF), Syrah (300 HF), Cabernet Sauvignon (350 HF), Gala (600 HF), Fuji (750 HF) e parcelas cadastradas. | `altitude_m`, `lat`, `lon`, `offline`, `refresh`, `year` |
| `comparar_safras_frio` | Compara o acúmulo de frio de inverno (maio-setembro) entre 2 a 5 safras (ex.: [2024, 2025]), destacando anomalias de inverno e percentual de cumprimento de dormência em Gala e Fuji. | `altitude_m`, `lat`, `lon`, `offline`, `years` |
| `buscar_cenas_sentinel2` | Busca cenas reais Sentinel-2 L2A via Copernicus Data Space STAC API para a parcela. | `days_back`, `max_cloud`, `parcel_id` |
| `gerar_script_gee` | Gera script Python pronto para Google Earth Engine (NDVI/NDRE/NDWI) sobre o polígono da parcela. | `parcel_id` |

### IoT e edge (6)

| Ferramenta | O que faz | Parâmetros |
|---|---|---|
| `registrar_leitura_iot` | Grava leitura de sensor IoT / estação meteorológica no banco da plataforma e aciona motor automático de alertas (geada, míldio, sarna, déficit hídrico). | `leaf_wetness_hours`, `parcel_id`*, `precipitation_mm`, `relative_humidity_pct`*, `soil_moisture_pct`*, `temperature_c`* |
| `exportar_iot_csv` | Exporta série histórica de leituras das estações IoT ESP32 em formato CSV pronto para planilhas ou análise estatística. | `limit`, `parcel_id` |
| `decodificar_uplink_lorawan` | Decodifica uplink LoRaWAN (TTN v3, ChirpStack ou payload binário Base64 de 10 bytes AU915), grava telemetria e aciona motor automático de alertas. | `decoded_payload`, `device_id`, `frm_payload`, `parcel_id` |
| `codificar_decodificar_lorawan_10b` | Codifica ou decodifica bit-a-bit o frame binário compactado de 10 bytes AU915 Brasil (compatível com esp32_lorawan_node.ino e tools/mqtt_bridge.py), calculando Time-on-Air Semtech (SF7..SF12), qualidade RF (RSSI/SNR) e autonomia estimada da bateria 18650. | `bandwidth_khz`, `battery_mah`, `frm_payload`, `hex_payload`, `leaf_wetness_hours`, `mode`, `precipitation_mm`, `relative_humidity_pct`, `rssi_dbm`, `snr_db`, `soil_moisture_pct`, `spreading_factor`, `temperature_c`, `tx_interval_sec` |
| `diagnosticar_nos_edge` | Lista nos Hardware Edge LoRaWAN AU915 e gateways MQTT locais com qualidade de enlace RF (RSSI/SNR), tensão da bateria 18650, pacotes recebidos e replays de buffer offline; opcionalmente gera kit de provisionamento para uma parcela. | `gateway_id`, `include_provision`, `parcel_id`, `stale_after_min` |
| `gerenciar_chaves_iot` | Gerencia chaves IoT por estação de campo com hash SHA-256 em SQLite (action: 'list', 'create' ou 'revoke'). Em 'create', retorna a chave plana apenas uma vez. | `action`, `expires_in_days`, `include_revoked`, `key_id`, `name`, `parcel_id`, `property_id`, `station_id` |

### Manejo e operação (7)

| Ferramenta | O que faz | Parâmetros |
|---|---|---|
| `listar_alertas_ativos` | Lista alertas agronômicos ativos (geada, míldio, sarna e déficit hídrico) disparados automaticamente pela telemetria IoT. | `only_active` |
| `registrar_manejo_campo` | Registra operação de campo no Caderno Digital com produto, dose/ha, custo e período de carência (PHI em dias). | `cost_brl_ha`, `dose_per_ha`, `notes`, `operation_type`*, `parcel_id`*, `phi_days`, `product_name`*, `unit` |
| `listar_manejo_campo` | Lista registros do Caderno de Campo Digital (pulverização, irrigação, poda, colheita) com status automático de período de carência antes da colheita. | `limit`, `parcel_id` |
| `consultar_janelas_pulverizacao` | Consulta previsão horária de 72h (Open-Meteo ao vivo ou modo offline) e classifica cada hora em verde (vento < 10 km/h, UR > 55%, T < 28 C, Delta-T <= 8 C), amarela (cautela) ou vermelha (proibida/deriva), retornando os melhores blocos contínuos e bico recomendado. | `altitude_m`, `hours`, `lat`, `lon`, `offline`, `parcel_id` |
| `planejar_calda_pulverizacao` | Calcula plano agronômico completo de calda (VRA por subzonas 2x2, TRV ou uniforme), número de tanques cheios e tanque parcial final, dosagem por tanque (per_ha, per_100l, pct_vv), ordem físico-química de mistura WALES/ABNT, tempo operacional, carência PHI e cruzamento com janelas antideriva 72h. | `dead_volume_l`, `include_weather_windows`, `offline`, `parcel_id`, `products`, `refill_time_min`, `safety_margin_pct`, `tank_capacity_l`, `volume_mode`, `work_rate_ha_h` |
| `otimizar_operacoes_vitigeoss` | Executa otimizador First Fit + Local Search nativo em Rust (microssegundos) balanceando prazo, custo e impacto ambiental. | `priority` |
| `simular_margem_safra` | Simula receita bruta esperada, economia de calda por taxa variável (VRA), perdas evitadas por alertas, payback em dias e ROI do hardware ESP32 com nuvem OCI Always Free. | `apple_price_brl_kg`, `avoided_loss_pct`, `conventional_spray_cost_brl_ha`, `esp32_nodes_count`, `grape_price_brl_kg`, `parcel_id` |

### Visão (3)

| Ferramenta | O que faz | Parâmetros |
|---|---|---|
| `diagnosticar_motor_onnx` | Diagnostica o motor neural ONNX Runtime (crate ort + CoreML Apple Silicon), valida o cabeçalho protobuf do arquivo .onnx em disco e opcionalmente executa auto-teste do decodificador YOLOv8 [1,5,8400] (reversão letterbox + NMS IoU). | `conf_threshold`, `iou_threshold`, `parcel_id`, `run_decode_self_test` |
| `analisar_produtividade_e_severidade_visao` | Converte detecções de visão computacional (imagem sintética da parcela ou contagens informadas) em estimativa agronômica de produtividade (cachos ou frutos/planta, kg/planta e t/ha calibrado por cultivar) e severidade foliar na escala Horsfall-Barratt (graus 1 a 12), com opção de persistir no histórico. | `detected_units`, `green_canopy_coverage_pct`, `image_lesion_coverage_pct`, `lesion_spots_detected`, `occlusion_factor`, `parcel_id`, `persist_log`, `plants_in_frame`, `plants_per_ha`, `unit_weight_g` |
| `historico_comparativo_visao` | Consulta o histórico temporal de inspeções de visão computacional por parcela ou propriedade, retornando tendências de produtividade estimada (t/ha), evolução na escala Horsfall-Barratt (1-12), sparklines e ranking comparativo entre talhões. | `limit`, `parcel_id`, `property_id` |

### ML e IA (10)

| Ferramenta | O que faz | Parâmetros |
|---|---|---|
| `prever_produtividade_ml` | Executa o motor de Machine Learning em Rust puro (Regressão Ridge L2 + Gradient Boosted Decision Stumps) treinado em harvest_history para prever produtividade (t/ha, toneladas totais, intervalo de confiança conformal 90% e contribuições aditivas por variável) de uma parcela especifica ou de toda a propriedade. | `chilling_hours`, `clusters_per_plant`, `disease_severity_pct`, `gdd_accumulated`, `ndre_mean`, `ndvi_mean`, `parcel_id`, `rainfall_mm`, `soil_moisture_pct` |
| `treinar_modelo_produtividade_ml` | Treina e avalia via validação cruzada estratificada 5-fold o motor ML preditivo de produtividade em Rust puro (Ridge L2 + Gradient Boosted Decision Stumps) sobre harvest_history, retornando R2, MAE, RMSE, MAPE, comparativo Ridge vs GBDS vs Ensemble e ranking de importância de variáveis. | `cv_folds`, `learning_rate`, `n_estimators`, `ridge_lambda` |
| `prever_risco_doencas_ml` | Executa o classificador probabilístico ML em Rust puro (Regressão Logística L2 via IRLS + Calibração Platt out-of-fold) para estimar risco 72h de Míldio da Videira, Sarna da Macieira e Déficit Hídrico, com explicabilidade aditiva por variável (log-odds e pontos percentuais) para uma parcela ou toda a fazenda. | `leaf_wetness_hours_72h`, `ndre_mean`, `ndvi_mean`, `parcel_id`, `precipitation_mm_72h`, `prior_disease_pct`, `relative_humidity_pct`, `soil_moisture_pct`, `temperature_c` |
| `treinar_modelo_doencas_ml` | Treina e valida via validação cruzada estratificada K-fold os 3 classificadores probabilísticos de doenças foliares e estresse 72h (Míldio, Sarna e Déficit Hídrico) usando Regressão Logística L2 + Calibração Platt, retornando Precision, Recall, F1, ROC-AUC, PR-AUC, Brier Score, matriz de confusão e importância de variáveis. | `calibrate_platt`, `cv_folds`, `l2_lambda`, `max_iter` |
| `listar_modelos_ml` | Lista o catálogo de modelos de IA da fazenda (produtividade Ridge/GBDS/Hibrido, classificadores de Míldio, Sarna e Déficit Hídrico e visão YOLOv8 ONNX) com métricas de validação cruzada (R2, MAE, RMSE, ROC-AUC, F1, Brier), nota de qualidade A-D e variáveis mais importantes. | `family` |
| `simular_cenario_what_if` | Simula cenários climáticos e agronômicos (what-if) sobre os dados ao vivo dos talhões: aplica deltas de temperatura, umidade, chuva, molhamento, solo, horas de frio, NDVI e severidade (com GDD e VPD recalculados fisicamente) e devolve variação de produtividade (t/ha, toneladas, receita), mudança de probabilidade de mildio/sarna/deficit hídrico 72h, curva de sensibilidade térmica, diagrama tornado e recomendações. | `chilling_hours_delta`, `disease_severity_delta_pct`, `humidity_delta_pct`, `include_sensitivity`, `leaf_wetness_delta_h`, `ndvi_delta`, `parcel_id`, `preset`, `rainfall_delta_pct`, `season_days`, `soil_moisture_delta_pct`, `temperature_delta_c` |
| `detectar_anomalias_sensores` | Detecta anomalias não-supervisionadas nos sensores IoT das estações (Z-score robusto MAD estilo Hampel, pico irreal, salto em degrau, sensor congelado, deriva Theil-Sen contra o consenso das estações, valor implausível e lacuna de transmissão) e devolve escore de confiabilidade 0-100 por estação. Somente leitura: não grava varredura nem cria alertas. | `hours`, `limit`, `parcel_id`, `severity_min` |
| `buscar_conhecimento_agronomico` | Busca BM25 no RAG agronômico local: base de conhecimento de viticultura e fruticultura de clima temperado (doenças, geada, frio, irrigação, deriva, nutrição, colheita), registros vivos da fazenda (alertas, caderno de campo, fichas de talhão, relatórios de safra, varreduras de sensores) e documentos adicionados pelo usuário. Devolve trechos ranqueados com citação numerada [n] e referência da fonte. | `crop`, `parcel_id`, `query`*, `sources`, `top_k` |
| `perguntar_copiloto_agronomico` | Envia uma pergunta agronômica simples ou composta ao Copiloto IA ReAct Multi-Ferramenta (Ollama Apple Silicon, OpenAI-compatível ou Router Local aterrado nas 37 ferramentas MCP), retornando resposta, passos ReAct encadeados, cartões de evidências estruturados e veredito operacional. | `max_steps`, `message`*, `offline`, `parcel_id`, `provider`, `session_id` |
| `diagnosticar_ia_local` | Diagnostica a pilha de IA local: plataforma (Apple Silicon M1-M4), servidor Ollama e modelos LLM baixados, modelo configurado, ONNX Runtime/CoreML e modelo YOLOv8, acurácia dos modelos ML (R2, ROC-AUC, notas), índice RAG BM25 e última varredura de sensores, com próximos passos. | `probe_ollama` |

### Administração (5)

| Ferramenta | O que faz | Parâmetros |
|---|---|---|
| `auditar_seguranca_sistema` | Executa auditoria completa de segurança e prontidão de produção v6.0 (segredos JWT/IoT, integridade SQLite WAL/FK, cadeia SHA-256 de auditoria, RBAC, cabeçalhos HTTP, paridade PostGIS e modelo ONNX). | nenhum |
| `consultar_trilha_auditoria` | Consulta a trilha de auditoria imutável (cadeia SHA-256) das operações de escrita autenticadas, verificando integridade (chain_valid) e permitindo filtrar por ator, ação ou tipo de recurso. | `action`, `actor`, `limit`, `resource_type` |
| `criar_backup_banco` | Executa snapshot online atômico do banco SQLite (VACUUM INTO) e retorna nome, caminho e tamanho em bytes. | nenhum |
| `diagnosticar_storage_dual` | Inspeciona a camada de repositório dual-backend (SQLite + PostgreSQL/PostGIS), contagem por tabela, plano/checksum SHA-256 de infra/migrations/postgis.sql e opcionalmente testa conectividade PostGIS ao vivo. | `check_postgis`, `database_url`, `timeout_ms` |
| `exportar_estado_json` | Exporta snapshot JSON completo e sanitizado do estado da plataforma (sem hashes de senha ou segredos de API), com checksum SHA-256 determinístico e status de integridade da trilha de auditoria. | `include_season_series`, `property_id` |

Parâmetros com `*` são obrigatórios.
