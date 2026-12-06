use std::io::{self, BufRead, Write};

use serde_json::{json, Value};

use crate::config::AppConfig;
use crate::db::Database;
use crate::models::{
    FieldLogIn, IoTApiKeyCreateIn, IoTApiKeyCreatedOut, IoTReadingIn, JsonRpcRequest,
    JsonRpcResponse, ParcelCreateIn,
};
use crate::services::{
    alerts, backup, economics, edge, geo, governance, lorawan, meteo, ml_disease, ml_yield,
    onnx_engine, prescription, report, satellite, season, security, spray, vision,
    vision_analytics, vitigeoss,
};
use crate::storage::{snapshot::ExportStateOptions, StorageManager};

pub mod ai_tools;

pub fn list_tools_schema() -> Value {
    let mut schema = base_tools_schema();
    if let Some(arr) = schema["tools"].as_array_mut() {
        arr.extend(ai_tools::ai_tool_schemas());
    }
    schema
}

fn base_tools_schema() -> Value {
    json!({
        "tools": [
            {
                "name": "listar_parcelas",
                "description": "Lista todas as parcelas de uva e maçã cadastradas com NDVI, sanidade, horas de frio exigidas e estimativa 3D.",
                "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
            },
            {
                "name": "consultar_clima_ao_vivo",
                "description": "Consulta Open-Meteo ao vivo (Vacaria/RS ou coordenadas informadas) e calcula Horas de Frio <=7,2C, Utah, Índice de Frio Noturno, GDD, Geada, Míldio e Sarna.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "lat": {"type": "number"},
                        "lon": {"type": "number"},
                        "past_days": {"type": "integer", "default": 7},
                        "forecast_days": {"type": "integer", "default": 7}
                    }
                }
            },
            {
                "name": "analisar_csv_estacao",
                "description": "Importa serie CSV de qualquer estação meteorologica propria e retorna Horas de Frio, Frio Noturno, GDD, Geada, Míldio e Sarna.",
                "inputSchema": {
                    "type": "object",
                    "properties": {"csv_text": {"type": "string"}},
                    "required": ["csv_text"]
                }
            },
            {
                "name": "buscar_cenas_sentinel2",
                "description": "Busca cenas reais Sentinel-2 L2A via Copernicus Data Space STAC API para a parcela.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "parcel_id": {"type": "string", "default": "p1"},
                        "days_back": {"type": "integer", "default": 120},
                        "max_cloud": {"type": "number", "default": 25}
                    }
                }
            },
            {
                "name": "gerar_script_gee",
                "description": "Gera script Python pronto para Google Earth Engine (NDVI/NDRE/NDWI) sobre o poligono da parcela.",
                "inputSchema": {
                    "type": "object",
                    "properties": {"parcel_id": {"type": "string", "default": "p1"}}
                }
            },
            {
                "name": "otimizar_operacoes_vitigeoss",
                "description": "Executa otimizador First Fit + Local Search nativo em Rust (microssegundos) balanceando prazo, custo e impacto ambiental.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "priority": {"type": "string", "enum": ["balanced", "time", "environment"], "default": "time"}
                    }
                }
            },
            {
                "name": "gerar_prescricao_geojson",
                "description": "Gera FeatureCollection GeoJSON RFC 7946 de taxa variavel (pulverização, irrigação e colheita seletiva).",
                "inputSchema": {
                    "type": "object",
                    "properties": {"parcel_id": {"type": "string", "default": "p3"}}
                }
            },
            {
                "name": "registrar_leitura_iot",
                "description": "Grava leitura de sensor IoT / estação meteorologica no banco da plataforma e aciona motor automatico de alertas (geada, míldio, sarna, déficit hídrico).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "parcel_id": {"type": "string"},
                        "temperature_c": {"type": "number"},
                        "relative_humidity_pct": {"type": "number"},
                        "soil_moisture_pct": {"type": "number"},
                        "leaf_wetness_hours": {"type": "number", "default": 0.0},
                        "precipitation_mm": {"type": "number", "default": 0.0}
                    },
                    "required": ["parcel_id", "temperature_c", "relative_humidity_pct", "soil_moisture_pct"]
                }
            },
            {
                "name": "listar_alertas_ativos",
                "description": "Lista alertas agronomicos ativos (geada, míldio, sarna e déficit hídrico) disparados automaticamente pela telemetria IoT.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "only_active": {"type": "boolean", "default": true}
                    }
                }
            },
            {
                "name": "criar_parcela",
                "description": "Cadastra uma nova parcela de uva ou maçã na plataforma independente com geometria automatica.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "code": {"type": "string"},
                        "name": {"type": "string"},
                        "crop_type": {"type": "string", "enum": ["uva", "maca"]},
                        "cultivar": {"type": "string"},
                        "area_ha": {"type": "number"},
                        "altitude_m": {"type": "integer", "default": 970},
                        "chilling_hours_req": {"type": "integer", "default": 300}
                    },
                    "required": ["code", "name", "crop_type", "cultivar", "area_ha"]
                }
            },
            {
                "name": "gerar_relatorio_parcela",
                "description": "Gera dossie agronomico completo (resumo estruturado + HTML imprimivel) com vigor, sanidade, prescricao VRA, alertas e leituras IoT da parcela.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "parcel_id": {"type": "string", "default": "p1"}
                    }
                }
            },
            {
                "name": "exportar_iot_csv",
                "description": "Exporta serie historica de leituras das estações IoT ESP32 em formato CSV pronto para planilhas ou analise estatistica.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "parcel_id": {"type": "string"},
                        "limit": {"type": "integer", "default": 50}
                    }
                }
            },
            {
                "name": "listar_manejo_campo",
                "description": "Lista registros do Caderno de Campo Digital (pulverização, irrigação, poda, colheita) com status automatico de período de carência antes da colheita.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "parcel_id": {"type": "string"},
                        "limit": {"type": "integer", "default": 30}
                    }
                }
            },
            {
                "name": "registrar_manejo_campo",
                "description": "Registra operação de campo no Caderno Digital com produto, dose/ha, custo e período de carência (PHI em dias).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "parcel_id": {"type": "string"},
                        "operation_type": {"type": "string", "enum": ["pulverizacao", "irrigacao", "poda", "raleio", "colheita"]},
                        "product_name": {"type": "string"},
                        "dose_per_ha": {"type": "number", "default": 0.0},
                        "unit": {"type": "string", "default": "L/ha"},
                        "cost_brl_ha": {"type": "number", "default": 0.0},
                        "phi_days": {"type": "integer", "default": 0},
                        "notes": {"type": "string", "default": ""}
                    },
                    "required": ["parcel_id", "operation_type", "product_name"]
                }
            },
            {
                "name": "simular_margem_safra",
                "description": "Simula receita bruta esperada, economia de calda por taxa variavel (VRA), perdas evitadas por alertas, payback em dias e ROI do hardware ESP32 com nuvem OCI Always Free.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "parcel_id": {"type": "string"},
                        "grape_price_brl_kg": {"type": "number", "default": 5.8},
                        "apple_price_brl_kg": {"type": "number", "default": 3.2},
                        "conventional_spray_cost_brl_ha": {"type": "number", "default": 4200.0},
                        "esp32_nodes_count": {"type": "integer", "default": 2},
                        "avoided_loss_pct": {"type": "number", "default": 6.5}
                    }
                }
            },
            {
                "name": "decodificar_uplink_lorawan",
                "description": "Decodifica uplink LoRaWAN (TTN v3, ChirpStack ou payload binario Base64 de 10 bytes AU915), grava telemetria e aciona motor automatico de alertas.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "parcel_id": {"type": "string", "default": "p5"},
                        "device_id": {"type": "string", "default": "lora-vacaria-p5"},
                        "frm_payload": {"type": "string"},
                        "decoded_payload": {"type": "object"}
                    }
                }
            },
            {
                "name": "criar_backup_banco",
                "description": "Executa snapshot online atomico do banco SQLite (VACUUM INTO) e retorna nome, caminho e tamanho em bytes.",
                "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
            },
            {
                "name": "analisar_geometria_espacial",
                "description": "Analisa geometria GeoJSON (CAR/QGIS), KML 2.2 (Google Earth) ou WKT POLYGON e calcula área geodesica em hectares, perimetro em metros, centroide, bbox e deteccao de sobreposicao com parcelas cadastradas.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "content": {"type": "string"},
                        "format": {"type": "string", "enum": ["auto", "geojson", "kml", "wkt"], "default": "auto"}
                    },
                    "required": ["content"]
                }
            },
            {
                "name": "localizar_parcela_gps",
                "description": "Identifica em qual parcela o ponto GPS (latitude, longitude) esta contido via ray-casting ou retorna a parcela mais próxima e distancia Haversine em metros.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "lat": {"type": "number"},
                        "lon": {"type": "number"}
                    },
                    "required": ["lat", "lon"]
                }
            },
            {
                "name": "rastrear_frio_sazonal",
                "description": "Consulta e calcula o rastreador sazonal de Horas de Frio (Maio-Setembro) via Open-Meteo Archive API + cache SQLite + fallback sintetico rotulado, retornando Weinberger <=7,2C, Utah Modificado, Modelo Dinamico (Chill Portions), quebra mensal e progresso de dormência para Chardonnay (250 HF), Syrah (300 HF), Cabernet Sauvignon (350 HF), Gala (600 HF), Fuji (750 HF) e parcelas cadastradas.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "year": {"type": "integer", "default": 2025},
                        "lat": {"type": "number"},
                        "lon": {"type": "number"},
                        "altitude_m": {"type": "integer", "default": 970},
                        "refresh": {"type": "boolean", "default": false},
                        "offline": {"type": "boolean", "default": false}
                    }
                }
            },
            {
                "name": "comparar_safras_frio",
                "description": "Compara o acumulo de frio de inverno (Maio-Setembro) entre 2 a 5 safras (ex.: [2024, 2025]), destacando anomalias de inverno e percentual de cumprimento de dormência em Gala e Fuji.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "years": {
                            "type": "array",
                            "items": {"type": "integer"},
                            "default": [2024, 2025]
                        },
                        "lat": {"type": "number"},
                        "lon": {"type": "number"},
                        "altitude_m": {"type": "integer", "default": 970},
                        "offline": {"type": "boolean", "default": false}
                    }
                }
            },
            {
                "name": "listar_propriedades",
                "description": "Lista propriedades rurais cadastradas (multi-propriedade) com municipio, UF, altitude, área total, contagem de parcelas e chaves IoT ativas; informe property_id para detalhar parcelas vinculadas.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "property_id": {"type": "string"}
                    }
                }
            },
            {
                "name": "gerenciar_chaves_iot",
                "description": "Gerencia chaves IoT por estação de campo com hash SHA-256 em SQLite (action: 'list', 'create' ou 'revoke'). Em 'create', retorna a chave plana apenas uma vez.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "action": {"type": "string", "enum": ["list", "create", "revoke"], "default": "list"},
                        "property_id": {"type": "string", "default": "prop-vacaria-01"},
                        "include_revoked": {"type": "boolean", "default": true},
                        "name": {"type": "string"},
                        "station_id": {"type": "string"},
                        "parcel_id": {"type": "string"},
                        "expires_in_days": {"type": "integer"},
                        "key_id": {"type": "integer"}
                    }
                }
            },
            {
                "name": "consultar_trilha_auditoria",
                "description": "Consulta a trilha de auditoria imutavel (cadeia SHA-256) das operações de escrita autenticadas, verificando integridade (chain_valid) e permitindo filtrar por ator, ação ou tipo de recurso.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "actor": {"type": "string"},
                        "action": {"type": "string"},
                        "resource_type": {"type": "string"},
                        "limit": {"type": "integer", "default": 30}
                    }
                }
            },
            {
                "name": "diagnosticar_storage_dual",
                "description": "Inspeciona a camada de repositorio dual-backend (SQLite + PostgreSQL/PostGIS), contagem por tabela, plano/checksum SHA-256 de infra/migrations/postgis.sql e opcionalmente testa conectividade PostGIS ao vivo.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "check_postgis": {"type": "boolean", "default": false},
                        "database_url": {"type": "string"},
                        "timeout_ms": {"type": "integer", "default": 2500}
                    }
                }
            },
            {
                "name": "exportar_estado_json",
                "description": "Exporta snapshot JSON completo e sanitizado do estado da plataforma (sem hashes de senha ou segredos de API), com checksum SHA-256 deterministico e status de integridade da trilha de auditoria.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "property_id": {"type": "string"},
                        "include_season_series": {"type": "boolean", "default": false}
                    }
                }
            },
            {
                "name": "consultar_janelas_pulverizacao",
                "description": "Consulta previsão horaria de 72h (Open-Meteo ao vivo ou modo offline) e classifica cada hora em verde (vento < 10 km/h, UR > 55%, T < 28 C, Delta-T <= 8 C), amarela (cautela) ou vermelha (proibida/deriva), retornando os melhores blocos continuos e bico recomendado.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "parcel_id": {"type": "string", "default": "p3"},
                        "lat": {"type": "number"},
                        "lon": {"type": "number"},
                        "altitude_m": {"type": "integer"},
                        "hours": {"type": "integer", "default": 72},
                        "offline": {"type": "boolean", "default": false}
                    }
                }
            },
            {
                "name": "planejar_calda_pulverizacao",
                "description": "Calcula plano agronomico completo de calda (VRA por subzonas 2x2, TRV ou uniforme), numero de tanques cheios e tanque parcial final, dosagem por tanque (per_ha, per_100l, pct_vv), ordem fisico-quimica de mistura WALES/ABNT, tempo operacional, carência PHI e cruzamento com janelas antideriva 72h.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "parcel_id": {"type": "string", "default": "p3"},
                        "volume_mode": {"type": "string", "enum": ["vra_subzones", "uniform", "trv"], "default": "vra_subzones"},
                        "tank_capacity_l": {"type": "number", "default": 400.0},
                        "dead_volume_l": {"type": "number", "default": 12.0},
                        "safety_margin_pct": {"type": "number", "default": 5.0},
                        "work_rate_ha_h": {"type": "number", "default": 1.6},
                        "refill_time_min": {"type": "number", "default": 18.0},
                        "products": {"type": "array", "items": {"type": "object"}},
                        "include_weather_windows": {"type": "boolean", "default": true},
                        "offline": {"type": "boolean", "default": false}
                    }
                }
            },
            {
                "name": "codificar_decodificar_lorawan_10b",
                "description": "Codifica ou decodifica bit-a-bit o frame binario compactado de 10 bytes AU915 Brasil (compativel com esp32_lorawan_node.ino e tools/mqtt_bridge.py), calculando Time-on-Air Semtech (SF7..SF12), qualidade RF (RSSI/SNR) e autonomia estimada da bateria 18650.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "mode": {"type": "string", "enum": ["encode", "decode"], "default": "encode"},
                        "temperature_c": {"type": "number"},
                        "relative_humidity_pct": {"type": "number"},
                        "soil_moisture_pct": {"type": "number"},
                        "leaf_wetness_hours": {"type": "number"},
                        "precipitation_mm": {"type": "number"},
                        "frm_payload": {"type": "string"},
                        "hex_payload": {"type": "string"},
                        "spreading_factor": {"type": "integer", "default": 9},
                        "bandwidth_khz": {"type": "integer", "default": 125},
                        "tx_interval_sec": {"type": "integer", "default": 900},
                        "battery_mah": {"type": "number", "default": 3000.0},
                        "rssi_dbm": {"type": "integer"},
                        "snr_db": {"type": "number"}
                    }
                }
            },
            {
                "name": "diagnosticar_nos_edge",
                "description": "Lista nos Hardware Edge LoRaWAN AU915 e gateways MQTT locais com qualidade de enlace RF (RSSI/SNR), tensao da bateria 18650, pacotes recebidos e replays de buffer offline; opcionalmente gera kit de provisionamento para uma parcela.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "parcel_id": {"type": "string"},
                        "gateway_id": {"type": "string"},
                        "include_provision": {"type": "boolean", "default": false},
                        "stale_after_min": {"type": "integer", "default": 60}
                    }
                }
            },
            {
                "name": "auditar_seguranca_sistema",
                "description": "Executa auditoria completa de seguranca e prontidao de produção v6.0 (segredos JWT/IoT, integridade SQLite WAL/FK, cadeia SHA-256 de auditoria, RBAC, cabecalhos HTTP, paridade PostGIS e modelo ONNX).",
                "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
            },
            {
                "name": "perguntar_copiloto_agronomico",
                "description": "Envia uma pergunta agronomica simples ou composta ao Copiloto IA ReAct Multi-Ferramenta (Ollama Apple Silicon, OpenAI-compativel ou Router Local aterrado nas 37 ferramentas MCP), retornando resposta, passos ReAct encadeados, cartoes de evidencias estruturados e veredito operacional.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "message": {"type": "string"},
                        "parcel_id": {"type": "string"},
                        "session_id": {"type": "string", "default": "mcp-session"},
                        "provider": {"type": "string", "enum": ["auto", "local_router", "ollama", "openai"], "default": "auto"},
                        "max_steps": {"type": "integer", "minimum": 1, "maximum": 6, "default": 5},
                        "offline": {"type": "boolean", "default": false}
                    },
                    "required": ["message"]
                }
            },
            {
                "name": "diagnosticar_motor_onnx",
                "description": "Diagnostica o motor neural ONNX Runtime (crate ort + CoreML Apple Silicon), válida o cabecalho protobuf do arquivo .onnx em disco e opcionalmente executa auto-teste do decodificador YOLOv8 [1,5,8400] (reversao letterbox + NMS IoU).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "run_decode_self_test": {"type": "boolean", "default": true},
                        "parcel_id": {"type": "string", "default": "p2"},
                        "conf_threshold": {"type": "number", "minimum": 0.01, "maximum": 0.99},
                        "iou_threshold": {"type": "number", "minimum": 0.05, "maximum": 0.95}
                    }
                }
            },
            {
                "name": "analisar_produtividade_e_severidade_visao",
                "description": "Converte deteccoes de visao computacional (imagem sintetica da parcela ou contagens informadas) em estimativa agronomica de produtividade (cachos ou frutos/planta, kg/planta e t/ha calibrado por cultivar) e severidade foliar na escala Horsfall-Barratt (graus 1 a 12), com opcao de persistir no histórico.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "parcel_id": {"type": "string", "default": "p2"},
                        "detected_units": {"type": "integer", "minimum": 0},
                        "lesion_spots_detected": {"type": "integer", "minimum": 0},
                        "image_lesion_coverage_pct": {"type": "number", "minimum": 0, "maximum": 100},
                        "green_canopy_coverage_pct": {"type": "number", "minimum": 0, "maximum": 100},
                        "plants_in_frame": {"type": "number", "minimum": 0.1, "maximum": 50.0, "default": 1.0},
                        "occlusion_factor": {"type": "number", "minimum": 1.0, "maximum": 5.0},
                        "plants_per_ha": {"type": "number", "minimum": 200, "maximum": 15000},
                        "unit_weight_g": {"type": "number", "minimum": 20, "maximum": 1200},
                        "persist_log": {"type": "boolean", "default": false}
                    }
                }
            },
            {
                "name": "historico_comparativo_visao",
                "description": "Consulta o histórico temporal de inspecoes de visao computacional por parcela ou propriedade, retornando tendencias de produtividade estimada (t/ha), evolucao na escala Horsfall-Barratt (1-12), sparklines e ranking comparativo entre talhoes.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "parcel_id": {"type": "string"},
                        "property_id": {"type": "string"},
                        "limit": {"type": "integer", "minimum": 1, "maximum": 500, "default": 60}
                    }
                }
            },
            {
                "name": "prever_produtividade_ml",
                "description": "Executa o motor de Machine Learning em Rust puro (Regressao Ridge L2 + Gradient Boosted Decision Stumps) treinado em harvest_history para prever produtividade (t/ha, toneladas totais, intervalo de confianca conformal 90% e contribuicoes aditivas por variavel) de uma parcela especifica ou de toda a propriedade.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "parcel_id": {"type": "string"},
                        "ndvi_mean": {"type": "number", "minimum": 0.05, "maximum": 0.99},
                        "ndre_mean": {"type": "number", "minimum": 0.02, "maximum": 0.95},
                        "chilling_hours": {"type": "number", "minimum": 0, "maximum": 2500},
                        "gdd_accumulated": {"type": "number", "minimum": 100, "maximum": 4500},
                        "rainfall_mm": {"type": "number", "minimum": 20, "maximum": 3500},
                        "disease_severity_pct": {"type": "number", "minimum": 0, "maximum": 100},
                        "clusters_per_plant": {"type": "number", "minimum": 0.1, "maximum": 600},
                        "soil_moisture_pct": {"type": "number", "minimum": 2, "maximum": 85}
                    }
                }
            },
            {
                "name": "treinar_modelo_produtividade_ml",
                "description": "Treina e avalia via validacao cruzada estratificada 5-fold o motor ML preditivo de produtividade em Rust puro (Ridge L2 + Gradient Boosted Decision Stumps) sobre harvest_history, retornando R2, MAE, RMSE, MAPE, comparativo Ridge vs GBDS vs Ensemble e ranking de importancia de variaveis.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "ridge_lambda": {"type": "number", "minimum": 0.001, "maximum": 1000.0, "default": 1.25},
                        "n_estimators": {"type": "integer", "minimum": 1, "maximum": 300, "default": 48},
                        "learning_rate": {"type": "number", "minimum": 0.001, "maximum": 1.0, "default": 0.10},
                        "cv_folds": {"type": "integer", "minimum": 2, "maximum": 10, "default": 5}
                    }
                }
            },
            {
                "name": "prever_risco_doencas_ml",
                "description": "Executa o classificador probabilistico ML em Rust puro (Regressao Logistica L2 via IRLS + Calibracao Platt out-of-fold) para estimar risco 72h de Míldio da Videira, Sarna da Macieira e Déficit Hídrico, com explicabilidade aditiva por variavel (log-odds e pontos percentuais) para uma parcela ou toda a fazenda.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "parcel_id": {"type": "string"},
                        "temperature_c": {"type": "number", "minimum": -15, "maximum": 50},
                        "relative_humidity_pct": {"type": "number", "minimum": 5, "maximum": 100},
                        "leaf_wetness_hours_72h": {"type": "number", "minimum": 0, "maximum": 72},
                        "precipitation_mm_72h": {"type": "number", "minimum": 0, "maximum": 600},
                        "soil_moisture_pct": {"type": "number", "minimum": 2, "maximum": 85},
                        "ndvi_mean": {"type": "number", "minimum": 0.05, "maximum": 0.99},
                        "ndre_mean": {"type": "number", "minimum": 0.02, "maximum": 0.95},
                        "prior_disease_pct": {"type": "number", "minimum": 0, "maximum": 100}
                    }
                }
            },
            {
                "name": "treinar_modelo_doencas_ml",
                "description": "Treina e válida via validacao cruzada estratificada K-fold os 3 classificadores probabilisticos de doencas foliares e estresse 72h (Míldio, Sarna e Déficit Hídrico) usando Regressao Logistica L2 + Calibracao Platt, retornando Precision, Recall, F1, ROC-AUC, PR-AUC, Brier Score, matriz de confusao e importancia de variaveis.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "l2_lambda": {"type": "number", "minimum": 0.01, "maximum": 500.0, "default": 1.5},
                        "cv_folds": {"type": "integer", "minimum": 2, "maximum": 10, "default": 5},
                        "max_iter": {"type": "integer", "minimum": 5, "maximum": 200, "default": 40},
                        "calibrate_platt": {"type": "boolean", "default": true}
                    }
                }
            }
        ]
    })
}

