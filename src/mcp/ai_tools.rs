//! Ferramentas MCP do Laboratorio de IA (Sprints AI-7+).
//!
//! Cada ferramenta devolve, alem dos dados, um objeto `copilot_card` (categoria, titulo, status,
//! resumo e metricas) consumido automaticamente pelo Copiloto IA para montar cartoes de evidencia.

use serde_json::{json, Value};

use crate::config::AppConfig;
use crate::db::Database;
use crate::services::{ml_anomaly, ml_lab, onnx_engine, rag};

pub fn ai_tool_schemas() -> Vec<Value> {
    vec![
        json!({
            "name": "listar_modelos_ml",
            "description": "Lista o catalogo de modelos de IA da fazenda (produtividade Ridge/GBDS/Hibrido, classificadores de Mildio, Sarna e Deficit Hidrico e visao YOLOv8 ONNX) com metricas de validacao cruzada (R2, MAE, RMSE, ROC-AUC, F1, Brier), nota de qualidade A-D e variaveis mais importantes.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "family": {"type": "string", "enum": ["regressao", "classificacao", "visao"], "description": "Filtra por familia de modelo"}
                }
            }
        }),
        json!({
            "name": "simular_cenario_what_if",
            "description": "Simula cenarios climaticos e agronomicos (what-if) sobre os dados ao vivo dos talhoes: aplica deltas de temperatura, umidade, chuva, molhamento, solo, horas de frio, NDVI e severidade (com GDD e VPD recalculados fisicamente) e devolve variacao de produtividade (t/ha, toneladas, receita), mudanca de probabilidade de mildio/sarna/deficit hidrico 72h, curva de sensibilidade termica, diagrama tornado e recomendacoes.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "parcel_id": {"type": "string", "description": "Talhao (ex.: p3). Ausente = fazenda inteira"},
                    "preset": {"type": "string", "enum": ["baseline", "onda_calor", "primavera_chuvosa", "seca_prolongada", "inverno_ameno", "geada_tardia"]},
                    "temperature_delta_c": {"type": "number", "minimum": -8, "maximum": 8},
                    "humidity_delta_pct": {"type": "number", "minimum": -50, "maximum": 50},
                    "rainfall_delta_pct": {"type": "number", "minimum": -95, "maximum": 300},
                    "leaf_wetness_delta_h": {"type": "number", "minimum": -72, "maximum": 72},
                    "soil_moisture_delta_pct": {"type": "number", "minimum": -40, "maximum": 40},
                    "chilling_hours_delta": {"type": "number", "minimum": -1500, "maximum": 1500},
                    "ndvi_delta": {"type": "number", "minimum": -0.5, "maximum": 0.5},
                    "disease_severity_delta_pct": {"type": "number", "minimum": -100, "maximum": 100},
                    "season_days": {"type": "number", "minimum": 1, "maximum": 365, "description": "Duracao do evento em dias"},
                    "include_sensitivity": {"type": "boolean", "default": false}
                }
            }
        }),
        json!({
            "name": "detectar_anomalias_sensores",
            "description": "Detecta anomalias nao-supervisionadas nos sensores IoT das estacoes (Z-score robusto MAD estilo Hampel, pico irreal, salto em degrau, sensor congelado, deriva Theil-Sen contra o consenso das estacoes, valor implausivel e lacuna de transmissao) e devolve escore de confiabilidade 0-100 por estacao. Somente leitura: nao grava varredura nem cria alertas.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "parcel_id": {"type": "string", "description": "Talhao (ex.: p2). Ausente = todas as estacoes"},
                    "hours": {"type": "number", "minimum": 1, "maximum": 2160, "default": 168, "description": "Janela de analise em horas ate a leitura mais recente"},
                    "severity_min": {"type": "string", "enum": ["baixa", "media", "alta", "critica"]},
                    "limit": {"type": "integer", "minimum": 1, "maximum": 200, "default": 25}
                }
            }
        }),
        json!({
            "name": "buscar_conhecimento_agronomico",
            "description": "Busca BM25 no RAG agronomico local: base de conhecimento de viticultura e fruticultura de clima temperado (doencas, geada, frio, irrigacao, deriva, nutricao, colheita), registros vivos da fazenda (alertas, caderno de campo, fichas de talhao, relatorios de safra, varreduras de sensores) e documentos adicionados pelo usuario. Devolve trechos ranqueados com citacao numerada [n] e referencia da fonte.",
            "inputSchema": {
                "type": "object",
                "required": ["query"],
                "properties": {
                    "query": {"type": "string", "minLength": 2, "maxLength": 500, "description": "Pergunta ou termos de busca"},
                    "top_k": {"type": "integer", "minimum": 1, "maximum": 20, "default": 5},
                    "crop": {"type": "string", "enum": ["uva", "maca"]},
                    "parcel_id": {"type": "string", "description": "Prioriza registros deste talhao"},
                    "sources": {"type": "array", "items": {"type": "string", "enum": ["base", "fazenda", "documento"]}}
                }
            }
        }),
        json!({
            "name": "diagnosticar_ia_local",
            "description": "Diagnostica a pilha de IA local: plataforma (Apple Silicon M1-M4), servidor Ollama e modelos LLM baixados, modelo configurado, ONNX Runtime/CoreML e modelo YOLOv8, acuracia dos modelos ML (R2, ROC-AUC, notas), indice RAG BM25 e ultima varredura de sensores, com proximos passos.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "probe_ollama": {"type": "boolean", "default": true, "description": "Sondar o Ollama pela rede (timeout 600 ms); aceita tambem o alias probe"}
                }
            }
        }),
    ]
}

