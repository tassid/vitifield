//! Extensoes do Copiloto IA (Sprints AI-9+): passos extras do planejador ReAct e citacoes RAG.

use serde_json::{json, Value};

use crate::db::Database;
use crate::services::rag;

fn contains_any(norm: &str, keys: &[&str]) -> bool {
    keys.iter().any(|k| norm.contains(k))
}

/// Passos extras (ferramenta, argumentos, pensamento) acrescentados ao plano inicial do Copiloto.
pub fn extra_plan_steps(norm: &str, parcel_id_opt: Option<&str>) -> Vec<(String, Value, String)> {
    let mut steps = Vec::new();
    if contains_any(
        norm,
        &[
            "base de conhecimento", "pesquise", "pesquisar", "referencia", "literatura", "manual tecnico",
            "boas praticas", "como controlar", "como manejar", "como prevenir", "o que e ", "por que",
            "recomendacao tecnica", "explique", "fontes", "caderno de campo", "historico de safra",
        ],
    ) {
        let mut args = json!({"query": norm.chars().take(300).collect::<String>(), "top_k": 4});
        if let Some(p) = parcel_id_opt.filter(|s| !s.trim().is_empty()) {
            args["parcel_id"] = json!(p);
        }
        steps.push((
            "buscar_conhecimento_agronomico".to_string(),
            args,
            "Consultando o RAG agronômico local (BM25 sobre base técnica, registros da fazenda e documentos) para fundamentar a resposta com citações.".to_string(),
        ));
    }
    if contains_any(
        norm,
        &["ollama", "modelo local", "ia local", "diagnostico da ia", "status da ia", "apple silicon", "coreml", "neural engine", "llm local", "onnx"],
    ) {
        steps.push((
            "diagnosticar_ia_local".to_string(),
            json!({"probe_ollama": true}),
            "Diagnosticando a pilha de IA local (Ollama, modelos baixados, ONNX/CoreML, acurácia ML e índice RAG).".to_string(),
        ));
    }
    steps
}

/// Recupera citacoes RAG relevantes para a pergunta (sempre executado pelo Copiloto, sem custo de passo ReAct).
pub fn rag_citations(db: &Database, question: &str, parcel_id: &str) -> Vec<rag::SearchHit> {
    let pid = if parcel_id.trim().is_empty() { None } else { Some(parcel_id) };
    let crop = pid.and_then(|p| db.get_parcel(p).ok().flatten()).map(|p| p.crop_type);
    rag::citations_for(db, question, pid, crop.as_deref(), 3)
}

/// Acrescenta a lista de fontes ao texto da resposta fundamentada.
pub fn append_citations(reply: String, hits: &[rag::SearchHit]) -> String {
    if hits.is_empty() {
        return reply;
    }
    let lines: Vec<String> = hits
        .iter()
        .map(|h| format!("{} — \"{}\"", h.citation, h.snippet))
        .collect();
    format!("{reply}\n\nFontes consultadas (RAG local BM25):\n{}", lines.join("\n"))
}

/// Bloco de contexto para o LLM com os trechos recuperados.
pub fn prompt_block(hits: &[rag::SearchHit]) -> String {
    if hits.is_empty() {
        return String::new();
    }
    let lines: Vec<String> = hits
        .iter()
        .map(|h| format!("[{}] {} ({}): {}", h.rank, h.title, h.source_label, h.snippet))
        .collect();
    format!(
        "\nTrechos recuperados da base de conhecimento e dos registros da fazenda (cite como [n] quando usar):\n{}",
        lines.join("\n")
    )
}

pub fn citations_json(hits: &[rag::SearchHit]) -> Vec<Value> {
    hits.iter()
        .map(|h| {
            json!({
                "rank": h.rank, "citation": h.citation, "title": h.title, "source_type": h.source_type,
                "source_label": h.source_label, "reference": h.reference, "score": h.score, "snippet": h.snippet
            })
        })
        .collect()
}