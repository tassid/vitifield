//! Sprint AI-9 (v6.9.0): RAG agronomico local em Rust puro.
//!
//! Indice invertido **BM25 (Okapi)** sobre:
//! - base de conhecimento embarcada (`rag_kb`, viticultura e fruticultura de clima temperado);
//! - registros vivos da fazenda: alertas, caderno de campo, fichas de talhao, relatorios de safra e
//!   varreduras de sensores;
//! - documentos adicionados pelo usuario (tabela `rag_documents`).
//!
//! Pipeline: normalizacao (minusculas, sem acentos) -> stopwords PT-BR -> stemmer leve de plurais ->
//! fragmentos de ate ~90 palavras com sobreposicao de uma frase -> BM25 com titulo em peso dobrado ->
//! um resultado por documento (diversidade) -> trecho com as frases que mais casam com a consulta.
//! O indice fica em cache por banco e e reconstruido quando os registros mudam ou apos 60 s.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::db::Database;
use crate::services::rag_kb::{KB, KB_VERSION};

pub const BM25_K1: f64 = 1.2;
pub const BM25_B: f64 = 0.75;
pub const TITLE_WEIGHT: usize = 2;
pub const CHUNK_MAX_WORDS: usize = 90;
pub const INDEX_TTL_SECS: u64 = 60;
pub const SOURCES: [&str; 3] = ["base", "fazenda", "documento"];

const STOPWORDS: &[&str] = &[
    "a", "ao", "aos", "as", "ate", "com", "como", "da", "das", "de", "do", "dos", "e", "ela", "elas", "ele",
    "eles", "em", "entre", "era", "essa", "esse", "esta", "este", "eu", "foi", "ha", "isso", "isto", "ja",
    "la", "lhe", "mais", "mas", "me", "mesmo", "meu", "minha", "muito", "na", "nas", "nem", "no", "nos",
    "nossa", "nosso", "num", "numa", "o", "os", "ou", "para", "pela", "pelas", "pelo", "pelos", "por",
    "qual", "quais", "quando", "que", "quem", "se", "sem", "ser", "seu", "seus", "sua", "suas", "so",
    "tambem", "te", "tem", "ter", "um", "uma", "umas", "uns", "voce", "sao", "sobre", "apos", "cada",
    "pode", "podem", "deve", "devem", "faz", "fazer", "esta", "estao", "tenho", "temos", "existe", "algum",
    "alguma", "onde", "porque", "entao", "agora", "hoje", "isso", "dia", "dias", "vez", "the", "of",
];

// ---------------------------------------------------------------------------
// Texto
// ---------------------------------------------------------------------------

fn fold_char(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
        'ç' | 'Ç' => 'c',
        'ñ' | 'Ñ' => 'n',
        _ => c.to_ascii_lowercase(),
    }
}

/// Stemmer leve para portugues: reduz plurais e algumas flexoes frequentes.
pub fn stem(tok: &str) -> String {
    let t = tok;
    let n = t.len();
    if n <= 3 || t.chars().all(|c| c.is_ascii_digit()) {
        return t.to_string();
    }
    let rules: [(&str, &str, usize); 9] = [
        ("coes", "cao", 6),
        ("soes", "sao", 6),
        ("oes", "ao", 5),
        ("aes", "ao", 5),
        ("ais", "al", 5),
        ("eis", "el", 5),
        ("ois", "ol", 5),
        ("ores", "or", 6),
        ("mente", "", 8),
    ];
    for (suf, rep, min_len) in rules {
        if n >= min_len && t.ends_with(suf) {
            return format!("{}{}", &t[..n - suf.len()], rep);
        }
    }
    if n >= 5 && t.ends_with("ns") {
        return format!("{}m", &t[..n - 2]);
    }
    if n >= 4 && t.ends_with('s') && !t.ends_with("ss") && !t.ends_with("us") && !t.ends_with("is") {
        return t[..n - 1].to_string();
    }
    t.to_string()
}

