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
                    "summary": "Catalogo de modelos de IA (produtividade Ridge/GBDS/Hibrido, classificadores de Mildio/Sarna/Deficit Hidrico e visao YOLOv8 ONNX) com metricas de validacao cruzada, nota de qualidade A-D, variaveis principais, endpoints e ferramentas MCP",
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
                                "season_days": {"type": "number", "minimum": 1, "maximum": 365, "default": 150, "description": "Duracao do evento climatico em dias (acopla delta de temperatura ao GDD)"},
                                "include_sensitivity": {"type": "boolean", "default": true},
                                "persist": {"type": "boolean", "default": true},
                                "price_brl_per_ton": {"type": "number", "exclusiveMinimum": 0, "maximum": 100000}
                            }
                        }}}
                    },
                    "responses": {
                        "200": {"description": "Resultado por talhao e agregado da fazenda"},
                        "400": {"description": "Delta fora da faixa, preset desconhecido ou preco invalido"},
                        "401": {"description": "Header Authorization enviado com JWT invalido"},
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
                    "summary": "Historico de simulacoes What-If persistidas (ml_whatif_runs)",
                    "parameters": [{"name": "limit", "in": "query", "schema": {"type": "integer", "minimum": 1, "maximum": 500, "default": 20}}],
                    "responses": {
                        "200": {"description": "Lista de simulacoes"},
                        "400": {"description": "limit fora da faixa"}
                    }
                }
            }),
        ),
    ]
}
