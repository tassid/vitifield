//! Sprint AI-10 (v6.10.0): painel de diagnostico de IA local (`GET /api/v1/ai/status`).
//!
//! Reune em uma resposta: plataforma (Apple Silicon ou nao), Ollama (alcance, modelos baixados,
//! modelo configurado), ONNX Runtime/CoreML, acuracia dos modelos ML, indice RAG, ultima varredura
//! de anomalias, MCP e um checklist de prontidao com proximos passos.

use std::time::Instant;

use axum::{
    extract::{Query, State},
    routing::get,
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::controllers::api::{ensure_trained_disease_suite, ensure_trained_yield_model, ApiErr, AppState};
use crate::services::{ml_lab, rag};

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/v1/ai/status", get(ai_status))
}

/// Modelos LLM recomendados por memoria unificada do Mac (quantizacao Q4 do Ollama).
pub fn recommended_llms() -> Value {
    json!([
        {"model": "llama3.2:3b", "min_unified_memory_gb": 8, "size_gb": 2.0, "uso": "Macs de 8 GB: respostas rapidas do Copiloto com ferramentas MCP"},
        {"model": "qwen2.5:7b", "min_unified_memory_gb": 16, "size_gb": 4.7, "uso": "Padrao recomendado: bom portugues tecnico e uso de ferramentas"},
        {"model": "qwen2.5:14b", "min_unified_memory_gb": 32, "size_gb": 9.0, "uso": "Macs de 32 GB ou mais: sinteses longas e raciocinio agronomico mais rico"}
    ])
}

pub fn platform_info() -> Value {
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    json!({
        "os": os,
        "arch": arch,
        "family": std::env::consts::FAMILY,
        "apple_silicon": os == "macos" && arch == "aarch64",
        "cpu_threads": threads,
        "metal_coreml_capable": os == "macos" && arch == "aarch64",
        "binary_version": env!("CARGO_PKG_VERSION")
    })
}

#[derive(Deserialize)]
struct StatusQuery {
    /// false = nao sonda o Ollama pela rede (resposta instantanea)
    probe: Option<bool>,
}

fn check(id: &str, label: &str, ok: bool, weight: u32, detail: String, fix: &str) -> Value {
    json!({"id": id, "label": label, "ok": ok, "weight": weight, "detail": detail, "fix": if ok { "" } else { fix }})
}