/// Normaliza, remove stopwords e aplica stemmer.
pub fn tokenize(text: &str) -> Vec<String> {
    let folded: String = text.chars().map(fold_char).collect();
    folded
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .filter(|w| w.len() >= 2 || w.chars().all(|c| c.is_ascii_digit()))
        .filter(|w| !STOPWORDS.contains(w))
        .map(stem)
        .collect()
}

fn split_sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = text.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        cur.push(*c);
        let end = matches!(c, '.' | '!' | '?' | ';')
            && chars.get(i + 1).map(|n| n.is_whitespace()).unwrap_or(true)
            // nao quebra numeros decimais nem abreviacoes curtas como "M.9"
            && !(i > 0 && chars[i - 1].is_ascii_digit() && chars.get(i + 1).map(|n| n.is_ascii_digit()).unwrap_or(false));
        if end {
            let s = cur.trim().to_string();
            if !s.is_empty() {
                out.push(s);
            }
            cur.clear();
        }
    }
    let s = cur.trim().to_string();
    if !s.is_empty() {
        out.push(s);
    }
    out
}

/// Fragmenta em blocos de ate `CHUNK_MAX_WORDS` palavras, repetindo a ultima frase no bloco seguinte.
pub fn chunk_text(text: &str) -> Vec<String> {
    let sentences = split_sentences(text);
    if sentences.is_empty() {
        return Vec::new();
    }
    let mut chunks = Vec::new();
    let mut cur: Vec<&String> = Vec::new();
    let mut words = 0usize;
    for s in &sentences {
        let w = s.split_whitespace().count();
        if words + w > CHUNK_MAX_WORDS && !cur.is_empty() {
            chunks.push(cur.iter().map(|x| x.as_str()).collect::<Vec<_>>().join(" "));
            let last = *cur.last().unwrap_or(&s);
            let carry = last.split_whitespace().count();
            cur = if carry < CHUNK_MAX_WORDS / 2 { vec![last] } else { Vec::new() };
            words = if cur.is_empty() { 0 } else { carry };
        }
        cur.push(s);
        words += w;
    }
    if !cur.is_empty() {
        let joined = cur.iter().map(|x| x.as_str()).collect::<Vec<_>>().join(" ");
        if chunks.last().map(|l| l != &joined).unwrap_or(true) {
            chunks.push(joined);
        }
    }
    chunks
}

// ---------------------------------------------------------------------------
// Documentos e indice
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RagDoc {
    pub doc_id: String,
    pub title: String,
    pub body: String,
    /// "base" | "fazenda" | "documento"
    pub source_type: String,
    pub source_label: String,
    pub crop: String,
    pub parcel_id: Option<String>,
    pub tags: String,
    pub reference: String,
    pub date: Option<String>,
}

#[derive(Clone, Debug)]
struct Chunk {
    doc: usize,
    ordinal: usize,
    text: String,
    len: f64,
}

pub struct RagIndex {
    docs: Vec<RagDoc>,
    chunks: Vec<Chunk>,
    postings: HashMap<String, Vec<(usize, f64)>>,
    avgdl: f64,
    pub built_us: u64,
    pub fingerprint: String,
    pub built_at: Instant,
}

#[derive(Clone, Debug, Serialize)]
pub struct IndexStats {
    pub kb_version: String,
    pub documents: usize,
    pub chunks: usize,
    pub vocabulary: usize,
    pub avg_chunk_tokens: f64,
    pub by_source: HashMap<String, usize>,
    pub built_us: u64,
    pub fingerprint: String,
    pub bm25: serde_json::Value,
}