fn metric(label: &str, value: impl Into<String>) -> Value {
    json!({"label": label, "value": value.into()})
}

/// Executa uma ferramenta de IA. Retorna `None` se o nome nao pertence a este modulo.
pub async fn execute_ai_tool(
    name: &str,
    args: &Value,
    db: &Database,
    http: &reqwest::Client,
    cfg: &AppConfig,
) -> Option<Result<Value, String>> {
    match name {
        "listar_modelos_ml" => Some(tool_list_models(args, db, cfg)),
        "simular_cenario_what_if" => Some(tool_what_if(args, db)),
        "detectar_anomalias_sensores" => Some(tool_anomalies(args, db)),
        "buscar_conhecimento_agronomico" => Some(tool_rag(args, db)),
        "diagnosticar_ia_local" => Some(tool_ai_status(args, db, http, cfg).await),
        _ => None,
    }
}

fn tool_list_models(args: &Value, db: &Database, cfg: &AppConfig) -> Result<Value, String> {
    let (ym, ds) = ml_lab::train_models_from_db(db)?;
    let s = onnx_engine::probe_onnx_runtime_status(cfg);
    let onnx = ml_lab::OnnxCatalogInfo {
        compiled_with_onnx: s.compiled_with_onnx_feature,
        model_present: s.model_exists,
        model_valid: s.model_onnx_header_valid,
        model_path: s.model_path,
        execution_provider: s.execution_provider_active,
    };
    let mut catalog = ml_lab::build_model_catalog(&ym, &ds, Some(&onnx));
    if let Some(fam) = args.get("family").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()) {
        if !["regressao", "classificacao", "visao"].contains(&fam) {
            return Err(format!("family invalida '{fam}'. Use regressao, classificacao ou visao."));
        }
        catalog.models.retain(|m| m.family == fam);
    }
    let summary = &catalog.summary;
    let card = json!({
        "category": "ml",
        "title": "Catálogo de Modelos IA",
        "status": if summary.grade_a_count * 2 >= summary.total_models { "ok" } else { "warning" },
        "summary": format!(
            "{} modelos ({} treinados, {} nota A): melhor R2={:.4}, macro ROC-AUC={:.4}",
            summary.total_models, summary.trained_models, summary.grade_a_count,
            summary.best_regression_r2, summary.macro_classification_auc
        ),
        "metrics": [
            metric("Modelos", summary.total_models.to_string()),
            metric("Nota A", summary.grade_a_count.to_string()),
            metric("Melhor R²", format!("{:.4}", summary.best_regression_r2)),
            metric("Macro AUC", format!("{:.4}", summary.macro_classification_auc)),
        ]
    });
    let mut v = serde_json::to_value(&catalog).map_err(|e| e.to_string())?;
    v["copilot_card"] = card;
    Ok(v)
}

