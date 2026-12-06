use serde_json::{json, Value};

pub fn build_openapi_spec() -> Value {
    let mut spec = base_openapi_spec();
    if let Some(paths) = spec["paths"].as_object_mut() {
        for (k, v) in crate::openapi_ai::ai_lab_paths() {
            paths.insert(k, v);
        }
    }
    spec
}

fn base_openapi_spec() -> Value {
    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "VitiField Pro API — Motor Nativo Rust",
            "version": env!("CARGO_PKG_VERSION"),
            "description": "API REST, SSE em tempo real e servidor MCP (JSON-RPC 2.0) da plataforma independente VitiField Pro para fruticultura de clima temperado (uva e maçã). Projetada para Oracle Cloud Always Free (Ampere A1 ARM · 2 OCPUs / 12 GB RAM)."
        },
        "servers": [
            {"url": "/", "description": "Servidor atual (local ou Oracle Cloud OCI)"}
        ],
        "components": {
            "securitySchemes": {
                "BearerJWT": {
                    "type": "http",
                    "scheme": "bearer",
                    "bearerFormat": "JWT",
                    "description": "Obtido via POST /api/v1/auth/login (demo: admin@vitifield.local / vitifield2026)"
                },
                "IoTApiKey": {
                    "type": "apiKey",
                    "in": "header",
                    "name": "X-API-Key",
                    "description": "Chave de estação IoT gerada via /api/v1/admin/api-keys (armazenada como hash SHA-256) ou chave mestre de demo (vf_iot_demo_key_2026)"
                }
            }
        },
        "paths": {
            "/api/v1/health": {
                "get": {
                    "tags": ["Sistema"],
                    "summary": "Healthcheck, versao, status ONNX e contagem de parcelas/alertas",
                    "responses": {"200": {"description": "Servidor saudavel"}}
                }
            },
            "/api/v1/openapi.json": {
                "get": {
                    "tags": ["Sistema"],
                    "summary": "Especificacao OpenAPI 3.1 em JSON",
                    "responses": {"200": {"description": "Documento OpenAPI 3.1"}}
                }
            },
            "/api/v1/events/stream": {
                "get": {
                    "tags": ["Tempo Real (SSE)"],
                    "summary": "Stream Server-Sent Events (SSE) para alertas críticos ESP32 e atualizacoes de parcelas em tempo real",
                    "responses": {"200": {"description": "Fluxo text/event-stream"}}
                }
            },
            "/api/v1/auth/register": {
                "post": {
                    "tags": ["Autenticacao JWT"],
                    "summary": "Registra novo usuário (admin, agronomo ou produtor) e retorna token JWT HS256",
                    "responses": {"201": {"description": "Usuário criado com token JWT"}}
                }
            },
            "/api/v1/auth/login": {
                "post": {
                    "tags": ["Autenticacao JWT"],
                    "summary": "Autentica usuário e emite JWT HS256 válido por 24h",
                    "responses": {"200": {"description": "Token JWT e perfil do usuário"}}
                }
            },
            "/api/v1/auth/me": {
                "get": {
                    "tags": ["Autenticacao JWT"],
                    "security": [{"BearerJWT": []}],
                    "summary": "Retorna claims da sessão autenticada",
                    "responses": {"200": {"description": "Dados do usuário autenticado"}}
                }
            },
            "/api/v1/properties": {
                "get": {
                    "tags": ["Multi-Propriedade"],
                    "summary": "Lista todas as propriedades rurais cadastradas com contagem de parcelas, área cultivada e chaves IoT ativas",
                    "responses": {"200": {"description": "Lista de propriedades"}}
                },
                "post": {
                    "tags": ["Multi-Propriedade"],
                    "security": [{"BearerJWT": []}],
                    "summary": "Cadastra nova propriedade rural (requer admin ou agronomo) e grava na trilha de auditoria",
                    "responses": {
                        "201": {"description": "Propriedade cadastrada"},
                        "400": {"description": "Dados invalidos (UF, coordenadas, área)"},
                        "403": {"description": "Perfil sem permissao"},
                        "409": {"description": "Codigo ou ID ja cadastrado"}
                    }
                }
            },
            "/api/v1/properties/{id}": {
                "get": {
                    "tags": ["Multi-Propriedade"],
                    "summary": "Detalha propriedade rural e suas parcelas vinculadas",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "responses": {
                        "200": {"description": "Propriedade e parcelas"},
                        "404": {"description": "Propriedade nao encontrada"}
                    }
                },
                "put": {
                    "tags": ["Multi-Propriedade"],
                    "security": [{"BearerJWT": []}],
                    "summary": "Atualiza dados cadastrais de uma propriedade rural (requer admin ou agronomo)",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "responses": {"200": {"description": "Propriedade atualizada"}}
                },
                "delete": {
                    "tags": ["Multi-Propriedade"],
                    "security": [{"BearerJWT": []}],
                    "summary": "Remove propriedade rural sem parcelas vinculadas (requer admin)",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "responses": {
                        "200": {"description": "Propriedade removida"},
                        "409": {"description": "Propriedade possui parcelas vinculadas"}
                    }
                }
            },
            "/api/v1/parcels": {
                "get": {
                    "tags": ["Parcelas WebGIS"],
                    "summary": "Lista parcelas (com filtro opcional ?property_id=...) incluindo geometria GeoJSON, NDVI/NDRE, frio exigido e estimativa 3D",
                    "parameters": [{"name": "property_id", "in": "query", "schema": {"type": "string"}}],
                    "responses": {"200": {"description": "Lista de parcelas"}}
                },
                "post": {
                    "tags": ["Parcelas WebGIS"],
                    "security": [{"BearerJWT": []}],
                    "summary": "Cadastra nova parcela e transmite evento SSE parcel_created",
                    "responses": {"201": {"description": "Parcela cadastrada"}}
                }
            },
            "/api/v1/parcels/{id}": {
                "get": {
                    "tags": ["Parcelas WebGIS"],
                    "summary": "Consulta detalhes completos de uma parcela",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "responses": {"200": {"description": "Parcela encontrada"}}
                },
                "delete": {
                    "tags": ["Parcelas WebGIS"],
                    "security": [{"BearerJWT": []}],
                    "summary": "Remove parcela (requer perfil admin ou agronomo)",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "responses": {"200": {"description": "Parcela removida"}}
                }
            },
            "/api/v1/parcels/{id}/report": {
                "get": {
                    "tags": ["Relatorios"],
                    "summary": "Gera dossie agronomico HTML pronto para impressao/PDF com indicadores, prescricao e telemetria",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "responses": {"200": {"description": "Relatorio HTML imprimivel"}}
                }
            },
            "/api/v1/parcels/{id}/zones": {
                "get": {
                    "tags": ["Motor Geoespacial"],
                    "summary": "Subdivide a parcela em grade de subzonas agronomicas VRA (rows x cols) retornando GeoJSON",
                    "parameters": [
                        {"name": "id", "in": "path", "required": true, "schema": {"type": "string"}},
                        {"name": "rows", "in": "query", "schema": {"type": "integer", "default": 2}},
                        {"name": "cols", "in": "query", "schema": {"type": "integer", "default": 2}}
                    ],
                    "responses": {"200": {"description": "FeatureCollection de subzonas"}}
                }
            },
            "/api/v1/geo/analyze": {
                "post": {
                    "tags": ["Motor Geoespacial"],
                    "summary": "Analisa GeoJSON (CAR/QGIS), KML 2.2 ou WKT POLYGON retornando área geodesica (ha), perimetro (m), centroide e sobreposicoes",
                    "responses": {"200": {"description": "Analise geometrica completa"}}
                }
            },
            "/api/v1/parcels/import-spatial": {
                "post": {
                    "tags": ["Motor Geoespacial"],
                    "security": [{"BearerJWT": []}],
                    "summary": "Importa 1 ou mais parcelas a partir de GeoJSON, KML ou WKT com área real calculada e notificacao SSE",
                    "responses": {"201": {"description": "Parcelas importadas"}}
                }
            },
            "/api/v1/geo/locate": {
                "get": {
                    "tags": ["Motor Geoespacial"],
                    "summary": "Localiza parcela contendo coordenada GPS (lat, lon) via ray-casting ou retorna a mais próxima e distancia Haversine",
                    "responses": {"200": {"description": "Resultado da localizacao GPS"}}
                }
            },
            "/api/v1/alerts": {
                "get": {
                    "tags": ["Alertas Automaticos"],
                    "summary": "Lista alertas agronomicos (geada, míldio, sarna e déficit hídrico)",
                    "parameters": [{"name": "only_active", "in": "query", "schema": {"type": "boolean", "default": true}}],
                    "responses": {"200": {"description": "Lista de alertas"}}
                }
            },
            "/api/v1/alerts/{id}/resolve": {
                "post": {
                    "tags": ["Alertas Automaticos"],
                    "summary": "Marca alerta como resolvido e notifica via SSE",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "integer"}}],
                    "responses": {"200": {"description": "Alerta resolvido"}}
                }
            },
            "/api/v1/meteo/live": {
                "get": {
                    "tags": ["Agrometeorologia"],
                    "summary": "Consulta Open-Meteo ao vivo e calcula Horas de Frio, Utah, IF, GDD, Geada, Míldio e Sarna",
                    "responses": {"200": {"description": "Indices agrometeorologicos"}}
                }
            },
            "/api/v1/meteo/import-csv": {
                "post": {
                    "tags": ["Agrometeorologia"],
                    "summary": "Importa CSV de estação meteorologica propria e calcula todos os indices",
                    "responses": {"200": {"description": "Series processadas"}}
                }
            },
            "/api/v1/meteo/season-chill": {
                "get": {
                    "tags": ["Agrometeorologia Sazonal"],
                    "summary": "Rastreador sazonal de Horas de Frio (Maio-Setembro) via Open-Meteo Archive API + cache SQLite + fallback sintetico rotulado, com Weinberger <=7.2C, Utah Modificado, Modelo Dinamico (Chill Portions) e progresso de dormência por cultivar e parcela",
                    "parameters": [
                        {"name": "year", "in": "query", "schema": {"type": "integer", "default": 2025}},
                        {"name": "lat", "in": "query", "schema": {"type": "number"}},
                        {"name": "lon", "in": "query", "schema": {"type": "number"}},
                        {"name": "altitude_m", "in": "query", "schema": {"type": "integer", "default": 970}},
                        {"name": "start_date", "in": "query", "schema": {"type": "string"}},
                        {"name": "end_date", "in": "query", "schema": {"type": "string"}},
                        {"name": "refresh", "in": "query", "schema": {"type": "boolean", "default": false}},
                        {"name": "offline", "in": "query", "schema": {"type": "boolean", "default": false}}
                    ],
                    "responses": {
                        "200": {"description": "Relatorio sazonal de horas de frio e dormência"},
                        "400": {"description": "Parametros de ano, coordenadas ou janela invalidos"}
                    }
                }
            },
            "/api/v1/meteo/season-chill/compare": {
                "get": {
                    "tags": ["Agrometeorologia Sazonal"],
                    "summary": "Compara o acumulo de frio de inverno (Maio-Setembro) entre 2 e 5 safras (ex.: ?years=2024,2025)",
                    "parameters": [
                        {"name": "years", "in": "query", "schema": {"type": "string", "default": "2024,2025"}},
                        {"name": "offline", "in": "query", "schema": {"type": "boolean", "default": false}}
                    ],
                    "responses": {"200": {"description": "Comparativo interanual de frio"}}
                }
            },
            "/api/v1/meteo/season-chill/evaluate": {
                "post": {
                    "tags": ["Agrometeorologia Sazonal"],
                    "summary": "Calcula o rastreador sazonal de dormência diretamente a partir de serie horaria ou CSV da estação propria da fazenda",
                    "responses": {
                        "200": {"description": "Avaliacao sazonal da estação propria"},
                        "400": {"description": "Serie vazia ou temperaturas fora da faixa fisica"}
                    }
                }
            },
            "/api/v1/satellite/scenes": {
                "get": {
                    "tags": ["Satelite"],
                    "summary": "Busca cenas Sentinel-2 L2A na API STAC Copernicus Data Space e gera script GEE",
                    "responses": {"200": {"description": "Cenas Sentinel-2"}}
                }
            },
            "/api/v1/vision/analyze": {
                "post": {
                    "tags": ["Visao Computacional"],
                    "summary": "Detecta cachos/frutos e lesoes foliares via ONNX Runtime (YOLOv8 + CoreML Apple Silicon) ou fallback Rust, convertendo em produtividade calibrada por cultivar (cachos/planta, kg/planta, t/ha) e severidade foliar na escala Horsfall-Barratt (1-12)",
                    "parameters": [
                        {"name": "parcel_id", "in": "query", "schema": {"type": "string", "default": "p1"}},
                        {"name": "mode", "in": "query", "schema": {"type": "string", "default": "clusters_3d"}},
                        {"name": "use_sample", "in": "query", "schema": {"type": "boolean", "default": false}},
                        {"name": "conf", "in": "query", "schema": {"type": "number", "minimum": 0.01, "maximum": 0.99, "default": 0.25}},
                        {"name": "iou", "in": "query", "schema": {"type": "number", "minimum": 0.05, "maximum": 0.95, "default": 0.45}},
                        {"name": "plants_in_frame", "in": "query", "schema": {"type": "number", "minimum": 0.1, "maximum": 50.0, "default": 1.0}},
                        {"name": "occlusion_factor", "in": "query", "schema": {"type": "number", "minimum": 1.0, "maximum": 5.0}},
                        {"name": "plants_per_ha", "in": "query", "schema": {"type": "number", "minimum": 200, "maximum": 15000}},
                        {"name": "unit_weight_g", "in": "query", "schema": {"type": "number", "minimum": 20, "maximum": 1200}}
                    ],
                    "responses": {
                        "200": {"description": "Deteccoes, cobertura percentual, telemetria ONNX/fallback e bloco agronomic_analytics (produtividade + Horsfall-Barratt)"},
                        "400": {"description": "Imagem ausente/inválida ou parametros de calibracao/limiares fora de faixa"},
                        "404": {"description": "Parcela nao encontrada"}
                    }
                }
            },
            "/api/v1/vision/annotate": {
                "post": {
                    "tags": ["Visao Computacional"],
                    "summary": "Retorna imagem PNG anotada no servidor Rust (ONNX YOLOv8 ou fallback) com bounding boxes e cabecalhos X-Vision-Backend, X-Yield-Est-T-Ha e X-HB-Grade",
                    "responses": {
                        "200": {"description": "Imagem image/png"},
                        "404": {"description": "Parcela nao encontrada"}
                    }
                }
            },
            "/api/v1/vision/history": {
                "get": {
                    "tags": ["Visao Computacional"],
                    "summary": "Retorna histórico temporal de inspecoes de visao computacional por parcela/propriedade com tendencias de produtividade (t/ha), evolucao na escala Horsfall-Barratt (1-12), sparklines e ranking comparativo",
                    "parameters": [
                        {"name": "parcel_id", "in": "query", "schema": {"type": "string"}},
                        {"name": "property_id", "in": "query", "schema": {"type": "string"}},
                        {"name": "limit", "in": "query", "schema": {"type": "integer", "minimum": 1, "maximum": 500, "default": 60}}
                    ],
                    "responses": {
                        "200": {"description": "Histórico temporal e comparativo multi-parcela"},
                        "400": {"description": "Parametro limit fora da faixa 1..500"},
                        "404": {"description": "Parcela ou propriedade não encontrada"}
                    }
                }
            },
            "/api/v1/vision/calibration": {
                "get": {
                    "tags": ["Visao Computacional"],
                    "summary": "Retorna tabela de calibracao agronomica por cultivar (uva e maçã), fatores por sistema de conducao e escala completa de 12 graus de Horsfall-Barratt (1945)",
                    "responses": {"200": {"description": "Catalogo de calibracao e escala Horsfall-Barratt"}}
                }
            },
            "/api/v1/vision/onnx/status": {
                "get": {
                    "tags": ["Visao Computacional", "Copiloto IA & Modelos"],
                    "summary": "Diagnostica o motor neural ONNX Runtime (feature ort, suporte CoreML Apple Silicon, validacao protobuf ModelProto do .onnx, SHA-256, dylib e status de fallback)",
                    "responses": {"200": {"description": "Status completo do motor neural ONNX Runtime"}}
                }
            },
            "/api/v1/vision/onnx/decode-test": {
                "post": {
                    "tags": ["Visao Computacional", "Copiloto IA & Modelos"],
                    "summary": "Executa o decodificador completo de tensores YOLOv8 ([1,5,8400], [1,4+C,N] ou [1,N,4+C]) com reversao de letterbox 640x640 e supressao NMS IoU",
                    "responses": {
                        "200": {"description": "Deteccoes decodificadas, caixas suprimidas pelo NMS e latencia de decodificacao"},
                        "400": {"description": "Dimensoes ou parametros de decodificacao invalidos"}
                    }
                }
            },
            "/api/v1/optimizer/schedule": {
                "post": {
                    "tags": ["Otimizador VitiGEOSS"],
                    "summary": "Executa First Fit + Local Search em Rust balanceando prazo, custo e impacto ambiental",
                    "responses": {"200": {"description": "Cronograma otimizado"}}
                }
            },
            "/api/v1/spray/windows": {
                "get": {
                    "tags": ["Pulverizacao & Calda"],
                    "summary": "Classifica janelas climaticas horarias de pulverização sem deriva (72h Open-Meteo + Delta-T + Ponto de Orvalho + VPD + fallback offline) em verde/amarela/vermelha",
                    "parameters": [
                        {"name": "parcel_id", "in": "query", "schema": {"type": "string"}},
                        {"name": "lat", "in": "query", "schema": {"type": "number"}},
                        {"name": "lon", "in": "query", "schema": {"type": "number"}},
                        {"name": "altitude_m", "in": "query", "schema": {"type": "integer"}},
                        {"name": "hours", "in": "query", "schema": {"type": "integer", "default": 72}},
                        {"name": "offline", "in": "query", "schema": {"type": "boolean", "default": false}}
                    ],
                    "responses": {
                        "200": {"description": "Janelas horarias e melhores blocos antideriva"},
                        "400": {"description": "Coordenadas ou janela de horas invalidas"},
                        "404": {"description": "Parcela nao encontrada"}
                    }
                }
            },
            "/api/v1/spray/plan": {
                "post": {
                    "tags": ["Pulverizacao & Calda"],
                    "summary": "Calcula plano agronomico de calda (VRA subzonas, TRV ou uniforme), tanques cheios/parcial, ordem WALES/ABNT, PHI, custo e cruzamento com janelas 72h; save_plan=true persiste em SQLite com JWT + auditoria",
                    "responses": {
                        "200": {"description": "Plano agronomico de calda calculado"},
                        "201": {"description": "Plano calculado e persistido (save_plan=true com JWT)"},
                        "400": {"description": "Parametros de tanque, dose ou formulacao invalidos"},
                        "401": {"description": "JWT obrigatório quando save_plan=true"},
                        "404": {"description": "Parcela nao encontrada"}
                    }
                }
            },
            "/api/v1/spray/plans": {
                "get": {
                    "tags": ["Pulverizacao & Calda"],
                    "summary": "Lista planos de calda salvos no banco (com filtro opcional ?parcel_id=)",
                    "parameters": [
                        {"name": "parcel_id", "in": "query", "schema": {"type": "string"}},
                        {"name": "limit", "in": "query", "schema": {"type": "integer", "default": 20}}
                    ],
                    "responses": {"200": {"description": "Lista de planos de calda salvos"}}
                }
            },
            "/api/v1/prescriptions/{id}/geojson": {
                "get": {
                    "tags": ["Prescricao VRA"],
                    "summary": "Exporta mapa de taxa variavel em GeoJSON RFC 7946",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "responses": {"200": {"description": "FeatureCollection GeoJSON"}}
                }
            },
            "/api/v1/prescriptions/{id}/kml": {
                "get": {
                    "tags": ["Prescricao VRA"],
                    "summary": "Exporta prescricao VRA em KML 2.2 para Google Earth Pro e QGIS",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "responses": {"200": {"description": "Arquivo KML 2.2"}}
                }
            },
            "/api/v1/field-logs": {
                "get": {
                    "tags": ["Caderno de Campo"],
                    "summary": "Lista operações de manejo e verifica período de carência (PHI) antes da colheita",
                    "responses": {"200": {"description": "Registros do caderno de campo"}}
                },
                "post": {
                    "tags": ["Caderno de Campo"],
                    "security": [{"BearerJWT": []}],
                    "summary": "Registra nova operação de campo (pulverização, poda, irrigação, colheita) com controle de carência",
                    "responses": {"201": {"description": "Operacao registrada"}}
                }
            },
            "/api/v1/economics/simulate": {
                "post": {
                    "tags": ["Simulador Economico & ROI"],
                    "summary": "Calcula receita estimada, economia de calda VRA, payback e ROI da estação ESP32 + OCI Always Free",
                    "responses": {"200": {"description": "Resumo economico e por parcela"}}
                }
            },
            "/metrics": {
                "get": {
                    "tags": ["Observabilidade Prometheus"],
                    "summary": "Metricas operacionais no formato padrao Prometheus/Grafana",
                    "responses": {"200": {"description": "Metricas Prometheus text/plain"}}
                }
            },
            "/api/v1/iot/readings": {
                "get": {
                    "tags": ["Telemetria IoT ESP32"],
                    "summary": "Lista leituras historicas IoT (com filtro opcional ?parcel_id=p1&limit=50)",
                    "responses": {"200": {"description": "Leituras IoT"}}
                },
                "post": {
                    "tags": ["Telemetria IoT ESP32"],
                    "security": [{"IoTApiKey": []}, {"BearerJWT": []}],
                    "summary": "Ingere leitura ESP32, dispara alertas automaticos e transmite via SSE em tempo real",
                    "responses": {"200": {"description": "Leitura salva e alertas acionados"}}
                }
            },
            "/api/v1/iot/export.csv": {
                "get": {
                    "tags": ["Telemetria IoT ESP32"],
                    "summary": "Exporta serie historica de telemetria IoT em CSV compativel com Excel/LibreOffice",
                    "responses": {"200": {"description": "Arquivo text/csv"}}
                }
            },
            "/api/v1/iot/lorawan": {
                "post": {
                    "tags": ["Telemetria IoT LoRaWAN"],
                    "security": [{"IoTApiKey": []}, {"BearerJWT": []}],
                    "summary": "Decodifica webhook LoRaWAN (TTN v3, ChirpStack v4 ou payload binario Base64/Hex de 10 bytes AU915), persiste leitura, atualiza edge_nodes e aciona alertas + SSE",
                    "responses": {"200": {"description": "Pacote decodificado e alertas disparados"}}
                }
            },
            "/api/v1/iot/edge/nodes": {
                "get": {
                    "tags": ["Hardware Edge v2"],
                    "summary": "Lista nos Hardware Edge LoRaWAN AU915 e gateways MQTT locais com RSSI/SNR, qualidade de enlace, bateria 18650, pacotes e replays offline",
                    "parameters": [
                        {"name": "parcel_id", "in": "query", "schema": {"type": "string"}},
                        {"name": "gateway_id", "in": "query", "schema": {"type": "string"}},
                        {"name": "stale_after_min", "in": "query", "schema": {"type": "integer", "default": 60}},
                        {"name": "limit", "in": "query", "schema": {"type": "integer", "default": 50}}
                    ],
                    "responses": {"200": {"description": "Inventario e telemetria RF dos nos Edge"}}
                }
            },
            "/api/v1/iot/edge/codec": {
                "post": {
                    "tags": ["Hardware Edge v2"],
                    "summary": "Codifica ou decodifica bit-a-bit o payload binario de 10 bytes AU915 (Base64/Hex) com calculadora Semtech Time-on-Air (SF7..SF12) e autonomia de bateria 18650",
                    "responses": {
                        "200": {"description": "Resultado do codec 10B e perfil RF AU915"},
                        "400": {"description": "Parametros ou payload binario invalidos"}
                    }
                }
            },
            "/api/v1/iot/edge/batch": {
                "post": {
                    "tags": ["Hardware Edge v2"],
                    "security": [{"IoTApiKey": []}, {"BearerJWT": []}],
                    "summary": "Ingestao em lote (1..200 itens) para drenagem de buffer SQLite offline da ponte MQTT-para-HTTP (tools/mqtt_bridge.py) com suporte a LoRaWAN 10B, ChirpStack v4, TTN v3 e JSON estruturado",
                    "responses": {
                        "201": {"description": "Lote processado com contagem de aceitos, replays offline e alertas"},
                        "400": {"description": "Lote vazio, excedendo 200 itens ou todos os itens invalidos"},
                        "401": {"description": "Chave X-API-Key ou JWT obrigatória"},
                        "403": {"description": "Escopo de parcela ou perfil insuficiente"}
                    }
                }
            },
            "/api/v1/iot/edge/provision": {
                "get": {
                    "tags": ["Hardware Edge v2"],
                    "summary": "Gera kit pronto de provisionamento (AU915 Sub-Band 2, defines C++ esp32_lorawan_node.ino, .env mqtt_bridge.py, codec JS ChirpStack v4 e comando mosquitto_pub)",
                    "parameters": [
                        {"name": "parcel_id", "in": "query", "schema": {"type": "string", "default": "p1"}},
                        {"name": "device_id", "in": "query", "schema": {"type": "string"}},
                        {"name": "gateway_id", "in": "query", "schema": {"type": "string"}},
                        {"name": "server_url", "in": "query", "schema": {"type": "string"}}
                    ],
                    "responses": {
                        "200": {"description": "Pacote de provisionamento Edge gerado"},
                        "404": {"description": "Parcela nao encontrada"}
                    }
                }
            },
            "/api/v1/ai/providers": {
                "get": {
                    "tags": ["Copiloto IA & Modelos"],
                    "summary": "Detecta provedores de IA disponiveis (Ollama Apple Silicon, OpenAI-compativel, Router Local MCP e ONNX)",
                    "responses": {"200": {"description": "Status dos provedores de IA"}}
                }
            },
            "/api/v1/copilot/chat": {
                "post": {
                    "tags": ["Copiloto IA & Modelos"],
                    "summary": "Envia pergunta agronomica ao Copiloto IA com orquestracao encadeada ReAct multi-ferramenta MCP, cartoes de evidencias, veredito operacional e persistencia no histórico",
                    "responses": {
                        "200": {"description": "Resposta fundamentada + trilha ReAct + cartoes de evidencias + veredito"},
                        "400": {"description": "Pergunta vazia"}
                    }
                }
            },
            "/api/v1/copilot/stream": {
                "post": {
                    "tags": ["Copiloto IA & Modelos"],
                    "summary": "Streaming Server-Sent Events (SSE) progressivo do Copiloto IA ReAct: emite eventos session_start, thought, tool_start, tool_result (com cartao de evidencia), chain_planned, decision, token e done",
                    "responses": {
                        "200": {"description": "Fluxo text/event-stream com raciocinio ReAct, evidencias e tokens progressivos"},
                        "400": {"description": "Pergunta vazia"}
                    }
                }
            },
            "/api/v1/copilot/history": {
                "get": {
                    "tags": ["Copiloto IA & Modelos"],
                    "summary": "Lista histórico de mensagens de uma sessão do Copiloto IA",
                    "responses": {"200": {"description": "Lista de mensagens"}}
                },
                "delete": {
                    "tags": ["Copiloto IA & Modelos"],
                    "summary": "Limpa o histórico de mensagens da sessão do Copiloto IA",
                    "responses": {"200": {"description": "Historico limpo"}}
                }
            },
            "/api/v1/ml/yield/history": {
                "get": {
                    "tags": ["Machine Learning Preditivo"],
                    "summary": "Lista registros historicos de safras (harvest_history) com filtros por parcela e cultura, resumo por safra e modelo de CSV",
                    "parameters": [
                        {"name": "parcel_id", "in": "query", "schema": {"type": "string"}},
                        {"name": "crop_type", "in": "query", "schema": {"type": "string", "enum": ["uva", "maca"]}},
                        {"name": "limit", "in": "query", "schema": {"type": "integer", "minimum": 1, "maximum": 2000, "default": 200}}
                    ],
                    "responses": {
                        "200": {"description": "Histórico de safras e estatisticas resumidas"},
                        "400": {"description": "Parametros invalidos"},
                        "404": {"description": "Parcela nao encontrada"}
                    }
                }
            },
            "/api/v1/ml/import-history-csv": {
                "post": {
                    "tags": ["Machine Learning Preditivo"],
                    "security": [{"BearerJWT": []}],
                    "summary": "Importa CSV de safras reais (delimitador ';' ou ',', suporta virgula decimal PT-BR) para harvest_history e re-treina automaticamente o modelo Ridge + GBDS (requer admin ou agronomo)",
                    "parameters": [
                        {"name": "replace_existing", "in": "query", "schema": {"type": "boolean", "default": false}}
                    ],
                    "responses": {
                        "201": {"description": "Registros importados e modelo ML re-treinado com metricas 5-fold CV"},
                        "400": {"description": "CSV vazio, cabecalho ausente ou nenhuma linha válida"},
                        "401": {"description": "JWT obrigatorio"},
                        "403": {"description": "Requer perfil admin ou agronomo"}
                    }
                }
            },
            "/api/v1/ml/yield/train": {
                "post": {
                    "tags": ["Machine Learning Preditivo"],
                    "summary": "Treina e válida em 5-fold CV o motor de previsão de produtividade em Rust puro (Regressao Ridge L2 + Gradient Boosted Decision Stumps), retornando R2, MAE, RMSE, comparativo de modelos e importancia de variaveis",
                    "responses": {
                        "200": {"description": "Relatorio completo de treino, validacao cruzada 5-fold e importancia de variaveis"},
                        "400": {"description": "Hiperparametros invalidos ou histórico insuficiente (<5 registros)"}
                    }
                }
            },
            "/api/v1/ml/yield/predict": {
                "get": {
                    "tags": ["Machine Learning Preditivo"],
                    "summary": "Preve produtividade (t/ha, toneladas totais e intervalo de confianca conformal 90% + explicabilidade aditiva) para uma parcela (?parcel_id=p1) ou para todas as parcelas cadastradas",
                    "parameters": [
                        {"name": "parcel_id", "in": "query", "schema": {"type": "string"}}
                    ],
                    "responses": {
                        "200": {"description": "Previsões de produtividade com IC 90% e contribuicoes por variavel"},
                        "404": {"description": "Parcela nao encontrada"}
                    }
                },
                "post": {
                    "tags": ["Machine Learning Preditivo"],
                    "summary": "Preve produtividade (t/ha + IC 90% + decomposicao aditiva) a partir de vetor de variaveis customizado ou overrides sobre uma parcela",
                    "responses": {
                        "200": {"description": "Previsão de produtividade calculada pelo modelo Ridge + GBDS"},
                        "400": {"description": "Variaveis agronomicas fora da faixa fisica"},
                        "404": {"description": "Parcela informada não encontrada"}
                    }
                }
            },
            "/api/v1/ml/train-disease": {
                "post": {
                    "tags": ["Machine Learning Preditivo"],
                    "summary": "Treina e válida em CV estratificada K-fold os 3 classificadores probabilisticos de doencas foliares e estresse 72h (Míldio, Sarna e Déficit Hídrico) usando Regressao Logistica L2 (IRLS) + Calibracao Platt OOF",
                    "responses": {
                        "200": {"description": "Metricas Precision, Recall, F1, ROC-AUC, PR-AUC, Brier Score bruto/calibrado, ECE, curva ROC e importancia de variaveis"},
                        "400": {"description": "Hiperparametros invalidos ou observacoes insuficientes"}
                    }
                }
            },
            "/api/v1/ml/predict-disease": {
                "get": {
                    "tags": ["Machine Learning Preditivo"],
                    "summary": "Preve probabilidades calibradas 72h de Míldio, Sarna e Déficit Hídrico com explicabilidade aditiva (log-odds e pontos percentuais) para uma parcela (?parcel_id=p3) ou todas as parcelas",
                    "parameters": [
                        {"name": "parcel_id", "in": "query", "schema": {"type": "string"}}
                    ],
                    "responses": {
                        "200": {"description": "Probabilidades calibradas 72h, nível de risco, contribuicoes aditivas e recomendacoes"},
                        "404": {"description": "Parcela nao encontrada"}
                    }
                },
                "post": {
                    "tags": ["Machine Learning Preditivo"],
                    "summary": "Preve risco probabilistico 72h de doencas e estresse com sobrescritas climaticas sobre uma parcela ou vetor customizado livre",
                    "responses": {
                        "200": {"description": "Previsão probabilistica 72h com explicabilidade aditiva por variavel"},
                        "400": {"description": "Variaveis fora da faixa fisica"},
                        "404": {"description": "Parcela informada não encontrada"}
                    }
                }
            },
            "/api/v1/ml/disease/observations": {
                "get": {
                    "tags": ["Machine Learning Preditivo"],
                    "summary": "Lista observacoes epidemiologicas rotuladas (disease_observations) e prevalencias por alvo",
                    "parameters": [
                        {"name": "parcel_id", "in": "query", "schema": {"type": "string"}},
                        {"name": "crop_type", "in": "query", "schema": {"type": "string", "enum": ["uva", "maca"]}},
                        {"name": "limit", "in": "query", "schema": {"type": "integer", "minimum": 1, "maximum": 5000, "default": 120}}
                    ],
                    "responses": {
                        "200": {"description": "Lista de observacoes rotuladas e resumo de prevalencias"},
                        "400": {"description": "Filtro invalido"}
                    }
                },
                "post": {
                    "tags": ["Machine Learning Preditivo"],
                    "security": [{"BearerJWT": []}],
                    "summary": "Registra nova observacao epidemiologica rotulada de campo e re-treina automaticamente a suite Logistica L2 + Platt (requer admin ou agronomo)",
                    "responses": {
                        "201": {"description": "Observacao registrada e modelos re-treinados"},
                        "400": {"description": "Dados fora da faixa fisica"},
                        "401": {"description": "JWT obrigatorio"},
                        "403": {"description": "Requer perfil admin ou agronomo"}
                    }
                }
            },
            "/api/v1/admin/backup": {
                "post": {
                    "tags": ["Administracao & Backup"],
                    "security": [{"BearerJWT": []}],
                    "summary": "Cria snapshot online atomico do SQLite (VACUUM INTO) — requer perfil admin",
                    "responses": {"201": {"description": "Snapshot criado"}}
                }
            },
            "/api/v1/admin/backups": {
                "get": {
                    "tags": ["Administracao & Backup"],
                    "security": [{"BearerJWT": []}],
                    "summary": "Lista snapshots de backup gravados em disco — requer perfil admin",
                    "responses": {"200": {"description": "Lista de snapshots"}}
                }
            },
            "/api/v1/admin/api-keys": {
                "get": {
                    "tags": ["Governanca & Chaves IoT"],
                    "security": [{"BearerJWT": []}],
                    "summary": "Lista metadados das chaves IoT por estação (nunca expoe hash nem segredo) — requer admin ou agronomo",
                    "parameters": [
                        {"name": "property_id", "in": "query", "schema": {"type": "string"}},
                        {"name": "include_revoked", "in": "query", "schema": {"type": "boolean", "default": true}}
                    ],
                    "responses": {"200": {"description": "Lista de chaves IoT"}}
                },
                "post": {
                    "tags": ["Governanca & Chaves IoT"],
                    "security": [{"BearerJWT": []}],
                    "summary": "Gera chave IoT de alta entropia por estação, persiste apenas hash SHA-256 em SQLite e retorna o segredo uma única vez — requer admin",
                    "responses": {"201": {"description": "Chave IoT criada"}}
                }
            },
            "/api/v1/admin/api-keys/{id}/revoke": {
                "post": {
                    "tags": ["Governanca & Chaves IoT"],
                    "security": [{"BearerJWT": []}],
                    "summary": "Revoga imediatamente uma chave IoT de estação (também disponível via DELETE /api/v1/admin/api-keys/{id}) — requer admin",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "integer"}}],
                    "responses": {"200": {"description": "Chave IoT revogada"}}
                }
            },
            "/api/v1/admin/audit-logs": {
                "get": {
                    "tags": ["Governanca & Auditoria"],
                    "security": [{"BearerJWT": []}],
                    "summary": "Consulta a trilha de auditoria imutavel (cadeia SHA-256) das operações autenticadas com verificacao automatica chain_valid — requer admin ou agronomo",
                    "parameters": [
                        {"name": "actor", "in": "query", "schema": {"type": "string"}},
                        {"name": "action", "in": "query", "schema": {"type": "string"}},
                        {"name": "resource_type", "in": "query", "schema": {"type": "string"}},
                        {"name": "limit", "in": "query", "schema": {"type": "integer", "default": 50}}
                    ],
                    "responses": {"200": {"description": "Trilha de auditoria e status de integridade"}}
                }
            },
            "/api/v1/admin/storage/status": {
                "get": {
                    "tags": ["Storage Dual-Backend"],
                    "security": [{"BearerJWT": []}],
                    "summary": "Diagnostico do repositorio dual-backend (SQLite embarcado + adaptador PostgreSQL/PostGIS, contagem por tabela e plano SHA-256 de postgis.sql) — requer admin ou agronomo",
                    "responses": {"200": {"description": "Status completo da camada de storage"}}
                }
            },
            "/api/v1/admin/storage/postgis/check": {
                "post": {
                    "tags": ["Storage Dual-Backend"],
                    "security": [{"BearerJWT": []}],
                    "summary": "Verifica conectividade real ao servidor PostgreSQL/PostGIS (handshake wire protocol, versao, extensao PostGIS e tabelas) — requer admin ou agronomo",
                    "responses": {
                        "200": {"description": "Diagnostico de conectividade PostGIS"},
                        "400": {"description": "DSN PostgreSQL invalida"}
                    }
                }
            },
            "/api/v1/admin/storage/postgis/migrate": {
                "post": {
                    "tags": ["Storage Dual-Backend"],
                    "security": [{"BearerJWT": []}],
                    "summary": "Simula (dry_run=true) ou executa de forma idempotente infra/migrations/postgis.sql com rastreamento SHA-256 em schema_migrations — requer admin",
                    "responses": {
                        "200": {"description": "Resultado da simulacao ou aplicação de migracoes"},
                        "400": {"description": "DSN ausente ou inválida"},
                        "502": {"description": "Servidor PostGIS indisponivel"}
                    }
                }
            },
            "/api/v1/admin/export-state": {
                "get": {
                    "tags": ["Storage Dual-Backend"],
                    "security": [{"BearerJWT": []}],
                    "summary": "Exporta snapshot JSON completo e sanitizado de todas as tabelas com checksum SHA-256 deterministico e validacao da cadeia de auditoria — requer admin",
                    "parameters": [
                        {"name": "property_id", "in": "query", "schema": {"type": "string"}},
                        {"name": "include_season_series", "in": "query", "schema": {"type": "boolean", "default": false}},
                        {"name": "download", "in": "query", "schema": {"type": "boolean", "default": false}}
                    ],
                    "responses": {
                        "200": {"description": "Snapshot JSON completo com header X-Snapshot-Sha256"},
                        "404": {"description": "Propriedade informada não encontrada"}
                    }
                }
            },
            "/api/v1/admin/security-audit": {
                "get": {
                    "tags": ["Seguranca & Prontidao v6"],
                    "security": [{"BearerJWT": []}],
                    "summary": "Executa auditoria de seguranca e prontidao de produção (JWT, IoT keys, SQLite WAL/FK/quick_check, cadeia SHA-256, RBAC, headers HTTP, PostGIS e ONNX) — requer admin",
                    "responses": {
                        "200": {"description": "Relatorio completo de auditoria com security_score_pct e checklist"},
                        "401": {"description": "JWT ausente ou inválido"},
                        "403": {"description": "Requer perfil admin"}
                    }
                }
            },
            "/mcp": {
                "post": {
                    "tags": ["Servidor MCP Nativo"],
                    "summary": "Endpoint JSON-RPC 2.0 Streamable HTTP expondo as ferramentas agronomicas (lista dinamica em tools/list), Laboratorio de IA (catalogo de modelos e simulador What-If), Classificador Probabilistico ML de Doencas 72h (Logistica L2 + Platt), ML Preditivo de Produtividade (Ridge + GBDS), Visao Avancada (Horsfall-Barratt), Motor Neural ONNX/CoreML, Copiloto IA ReAct, Hardware Edge AU915, calda antideriva, seguranca, governanca e storage para agentes de IA",
                    "responses": {"200": {"description": "Resposta JSON-RPC 2.0"}}
                }
            }
        }
    })
}