async fn ai_status(State(st): State<AppState>, Query(q): Query<StatusQuery>) -> Result<Json<Value>, ApiErr> {
    let t0 = Instant::now();
    st.metrics.add_ai("vitifield_ai_status_queries_total", 1);
    let probe = q.probe.unwrap_or(true);

    // Provedores de IA (Ollama/OpenAI-compativel/ONNX)
    let providers = if probe {
        st.metrics.add_ai("vitifield_ai_ollama_probes_total", 1);
        crate::services::copilot::detect_ai_providers(&st.http, &st.cfg).await
    } else {
        let s = crate::services::onnx_engine::probe_onnx_runtime_status(&st.cfg);
        json!({
            "default_provider": st.cfg.llm_provider,
            "ollama": {"url": st.cfg.ollama_url, "reachable": Value::Null, "configured_model": st.cfg.ollama_model, "installed_models": []},
            "onnx_vision": {
                "model_exists": s.model_exists, "model_valid": s.model_onnx_header_valid, "model_path": s.model_path,
                "compiled_with_onnx_feature": s.compiled_with_onnx_feature, "compiled_with_coreml_feature": s.compiled_with_coreml_feature,
                "execution_provider_active": s.execution_provider_active, "session_ready": s.session_ready
            }
        })
    };
    let ollama_ok = providers["ollama"]["reachable"].as_bool() == Some(true);
    let installed: Vec<String> = providers["ollama"]["installed_models"]
        .as_array()
        .map(|a| a.iter().filter_map(|m| m.as_str().map(ToString::to_string)).collect())
        .unwrap_or_default();
    let configured = st.cfg.ollama_model.clone();
    let model_ready = installed.iter().any(|m| m == &configured || m.starts_with(&format!("{configured}:")));

    // Modelos ML
    let ym = ensure_trained_yield_model(&st)?;
    let ds = ensure_trained_disease_suite(&st)?;
    let catalog = ml_lab::build_model_catalog(&ym, &ds, None);
    let ml = json!({
        "yield_cv_r2": ym.cv_metrics.r2,
        "yield_cv_mae_t_ha": ym.cv_metrics.mae_t_ha,
        "yield_samples": ym.sample_count,
        "disease_macro_roc_auc": ds.macro_roc_auc,
        "disease_samples": ds.sample_count,
        "models_trained": catalog.summary.trained_models,
        "grade_a_models": catalog.summary.grade_a_count,
        "total_train_ms": catalog.summary.total_train_ms,
        "grades": catalog.models.iter().map(|m| json!({"key": m.key, "grade": m.quality_grade})).collect::<Vec<_>>()
    });

    // RAG
    let (ix, cached) = rag::index_for(&st.db);
    let rs = ix.stats();

    // Anomalias
    let last_scan = st.db.list_anomaly_scans(1).ok().and_then(|v| v.into_iter().next());

    // MCP
    let tools = crate::mcp::list_tools_schema()["tools"].as_array().map(|a| a.len()).unwrap_or(0);

    let onnx = &providers["onnx_vision"];
    let onnx_model_ok = onnx["model_exists"].as_bool() == Some(true) && onnx["model_valid"].as_bool() == Some(true);
    let platform = platform_info();
    let apple = platform["apple_silicon"].as_bool() == Some(true);

    let checks = vec![
        check("servidor", "Servidor Rust e banco de dados", true, 10, format!("v{} com {} ferramentas MCP", env!("CARGO_PKG_VERSION"), tools), ""),
        check(
            "ml",
            "Modelos ML treinados com nota A",
            catalog.summary.grade_a_count >= 4,
            20,
            format!("{} de {} modelos com nota A; R² produtividade {:.4}; ROC-AUC doenças {:.4}", catalog.summary.grade_a_count, catalog.summary.total_models, ym.cv_metrics.r2, ds.macro_roc_auc),
            "Importe o histórico de safras (POST /api/v1/ml/import-history-csv) e re-treine (POST /api/v1/ml/models/retrain).",
        ),
        check(
            "rag",
            "Índice RAG BM25",
            rs.documents >= 30,
            15,
            format!("{} documentos, {} fragmentos, {} termos", rs.documents, rs.chunks, rs.vocabulary),
            "Verifique o banco de dados; a base técnica embarcada deveria somar ao menos 30 documentos.",
        ),
        check(
            "ollama",
            "Servidor Ollama acessível",
            ollama_ok,
            20,
            if !probe { "não sondado (probe=false)".into() } else if ollama_ok { format!("{} modelo(s) baixado(s)", installed.len()) } else { format!("sem resposta em {}", st.cfg.ollama_url) },
            "Rode scripts/setup_mac_ollama_ai.sh ou execute 'ollama serve' e confira OLLAMA_URL.",
        ),
        check(
            "modelo_llm",
            "Modelo LLM configurado baixado",
            model_ready,
            15,
            format!("OLLAMA_MODEL={configured}"),
            "Baixe o modelo com 'ollama pull <modelo>' ou ajuste OLLAMA_MODEL para um modelo instalado.",
        ),
        check(
            "onnx",
            "Modelo de visão YOLOv8 ONNX",
            onnx_model_ok,
            10,
            onnx["model_path"].as_str().unwrap_or("models/vitifield_wgisd.onnx").to_string(),
            "Gere o modelo com ml_training/train_wgisd_yolov8_onnx.py e compile com --features onnx (no Mac: --features onnx-coreml).",
        ),
        check(
            "sensores",
            "Varredura de sensores IoT executada",
            last_scan.is_some(),
            10,
            last_scan.as_ref().map(|s| format!("varredura #{} com confiabilidade média {:.1}", s.id, s.mean_reliability)).unwrap_or_else(|| "nenhuma varredura gravada".into()),
            "Execute POST /api/v1/ml/anomalies/scan (admin/agrônomo) ou use o botão na aba IA & Modelos ML.",
        ),
    ];
    let total: u32 = checks.iter().map(|c| c["weight"].as_u64().unwrap_or(0) as u32).sum();
    let got: u32 = checks
        .iter()
        .filter(|c| c["ok"].as_bool() == Some(true))
        .map(|c| c["weight"].as_u64().unwrap_or(0) as u32)
        .sum();
    let score = (100.0 * got as f64 / total.max(1) as f64).round();
    let level = if score >= 90.0 {
        "pronto"
    } else if score >= 60.0 {
        "parcial"
    } else {
        "basico"
    };
    let next_steps: Vec<Value> = checks
        .iter()
        .filter(|c| c["ok"].as_bool() == Some(false))
        .map(|c| json!({"check": c["id"], "acao": c["fix"]}))
        .collect();

    Ok(Json(json!({
        "generated_at": chrono::Utc::now().to_rfc3339(),
        "readiness": {"score": score, "level": level, "checks": checks, "next_steps": next_steps},
        "platform": platform,
        "llm": {
            "default_provider": st.cfg.llm_provider,
            "ollama": providers["ollama"],
            "openai_compatible": providers.get("openai_compatible").cloned().unwrap_or(Value::Null),
            "configured_model_ready": model_ready,
            "probed": probe,
            "recommended_models": recommended_llms(),
            "copilot_mode": if ollama_ok && model_ready { "llm_local_ollama" } else { "roteador_local_fundamentado" }
        },
        "onnx_vision": providers["onnx_vision"],
        "ml": ml,
        "rag": {"index": rs, "index_cached": cached},
        "anomalies": {"last_scan": last_scan, "scans_stored": st.db.count_anomaly_scans().unwrap_or(0)},
        "mcp": {"tools": tools, "http_endpoint": "/mcp", "stdio_flag": "--mcp-stdio"},
        "apple_silicon_tips": if apple {
            json!(["Compile com 'cargo build --release --features onnx-coreml' para inferência de visão no Neural Engine/GPU via CoreML.", "O Ollama usa Metal automaticamente no Apple Silicon; mantenha ao menos 4 GB livres além do tamanho do modelo."])
        } else {
            json!(["Plataforma não-Apple: o pacote start_mac.sh e o provedor CoreML se aplicam apenas a Macs M1/M2/M3/M4."])
        },
        "compute_us": t0.elapsed().as_micros() as u64
    })))
}