fn tool_what_if(args: &Value, db: &Database) -> Result<Value, String> {
    let req = ml_lab::WhatIfRequest {
        parcel_id: args.get("parcel_id").and_then(|v| v.as_str()).map(ToString::to_string),
        preset: args.get("preset").and_then(|v| v.as_str()).map(ToString::to_string),
        temperature_delta_c: args.get("temperature_delta_c").and_then(|v| v.as_f64()),
        humidity_delta_pct: args.get("humidity_delta_pct").and_then(|v| v.as_f64()),
        rainfall_delta_pct: args.get("rainfall_delta_pct").and_then(|v| v.as_f64()),
        leaf_wetness_delta_h: args.get("leaf_wetness_delta_h").and_then(|v| v.as_f64()),
        soil_moisture_delta_pct: args.get("soil_moisture_delta_pct").and_then(|v| v.as_f64()),
        chilling_hours_delta: args.get("chilling_hours_delta").and_then(|v| v.as_f64()),
        ndvi_delta: args.get("ndvi_delta").and_then(|v| v.as_f64()),
        disease_severity_delta_pct: args.get("disease_severity_delta_pct").and_then(|v| v.as_f64()),
        season_days: args.get("season_days").and_then(|v| v.as_f64()),
        include_sensitivity: Some(args.get("include_sensitivity").and_then(|v| v.as_bool()).unwrap_or(false)),
        persist: Some(false),
        price_brl_per_ton: args.get("price_brl_per_ton").and_then(|v| v.as_f64()),
    };
    let (ym, ds) = ml_lab::train_models_from_db(db)?;
    let resp = ml_lab::run_what_if(db, &ym, &ds, &req).map_err(|e| e.to_string())?;
    let f = &resp.farm;
    let status = if f.delta_pct <= -10.0 || f.new_alerts > 0 {
        "critical"
    } else if f.delta_pct < -3.0 || f.highest_risk_pct >= 50.0 {
        "warning"
    } else {
        "ok"
    };
    let card = json!({
        "category": "ml",
        "title": format!("Simulação What-If: {}", resp.scenario_label),
        "status": status,
        "summary": format!(
            "Cenário {}: produção {:+.1}% ({:+.1} t; receita {:+.0} R$), {} novo(s) alerta(s); maior risco {} {:.1}%",
            resp.scenario_key, f.delta_pct, f.delta_tons, f.revenue_delta_brl, f.new_alerts,
            f.highest_risk_parcel.clone().unwrap_or_default(), f.highest_risk_pct
        ),
        "metrics": [
            metric("Δ Produção", format!("{:+.1}%", f.delta_pct)),
            metric("Δ Toneladas", format!("{:+.1} t", f.delta_tons)),
            metric("Novos Alertas", f.new_alerts.to_string()),
            metric("Maior Risco", format!("{:.1}%", f.highest_risk_pct)),
        ]
    });
    let mut v = serde_json::to_value(&resp).map_err(|e| e.to_string())?;
    v["copilot_card"] = card;
    Ok(v)
}