impl RagIndex {
    pub fn build(docs: Vec<RagDoc>, fingerprint: String) -> Self {
        let t0 = Instant::now();
        let mut chunks = Vec::new();
        let mut postings: HashMap<String, Vec<(usize, f64)>> = HashMap::new();
        for (di, d) in docs.iter().enumerate() {
            let title_toks = tokenize(&d.title);
            let tag_toks = tokenize(&d.tags);
            for (ord, text) in chunk_text(&d.body).into_iter().enumerate() {
                let mut tf: HashMap<String, f64> = HashMap::new();
                let body_toks = tokenize(&text);
                for t in &body_toks {
                    *tf.entry(t.clone()).or_default() += 1.0;
                }
                for t in &title_toks {
                    *tf.entry(t.clone()).or_default() += TITLE_WEIGHT as f64;
                }
                for t in &tag_toks {
                    *tf.entry(t.clone()).or_default() += 1.0;
                }
                let len = body_toks.len() as f64 + (title_toks.len() * TITLE_WEIGHT + tag_toks.len()) as f64;
                let ci = chunks.len();
                for (t, f) in tf {
                    postings.entry(t).or_default().push((ci, f));
                }
                chunks.push(Chunk { doc: di, ordinal: ord, text, len });
            }
        }
        let avgdl = if chunks.is_empty() {
            1.0
        } else {
            chunks.iter().map(|c| c.len).sum::<f64>() / chunks.len() as f64
        };
        Self {
            docs,
            chunks,
            postings,
            avgdl,
            built_us: t0.elapsed().as_micros() as u64,
            fingerprint,
            built_at: Instant::now(),
        }
    }

    pub fn stats(&self) -> IndexStats {
        let mut by_source: HashMap<String, usize> = HashMap::new();
        for d in &self.docs {
            *by_source.entry(d.source_type.clone()).or_default() += 1;
        }
        IndexStats {
            kb_version: KB_VERSION.into(),
            documents: self.docs.len(),
            chunks: self.chunks.len(),
            vocabulary: self.postings.len(),
            avg_chunk_tokens: (self.avgdl * 100.0).round() / 100.0,
            by_source,
            built_us: self.built_us,
            fingerprint: self.fingerprint.clone(),
            bm25: serde_json::json!({"k1": BM25_K1, "b": BM25_B, "title_weight": TITLE_WEIGHT, "chunk_max_words": CHUNK_MAX_WORDS}),
        }
    }

    fn idf(&self, term: &str) -> f64 {
        let n = self.chunks.len() as f64;
        let df = self.postings.get(term).map(|p| p.len()).unwrap_or(0) as f64;
        (1.0 + (n - df + 0.5) / (df + 0.5)).ln()
    }

    pub fn search(&self, q: &SearchQuery) -> Vec<SearchHit> {
        let mut qtoks = tokenize(&q.query);
        qtoks.sort();
        qtoks.dedup();
        let mut scores: HashMap<usize, f64> = HashMap::new();
        for t in &qtoks {
            let Some(plist) = self.postings.get(t) else { continue };
            let idf = self.idf(t);
            for (ci, tf) in plist {
                let c = &self.chunks[*ci];
                let denom = tf + BM25_K1 * (1.0 - BM25_B + BM25_B * c.len / self.avgdl);
                *scores.entry(*ci).or_default() += idf * tf * (BM25_K1 + 1.0) / denom;
            }
        }
        let mut ranked: Vec<(usize, f64)> = scores
            .into_iter()
            .filter_map(|(ci, s)| {
                let d = &self.docs[self.chunks[ci].doc];
                if let Some(src) = &q.sources {
                    if !src.iter().any(|x| x == &d.source_type) {
                        return None;
                    }
                }
                if let Some(crop) = q.crop.as_deref() {
                    if d.crop != "geral" && d.crop != crop {
                        return None;
                    }
                }
                let mut s = s;
                if let Some(p) = q.parcel_id.as_deref() {
                    if d.parcel_id.as_deref() == Some(p) {
                        s *= 1.25;
                    }
                }
                Some((ci, s))
            })
            .collect();
        ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal).then(a.0.cmp(&b.0)));

        let qset: HashSet<&str> = qtoks.iter().map(|s| s.as_str()).collect();
        let mut seen_docs = HashSet::new();
        let mut out = Vec::new();
        for (ci, score) in ranked {
            let c = &self.chunks[ci];
            if !seen_docs.insert(c.doc) {
                continue;
            }
            let d = &self.docs[c.doc];
            let (snippet, matched) = best_snippet(&c.text, &qset);
            out.push(SearchHit {
                rank: out.len() + 1,
                doc_id: d.doc_id.clone(),
                chunk: c.ordinal,
                title: d.title.clone(),
                source_type: d.source_type.clone(),
                source_label: d.source_label.clone(),
                crop: d.crop.clone(),
                parcel_id: d.parcel_id.clone(),
                reference: d.reference.clone(),
                date: d.date.clone(),
                score: (score * 10_000.0).round() / 10_000.0,
                snippet,
                matched_terms: matched,
                citation: String::new(),
            });
            if out.len() >= q.top_k {
                break;
            }
        }
        for h in &mut out {
            h.citation = format!("[{}] {} — {}", h.rank, h.title, h.source_label);
        }
        out
    }
}