pub async fn handle_rpc(
    req: JsonRpcRequest,
    db: &Database,
    http: &reqwest::Client,
    cfg: &AppConfig,
) -> Option<JsonRpcResponse> {
    if req.method == "notifications/initialized" {
        return None;
    }

    let id = req.id.clone();
    match req.method.as_str() {
        "initialize" => Some(JsonRpcResponse {
            jsonrpc: "2.0".into(),
            id,
            result: Some(json!({
                "protocolVersion": "2025-03-26",
                "capabilities": {"tools": {"listChanged": false}},
                "serverInfo": {
                    "name": "vitifield-rs",
                    "version": env!("CARGO_PKG_VERSION"),
                },
                "instructions": "Servidor MCP nativo em Rust da plataforma independente VitiField Pro para fruticultura de clima temperado."
            })),
            error: None,
        }),
        "ping" => Some(JsonRpcResponse {
            jsonrpc: "2.0".into(),
            id,
            result: Some(json!({})),
            error: None,
        }),
        "tools/list" => Some(JsonRpcResponse {
            jsonrpc: "2.0".into(),
            id,
            result: Some(list_tools_schema()),
            error: None,
        }),
        "tools/call" => {
            let name = req.params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = req.params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            match execute_tool(name, &args, db, http, cfg).await {
                Ok(val) => Some(JsonRpcResponse {
                    jsonrpc: "2.0".into(),
                    id,
                    result: Some(json!({
                        "content": [{
                            "type": "text",
                            "text": serde_json::to_string_pretty(&val).unwrap_or_default()
                        }],
                        "structuredContent": val,
                        "isError": false
                    })),
                    error: None,
                }),
                Err(msg) => Some(JsonRpcResponse {
                    jsonrpc: "2.0".into(),
                    id,
                    result: Some(json!({
                        "content": [{"type": "text", "text": msg}],
                        "isError": true
                    })),
                    error: None,
                }),
            }
        }
        other => Some(JsonRpcResponse {
            jsonrpc: "2.0".into(),
            id,
            result: None,
            error: Some(json!({"code": -32601, "message": format!("Metodo MCP não suportado: {other}")})),
        }),
    }
}