fn tool_anomalies(args: &Value, db: &Database) -> Result<Value, String> {
    let sev = args.get("severity_min").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty());
    if let Some(s) = sev {
        if !ml_anomaly::SEVERITIES.contains(&s) {
            return Err(format!("severity_min invalida '{s}'. Use baixa, media, alta ou critica."));
        }
    }
    let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(25);
    if limit == 0 || limit > 200 {
        return Err("limit deve estar entre 1 e 200.".into());
    }
    let cfg = ml_anomaly::ScanRequest {
        hours: args.get("hours").and_then(|v| v.as_f64()),
        ..Default::default()
    }
    .to_config()?;
    let pid = args.get("parcel_id").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty());
    let mut rep = ml_anomaly::scan_database(db, pid, &cfg).map_err(|e| e.to_string())?;
    ml_anomaly::filter_report(&mut rep, pid, None, sev, limit as usize);
    let s = &rep.summary;
    let status = if s.stations_unreliable > 0 || s.by_severity.get("critica").copied().unwrap_or(0) > 0 {
        "critical"
    } else if s.stations_attention > 0 || s.anomalies_total > 0 {
        "warning"
    } else {
        "ok"
    };
    let card = json!({
        "category": "iot",
        "title": "Anomalias IoT & Confiabilidade das Estações",
        "status": status,
        "summary": format!(
            "{} estação(ões), {} leituras: {} anomalia(s); confiabilidade média {:.1}/100; pior {} ({:.1})",
            s.stations, s.readings_analyzed, s.anomalies_total, s.mean_reliability,
            s.worst_station.clone().unwrap_or_else(|| "-".into()), s.worst_score
        ),
        "metrics": [
            metric("Estações", s.stations.to_string()),
            metric("Anomalias", s.anomalies_total.to_string()),
            metric("Confiab. Média", format!("{:.1}", s.mean_reliability)),
            metric("Não Confiáveis", s.stations_unreliable.to_string()),
        ]
    });
    let mut v = serde_json::to_value(&rep).map_err(|e| e.to_string())?;
    v["copilot_card"] = card;
    Ok(v)
}
fn tool_rag(args: &Value, db: &Database) -> Result<Value, String> {
    let q = rag::SearchQuery {
        query: args.get("query").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        top_k: args.get("top_k").and_then(|v| v.as_u64()).unwrap_or(5) as usize,
        crop: args.get("crop").and_then(|v| v.as_str()).map(ToString::to_string),
        parcel_id: args.get("parcel_id").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()).map(ToString::to_string),
        sources: args.get("sources").and_then(|v| v.as_array()).map(|a| {
            a.iter().filter_map(|x| x.as_str().map(ToString::to_string)).collect()
        }),
    };
    q.validate()?;
    let resp = rag::search(db, &q);
    let top = resp.results.first();
    let card = json!({
        "category": "conhecimento",
        "title": "RAG Agronômico Local (BM25)",
        "status": if resp.results.is_empty() { "warning" } else { "ok" },
        "summary": match top {
            Some(h) => format!("{} trecho(s) recuperado(s) de {} documentos; melhor: {} (BM25 {:.2})", resp.count, resp.index.documents, h.citation, h.score),
            None => format!("Nenhum trecho relevante entre {} documentos indexados.", resp.index.documents),
        },
        "metrics": [
            metric("Resultados", resp.count.to_string()),
            metric("Documentos", resp.index.documents.to_string()),
            metric("Fragmentos", resp.index.chunks.to_string()),
            metric("Busca", format!("{} µs", resp.search_us)),
        ]
    });
    let mut v = serde_json::to_value(&resp).map_err(|e| e.to_string())?;
    v["citations"] = json!(resp.results.iter().map(|h| h.citation.clone()).collect::<Vec<_>>());
    v["copilot_card"] = card;
    Ok(v)
}
async fn tool_ai_status(args: &Value, db: &Database, http: &reqwest::Client, cfg: &AppConfig) -> Result<Value, String> {
    let probe = args.get("probe_ollama").or_else(|| args.get("probe")).and_then(|v| v.as_bool()).unwrap_or(true);
    let providers = if probe {
        crate::services::copilot::detect_ai_providers(http, cfg).await
    } else {
        json!({"ollama": {"url": cfg.ollama_url, "reachable": Value::Null, "configured_model": cfg.ollama_model, "installed_models": []}})
    };
    let onnx = onnx_engine::probe_onnx_runtime_status(cfg);
    let (ym, ds) = ml_lab::train_models_from_db(db)?;
    let (ix, _) = rag::index_for(db);
    let rs = ix.stats();
    let platform = crate::controllers::ai_status::platform_info();
    let ollama_ok = providers["ollama"]["reachable"].as_bool() == Some(true);
    let installed: Vec<String> = providers["ollama"]["installed_models"]
        .as_array()
        .map(|a| a.iter().filter_map(|m| m.as_str().map(ToString::to_string)).collect())
        .unwrap_or_default();
    let model_ready = installed.iter().any(|m| m == &cfg.ollama_model || m.starts_with(&format!("{}:", cfg.ollama_model)));
    let mut steps = Vec::new();
    if probe && !ollama_ok {
        steps.push(format!("Inicie o Ollama ('ollama serve') ou rode scripts/setup_mac_ollama_ai.sh; URL atual {}", cfg.ollama_url));
    }
    if probe && ollama_ok && !model_ready {
        steps.push(format!("Baixe o modelo configurado: ollama pull {}", cfg.ollama_model));
    }
    if !(onnx.model_exists && onnx.model_onnx_header_valid) {
        steps.push("Gere models/vitifield_wgisd.onnx com ml_training/train_wgisd_yolov8_onnx.py e compile com --features onnx-coreml no Mac.".into());
    }
    let status = if (!probe || (ollama_ok && model_ready)) && onnx.model_exists { "ok" } else { "warning" };
    let card = json!({
        "category": "ia",
        "title": "Diagnóstico da IA Local",
        "status": status,
        "summary": format!(
            "{} {}: Ollama {}{}; ONNX {}; R² {:.4}; ROC-AUC {:.4}; RAG {} documentos",
            platform["os"].as_str().unwrap_or("?"), platform["arch"].as_str().unwrap_or("?"),
            if !probe { "não sondado" } else if ollama_ok { "ativo" } else { "inacessível" },
            if ollama_ok { format!(" ({} modelo(s))", installed.len()) } else { String::new() },
            if onnx.model_exists && onnx.model_onnx_header_valid { "pronto" } else { "sem modelo .onnx" },
            ym.cv_metrics.r2, ds.macro_roc_auc, rs.documents
        ),
        "metrics": [
            metric("Apple Silicon", if platform["apple_silicon"].as_bool() == Some(true) { "sim" } else { "não" }),
            metric("Ollama", if ollama_ok { "ativo" } else { "inativo" }),
            metric("R² Safra", format!("{:.4}", ym.cv_metrics.r2)),
            metric("Docs RAG", rs.documents.to_string()),
        ]
    });
    Ok(json!({
        "platform": platform,
        "ollama": providers["ollama"],
        "configured_model_ready": model_ready,
        "onnx": {"model_exists": onnx.model_exists, "model_valid": onnx.model_onnx_header_valid, "compiled_with_onnx": onnx.compiled_with_onnx_feature, "compiled_with_coreml": onnx.compiled_with_coreml_feature, "execution_provider": onnx.execution_provider_active},
        "ml": {"yield_cv_r2": ym.cv_metrics.r2, "disease_macro_roc_auc": ds.macro_roc_auc},
        "rag": {"documents": rs.documents, "chunks": rs.chunks, "vocabulary": rs.vocabulary},
        "recommended_models": crate::controllers::ai_status::recommended_llms(),
        "next_steps": steps,
        "copilot_card": card
    }))
}