pub fn render_docs_html() -> String {
    r##"<!DOCTYPE html>
<html lang="pt-BR">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>VitiField Pro v6.5 — Documentacao Interativa OpenAPI 3.1</title>
  <style>
    :root { --bg:#0e1412; --card:#151f1c; --border:#24352f; --text:#eef2ef; --muted:#9fb0a8; --accent:#35a177; --warn:#d4922a; }
    * { box-sizing:border-box; }
    body { margin:0; font-family:system-ui,-apple-system,Segoe UI,sans-serif; background:var(--bg); color:var(--text); line-height:1.5; }
    header { padding:20px 28px; border-bottom:1px solid var(--border); display:flex; flex-wrap:wrap; gap:16px; align-items:center; justify-content:space-between; background:#111916; }
    h1 { margin:0; font-size:1.25rem; }
    .sub { color:var(--muted); font-size:0.9rem; margin:4px 0 0; }
    .links { display:flex; gap:10px; }
    a.btn { color:var(--text); text-decoration:none; border:1px solid var(--border); padding:8px 14px; border-radius:8px; font-size:0.86rem; background:var(--card); }
    a.btn.primary { background:var(--accent); color:#07140f; font-weight:600; border-color:var(--accent); }
    main { max-width:1080px; margin:24px auto; padding:0 20px 48px; }
    .endpoint { background:var(--card); border:1px solid var(--border); border-radius:10px; padding:14px 16px; margin-bottom:12px; display:flex; flex-wrap:wrap; align-items:center; gap:12px; justify-content:space-between; }
    .left { display:flex; align-items:center; gap:10px; flex-wrap:wrap; }
    .method { font-family:monospace; font-weight:700; font-size:0.78rem; padding:4px 8px; border-radius:6px; min-width:62px; text-align:center; }
    .GET { background:#16392c; color:#5eead4; }
    .POST { background:#3a2b13; color:#fbbf24; }
    .PUT { background:#1c2e45; color:#93c5fd; }
    .DELETE { background:#3b161b; color:#fda4af; }
    .path { font-family:monospace; font-size:0.95rem; font-weight:600; }
    .desc { color:var(--muted); font-size:0.88rem; width:100%; margin-top:4px; }
    .tag { font-size:0.75rem; color:var(--muted); border:1px solid var(--border); padding:2px 8px; border-radius:999px; }
    button.try { background:transparent; color:var(--accent); border:1px solid var(--accent); border-radius:7px; padding:5px 10px; cursor:pointer; font-size:0.82rem; }
    button.try:hover { background:var(--accent); color:#07140f; }
    pre { background:#090d0c; border:1px solid var(--border); border-radius:8px; padding:12px; overflow:auto; max-height:320px; font-size:0.82rem; display:none; width:100%; margin:10px 0 0; }
  </style>
</head>
<body>
  <header>
    <div>
      <h1>VitiField Pro v6.2 · OpenAPI 3.1 Explorer</h1>
      <p class="sub">Servido diretamente pelo binario unico Rust (Axum 0.8 + Tokio) sem dependencias externas.</p>
    </div>
    <div class="links">
      <a class="btn" href="/api/v1/openapi.json" target="_blank">Baixar openapi.json</a>
      <a class="btn primary" href="/">Abrir WebGIS v6.2</a>
    </div>
  </header>
  <main id="app">Carregando especificacao OpenAPI 3.1...</main>
  <script>
    fetch('/api/v1/openapi.json').then(r => r.json()).then(spec => {
      const app = document.getElementById('app');
      app.innerHTML = '';
      for (const [path, ops] of Object.entries(spec.paths || {})) {
        for (const [method, info] of Object.entries(ops)) {
          const m = method.toUpperCase();
          const card = document.createElement('div');
          card.className = 'endpoint';
          const canQuickTry = m === 'GET' && !path.includes('{') && !path.includes('stream') && !path.includes('/me');
          card.innerHTML = `
            <div class="left">
              <span class="method ${m}">${m}</span>
              <span class="path">${path}</span>
              <span class="tag">${(info.tags && info.tags[0]) || 'API'}</span>
            </div>
            <div>${canQuickTry ? `<button class="try" data-path="${path}">Testar GET</button>` : ''}</div>
            <div class="desc">${info.summary || ''}</div>
            <pre></pre>
          `;
          const btn = card.querySelector('button.try');
          if (btn) {
            btn.addEventListener('click', async () => {
              const pre = card.querySelector('pre');
              pre.style.display = 'block';
              pre.textContent = 'Consultando...';
              const res = await fetch(path);
              const txt = await res.text();
              try { pre.textContent = JSON.stringify(JSON.parse(txt), null, 2); }
              catch { pre.textContent = txt.slice(0, 3000); }
            });
          }
          app.appendChild(card);
        }
      }
    });
  </script>
</body>
</html>"##.to_string()
}
