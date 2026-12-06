//! Caminhos OpenAPI 3.1 do Laboratorio de IA (Sprints AI-7+), mesclados em /api/v1/openapi.json.

use serde_json::{json, Value};

pub fn ai_lab_paths() -> Vec<(String, Value)> {
    let tag = "Laboratorio de IA";
    vec![
        (
            "/api/v1/ml/models".into(),
            json!({
                "get": {
                    "tags": [tag],
                    "summary": "Catalogo de modelos de IA (produtividade Ridge/GBDS/Hibrido, classificadores de Míldio/Sarna/Déficit Hídrico e visao YOLOv8 ONNX) com metricas de validacao cruzada, nota de qualidade A-D, variaveis principais, endpoints e ferramentas MCP",
                    "responses": {"200": {"description": "Catalogo com resumo, modelos e presets de cenario"}}
                }
            }),
        ),
        (
            "/api/v1/ml/models/retrain".into(),
            json!({
                "post": {
                    "tags": [tag],
                    "security": [{"BearerJWT": []}],
                    "summary": "Re-treina em lote todos os modelos ML (produtividade 5-fold + 3 classificadores L2+Platt) e devolve tempos de treino em milissegundos (requer admin ou agronomo)",
                    "responses": {
                        "200": {"description": "Tempos de treino e catalogo atualizado"},
                        "401": {"description": "JWT obrigatorio"},
                        "403": {"description": "Requer perfil admin ou agronomo"}
                    }
                }
            }),
        ),
        (
            "/api/v1/ml/what-if".into(),
            json!({
                "post": {
                    "tags": [tag],
                    "summary": "Simulador What-If de cenarios climaticos e agronomicos sobre dados ao vivo dos talhoes (GDD e VPD acoplados fisicamente), com variacao de produtividade, toneladas, receita, probabilidades 72h, curva de sensibilidade termica, diagrama tornado e recomendacoes",
                    "requestBody": {
                        "content": {"application/json": {"schema": {
                            "type": "object",
                            "properties": {
                                "parcel_id": {"type": "string"},
                                "preset": {"type": "string", "enum": ["baseline", "onda_calor", "primavera_chuvosa", "seca_prolongada", "inverno_ameno", "geada_tardia"]},
                                "temperature_delta_c": {"type": "number", "minimum": -8, "maximum": 8},
                                "humidity_delta_pct": {"type": "number", "minimum": -50, "maximum": 50},
                                "rainfall_delta_pct": {"type": "number", "minimum": -95, "maximum": 300},
                                "leaf_wetness_delta_h": {"type": "number", "minimum": -72, "maximum": 72},
                                "soil_moisture_delta_pct": {"type": "number", "minimum": -40, "maximum": 40},
                                "chilling_hours_delta": {"type": "number", "minimum": -1500, "maximum": 1500},
                                "ndvi_delta": {"type": "number", "minimum": -0.5, "maximum": 0.5},
                                "disease_severity_delta_pct": {"type": "number", "minimum": -100, "maximum": 100},
                                "season_days": {"type": "number", "minimum": 1, "maximum": 365, "default": 150, "description": "Duracao do evento climático em dias (acopla delta de temperatura ao GDD)"},
                                "include_sensitivity": {"type": "boolean", "default": true},
                                "persist": {"type": "boolean", "default": true},
                                "price_brl_per_ton": {"type": "number", "exclusiveMinimum": 0, "maximum": 100000}
                            }
                        }}}
                    },
                    "responses": {
                        "200": {"description": "Resultado por talhao e agregado da fazenda"},
                        "400": {"description": "Delta fora da faixa, preset desconhecido ou preco inválido"},
                        "401": {"description": "Header Authorization enviado com JWT inválido"},
                        "404": {"description": "Parcela nao encontrada"}
                    }
                }
            }),
        ),
        (
            "/api/v1/ml/what-if/presets".into(),
            json!({
                "get": {
                    "tags": [tag],
                    "summary": "Lista cenarios pre-definidos, limites de cada alavanca e acoplamentos fisicos usados no simulador",
                    "responses": {"200": {"description": "Presets, limites e acoplamentos"}}
                }
            }),
        ),
        (
            "/api/v1/ml/what-if/runs".into(),
            json!({
                "get": {
                    "tags": [tag],
                    "summary": "Histórico de simulacoes What-If persistidas (ml_whatif_runs)",
                    "parameters": [{"name": "limit", "in": "query", "schema": {"type": "integer", "minimum": 1, "maximum": 500, "default": 20}}],
                    "responses": {
                        "200": {"description": "Lista de simulacoes"},
                        "400": {"description": "limit fora da faixa"}
                    }
                }
            }),
        ),
        (
            "/api/v1/ml/anomalies".into(),
            json!({
                "get": {
                    "tags": [tag],
                    "summary": "Anomalias não-supervisionadas dos sensores IoT (Z-score robusto MAD/Hampel, pico irreal, salto em degrau, sensor congelado, deriva Theil-Sen contra o consenso, valor implausivel, lacuna) e escore de confiabilidade 0-100 por estação (somente leitura)",
                    "parameters": [
                        {"name": "parcel_id", "in": "query", "schema": {"type": "string"}},
                        {"name": "kind", "in": "query", "schema": {"type": "string", "enum": ["fora_faixa_plausivel", "outlier_mad", "pico_irreal", "salto_degrau", "sensor_congelado", "deriva", "lacuna_transmissao"]}},
                        {"name": "severity", "in": "query", "description": "Severidade minima", "schema": {"type": "string", "enum": ["baixa", "media", "alta", "critica"]}},
                        {"name": "hours", "in": "query", "schema": {"type": "number", "minimum": 1, "maximum": 2160, "default": 168}},
                        {"name": "limit", "in": "query", "schema": {"type": "integer", "minimum": 1, "maximum": 2000, "default": 200}}
                    ],
                    "responses": {
                        "200": {"description": "Resumo, estações com confiabilidade, anomalias e ultima varredura persistida"},
                        "400": {"description": "Filtro invalido"},
                        "404": {"description": "Parcela nao encontrada"}
                    }
                }
            }),
        ),
        (
            "/api/v1/ml/anomalies/scan".into(),
            json!({
                "post": {
                    "tags": [tag],
                    "security": [{"BearerJWT": []}],
                    "summary": "Executa varredura de anomalias sobre o histórico iot_readings (persiste em ml_anomaly_scans e cria alertas de sensor não confiavel) ou sobre leituras inline (verificacao de qualidade pre-ingestao, sem persistencia). Requer admin ou agronomo",
                    "requestBody": {"content": {"application/json": {"schema": {
                        "type": "object",
                        "properties": {
                            "parcel_id": {"type": "string"},
                            "hours": {"type": "number", "minimum": 1, "maximum": 2160, "default": 168},
                            "mad_threshold": {"type": "number", "minimum": 2.5, "maximum": 10, "default": 3.5},
                            "frozen_min_run": {"type": "integer", "minimum": 3, "maximum": 96, "default": 6},
                            "drift_min_points": {"type": "integer", "minimum": 6, "maximum": 500, "default": 12},
                            "persist": {"type": "boolean", "default": true},
                            "create_alerts": {"type": "boolean", "default": true},
                            "readings": {"type": "array", "maxItems": 5000, "items": {
                                "type": "object",
                                "required": ["parcel_id", "recorded_at", "temperature_c", "relative_humidity_pct", "soil_moisture_pct"],
                                "properties": {
                                    "parcel_id": {"type": "string"},
                                    "recorded_at": {"type": "string", "format": "date-time"},
                                    "temperature_c": {"type": "number"},
                                    "relative_humidity_pct": {"type": "number"},
                                    "soil_moisture_pct": {"type": "number"},
                                    "leaf_wetness_hours": {"type": "number"},
                                    "precipitation_mm": {"type": "number"},
                                    "source": {"type": "string"}
                                }
                            }}
                        }
                    }}}},
                    "responses": {
                        "200": {"description": "Relatorio da varredura com scan_id e alertas criados"},
                        "400": {"description": "Parametros ou leituras inline invalidos"},
                        "401": {"description": "JWT obrigatorio"},
                        "403": {"description": "Requer perfil admin ou agronomo"},
                        "404": {"description": "Parcela nao encontrada"}
                    }
                }
            }),
        ),
        (
            "/api/v1/ml/anomalies/scans".into(),
            json!({
                "get": {
                    "tags": [tag],
                    "summary": "Histórico de varreduras de anomalias persistidas (ml_anomaly_scans)",
                    "parameters": [{"name": "limit", "in": "query", "schema": {"type": "integer", "minimum": 1, "maximum": 500, "default": 20}}],
                    "responses": {"200": {"description": "Lista de varreduras"}, "400": {"description": "limit fora da faixa"}}
                }
            }),
        ),
        (
            "/api/v1/rag/search".into(),
            json!({
                "post": {
                    "tags": ["RAG Agronomico"],
                    "summary": "Busca BM25 local sobre a base de conhecimento de viticultura e fruticultura, registros vivos da fazenda (alertas, caderno de campo, fichas, safras, varreduras de sensores) e documentos do usuário, com trechos e citacoes numeradas",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {
                        "type": "object",
                        "required": ["query"],
                        "properties": {
                            "query": {"type": "string", "minLength": 2, "maxLength": 500},
                            "top_k": {"type": "integer", "minimum": 1, "maximum": 20, "default": 5},
                            "sources": {"type": "array", "items": {"type": "string", "enum": ["base", "fazenda", "documento"]}},
                            "crop": {"type": "string", "enum": ["uva", "maca"]},
                            "parcel_id": {"type": "string"}
                        }
                    }}}},
                    "responses": {
                        "200": {"description": "Resultados ranqueados com snippet, termos casados, citacao e estatisticas do índice"},
                        "400": {"description": "Consulta vazia, top_k, sources ou crop invalidos"},
                        "404": {"description": "Parcela nao encontrada"}
                    }
                }
            }),
        ),
        (
            "/api/v1/rag/index".into(),
            json!({
                "get": {
                    "tags": ["RAG Agronomico"],
                    "summary": "Estatisticas do índice BM25 (documentos por origem, fragmentos, vocabulario, tempo de construcao e parametros)",
                    "responses": {"200": {"description": "Estatisticas do indice"}}
                }
            }),
        ),
        (
            "/api/v1/rag/documents".into(),
            json!({
                "get": {
                    "tags": ["RAG Agronomico"],
                    "summary": "Lista documentos adicionados pelo usuário a base de conhecimento",
                    "parameters": [{"name": "limit", "in": "query", "schema": {"type": "integer", "minimum": 1, "maximum": 500, "default": 50}}],
                    "responses": {"200": {"description": "Documentos"}, "400": {"description": "limit fora da faixa"}}
                },
                "post": {
                    "tags": ["RAG Agronomico"],
                    "security": [{"BearerJWT": []}],
                    "summary": "Adiciona documento (protocolo, laudo, recomendação tecnica) ao índice RAG; reindexacao imediata (admin ou agronomo)",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {
                        "type": "object",
                        "required": ["title", "body"],
                        "properties": {
                            "title": {"type": "string", "minLength": 3, "maxLength": 200},
                            "body": {"type": "string", "minLength": 40, "maxLength": 50000},
                            "crop": {"type": "string", "enum": ["uva", "maca", "geral"], "default": "geral"},
                            "tags": {"type": "string", "maxLength": 300},
                            "source": {"type": "string", "maxLength": 120, "default": "manual"}
                        }
                    }}}},
                    "responses": {
                        "201": {"description": "Documento indexado com numero de fragmentos"},
                        "400": {"description": "Validacao"},
                        "401": {"description": "JWT obrigatorio"},
                        "403": {"description": "Requer admin ou agronomo"},
                        "409": {"description": "Titulo duplicado"}
                    }
                }
            }),
        ),
        (
            "/api/v1/rag/documents/{id}".into(),
            json!({
                "delete": {
                    "tags": ["RAG Agronomico"],
                    "security": [{"BearerJWT": []}],
                    "summary": "Remove documento do índice RAG (admin)",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "integer"}}],
                    "responses": {
                        "200": {"description": "Removido"},
                        "401": {"description": "JWT obrigatorio"},
                        "403": {"description": "Requer admin"},
                        "404": {"description": "Documento inexistente"}
                    }
                }
            }),
        ),
        (
            "/api/v1/ai/status".into(),
            json!({
                "get": {
                    "tags": ["IA Local"],
                    "summary": "Painel de diagnostico da IA local: plataforma (Apple Silicon), Ollama e modelos baixados, ONNX Runtime/CoreML, acuracia dos modelos ML, índice RAG, ultima varredura de sensores, MCP e checklist de prontidao 0-100 com próximos passos",
                    "parameters": [{"name": "probe", "in": "query", "description": "false evita a sondagem de rede do Ollama", "schema": {"type": "boolean", "default": true}}],
                    "responses": {
                        "200": {"description": "Diagnostico completo"},
                        "400": {"description": "Parametro probe invalido"}
                    }
                }
            }),
        ),
    ]
}