/// Seleciona as frases do fragmento com mais termos da consulta (ate ~320 caracteres).
fn best_snippet(text: &str, q: &HashSet<&str>) -> (String, Vec<String>) {
    let sents = split_sentences(text);
    let mut matched_all: Vec<String> = Vec::new();
    let mut best = (0usize, 0usize);
    for (i, s) in sents.iter().enumerate() {
        let toks = tokenize(s);
        let hits = toks.iter().filter(|t| q.contains(t.as_str())).collect::<HashSet<_>>().len();
        for t in toks.iter().filter(|t| q.contains(t.as_str())) {
            if !matched_all.contains(t) {
                matched_all.push(t.clone());
            }
        }
        if hits > best.1 {
            best = (i, hits);
        }
    }
    let mut snippet = sents.get(best.0).cloned().unwrap_or_default();
    if snippet.chars().count() < 160 {
        if let Some(next) = sents.get(best.0 + 1) {
            snippet = format!("{snippet} {next}");
        }
    }
    if snippet.chars().count() > 320 {
        snippet = snippet.chars().take(317).collect::<String>() + "...";
    }
    (snippet, matched_all)
}

#[derive(Clone, Debug, Deserialize, Default)]
pub struct SearchQuery {
    pub query: String,
    #[serde(default = "default_top_k")]
    pub top_k: usize,
    pub sources: Option<Vec<String>>,
    pub crop: Option<String>,
    pub parcel_id: Option<String>,
}

fn default_top_k() -> usize {
    5
}