pub(crate) async fn execute_tool(
    name: &str,
    args: &Value,
    db: &Database,
    http: &reqwest::Client,
    cfg: &AppConfig,
) -> Result<Value, String> {
    match name {
        "listar_parcelas" => {
            let parcels = db.list_parcels()?;
            Ok(serde_json::to_value(parcels).map_err(|e| e.to_string())?)
        }
        "consultar_clima_ao_vivo" => {
            let parcels = db.list_parcels()?;
            let lat = args.get("lat").and_then(|v| v.as_f64());
            let lon = args.get("lon").and_then(|v| v.as_f64());
            let past = args.get("past_days").and_then(|v| v.as_u64()).unwrap_or(7) as u32;
            let fore = args.get("forecast_days").and_then(|v| v.as_u64()).unwrap_or(7) as u32;
            Ok(meteo::fetch_live_meteo(http, cfg, &parcels, lat, lon, past, fore).await)
        }
        "analisar_csv_estacao" => {
            let csv_text = args
                .get("csv_text")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Parametro obrigatório 'csv_text' ausente.".to_string())?;
            meteo::parse_station_csv(csv_text)
        }
        "buscar_cenas_sentinel2" => {
            let pid = args.get("parcel_id").and_then(|v| v.as_str()).unwrap_or("p1");
            let days = args.get("days_back").and_then(|v| v.as_i64()).unwrap_or(120);
            let cloud = args.get("max_cloud").and_then(|v| v.as_f64()).unwrap_or(25.0);
            let p = db
                .get_parcel(pid)?
                .ok_or_else(|| format!("Parcela '{pid}' não encontrada."))?;
            Ok(satellite::search_sentinel2_scenes(http, cfg, &p, days, cloud).await)
        }
        "gerar_script_gee" => {
            let pid = args.get("parcel_id").and_then(|v| v.as_str()).unwrap_or("p1");
            let p = db
                .get_parcel(pid)?
                .ok_or_else(|| format!("Parcela '{pid}' não encontrada."))?;
            Ok(json!({"parcel_id": pid, "gee_script": satellite::generate_gee_script(&p)}))
        }
        "otimizar_operacoes_vitigeoss" => {
            let prio = args.get("priority").and_then(|v| v.as_str()).unwrap_or("time");
            let parcels = db.list_parcels()?;
            Ok(vitigeoss::optimize_schedule(&parcels, prio))
        }
        "gerar_prescricao_geojson" => {
            let pid = args.get("parcel_id").and_then(|v| v.as_str()).unwrap_or("p3");
            let p = db
                .get_parcel(pid)?
                .ok_or_else(|| format!("Parcela '{pid}' não encontrada."))?;
            Ok(prescription::build_variable_rate_geojson(&p))
        }
        "registrar_leitura_iot" => {
            let input: IoTReadingIn = serde_json::from_value(args.clone())
                .map_err(|e| format!("Parametros IoT invalidos: {e}"))?;
            let parcel = db
                .get_parcel(&input.parcel_id)?
                .ok_or_else(|| format!("Parcela '{}' não encontrada.", input.parcel_id))?;
            let saved = db.insert_iot(&input)?;
            let triggered = alerts::evaluate_iot_and_create_alerts(db, http, cfg, &parcel, &input).await;
            Ok(json!({
                "reading": saved,
                "alerts_triggered": triggered
            }))
        }
        "listar_alertas_ativos" => {
            let only_active = args.get("only_active").and_then(|v| v.as_bool()).unwrap_or(true);
            let items = db.list_alerts(only_active)?;
            Ok(serde_json::to_value(items).map_err(|e| e.to_string())?)
        }
        "criar_parcela" => {
            let input: ParcelCreateIn = serde_json::from_value(args.clone())
                .map_err(|e| format!("Parametros de parcela invalidos: {e}"))?;
            let created = db.create_parcel(input)?;
            Ok(serde_json::to_value(created).map_err(|e| e.to_string())?)
        }
        "gerar_relatorio_parcela" => {
            let pid = args.get("parcel_id").and_then(|v| v.as_str()).unwrap_or("p1");
            let p = db
                .get_parcel(pid)?
                .ok_or_else(|| format!("Parcela '{pid}' não encontrada."))?;
            let readings = db.list_iot_filtered(Some(pid), 20)?;
            let active_alerts = db.list_alerts(true)?;
            let html = report::render_parcel_report_html(&p, &readings, &active_alerts);
            Ok(json!({
                "parcel_id": p.id,
                "parcel_name": p.name,
                "report_url": format!("/api/v1/parcels/{}/report", p.id),
                "iot_readings_included": readings.len(),
                "html_bytes": html.len(),
                "html_preview": html.chars().take(400).collect::<String>()
            }))
        }
        "exportar_iot_csv" => {
            let pid = args.get("parcel_id").and_then(|v| v.as_str());
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(50).clamp(1, 500) as usize;
            let readings = db.list_iot_filtered(pid, limit)?;
            let csv = report::render_iot_csv(&readings);
            Ok(json!({
                "rows": readings.len(),
                "parcel_id": pid,
                "csv": csv
            }))
        }
        "listar_manejo_campo" => {
            let pid = args.get("parcel_id").and_then(|v| v.as_str());
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(30).clamp(1, 200) as usize;
            let logs = db.list_field_logs(pid, limit)?;
            Ok(serde_json::to_value(logs).map_err(|e| e.to_string())?)
        }
        "registrar_manejo_campo" => {
            let input: FieldLogIn = serde_json::from_value(args.clone())
                .map_err(|e| format!("Parametros de manejo invalidos: {e}"))?;
            if db.get_parcel(&input.parcel_id)?.is_none() {
                return Err(format!("Parcela '{}' não encontrada.", input.parcel_id));
            }
            let saved = db.insert_field_log(&input, "agente_mcp@vitifield.local")?;
            Ok(serde_json::to_value(saved).map_err(|e| e.to_string())?)
        }
        "simular_margem_safra" => {
            let req: economics::EconomicsRequest = serde_json::from_value(args.clone())
                .unwrap_or_else(|_| serde_json::from_value(json!({})).unwrap());
            let parcels = db.list_parcels()?;
            Ok(economics::simulate_economics(&parcels, &req))
        }
        "decodificar_uplink_lorawan" => {
            let mut uplink: lorawan::LoRaWanUplink = serde_json::from_value(args.clone())
                .map_err(|e| format!("Uplink LoRaWAN inválido: {e}"))?;
            if uplink.frm_payload.is_none() && uplink.decoded_payload.is_none() && uplink.uplink_message.is_none() {
                uplink.frm_payload = Some(lorawan::encode_compact_10b(-0.65, 95.5, 20.5, 8.5, 11.25));
            }
            let packet = lorawan::decode_lorawan_uplink(&uplink)?;
            let parcel = db
                .get_parcel(&packet.reading.parcel_id)?
                .ok_or_else(|| format!("Parcela '{}' não encontrada.", packet.reading.parcel_id))?;
            let saved = db.insert_iot(&packet.reading)?;
            let triggered = alerts::evaluate_iot_and_create_alerts(db, http, cfg, &parcel, &packet.reading).await;
            Ok(json!({
                "packet": packet,
                "reading": saved,
                "alerts_triggered": triggered
            }))
        }
        "criar_backup_banco" => {
            let info = backup::create_snapshot(db, &cfg.db_path)?;
            Ok(serde_json::to_value(info).map_err(|e| e.to_string())?)
        }
        "analisar_geometria_espacial" => {
            let req: geo::SpatialAnalyzeRequest = serde_json::from_value(args.clone())
                .map_err(|e| format!("Parametros espaciais invalidos: {e}"))?;
            let existing = db.list_parcels()?;
            let (fmt, features) = geo::parse_and_analyze_spatial(&req, &existing)?;
            let total_area_ha: f64 = (features.iter().map(|f| f.area_ha).sum::<f64>() * 1000.0).round() / 1000.0;
            let total_perimeter_m: f64 = (features.iter().map(|f| f.perimeter_m).sum::<f64>() * 10.0).round() / 10.0;
            Ok(json!({
                "format_detected": fmt,
                "features_count": features.len(),
                "total_area_ha": total_area_ha,
                "total_perimeter_m": total_perimeter_m,
                "features": features
            }))
        }
        "localizar_parcela_gps" => {
            let lat = args.get("lat").and_then(|v| v.as_f64()).ok_or("Parametro 'lat' obrigatorio.")?;
            let lon = args.get("lon").and_then(|v| v.as_f64()).ok_or("Parametro 'lon' obrigatorio.")?;
            let parcels = db.list_parcels()?;
            Ok(geo::locate_gps_point(&parcels, lat, lon))
        }
        "rastrear_frio_sazonal" => {
            let year = args.get("year").and_then(|v| v.as_i64()).map(|v| v as i32);
            let lat = args.get("lat").and_then(|v| v.as_f64());
            let lon = args.get("lon").and_then(|v| v.as_f64());
            let alt = args.get("altitude_m").and_then(|v| v.as_i64()).map(|v| v as i32);
            let refresh = args.get("refresh").and_then(|v| v.as_bool()).unwrap_or(false);
            let offline = args.get("offline").and_then(|v| v.as_bool()).unwrap_or(false);
            let params = season::validate_params(year, lat, lon, alt, None, None, refresh, offline, cfg)?;
            let parcels = db.list_parcels()?;
            let rep = season::get_season_chill_report(db, http, cfg, &parcels, &params).await?;
            Ok(serde_json::to_value(rep).map_err(|e| e.to_string())?)
        }
        "comparar_safras_frio" => {
            let years: Vec<i32> = args
                .get("years")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_i64().map(|n| n as i32))
                        .collect()
                })
                .filter(|v: &Vec<i32>| !v.is_empty())
                .unwrap_or_else(|| vec![2024, 2025]);
            let lat = args.get("lat").and_then(|v| v.as_f64());
            let lon = args.get("lon").and_then(|v| v.as_f64());
            let alt = args.get("altitude_m").and_then(|v| v.as_i64()).map(|v| v as i32);
            let offline = args.get("offline").and_then(|v| v.as_bool()).unwrap_or(false);
            let parcels = db.list_parcels()?;
            season::compare_seasons(db, http, cfg, &parcels, &years, lat, lon, alt, offline).await
        }
        "listar_propriedades" => {
            if let Some(pid) = args.get("property_id").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
                let prop = db
                    .get_property(pid.trim())?
                    .ok_or_else(|| format!("Propriedade '{pid}' não encontrada."))?;
                let parcels = db.list_parcels_by_property(Some(pid.trim()))?;
                Ok(json!({
                    "property": prop,
                    "parcels": parcels
                }))
            } else {
                let props = db.list_properties()?;
                Ok(serde_json::to_value(props).map_err(|e| e.to_string())?)
            }
        }
        "gerenciar_chaves_iot" => {
            let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("list");
            match action {
                "list" => {
                    let pid = args.get("property_id").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty());
                    let inc = args.get("include_revoked").and_then(|v| v.as_bool()).unwrap_or(true);
                    let keys = db.list_api_keys(pid, inc)?;
                    Ok(json!({"count": keys.len(), "keys": keys}))
                }
                "create" => {
                    let input = IoTApiKeyCreateIn {
                        name: args
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Estacao IoT MCP")
                            .to_string(),
                        station_id: args
                            .get("station_id")
                            .and_then(|v| v.as_str())
                            .ok_or("Parametro obrigatório 'station_id' ausente para action='create'.")?
                            .to_string(),
                        property_id: args
                            .get("property_id")
                            .and_then(|v| v.as_str())
                            .unwrap_or("prop-vacaria-01")
                            .to_string(),
                        parcel_id: args.get("parcel_id").and_then(|v| v.as_str()).map(ToString::to_string),
                        scopes: args
                            .get("scopes")
                            .and_then(|v| v.as_str())
                            .unwrap_or("iot:write,lorawan:write")
                            .to_string(),
                        expires_in_days: args.get("expires_in_days").and_then(|v| v.as_i64()),
                    };
                    governance::validate_api_key_create(&input)?;
                    if db.get_property(input.property_id.trim())?.is_none() {
                        return Err(format!("Propriedade '{}' não encontrada.", input.property_id));
                    }
                    if let Some(ref pid) = input.parcel_id {
                        if !pid.trim().is_empty() && db.get_parcel(pid.trim())?.is_none() {
                            return Err(format!("Parcela '{pid}' não encontrada."));
                        }
                    }
                    let (raw_key, key_prefix, key_hash) =
                        governance::generate_station_api_key(input.station_id.trim(), &cfg.jwt_secret);
                    let expires_at = input
                        .expires_in_days
                        .map(|d| (chrono::Utc::now() + chrono::Duration::days(d)).to_rfc3339());
                    let saved = db.create_api_key(
                        &input.name,
                        &input.station_id,
                        &input.property_id,
                        input.parcel_id.as_deref(),
                        &key_prefix,
                        &key_hash,
                        &input.scopes,
                        "agente_mcp@vitifield.local",
                        expires_at.as_deref(),
                    )?;
                    let _ = db.insert_audit_log(
                        "agente_mcp@vitifield.local",
                        "admin",
                        "MCP",
                        "/mcp#gerenciar_chaves_iot",
                        "api_key.create",
                        "api_key",
                        &saved.id.to_string(),
                        201,
                        "mcp",
                        &format!("Chave IoT SHA-256 criada via MCP para estação '{}'", saved.station_id),
                        json!({"station_id": saved.station_id, "key_prefix": saved.key_prefix}),
                    );
                    let out = IoTApiKeyCreatedOut {
                        api_key: raw_key,
                        warning: "Copie esta chave agora; somente o hash SHA-256 foi armazenado.".into(),
                        key: saved,
                    };
                    Ok(serde_json::to_value(out).map_err(|e| e.to_string())?)
                }
                "revoke" => {
                    let key_id = args
                        .get("key_id")
                        .and_then(|v| v.as_i64())
                        .ok_or("Parametro obrigatório 'key_id' ausente para action='revoke'.")?;
                    let revoked = db
                        .revoke_api_key(key_id, "agente_mcp@vitifield.local")?
                        .ok_or_else(|| format!("Chave IoT #{key_id} não encontrada."))?;
                    let _ = db.insert_audit_log(
                        "agente_mcp@vitifield.local",
                        "admin",
                        "MCP",
                        "/mcp#gerenciar_chaves_iot",
                        "api_key.revoke",
                        "api_key",
                        &key_id.to_string(),
                        200,
                        "mcp",
                        &format!("Chave IoT #{key_id} ({}) revogada via MCP", revoked.station_id),
                        json!({"station_id": revoked.station_id, "key_prefix": revoked.key_prefix}),
                    );
                    Ok(json!({"revoked": true, "key": revoked}))
                }
                other => Err(format!("Acao '{other}' invalida em gerenciar_chaves_iot. Use 'list', 'create' ou 'revoke'.")),
            }
        }
        "consultar_trilha_auditoria" => {
            let actor = args.get("actor").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty());
            let action = args.get("action").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty());
            let resource_type = args
                .get("resource_type")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty());
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(30).clamp(1, 200) as usize;
            let logs = db.list_audit_logs(actor, action, resource_type, limit)?;
            let (chain_valid, broken_entry_id, total_entries) = db.verify_all_audit_chain()?;
            Ok(json!({
                "total_entries": total_entries,
                "returned_count": logs.len(),
                "chain_valid": chain_valid,
                "broken_entry_id": broken_entry_id,
                "logs": logs
            }))
        }
        "diagnosticar_storage_dual" => {
            let manager = StorageManager::new(db.clone(), cfg);
            let status = manager.status()?;
            let check_pg = args
                .get("check_postgis")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if check_pg {
                let dsn = args
                    .get("database_url")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty());
                let timeout_ms = args.get("timeout_ms").and_then(|v| v.as_u64());
                let check = manager.check_postgis(dsn, timeout_ms).await?;
                Ok(json!({
                    "status": status,
                    "postgis_check": check
                }))
            } else {
                Ok(serde_json::to_value(status).map_err(|e| e.to_string())?)
            }
        }
        "exportar_estado_json" => {
            let manager = StorageManager::new(db.clone(), cfg);
            let opts = ExportStateOptions {
                property_id: args
                    .get("property_id")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string),
                include_season_series: args
                    .get("include_season_series")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
            };
            let snap = manager.export_full_state(&opts).map_err(|e| {
                e.strip_prefix("NOT_FOUND:")
                    .map(ToString::to_string)
                    .unwrap_or(e)
            })?;
            Ok(serde_json::to_value(snap).map_err(|e| e.to_string())?)
        }
        "consultar_janelas_pulverizacao" => {
            let query: spray::SprayWindowQuery = serde_json::from_value(args.clone())
                .map_err(|e| format!("Parametros de janela de pulverização invalidos: {e}"))?;
            let parcel = if let Some(ref pid) = query.parcel_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                Some(
                    db.get_parcel(pid)?
                        .ok_or_else(|| format!("Parcela '{pid}' não encontrada."))?,
                )
            } else {
                None
            };
            let rep = spray::fetch_spray_windows(http, cfg, parcel.as_ref(), &query).await?;
            Ok(serde_json::to_value(rep).map_err(|e| e.to_string())?)
        }
        "planejar_calda_pulverizacao" => {
            let req: spray::SprayPlanRequest = serde_json::from_value(args.clone())
                .map_err(|e| format!("Parametros de plano de calda invalidos: {e}"))?;
            let parcel = if let Some(ref pid) = req.parcel_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                Some(
                    db.get_parcel(pid)?
                        .ok_or_else(|| format!("Parcela '{pid}' não encontrada."))?,
                )
            } else if req.custom_area_ha.is_none() {
                db.get_parcel("p1")?
            } else {
                None
            };
            let plan = spray::compute_spray_plan(http, cfg, parcel.as_ref(), &req).await?;
            Ok(serde_json::to_value(plan).map_err(|e| e.to_string())?)
        }
        "codificar_decodificar_lorawan_10b" => {
            let req: edge::EdgeCodecRequest = serde_json::from_value(args.clone())
                .map_err(|e| format!("Parametros de codec LoRaWAN 10B invalidos: {e}"))?;
            let out = edge::run_edge_codec(&req)?;
            Ok(serde_json::to_value(out).map_err(|e| e.to_string())?)
        }
        "diagnosticar_nos_edge" => {
            let parcel_filter = args
                .get("parcel_id")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let gw_filter = args
                .get("gateway_id")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let stale_after = args
                .get("stale_after_min")
                .and_then(|v| v.as_i64())
                .unwrap_or(60)
                .clamp(5, 1440);
            let rows = db.list_edge_nodes(parcel_filter, gw_filter, 100)?;
            let views: Vec<edge::EdgeNodeView> = rows
                .into_iter()
                .map(|r| edge::decorate_edge_node(r, stale_after))
                .collect();
            let include_prov = args
                .get("include_provision")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let provision = if include_prov {
                let target_pid = parcel_filter.unwrap_or("p1");
                let parcel = db
                    .get_parcel(target_pid)?
                    .ok_or_else(|| format!("Parcela '{target_pid}' não encontrada."))?;
                Some(edge::build_provision_bundle(
                    &parcel,
                    "",
                    gw_filter.unwrap_or("gw-fazenda-vacaria-01"),
                    "http://127.0.0.1:8080",
                ))
            } else {
                None
            };
            Ok(json!({
                "count": views.len(),
                "au915_sub_band_2_mhz": edge::AU915_SB2_FREQUENCIES_MHZ,
                "nodes": views,
                "provision": provision
            }))
        }
        "auditar_seguranca_sistema" => {
            let storage = StorageManager::new(db.clone(), cfg);
            let auth_stats = crate::rate_limit::RateLimiterStats {
                active_keys: 0,
                window_secs: 60,
                max_requests: 20,
                max_keys: 4096,
            };
            let iot_stats = crate::rate_limit::RateLimiterStats {
                active_keys: 0,
                window_secs: 60,
                max_requests: 180,
                max_keys: 4096,
            };
            let report = security::run_security_audit(db, &storage, cfg, auth_stats, iot_stats)?;
            Ok(serde_json::to_value(report).map_err(|e| e.to_string())?)
        }
        "perguntar_copiloto_agronomico" => {
            let req: crate::models::CopilotChatRequest = serde_json::from_value(args.clone())
                .map_err(|e| format!("Parametros do copiloto invalidos: {e}"))?;
            let resp = Box::pin(crate::services::copilot::run_copilot_chat(db, http, cfg, &req)).await?;
            Ok(serde_json::to_value(resp).map_err(|e| e.to_string())?)
        }
        "diagnosticar_motor_onnx" => {
            let status = onnx_engine::probe_onnx_runtime_status(cfg);
            let run_self_test = args
                .get("run_decode_self_test")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let decode_self_test = if run_self_test {
                let parcel_id = args
                    .get("parcel_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("p2")
                    .to_string();
                let conf = args.get("conf_threshold").and_then(|v| v.as_f64()).map(|v| v as f32);
                let iou = args.get("iou_threshold").and_then(|v| v.as_f64()).map(|v| v as f32);
                let req = onnx_engine::OnnxDecodeTestRequest {
                    parcel_id,
                    orig_w: 640,
                    orig_h: 360,
                    num_classes: 1,
                    num_anchors: 8400,
                    transposed: false,
                    conf_threshold: conf,
                    iou_threshold: iou,
                    boxes: Vec::new(),
                };
                Some(onnx_engine::run_decode_test(cfg, &req)?)
            } else {
                None
            };
            Ok(json!({
                "status": status,
                "decode_self_test": decode_self_test
            }))
        }
        "analisar_produtividade_e_severidade_visao" => {
            let parcel_id = args
                .get("parcel_id")
                .and_then(|v| v.as_str())
                .unwrap_or("p2");
            let parcel = db
                .get_parcel(parcel_id)?
                .ok_or_else(|| format!("Parcela '{parcel_id}' não encontrada."))?;
            let overrides = vision_analytics::VisionCalibrationOverrides {
                plants_in_frame: args.get("plants_in_frame").and_then(|v| v.as_f64()),
                occlusion_factor: args.get("occlusion_factor").and_then(|v| v.as_f64()),
                plants_per_ha: args.get("plants_per_ha").and_then(|v| v.as_f64()),
                unit_weight_g: args.get("unit_weight_g").and_then(|v| v.as_f64()),
            };
            let persist_log = args
                .get("persist_log")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);

            let (analytics, engine_label, provider_label, elapsed_ms) =
                if let Some(units) = args.get("detected_units").and_then(|v| v.as_u64()) {
                    let lesion_spots = args
                        .get("lesion_spots_detected")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0) as usize;
                    let img_lesion = args
                        .get("image_lesion_coverage_pct")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    let canopy = args
                        .get("green_canopy_coverage_pct")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(35.0);
                    let an = vision_analytics::compute_vision_agronomic_analytics(
                        &parcel,
                        units as usize,
                        lesion_spots,
                        img_lesion,
                        canopy,
                        0.87,
                        false,
                        &overrides,
                    )?;
                    (an, "mcp_direct_calibration".to_string(), "mcp_calibration".to_string(), 0.05)
                } else {
                    let sample = vision::generate_sample_vineyard_png();
                    let outcome = onnx_engine::analyze_with_onnx_or_fallback(
                        &sample,
                        parcel_id,
                        "clusters_3d",
                        cfg,
                        None,
                        None,
                    )?;
                    let an = vision_analytics::compute_analytics_from_vision_payload(
                        &parcel,
                        &outcome.payload,
                        outcome.onnx_used,
                        &overrides,
                    )?;
                    let eng = outcome
                        .payload
                        .get("engine")
                        .and_then(|v| v.as_str())
                        .unwrap_or("rust_native")
                        .to_string();
                    let ms = outcome
                        .payload
                        .get("elapsed_ms")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    (an, eng, outcome.execution_provider, ms)
                };

            let log_id = if persist_log {
                Some(db.log_vision_enriched(
                    parcel_id,
                    &engine_label,
                    analytics.yield_estimate.detected_units,
                    analytics.foliar_severity.image_lesion_coverage_pct,
                    elapsed_ms,
                    &provider_label,
                    &analytics,
                )?)
            } else {
                None
            };

            Ok(json!({
                "parcel_id": parcel.id,
                "parcel_code": parcel.code,
                "cultivar": parcel.cultivar,
                "engine": engine_label,
                "log_id": log_id,
                "agronomic_analytics": analytics
            }))
        }
        "historico_comparativo_visao" => {
            let parcel_filter = args
                .get("parcel_id")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            let property_filter = args
                .get("property_id")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            let limit = args
                .get("limit")
                .and_then(|v| v.as_u64())
                .unwrap_or(60)
                .clamp(1, 500) as usize;

            if let Some(ref pid) = parcel_filter {
                if db.get_parcel(pid)?.is_none() {
                    return Err(format!("Parcela '{pid}' não encontrada."));
                }
            }
            if let Some(ref prop_id) = property_filter {
                if db.get_property(prop_id)?.is_none() {
                    return Err(format!("Propriedade '{prop_id}' não encontrada."));
                }
            }

            let parcels = db.list_parcels_by_property(property_filter.as_deref())?;
            let mut logs = db.list_vision_logs_filtered(parcel_filter.as_deref(), limit)?;
            if property_filter.is_some() {
                let allowed: std::collections::HashSet<&str> = parcels.iter().map(|p| p.id.as_str()).collect();
                logs.retain(|l| allowed.contains(l.parcel_id.as_str()));
            }
            let report = vision_analytics::build_vision_history_report(
                logs,
                &parcels,
                parcel_filter,
                property_filter,
                limit,
            );
            Ok(serde_json::to_value(report).map_err(|e| e.to_string())?)
        }
        "prever_produtividade_ml" => {
            let records = db.list_harvest_history(None, None, 2000)?;
            let parcels = db.list_parcels()?;
            let model =
                ml_yield::train_yield_model(&records, &parcels, &ml_yield::YieldTrainingConfig::default())?;
            let overrides = ml_yield::YieldPredictRequest {
                parcel_id: args
                    .get("parcel_id")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string),
                crop_type: args
                    .get("crop_type")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string),
                cultivar: args
                    .get("cultivar")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string),
                ndvi_mean: args.get("ndvi_mean").and_then(|v| v.as_f64()),
                ndre_mean: args.get("ndre_mean").and_then(|v| v.as_f64()),
                chilling_hours: args.get("chilling_hours").and_then(|v| v.as_f64()),
                chilling_hours_req: args.get("chilling_hours_req").and_then(|v| v.as_f64()),
                gdd_accumulated: args.get("gdd_accumulated").and_then(|v| v.as_f64()),
                rainfall_mm: args.get("rainfall_mm").and_then(|v| v.as_f64()),
                disease_severity_pct: args.get("disease_severity_pct").and_then(|v| v.as_f64()),
                clusters_per_plant: args.get("clusters_per_plant").and_then(|v| v.as_f64()),
                soil_moisture_pct: args.get("soil_moisture_pct").and_then(|v| v.as_f64()),
                altitude_m: args
                    .get("altitude_m")
                    .and_then(|v| v.as_i64())
                    .map(|n| n as i32),
            };

            if let Some(ref pid) = overrides.parcel_id {
                let parcel = db
                    .get_parcel(pid)?
                    .ok_or_else(|| format!("Parcela '{pid}' não encontrada."))?;
                let latest_vis = db
                    .list_vision_logs_filtered(Some(pid), 1)
                    .ok()
                    .and_then(|v| v.into_iter().next())
                    .map(|l| l.clusters_per_plant)
                    .filter(|&c| c > 0.5);
                let latest_soil = db
                    .list_iot(50)
                    .ok()
                    .and_then(|v| v.into_iter().find(|r| r.parcel_id == *pid))
                    .map(|r| r.soil_moisture_pct);
                let latest_hist = db
                    .list_harvest_history(Some(pid), None, 1)
                    .ok()
                    .and_then(|v| v.into_iter().next());
                let inp = ml_yield::build_live_feature_input_for_parcel(
                    &parcel,
                    latest_vis,
                    latest_soil,
                    latest_hist.as_ref(),
                    Some(&overrides),
                )?;
                let pred = model.predict(&inp, Some(&parcel))?;
                return Ok(json!({
                    "mode": "single_parcel",
                    "model_cv": model.cv_metrics,
                    "feature_importance_top3": model.feature_importance.iter().take(3).collect::<Vec<_>>(),
                    "prediction": pred
                }));
            }

            let mut preds = Vec::with_capacity(parcels.len());
            let mut total_tons = 0.0_f64;
            for p in &parcels {
                let latest_vis = db
                    .list_vision_logs_filtered(Some(&p.id), 1)
                    .ok()
                    .and_then(|v| v.into_iter().next())
                    .map(|l| l.clusters_per_plant)
                    .filter(|&c| c > 0.5);
                let latest_soil = db
                    .list_iot(50)
                    .ok()
                    .and_then(|v| v.into_iter().find(|r| r.parcel_id == p.id))
                    .map(|r| r.soil_moisture_pct);
                let latest_hist = db
                    .list_harvest_history(Some(&p.id), None, 1)
                    .ok()
                    .and_then(|v| v.into_iter().next());
                let inp = ml_yield::build_live_feature_input_for_parcel(
                    p,
                    latest_vis,
                    latest_soil,
                    latest_hist.as_ref(),
                    None,
                )?;
                let pred = model.predict(&inp, Some(p))?;
                total_tons += pred.predicted_total_tons.unwrap_or(0.0);
                preds.push(pred);
            }
            Ok(json!({
                "mode": "all_parcels",
                "count": preds.len(),
                "predicted_total_tons": ml_yield::round2(total_tons),
                "model_cv": model.cv_metrics,
                "feature_importance_top3": model.feature_importance.iter().take(3).collect::<Vec<_>>(),
                "predictions": preds
            }))
        }
        "treinar_modelo_produtividade_ml" => {
            let def = ml_yield::YieldTrainingConfig::default();
            let train_cfg = ml_yield::YieldTrainingConfig {
                ridge_lambda: args
                    .get("ridge_lambda")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(def.ridge_lambda),
                n_estimators: args
                    .get("n_estimators")
                    .and_then(|v| v.as_u64())
                    .map(|n| n as usize)
                    .unwrap_or(def.n_estimators),
                learning_rate: args
                    .get("learning_rate")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(def.learning_rate),
                l2_leaf_reg: args
                    .get("l2_leaf_reg")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(def.l2_leaf_reg),
                cv_folds: args
                    .get("cv_folds")
                    .and_then(|v| v.as_u64())
                    .map(|n| n as usize)
                    .unwrap_or(def.cv_folds),
            };
            let records = db.list_harvest_history(None, None, 2000)?;
            let parcels = db.list_parcels()?;
            let model = ml_yield::train_yield_model(&records, &parcels, &train_cfg)?;
            Ok(serde_json::to_value(model.to_report()).map_err(|e| e.to_string())?)
        }
        "prever_risco_doencas_ml" => {
            let obs = db.list_disease_observations(None, None, 3000)?;
            let suite =
                ml_disease::train_disease_suite(&obs, &ml_disease::DiseaseTrainingConfig::default())?;
            let overrides = ml_disease::DiseasePredictRequest {
                parcel_id: args
                    .get("parcel_id")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string),
                crop_type: args
                    .get("crop_type")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string),
                cultivar: args
                    .get("cultivar")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string),
                temperature_c: args.get("temperature_c").and_then(|v| v.as_f64()),
                relative_humidity_pct: args.get("relative_humidity_pct").and_then(|v| v.as_f64()),
                leaf_wetness_hours_72h: args.get("leaf_wetness_hours_72h").and_then(|v| v.as_f64()),
                precipitation_mm_72h: args.get("precipitation_mm_72h").and_then(|v| v.as_f64()),
                soil_moisture_pct: args.get("soil_moisture_pct").and_then(|v| v.as_f64()),
                vpd_kpa: args.get("vpd_kpa").and_then(|v| v.as_f64()),
                ndvi_mean: args.get("ndvi_mean").and_then(|v| v.as_f64()),
                ndre_mean: args.get("ndre_mean").and_then(|v| v.as_f64()),
                prior_disease_pct: args.get("prior_disease_pct").and_then(|v| v.as_f64()),
            };
            let recent_iot = db.list_iot(100).unwrap_or_default();

            if let Some(ref pid) = overrides.parcel_id {
                let parcel = db
                    .get_parcel(pid)?
                    .ok_or_else(|| format!("Parcela '{pid}' não encontrada."))?;
                let latest_vis = db
                    .list_vision_logs_filtered(Some(pid), 1)
                    .ok()
                    .and_then(|v| v.into_iter().next())
                    .map(|l| l.canopy_severity_pct);
                let inp = ml_disease::build_live_disease_input_for_parcel(
                    &parcel,
                    &recent_iot,
                    latest_vis,
                    Some(&overrides),
                )?;
                let pred = suite.predict(&inp, Some(&parcel))?;
                return Ok(json!({
                    "mode": "single_parcel",
                    "macro_metrics": {
                        "precision": suite.macro_precision,
                        "recall": suite.macro_recall,
                        "f1": suite.macro_f1,
                        "roc_auc": suite.macro_roc_auc,
                        "brier_calibrated": suite.macro_brier_calibrated
                    },
                    "prediction": pred
                }));
            }

            let parcels = db.list_parcels()?;
            let mut preds = Vec::with_capacity(parcels.len());
            for p in &parcels {
                let latest_vis = db
                    .list_vision_logs_filtered(Some(&p.id), 1)
                    .ok()
                    .and_then(|v| v.into_iter().next())
                    .map(|l| l.canopy_severity_pct);
                let inp = ml_disease::build_live_disease_input_for_parcel(
                    p,
                    &recent_iot,
                    latest_vis,
                    None,
                )?;
                preds.push(suite.predict(&inp, Some(p))?);
            }
            Ok(json!({
                "mode": "all_parcels",
                "count": preds.len(),
                "macro_metrics": {
                    "precision": suite.macro_precision,
                    "recall": suite.macro_recall,
                    "f1": suite.macro_f1,
                    "roc_auc": suite.macro_roc_auc,
                    "brier_calibrated": suite.macro_brier_calibrated
                },
                "predictions": preds
            }))
        }
        "treinar_modelo_doencas_ml" => {
            let def = ml_disease::DiseaseTrainingConfig::default();
            let train_cfg = ml_disease::DiseaseTrainingConfig {
                l2_lambda: args
                    .get("l2_lambda")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(def.l2_lambda),
                cv_folds: args
                    .get("cv_folds")
                    .and_then(|v| v.as_u64())
                    .map(|n| n as usize)
                    .unwrap_or(def.cv_folds),
                max_iter: args
                    .get("max_iter")
                    .and_then(|v| v.as_u64())
                    .map(|n| n as usize)
                    .unwrap_or(def.max_iter),
                calibrate_platt: args
                    .get("calibrate_platt")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(def.calibrate_platt),
            };
            let obs = db.list_disease_observations(None, None, 3000)?;
            let suite = ml_disease::train_disease_suite(&obs, &train_cfg)?;
            Ok(serde_json::to_value(suite.to_report()).map_err(|e| e.to_string())?)
        }
        other => match ai_tools::execute_ai_tool(other, args, db, http, cfg).await {
            Some(res) => res,
            None => Err(format!("Ferramenta MCP desconhecida: '{other}'.")),
        },
    }
}

pub async fn run_stdio_server(db: Database, http: reqwest::Client, cfg: AppConfig) -> Result<(), String> {
    let stdin = io::stdin();
    let mut stdout = io::stdout();

    for line_res in stdin.lock().lines() {
        let line = line_res.map_err(|e| format!("Erro lendo stdin MCP: {e}"))?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: JsonRpcRequest = match serde_json::from_str(trimmed) {
            Ok(r) => r,
            Err(e) => {
                let err_resp = JsonRpcResponse {
                    jsonrpc: "2.0".into(),
                    id: None,
                    result: None,
                    error: Some(json!({"code": -32700, "message": format!("Parse error: {e}")})),
                };
                let _ = writeln!(stdout, "{}", serde_json::to_string(&err_resp).unwrap_or_default());
                let _ = stdout.flush();
                continue;
            }
        };

        if let Some(resp) = handle_rpc(req, &db, &http, &cfg).await {
            let out = serde_json::to_string(&resp).map_err(|e| e.to_string())?;
            writeln!(stdout, "{out}").map_err(|e| e.to_string())?;
            stdout.flush().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