impl SearchQuery {
    pub fn validate(&self) -> Result<(), String> {
        let q = self.query.trim();
        if q.chars().count() < 2 || q.chars().count() > 500 {
            return Err("query deve ter entre 2 e 500 caracteres.".into());
        }
        if tokenize(q).is_empty() {
            return Err("query sem termos pesquisaveis (apenas palavras vazias).".into());
        }
        if self.top_k == 0 || self.top_k > 20 {
            return Err("top_k deve estar entre 1 e 20.".into());
        }
        if let Some(s) = &self.sources {
            if s.is_empty() || s.iter().any(|x| !SOURCES.contains(&x.as_str())) {
                return Err("sources aceita apenas base, fazenda e documento.".into());
            }
        }
        if let Some(c) = self.crop.as_deref() {
            if c != "uva" && c != "maca" {
                return Err("crop deve ser uva ou maca.".into());
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SearchHit {
    pub rank: usize,
    pub doc_id: String,
    pub chunk: usize,
    pub title: String,
    pub source_type: String,
    pub source_label: String,
    pub crop: String,
    pub parcel_id: Option<String>,
    pub reference: String,
    pub date: Option<String>,
    pub score: f64,
    pub snippet: String,
    pub matched_terms: Vec<String>,
    pub citation: String,
}

// ---------------------------------------------------------------------------
// Corpus: base embarcada + registros vivos + documentos do usuario
// ---------------------------------------------------------------------------

fn kb_docs() -> Vec<RagDoc> {
    KB.iter()
        .map(|d| RagDoc {
            doc_id: d.id.into(),
            title: d.title.into(),
            body: d.body.into(),
            source_type: "base".into(),
            source_label: "Base de conhecimento VitiField".into(),
            crop: d.crop.into(),
            parcel_id: None,
            tags: d.tags.into(),
            reference: format!("kb:{}", d.id),
            date: None,
        })
        .collect()
}

fn crop_label(c: &str) -> &'static str {
    match c {
        "uva" => "videira uva",
        "maca" => "macieira maçã",
        _ => "",
    }
}

/// Converte os registros vivos do banco em documentos pesquisaveis.
pub fn farm_docs(db: &Database) -> Vec<RagDoc> {
    let mut out = Vec::new();
    let parcels = db.list_parcels().unwrap_or_default();
    let crop_of: HashMap<String, String> = parcels.iter().map(|p| (p.id.clone(), p.crop_type.clone())).collect();
    let crop = |pid: &str| crop_of.get(pid).cloned().unwrap_or_else(|| "geral".into());
    for p in &parcels {
        out.push(RagDoc {
            doc_id: format!("talhao:{}", p.id),
            title: format!("Ficha do talhão {} ({}) · {}", p.code, p.id, p.name),
            body: format!(
                "Talhão {} ({}) de {} cultivar {} com {:.1} ha a {} m de altitude, conduzido em {}. Exigência de frio {} horas. NDVI atual {:.2}, NDRE {:.2}, severidade de doença {:.1}%, produtividade estimada {:.1} t/ha, estádio de maturação {} de {}. Ação recomendada: {}.",
                p.code, p.id, crop_label(&p.crop_type), p.cultivar, p.area_ha, p.altitude_m, p.training_system,
                p.chilling_hours_req, p.ndvi_current, p.ndre_current, p.disease_pct, p.estimated_yield_t_ha,
                p.maturity_stage, p.maturity_total_stages, p.recommended_action
            ),
            source_type: "fazenda".into(),
            source_label: format!("Ficha técnica do talhão {}", p.code),
            crop: p.crop_type.clone(),
            parcel_id: Some(p.id.clone()),
            tags: format!("talhao {} {} {}", p.id, p.code, p.cultivar),
            reference: format!("/api/v1/parcels/{}", p.id),
            date: None,
        });
    }
    for a in db.list_all_alerts_ordered().unwrap_or_default().iter().rev().take(300) {
        out.push(RagDoc {
            doc_id: format!("alerta:{}", a.id),
            title: a.title.clone(),
            body: format!(
                "Alerta de {} com severidade {} no talhão {} registrado em {}. {} Situação: {}.",
                a.category, a.severity, a.parcel_id, a.created_at.get(..10).unwrap_or(&a.created_at),
                a.message, if a.resolved { "resolvido" } else { "ativo" }
            ),
            source_type: "fazenda".into(),
            source_label: format!("Alerta #{} ({})", a.id, a.created_at.get(..10).unwrap_or("")),
            crop: crop(&a.parcel_id),
            parcel_id: Some(a.parcel_id.clone()),
            tags: format!("alerta {} {} {}", a.category, a.severity, a.parcel_id),
            reference: "/api/v1/alerts".into(),
            date: Some(a.created_at.clone()),
        });
    }
    for f in db.list_all_field_logs_ordered().unwrap_or_default().iter().rev().take(300) {
        out.push(RagDoc {
            doc_id: format!("caderno:{}", f.id),
            title: format!("Caderno de campo: {} no talhão {}", f.operation_type, f.parcel_id),
            body: format!(
                "Em {} foi registrada a operação {} no talhão {} com {}, dose {} {} e custo de R$ {:.2} por hectare. Período de carência de {} dias, colheita liberada após {}. Responsável: {}. Observações: {}",
                f.performed_at.get(..10).unwrap_or(&f.performed_at), f.operation_type, f.parcel_id, f.product_name,
                f.dose_per_ha, f.unit, f.cost_brl_ha, f.phi_days,
                f.harvest_safe_after.get(..10).unwrap_or(&f.harvest_safe_after), f.operator_email, f.notes
            ),
            source_type: "fazenda".into(),
            source_label: format!("Caderno de campo #{} ({})", f.id, f.performed_at.get(..10).unwrap_or("")),
            crop: crop(&f.parcel_id),
            parcel_id: Some(f.parcel_id.clone()),
            tags: format!("caderno manejo {} {} carencia", f.operation_type, f.parcel_id),
            reference: "/api/v1/field-logs".into(),
            date: Some(f.performed_at.clone()),
        });
    }
    for h in db.list_harvest_history(None, None, 500).unwrap_or_default() {
        out.push(RagDoc {
            doc_id: format!("safra:{}", h.id),
            title: format!("Relatório de safra {} do talhão {} ({})", h.season_year, h.parcel_id, h.cultivar),
            body: format!(
                "Safra {} do talhão {} de {} {}: produtividade colhida de {:.2} t/ha com NDVI médio {:.2}, NDRE {:.2}, {:.0} horas de frio, {:.0} graus-dia, {:.0} mm de chuva, severidade de doença {:.1}% e umidade do solo {:.1}%. {}",
                h.season_year, h.parcel_id, crop_label(&h.crop_type), h.cultivar, h.actual_yield_t_ha, h.ndvi_mean,
                h.ndre_mean, h.chilling_hours, h.gdd_accumulated, h.rainfall_mm, h.disease_severity_pct,
                h.soil_moisture_pct, h.notes
            ),
            source_type: "fazenda".into(),
            source_label: format!("Histórico de safra {} · {}", h.season_year, h.parcel_id),
            crop: h.crop_type.clone(),
            parcel_id: Some(h.parcel_id.clone()),
            tags: format!("safra produtividade colheita {} {}", h.parcel_id, h.season_year),
            reference: "/api/v1/ml/yield/history".into(),
            date: Some(h.created_at.clone()),
        });
    }
    for s in db.list_anomaly_scans(5).unwrap_or_default() {
        out.push(RagDoc {
            doc_id: format!("varredura:{}", s.id),
            title: format!("Relatório de varredura de sensores IoT #{}", s.id),
            body: format!(
                "Varredura de anomalias dos sensores em {} analisou {} leituras de {} estações e encontrou {} anomalias, {} críticas. Confiabilidade média {:.1} de 100; pior estação {} com {:.1} pontos.",
                s.created_at.get(..10).unwrap_or(&s.created_at), s.readings_analyzed, s.stations_count,
                s.anomalies_count, s.critical_count, s.mean_reliability, s.worst_station, s.worst_score
            ),
            source_type: "fazenda".into(),
            source_label: format!("Varredura de sensores #{}", s.id),
            crop: "geral".into(),
            parcel_id: None,
            tags: "sensor estacao iot anomalia confiabilidade".into(),
            reference: "/api/v1/ml/anomalies/scans".into(),
            date: Some(s.created_at.clone()),
        });
    }
    out
}

fn user_docs(db: &Database) -> Vec<RagDoc> {
    db.list_rag_documents(5000)
        .unwrap_or_default()
        .into_iter()
        .map(|d| RagDoc {
            doc_id: format!("doc:{}", d.id),
            title: d.title,
            body: d.body,
            source_type: "documento".into(),
            source_label: format!("Documento #{} · {}", d.id, d.source),
            crop: d.crop,
            parcel_id: None,
            tags: d.tags,
            reference: format!("/api/v1/rag/documents/{}", d.id),
            date: Some(d.created_at),
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Cache por banco
// ---------------------------------------------------------------------------

type IndexCache = Mutex<HashMap<usize, Arc<RagIndex>>>;

fn cache() -> &'static IndexCache {
    static C: OnceLock<IndexCache> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Devolve o indice do banco (reconstroi se os registros mudaram ou o TTL expirou) e se veio do cache.
pub fn index_for(db: &Database) -> (Arc<RagIndex>, bool) {
    let fp = db.rag_fingerprint().unwrap_or_else(|_| "erro".into());
    let key = db.instance_id();
    if let Ok(map) = cache().lock() {
        if let Some(ix) = map.get(&key) {
            if ix.fingerprint == fp && ix.built_at.elapsed().as_secs() < INDEX_TTL_SECS {
                return (ix.clone(), true);
            }
        }
    }
    let mut docs = kb_docs();
    docs.extend(farm_docs(db));
    docs.extend(user_docs(db));
    let ix = Arc::new(RagIndex::build(docs, fp));
    if let Ok(mut map) = cache().lock() {
        if map.len() > 32 {
            map.clear();
        }
        map.insert(key, ix.clone());
    }
    (ix, false)
}

/// Remove o indice em cache do banco (apos inserir/remover documentos).
pub fn invalidate(db: &Database) {
    if let Ok(mut map) = cache().lock() {
        map.remove(&db.instance_id());
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct SearchResponse {
    pub query: String,
    pub query_terms: Vec<String>,
    pub count: usize,
    pub results: Vec<SearchHit>,
    pub index: IndexStats,
    pub index_cached: bool,
    pub search_us: u64,
}

pub fn search(db: &Database, q: &SearchQuery) -> SearchResponse {
    let (ix, cached) = index_for(db);
    let t0 = Instant::now();
    let results = ix.search(q);
    let search_us = t0.elapsed().as_micros() as u64;
    let mut terms = tokenize(&q.query);
    terms.dedup();
    SearchResponse {
        query: q.query.trim().to_string(),
        query_terms: terms,
        count: results.len(),
        results,
        index: ix.stats(),
        index_cached: cached,
        search_us,
    }
}

/// Citacoes para o Copiloto: resultados relevantes (>= 35% do melhor e BM25 >= 2).
pub fn citations_for(db: &Database, question: &str, parcel_id: Option<&str>, crop: Option<&str>, max: usize) -> Vec<SearchHit> {
    let q = SearchQuery {
        query: question.chars().take(500).collect(),
        top_k: max.clamp(1, 10),
        sources: None,
        crop: crop.map(ToString::to_string),
        parcel_id: parcel_id.map(ToString::to_string),
    };
    if q.validate().is_err() {
        return Vec::new();
    }
    let (ix, _) = index_for(db);
    let hits = ix.search(&q);
    let top = hits.first().map(|h| h.score).unwrap_or(0.0);
    if top < 2.0 {
        return Vec::new();
    }
    hits.into_iter().filter(|h| h.score >= top * 0.35).collect()
}

/// Documento persistido pelo usuario (tabela `rag_documents`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RagDocumentOut {
    pub id: i64,
    pub title: String,
    pub body: String,
    pub crop: String,
    pub tags: String,
    pub source: String,
    pub created_by: String,
    pub created_at: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RagDocumentIn {
    pub title: String,
    pub body: String,
    #[serde(default = "default_crop")]
    pub crop: String,
    #[serde(default)]
    pub tags: String,
    #[serde(default = "default_source")]
    pub source: String,
}

fn default_crop() -> String {
    "geral".into()
}

fn default_source() -> String {
    "manual".into()
}

impl RagDocumentIn {
    pub fn validate(&self) -> Result<(), String> {
        let t = self.title.trim().chars().count();
        if !(3..=200).contains(&t) {
            return Err("title deve ter entre 3 e 200 caracteres.".into());
        }
        let b = self.body.trim().chars().count();
        if !(40..=50_000).contains(&b) {
            return Err("body deve ter entre 40 e 50000 caracteres.".into());
        }
        if !["uva", "maca", "geral"].contains(&self.crop.as_str()) {
            return Err("crop deve ser uva, maca ou geral.".into());
        }
        if self.tags.chars().count() > 300 || self.source.trim().chars().count() > 120 {
            return Err("tags (max 300) ou source (max 120) muito longos.".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizer_and_stemmer() {
        assert_eq!(tokenize("Doenças das Folhas!"), vec!["doenca", "folha"]);
        assert_eq!(stem("infeccoes"), "infeccao");
        assert_eq!(stem("plantacoes"), "plantacao");
        assert_eq!(stem("nutricionais"), "nutricional");
        assert_eq!(stem("valores"), "valor");
        assert_eq!(stem("botrytis"), "botrytis");
        assert_eq!(stem("2024"), "2024");
        assert!(tokenize("o que é a de para").is_empty());
        assert_eq!(tokenize("Míldio"), tokenize("mildio"));
    }

    #[test]
    fn chunking_keeps_overlap_and_decimals() {
        let text = "Frase um tem 2,5 mm de chuva. ".repeat(40);
        let chunks = chunk_text(&text);
        assert!(chunks.len() >= 3);
        assert!(chunks.iter().all(|c| c.split_whitespace().count() <= CHUNK_MAX_WORDS + 10));
        let s = split_sentences("Use M.9 no pomar. Valor 0.5 por armadilha.");
        assert_eq!(s.len(), 2, "{s:?}");
    }

    #[test]
    fn bm25_ranks_relevant_kb_documents() {
        let ix = RagIndex::build(kb_docs(), "t".into());
        let st = ix.stats();
        assert_eq!(st.documents, KB.len());
        assert!(st.chunks >= KB.len());
        let q = |s: &str| SearchQuery { query: s.into(), top_k: 5, ..Default::default() };
        let r = ix.search(&q("tabela de Mills molhamento sarna macieira"));
        assert_eq!(r[0].doc_id, "kb-sarna-mills", "{r:#?}");
        let r = ix.search(&q("como evitar deriva na pulverização com vento"));
        assert_eq!(r[0].doc_id, "kb-deriva");
        let r = ix.search(&q("geada tardia na floração proteção por aspersão"));
        assert_eq!(r[0].doc_id, "kb-geada");
        let r = ix.search(&q("bitter pit cálcio"));
        assert_eq!(r[0].doc_id, "kb-calcio-bitter-pit");
        // um resultado por documento e citacao numerada
        let ids: HashSet<_> = r.iter().map(|h| h.doc_id.clone()).collect();
        assert_eq!(ids.len(), r.len());
        assert!(r[0].citation.starts_with("[1] "));
        assert!(!r[0].snippet.is_empty() && !r[0].matched_terms.is_empty());
        // filtro de cultura
        let r = ix.search(&SearchQuery { query: "doença fúngica chuva".into(), top_k: 20, crop: Some("maca".into()), ..Default::default() });
        assert!(r.iter().all(|h| h.crop != "uva"));
        // termo inexistente
        assert!(ix.search(&q("xilofone quântico")).is_empty());
    }

    #[test]
    fn query_validation() {
        let ok = SearchQuery { query: "mildio".into(), top_k: 5, ..Default::default() };
        assert!(ok.validate().is_ok());
        assert!(SearchQuery { query: " ".into(), top_k: 5, ..Default::default() }.validate().is_err());
        assert!(SearchQuery { query: "o que e".into(), top_k: 5, ..Default::default() }.validate().is_err());
        assert!(SearchQuery { query: "mildio".into(), top_k: 0, ..Default::default() }.validate().is_err());
        assert!(SearchQuery { query: "mildio".into(), top_k: 5, sources: Some(vec!["web".into()]), ..Default::default() }.validate().is_err());
        assert!(SearchQuery { query: "mildio".into(), top_k: 5, crop: Some("soja".into()), ..Default::default() }.validate().is_err());
        let d = RagDocumentIn { title: "ok".into(), body: "x".into(), crop: "geral".into(), tags: String::new(), source: "manual".into() };
        assert!(d.validate().is_err());
    }
}
