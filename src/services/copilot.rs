use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tokio::sync::mpsc;

use crate::config::AppConfig;
use crate::db::Database;
use crate::mcp;
use crate::models::{
    CopilotChatRequest, CopilotChatResponse, CopilotDecisionVerdict, CopilotEvidenceCard,
    CopilotEvidenceMetric, CopilotReactStep, CopilotReactTracePayload, CopilotToolTrace,
};

#[derive(Clone, Debug)]
pub struct PlannedReactTool {
    pub tool_name: String,
    pub arguments: Value,
    pub thought: String,
    pub phase: String, // "plan" | "chain_followup" | "verify"
}

#[derive(Clone, Debug)]
pub struct CopilotStreamEvent {
    pub event: &'static str,
    pub data: Value,
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn normalize_pt(input: &str) -> String {
    input
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

pub fn infer_parcel_id(norm: &str, fallback: Option<&str>) -> String {
    for (needle, pid) in [
        ("vf-01", "p1"),
        ("vf-02", "p2"),
        ("vf-03", "p3"),
        ("vf-04", "p4"),
        ("vf-05", "p5"),
        ("parcela 1", "p1"),
        ("parcela 2", "p2"),
        ("parcela 3", "p3"),
        ("parcela 4", "p4"),
        ("parcela 5", "p5"),
        ("talhao 1", "p1"),
        ("talhao 2", "p2"),
        ("talhao 3", "p3"),
        ("talhao 4", "p4"),
        ("talhao 5", "p5"),
        ("p1", "p1"),
        ("p2", "p2"),
        ("p3", "p3"),
        ("p4", "p4"),
        ("p5", "p5"),
        ("chardonnay", "p1"),
        ("cabernet", "p2"),
        ("syrah", "p3"),
        ("gala", "p4"),
        ("fuji", "p5"),
    ] {
        if norm.contains(needle) {
            return pid.to_string();
        }
    }
    fallback
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("p1")
        .to_string()
}

fn contains_any(haystack: &str, terms: &[&str]) -> bool {
    terms.iter().any(|t| haystack.contains(t))
}

fn push_unique_step(
    plan: &mut Vec<PlannedReactTool>,
    max_steps: usize,
    tool_name: &str,
    arguments: Value,
    thought: impl Into<String>,
    phase: &str,
) {
    if !plan.iter().any(|p| p.tool_name == tool_name) && plan.len() < max_steps {
        plan.push(PlannedReactTool {
            tool_name: tool_name.to_string(),
            arguments,
            thought: thought.into(),
            phase: phase.to_string(),
        });
    }
}

/// Constroi o plano inicial ReAct (raciocinio + ferramentas MCP + argumentos) a partir de uma pergunta simples ou composta.
pub fn build_initial_react_plan(
    message: &str,
    parcel_id_opt: Option<&str>,
    max_steps: usize,
    offline: bool,
) -> Vec<PlannedReactTool> {
    let norm = normalize_pt(message);
    let pid = infer_parcel_id(&norm, parcel_id_opt);
    let cap = max_steps.clamp(1, 6);
    let mut plan: Vec<PlannedReactTool> = Vec::new();

    let asks_spray = contains_any(
        &norm,
        &[
            "pulveriz",
            "deriva",
            "vento",
            "janela",
            "aplicar",
            "fungicida",
            "calda",
            "tanque",
        ],
    );
    let asks_mix_explicit = contains_any(&norm, &["calda", "tanque", "dosagem", "mistura", "wales"]);
    let asks_phi = contains_any(
        &norm,
        &["carencia", "phi", "caderno", "manejo", "colheita", "colher", "aplicacao"],
    );
    let asks_alerts = contains_any(
        &norm,
        &["alerta", "critico", "geada", "emergencia", "risco", "ocorrencia"],
    );
    let asks_chill = contains_any(
        &norm,
        &["frio", "dormencia", "inverno", "utah", "brotacao", "sazonal"],
    );
    let asks_weather = contains_any(
        &norm,
        &["clima", "tempo", "chuva", "previsao", "mildio", "sarna", "umidade"],
    );
    let asks_roi = contains_any(
        &norm,
        &["margem", "roi", "lucro", "receita", "payback", "economia", "financeiro", "custo"],
    );
    let asks_opt = contains_any(&norm, &["otimiz", "equipe", "cronograma", "agenda", "vitigeoss"]);
    let asks_sat = contains_any(&norm, &["satelite", "sentinel", "ndvi", "ndre", "imagem", "vigor"]);
    let asks_edge = contains_any(
        &norm,
        &["edge", "lora", "esp32", "sensor", "estacao", "bateria", "rssi", "mqtt"],
    );
    let asks_sec = contains_any(
        &norm,
        &["seguranca", "auditoria", "jwt", "chave", "backup", "saude", "hardening"],
    );
    let asks_horizon_48 = norm.contains("amanha") || norm.contains("48h");
    let spray_hours = if asks_horizon_48 { 48 } else { 72 };

    // Ordem estrategica de raciocinio: janelas/vento -> carencia/caderno -> alertas -> calda/clima -> demais dominios
    if asks_spray {
        let horizon_label = if asks_horizon_48 { "48h (incl. amanha)" } else { "72h" };
        push_unique_step(
            &mut plan,
            cap,
            "consultar_janelas_pulverizacao",
            json!({"parcel_id": pid, "hours": spray_hours, "offline": offline}),
            format!(
                "Avaliando janelas meteorologicas antideriva de {horizon_label} para a parcela {pid} (vento, UR, Delta-T e chuva)."
            ),
            "plan",
        );
    }

    if asks_phi {
        push_unique_step(
            &mut plan,
            cap,
            "listar_manejo_campo",
            json!({"parcel_id": pid, "limit": 10}),
            format!(
                "Consultando o caderno de campo da parcela {pid} para verificar periodo de carencia (PHI) ativo e aplicacoes recentes."
            ),
            "plan",
        );
    }

    if asks_alerts {
        push_unique_step(
            &mut plan,
            cap,
            "listar_alertas_ativos",
            json!({"only_active": true}),
            format!(
                "Checando alertas agronomicos ativos (geada, mildio, sarna e deficit hidrico) com foco na parcela {pid}."
            ),
            "plan",
        );
    }

    // Se pediu calda/tanque explicitamente, entra no plano inicial; caso contrario, pode ser encadeada via ReAct apos observar janelas
    if asks_mix_explicit {
        push_unique_step(
            &mut plan,
            cap,
            "planejar_calda_pulverizacao",
            json!({
                "parcel_id": pid,
                "tank_capacity_l": 400.0,
                "include_weather_windows": false,
                "offline": offline
            }),
            format!(
                "Calculando volume de calda VRA, numero de tanques e ordem fisico-quimica WALES para {pid}."
            ),
            "plan",
        );
    }

    if asks_chill {
        push_unique_step(
            &mut plan,
            cap,
            "rastrear_frio_sazonal",
            json!({"offline": offline}),
            "Verificando acumulo sazonal de Horas de Frio (<= 7,2 C), unidades Utah e Chill Portions por cultivar.",
            "plan",
        );
    }

    if asks_weather {
        push_unique_step(
            &mut plan,
            cap,
            "consultar_clima_ao_vivo",
            json!({"past_days": 5, "forecast_days": 5}),
            "Consultando indices agrometeorologicos ao vivo (risco de geada, mildio da videira e sarna da macieira).",
            "plan",
        );
    }

    if asks_roi {
        push_unique_step(
            &mut plan,
            cap,
            "simular_margem_safra",
            json!({"esp32_nodes_count": 2}),
            "Simulando receita bruta, economia de insumos VRA e payback do hardware ESP32.",
            "plan",
        );
    }

    if asks_opt {
        let prio = if norm.contains("ambient") || norm.contains("impacto") {
            "environment"
        } else if norm.contains("prazo") || norm.contains("rapido") {
            "time"
        } else {
            "balanced"
        };
        push_unique_step(
            &mut plan,
            cap,
            "otimizar_operacoes_vitigeoss",
            json!({"priority": prio}),
            format!("Executando otimizacao de cronograma VitiGEOSS com prioridade '{prio}'."),
            "plan",
        );
    }

    if asks_sat {
        push_unique_step(
            &mut plan,
            cap,
            "listar_parcelas",
            json!({}),
            "Consultando vigor vegetativo (NDVI/NDRE) e estado fitossanitario das parcelas cadastradas.",
            "plan",
        );
    }

    if asks_edge {
        push_unique_step(
            &mut plan,
            cap,
            "diagnosticar_nos_edge",
            json!({"stale_after_min": 60}),
            "Diagnosticando nos Hardware Edge LoRaWAN AU915 e gateways MQTT (RSSI, SNR e bateria 18650).",
            "plan",
        );
    }

    if asks_sec {
        push_unique_step(
            &mut plan,
            cap,
            "auditar_seguranca_sistema",
            json!({}),
            "Executando auditoria de seguranca (JWT, chaves IoT SHA-256, SQLite WAL e cadeia de auditoria).",
            "plan",
        );
    }

    if contains_any(
        &norm,
        &[
            "produtividade",
            "previsao de safra",
            "prever safra",
            "t/ha",
            "tonelada",
            "ridge",
            "boosting",
            "decision stump",
            "modelo ml",
            "machine learning",
            "intervalo de confianca",
            "importancia de variaveis",
            "r2",
            "rmse",
        ],
    ) {
        let mut p_args = json!({});
        if let Some(pid) = parcel_id_opt.filter(|s| !s.trim().is_empty()) {
            p_args["parcel_id"] = json!(pid);
        }
        push_unique_step(
            &mut plan,
            cap,
            "prever_produtividade_ml",
            p_args,
            "Executando motor ML de produtividade em Rust puro (Ridge L2 + Gradient Boosted Decision Stumps) para prever t/ha e intervalo de confianca 90%.",
            "plan",
        );
        if contains_any(
            &norm,
            &[
                "r2",
                "rmse",
                "mae",
                "5-fold",
                "validacao cruzada",
                "importancia",
                "treinar",
                "acuracia",
                "ridge",
                "boosting",
            ],
        ) {
            push_unique_step(
                &mut plan,
                cap,
                "treinar_modelo_produtividade_ml",
                json!({}),
                "Validando modelo Ridge + GBDS em 5-fold CV (R2, MAE, RMSE e importancia de variaveis).",
                "plan",
            );
        }
    }

    if contains_any(
        &norm,
        &[
            "probabilidade",
            "chance de",
            "risco 72h",
            "classificador",
            "logistica",
            "platt",
            "roc-auc",
            "roc auc",
            "f1-score",
            "brier",
            "deficit hidrico",
            "estresse hidrico",
            "doenca foliar",
            "doencas foliares",
            "mildio",
            "sarna",
        ],
    ) {
        let mut d_args = json!({});
        if let Some(pid) = parcel_id_opt.filter(|s| !s.trim().is_empty()) {
            d_args["parcel_id"] = json!(pid);
        }
        push_unique_step(
            &mut plan,
            cap,
            "prever_risco_doencas_ml",
            d_args,
            "Executando classificador probabilistico ML em Rust puro (Regressao Logistica L2 + Platt) para estimar risco 72h de mildio, sarna e deficit hidrico com explicabilidade aditiva.",
            "plan",
        );
        if contains_any(
            &norm,
            &[
                "roc",
                "auc",
                "f1",
                "precision",
                "recall",
                "brier",
                "platt",
                "calibracao",
                "treinar",
                "acuracia",
                "matriz de confusao",
            ],
        ) {
            push_unique_step(
                &mut plan,
                cap,
                "treinar_modelo_doencas_ml",
                json!({}),
                "Avaliando classificadores logisticos L2 + Platt em validacao cruzada estratificada (Precision, Recall, F1, ROC-AUC e Brier Score).",
                "plan",
            );
        }
    }

    if contains_any(
        &norm,
        &[
            "horsfall",
            "barratt",
            "visao",
            "cacho",
            "cachos",
            "severidade foliar",
            "historico de visao",
            "inspecao visual",
            "produtividade visual",
        ],
    ) {
        let mut v_args = json!({"limit": 40});
        if let Some(pid) = parcel_id_opt.filter(|s| !s.trim().is_empty()) {
            v_args["parcel_id"] = json!(pid);
        }
        push_unique_step(
            &mut plan,
            cap,
            "historico_comparativo_visao",
            v_args,
            "Consultando historico temporal de visao computacional (produtividade por cultivar e severidade na escala Horsfall-Barratt 1-12).",
            "plan",
        );
    }

    for (tool, args, thought) in ai_lab_plan_steps(&norm, parcel_id_opt) {
        push_unique_step(&mut plan, cap, &tool, args, thought, "plan");
    }

    if contains_any(
        &norm,
        &["parcela", "talhao", "talhoes", "uva", "maca", "cultivar", "resumo", "geral", "status"],
    ) || plan.is_empty()
    {
        push_unique_step(
            &mut plan,
            cap,
            "listar_parcelas",
            json!({}),
            "Levantando panorama geral das parcelas cadastradas, area cultivada, NDVI e sintomas foliares.",
            "plan",
        );
        push_unique_step(
            &mut plan,
            cap,
            "listar_alertas_ativos",
            json!({"only_active": true}),
            "Verificando alertas agronomicos ativos que exigem intervencao imediata.",
            "plan",
        );
    }

    plan
}

/// Retrocompatibilidade com v6.1: retorna apenas `(tool_name, args)` do plano inicial.
pub fn plan_mcp_tools(message: &str, parcel_id_opt: Option<&str>) -> Vec<(String, Value)> {
    build_initial_react_plan(message, parcel_id_opt, 4, false)
        .into_iter()
        .map(|s| (s.tool_name, s.arguments))
        .collect()
}

/// Deriva passos encadeados ReAct (follow-up) a partir das observacoes ja coletadas.
pub fn derive_react_followups(
    message: &str,
    parcel_id: &str,
    offline: bool,
    executed_names: &[String],
    last_tool: &str,
    last_result: &Result<Value, String>,
) -> Vec<PlannedReactTool> {
    let Ok(val) = last_result else {
        return Vec::new();
    };
    let norm = normalize_pt(message);
    let already = |name: &str| executed_names.iter().any(|n| n == name);
    let mut followups = Vec::new();

    match last_tool {
        "consultar_janelas_pulverizacao" => {
            let green = val["summary"]["green_hours"].as_u64().unwrap_or(0);
            let yellow = val["summary"]["yellow_hours"].as_u64().unwrap_or(0);
            let asks_spray = contains_any(&norm, &["pulveriz", "aplicar", "fungicida", "deriva", "vento"]);
            if asks_spray && (green > 0 || yellow > 0) && !already("planejar_calda_pulverizacao") {
                followups.push(PlannedReactTool {
                    tool_name: "planejar_calda_pulverizacao".into(),
                    arguments: json!({
                        "parcel_id": parcel_id,
                        "tank_capacity_l": 400.0,
                        "include_weather_windows": false,
                        "offline": offline
                    }),
                    thought: format!(
                        "Foram identificadas {green}h verdes e {yellow}h amarelas para {parcel_id}; encadeando plano de calda VRA, tanques e ordem WALES para deixar a ordem de servico pronta."
                    ),
                    phase: "chain_followup".into(),
                });
            }
            // Se o usuario perguntou sobre pulverizacao mas nao mencionou carencia/alertas explicitamente, ainda assim verifica PHI por seguranca operacional
            if asks_spray && !already("listar_manejo_campo") {
                followups.push(PlannedReactTool {
                    tool_name: "listar_manejo_campo".into(),
                    arguments: json!({"parcel_id": parcel_id, "limit": 8}),
                    thought: format!(
                        "Checagem encadeada de seguranca operacional: verificando o caderno de campo de {parcel_id} para confirmar ausencia de conflito de carencia (PHI) ou aplicacao duplicada."
                    ),
                    phase: "chain_followup".into(),
                });
            }
        }
        "listar_alertas_ativos" => {
            if let Some(arr) = val.as_array() {
                let has_disease_alert = arr.iter().any(|a| {
                    let cat = a["category"].as_str().unwrap_or("").to_lowercase();
                    let matches_parcel = a["parcel_id"]
                        .as_str()
                        .map(|p| p.eq_ignore_ascii_case(parcel_id))
                        .unwrap_or(false);
                    (cat.contains("mildio") || cat.contains("sarna")) && (matches_parcel || !norm.contains("p1"))
                });
                let has_frost_alert = arr.iter().any(|a| {
                    a["category"].as_str().unwrap_or("").to_lowercase().contains("geada")
                });

                if has_disease_alert
                    && !already("consultar_janelas_pulverizacao")
                    && contains_any(&norm, &["acao", "fazer", "intervir", "recomend", "trat", "alerta"])
                {
                    followups.push(PlannedReactTool {
                        tool_name: "consultar_janelas_pulverizacao".into(),
                        arguments: json!({"parcel_id": parcel_id, "hours": 48, "offline": offline}),
                        thought: format!(
                            "Alerta fitossanitario ativo detectado; encadeando verificacao de janelas antideriva 48h para indicar o horario seguro de controle em {parcel_id}."
                        ),
                        phase: "chain_followup".into(),
                    });
                } else if has_frost_alert && !already("rastrear_frio_sazonal") {
                    followups.push(PlannedReactTool {
                        tool_name: "rastrear_frio_sazonal".into(),
                        arguments: json!({"offline": offline}),
                        thought: "Alerta de geada ativo; encadeando historico sazonal de horas de frio para contextualizar dormencia e risco de brotacao.".into(),
                        phase: "chain_followup".into(),
                    });
                }
            }
        }
        "listar_manejo_campo" => {
            let asks_harvest = contains_any(&norm, &["colher", "colheita"]);
            if asks_harvest && !already("listar_parcelas") {
                followups.push(PlannedReactTool {
                    tool_name: "listar_parcelas".into(),
                    arguments: json!({}),
                    thought: format!(
                        "Pergunta de colheita em {parcel_id}; encadeando consulta de parcelas para cruzar estagio de maturacao e produtividade estimada com a carencia PHI."
                    ),
                    phase: "chain_followup".into(),
                });
            }
        }
        _ => {}
    }

    followups
}

fn summarize_tool_output(tool_name: &str, val: &Value) -> String {
    match tool_name {
        "listar_parcelas" => {
            let count = val.as_array().map(|a| a.len()).unwrap_or(0);
            let total_ha: f64 = val
                .as_array()
                .map(|a| a.iter().filter_map(|p| p["area_ha"].as_f64()).sum())
                .unwrap_or(0.0);
            format!("{count} parcelas cadastradas ({total_ha:.1} ha totais)")
        }
        "listar_alertas_ativos" => {
            let count = val.as_array().map(|a| a.len()).unwrap_or(0);
            format!("{count} alerta(s) agronomico(s) ativo(s)")
        }
        "consultar_clima_ao_vivo" => {
            let ch = val["indices"]["chilling_hours_le_7_2"].as_u64().unwrap_or(0);
            let frost = val["indices"]["frost_risk"]["level"].as_str().unwrap_or("N/D");
            let mildew = val["indices"]["disease_models"]["grape_downy_mildew"]["level"]
                .as_str()
                .unwrap_or("N/D");
            format!("Clima ao vivo: {ch} HF (<=7,2 C), Geada {frost}, Mildio {mildew}")
        }
        "rastrear_frio_sazonal" => {
            let hf = val["summary"]["hf_le_7_2"]
                .as_u64()
                .map(|v| v as f64)
                .or_else(|| val["accumulated"]["chilling_hours_le_7_2"].as_f64())
                .unwrap_or(0.0);
            let utah = val["summary"]["utah_modified_cu"].as_f64().unwrap_or(0.0);
            let src = val["data_origin"].as_str().unwrap_or("sazonal");
            format!("Frio sazonal ({src}): {hf:.0} HF (<=7,2 C) · {utah:.0} UC Utah")
        }
        "consultar_janelas_pulverizacao" => {
            let green = val["summary"]["green_hours"].as_u64().unwrap_or(0);
            let yellow = val["summary"]["yellow_hours"].as_u64().unwrap_or(0);
            let red = val["summary"]["red_hours"].as_u64().unwrap_or(0);
            format!("Janelas: {green}h verdes, {yellow}h amarelas, {red}h vermelhas")
        }
        "planejar_calda_pulverizacao" => {
            let vol = val["gross_mix_volume_l"].as_f64().unwrap_or(0.0);
            let tanks = val["total_tanks_count"].as_u64().unwrap_or(0);
            let cost = val["total_cost_brl"].as_f64().unwrap_or(0.0);
            format!("Calda: {vol:.0} L em {tanks} tanque(s), custo estimado R$ {cost:.2}")
        }
        "listar_manejo_campo" => {
            let arr = val.as_array();
            let count = arr.map(|a| a.len()).unwrap_or(0);
            let phi_active = arr
                .map(|a| a.iter().filter(|x| x["phi_active"].as_bool() == Some(true)).count())
                .unwrap_or(0);
            format!("{count} registro(s) no caderno ({phi_active} em carencia ativa)")
        }
        "simular_margem_safra" => {
            let rev = val["summary"]["total_gross_revenue_brl"].as_f64().unwrap_or(0.0);
            let save = val["summary"]["vra_input_savings_brl"].as_f64().unwrap_or(0.0);
            let payback = val["summary"]["estimated_payback_days"].as_f64().unwrap_or(0.0);
            format!("Receita R$ {rev:.0}, economia VRA R$ {save:.0}, payback {payback:.0} dias")
        }
        "otimizar_operacoes_vitigeoss" => {
            let days = val["summary"]["makespan_days"].as_f64().unwrap_or(0.0);
            let tasks = val["schedule"].as_array().map(|a| a.len()).unwrap_or(0);
            format!("Cronograma otimizado: {tasks} operacoes em {days:.1} dias")
        }
        "diagnosticar_nos_edge" => {
            let count = val["count"].as_u64().unwrap_or(0);
            format!("{count} no(s) Edge (LoRaWAN AU915 / MQTT) monitorado(s)")
        }
        "auditar_seguranca_sistema" => {
            let score = val["security_score_pct"]
                .as_u64()
                .or_else(|| val["score"].as_u64())
                .unwrap_or(0);
            let level = val["readiness_level"]
                .as_str()
                .or_else(|| val["grade"].as_str())
                .unwrap_or("N/D");
            format!("Auditoria de seguranca: {score}% ({level})")
        }
        "prever_produtividade_ml" => {
            if let Some(pred) = val.get("prediction") {
                let y = pred["predicted_yield_t_ha"].as_f64().unwrap_or(0.0);
                let lo = pred["ci90_low_t_ha"].as_f64().unwrap_or(0.0);
                let hi = pred["ci90_high_t_ha"].as_f64().unwrap_or(0.0);
                let cv_r2 = val["model_cv"]["r2"].as_f64().unwrap_or(0.0);
                format!(
                    "Previsao ML Ridge+GBDS: {y:.2} t/ha (IC 90%: {lo:.2}-{hi:.2} t/ha; CV R2={cv_r2:.4})"
                )
            } else {
                let n = val["count"].as_u64().unwrap_or(0);
                let tons = val["predicted_total_tons"].as_f64().unwrap_or(0.0);
                let cv_r2 = val["model_cv"]["r2"].as_f64().unwrap_or(0.0);
                format!("Previsao ML de {n} parcela(s): {tons:.1} t totais (CV R2={cv_r2:.4})")
            }
        }
        "treinar_modelo_produtividade_ml" => {
            let r2 = val["cv_metrics"]["r2"].as_f64().unwrap_or(0.0);
            let mae = val["cv_metrics"]["mae_t_ha"].as_f64().unwrap_or(0.0);
            let rmse = val["cv_metrics"]["rmse_t_ha"].as_f64().unwrap_or(0.0);
            let samples = val["sample_count"].as_u64().unwrap_or(0);
            format!(
                "Modelo Ridge+GBDS validado em 5-fold CV ({samples} registros): R2={r2:.4}, MAE={mae:.2} t/ha, RMSE={rmse:.2} t/ha"
            )
        }
        "prever_risco_doencas_ml" => {
            let auc = val["macro_metrics"]["roc_auc"].as_f64().unwrap_or(0.0);
            let f1 = val["macro_metrics"]["f1"].as_f64().unwrap_or(0.0);
            if let Some(pred) = val.get("prediction") {
                let top = pred["highest_risk_target"].as_str().unwrap_or("mildio");
                let prob = pred["highest_probability_pct"].as_f64().unwrap_or(0.0);
                let lvl = pred["overall_risk_level"].as_str().unwrap_or("baixo");
                format!(
                    "Risco ML 72h ({lvl}): maior probabilidade em {top} ({prob:.1}%; macro ROC-AUC={auc:.3}, F1={f1:.3})"
                )
            } else {
                let n = val["count"].as_u64().unwrap_or(0);
                format!("Classificador ML 72h avaliado em {n} parcela(s) (macro ROC-AUC={auc:.3}, F1={f1:.3})")
            }
        }
        "treinar_modelo_doencas_ml" => {
            let f1 = val["macro_f1"].as_f64().unwrap_or(0.0);
            let auc = val["macro_roc_auc"].as_f64().unwrap_or(0.0);
            let brier = val["macro_brier_calibrated"].as_f64().unwrap_or(0.0);
            let samples = val["sample_count"].as_u64().unwrap_or(0);
            format!(
                "Classificadores Logisticos L2+Platt validados em CV estratificada ({samples} obs.): Macro F1={f1:.4}, Macro ROC-AUC={auc:.4}, Brier={brier:.4}"
            )
        }
        _ => val["copilot_card"]["summary"]
            .as_str()
            .map(ToString::to_string)
            .unwrap_or_else(|| "Ferramenta executada com sucesso".to_string()),
    }
}

/// Extensao de roteamento ReAct para as ferramentas do Laboratorio de IA (Sprints AI-7+).
/// Recebe a pergunta ja normalizada (minusculas, sem acentos) e devolve passos adicionais.
pub fn ai_lab_plan_steps(norm: &str, parcel_id_opt: Option<&str>) -> Vec<(String, Value, String)> {
    let mut steps = Vec::new();
    let with_parcel = |mut v: Value| {
        if let Some(pid) = parcel_id_opt.filter(|s| !s.trim().is_empty()) {
            v["parcel_id"] = json!(pid);
        }
        v
    };
    let asks_whatif = contains_any(
        norm,
        &["e se", "what-if", "what if", "cenario", "simular", "simulacao", "onda de calor", "seca prolongada", "primavera chuvosa", "inverno ameno", "geada tardia", "graus a mais", "graus a menos"],
    );
    if asks_whatif {
        let preset = if contains_any(norm, &["onda de calor", "calor extremo"]) {
            Some("onda_calor")
        } else if contains_any(norm, &["seca", "estiagem", "la nina"]) {
            Some("seca_prolongada")
        } else if contains_any(norm, &["chuvosa", "el nino", "muita chuva"]) {
            Some("primavera_chuvosa")
        } else if contains_any(norm, &["inverno ameno", "pouco frio", "frio insuficiente"]) {
            Some("inverno_ameno")
        } else if contains_any(norm, &["geada tardia", "geada"]) {
            Some("geada_tardia")
        } else {
            None
        };
        let mut args = with_parcel(json!({"include_sensitivity": false}));
        if let Some(p) = preset {
            args["preset"] = json!(p);
        } else if let Some(dt) = extract_temperature_delta(norm) {
            args["temperature_delta_c"] = json!(dt);
        } else {
            args["preset"] = json!("onda_calor");
        }
        steps.push((
            "simular_cenario_what_if".to_string(),
            args,
            "Simulando cenário what-if com os modelos ML (produtividade Ridge+GBDS e risco 72h L2+Platt), recalculando GDD e VPD fisicamente.".to_string(),
        ));
    }
    if contains_any(norm, &["modelos ml", "modelos de ia", "catalogo", "quais modelos", "qualidade dos modelos", "nota dos modelos", "laboratorio de ml"]) {
        steps.push((
            "listar_modelos_ml".to_string(),
            json!({}),
            "Consultando o catálogo de modelos de IA com métricas de validação cruzada e nota de qualidade A-D.".to_string(),
        ));
    }
    if contains_any(
        norm,
        &["anomalia", "sensor congelado", "sensor travado", "deriva", "sensor com defeito", "sensor defeituoso", "confiabilidade", "leitura estranha", "leituras estranhas", "pico irreal", "estacao confiavel", "sensores confiaveis"],
    ) {
        steps.push((
            "detectar_anomalias_sensores".to_string(),
            with_parcel(json!({"limit": 15})),
            "Varrendo as séries IoT com Z-score robusto (MAD), detecção de pico, sensor congelado e deriva Theil-Sen para pontuar a confiabilidade das estações.".to_string(),
        ));
    }
    steps.extend(crate::services::copilot_ext::extra_plan_steps(norm, parcel_id_opt));
    steps
}

/// Extrai "2 graus a mais" / "+3 c" / "3 graus a menos" de uma pergunta normalizada.
fn extract_temperature_delta(norm: &str) -> Option<f64> {
    let tokens: Vec<&str> = norm.split_whitespace().collect();
    for (i, tok) in tokens.iter().enumerate() {
        let cleaned = tok.trim_start_matches('+').trim_end_matches(|c: char| !c.is_ascii_digit() && c != '.' && c != ',');
        let Ok(v) = cleaned.replace(',', ".").parse::<f64>() else { continue };
        let next = tokens.get(i + 1).copied().unwrap_or("");
        if !(next.starts_with("grau") || next == "c" || next == "°c" || tok.ends_with('c')) {
            continue;
        }
        let tail = tokens[i + 1..tokens.len().min(i + 5)].join(" ");
        let sign = if tail.contains("a menos") || tail.contains("mais frio") || tok.starts_with('-') { -1.0 } else { 1.0 };
        return Some((sign * v.abs()).clamp(-8.0, 8.0));
    }
    None
}

fn metric(label: impl Into<String>, value: impl Into<String>) -> CopilotEvidenceMetric {
    CopilotEvidenceMetric {
        label: label.into(),
        value: value.into(),
    }
}

fn short_iso_window(ts: &str) -> String {
    if ts.len() >= 16 {
        ts[..16].replace('T', " ")
    } else {
        ts.to_string()
    }
}

pub fn build_evidence_card(
    step: usize,
    tool_name: &str,
    parcel_id: &str,
    res: &Result<Value, String>,
    duration_ms: f64,
) -> CopilotEvidenceCard {
    let id = format!("step-{step}-{tool_name}");
    let Err(err_msg) = res else {
        let val = res.as_ref().expect("checked Ok");
        let summary = summarize_tool_output(tool_name, val);
        return match tool_name {
            "consultar_janelas_pulverizacao" => {
                let green = val["summary"]["green_hours"].as_u64().unwrap_or(0);
                let yellow = val["summary"]["yellow_hours"].as_u64().unwrap_or(0);
                let red = val["summary"]["red_hours"].as_u64().unwrap_or(0);
                let best = val["summary"]["next_green_window"]
                    .as_object()
                    .or_else(|| val["best_windows"].as_array().and_then(|a| a.first()).and_then(|v| v.as_object()));
                let next_win = best
                    .and_then(|b| b.get("start_time"))
                    .and_then(|s| s.as_str())
                    .map(short_iso_window)
                    .unwrap_or_else(|| "Nenhuma verde".into());
                let max_wind = best
                    .and_then(|b| b.get("max_wind_kmh"))
                    .and_then(|v| v.as_f64())
                    .map(|w| format!("{w:.1} km/h"))
                    .unwrap_or_else(|| "N/D".into());
                let nozzle = best
                    .and_then(|b| b.get("recommended_nozzle"))
                    .and_then(|s| s.as_str())
                    .unwrap_or("Inducao de ar");
                let status = if green >= 3 {
                    "ok"
                } else if green > 0 || yellow >= 2 {
                    "warning"
                } else {
                    "critical"
                };
                CopilotEvidenceCard {
                    id,
                    step,
                    tool_name: tool_name.into(),
                    category: "pulverizacao".into(),
                    title: format!("Janelas Antideriva ({parcel_id})"),
                    status: status.into(),
                    summary,
                    metrics: vec![
                        metric("Horas Verdes", format!("{green}h")),
                        metric("Amarelas / Vermelhas", format!("{yellow}h / {red}h")),
                        metric("Próx. Janela", next_win),
                        metric("Vento Máx. Bloco", max_wind),
                        metric("Bico", nozzle.to_string()),
                    ],
                    duration_ms,
                }
            }
            "planejar_calda_pulverizacao" => {
                let vol = val["gross_mix_volume_l"].as_f64().unwrap_or(0.0);
                let tanks = val["total_tanks_count"].as_u64().unwrap_or(0);
                let hrs = val["total_operation_hours"].as_f64().unwrap_or(0.0);
                let cost = val["total_cost_brl"].as_f64().unwrap_or(0.0);
                let saved_pct = val["vra_savings_pct"].as_f64().unwrap_or(0.0);
                CopilotEvidenceCard {
                    id,
                    step,
                    tool_name: tool_name.into(),
                    category: "calda".into(),
                    title: format!("Plano de Calda VRA ({parcel_id})"),
                    status: "ok".into(),
                    summary,
                    metrics: vec![
                        metric("Calda Bruta", format!("{vol:.1} L")),
                        metric("Tanques", format!("{tanks}")),
                        metric("Tempo Est.", format!("{hrs:.2} h")),
                        metric("Custo Est.", format!("R$ {cost:.2}")),
                        metric("Economia VRA", format!("{saved_pct:.1}%")),
                    ],
                    duration_ms,
                }
            }
            "listar_manejo_campo" => {
                let arr = val.as_array();
                let count = arr.map(|a| a.len()).unwrap_or(0);
                let phi_list: Vec<&Value> = arr
                    .map(|a| a.iter().filter(|x| x["phi_active"].as_bool() == Some(true)).collect())
                    .unwrap_or_default();
                let last_prod = arr
                    .and_then(|a| a.first())
                    .and_then(|x| x["product_name"].as_str())
                    .unwrap_or("Sem registros");
                let safe_after = phi_list
                    .first()
                    .and_then(|x| x["harvest_safe_after"].as_str())
                    .map(short_iso_window)
                    .unwrap_or_else(|| "Liberado".into());
                let status = if phi_list.is_empty() { "ok" } else { "warning" };
                CopilotEvidenceCard {
                    id,
                    step,
                    tool_name: tool_name.into(),
                    category: "carencia".into(),
                    title: format!("Caderno & Carência PHI ({parcel_id})"),
                    status: status.into(),
                    summary,
                    metrics: vec![
                        metric("Registros", format!("{count}")),
                        metric("PHI Ativa", format!("{}", phi_list.len())),
                        metric("Colheita Segura", safe_after),
                        metric("Último Produto", last_prod.to_string()),
                    ],
                    duration_ms,
                }
            }
            "listar_alertas_ativos" => {
                let arr = val.as_array();
                let total = arr.map(|a| a.len()).unwrap_or(0);
                let on_parcel = arr
                    .map(|a| {
                        a.iter()
                            .filter(|x| {
                                x["parcel_id"]
                                    .as_str()
                                    .map(|p| p.eq_ignore_ascii_case(parcel_id))
                                    .unwrap_or(false)
                            })
                            .count()
                    })
                    .unwrap_or(0);
                let has_critical = arr
                    .map(|a| {
                        a.iter().any(|x| {
                            matches!(
                                x["severity"].as_str().unwrap_or("").to_lowercase().as_str(),
                                "critico" | "crítico" | "critical"
                            )
                        })
                    })
                    .unwrap_or(false);
                let top_title = arr
                    .and_then(|a| {
                        a.iter()
                            .find(|x| {
                                x["parcel_id"]
                                    .as_str()
                                    .map(|p| p.eq_ignore_ascii_case(parcel_id))
                                    .unwrap_or(false)
                            })
                            .or_else(|| a.first())
                    })
                    .and_then(|x| x["title"].as_str())
                    .unwrap_or("Nenhum ativo");
                let status = if has_critical {
                    "critical"
                } else if total > 0 {
                    "warning"
                } else {
                    "ok"
                };
                CopilotEvidenceCard {
                    id,
                    step,
                    tool_name: tool_name.into(),
                    category: "alertas".into(),
                    title: "Alertas Agronômicos Ativos".into(),
                    status: status.into(),
                    summary,
                    metrics: vec![
                        metric("Total Ativos", format!("{total}")),
                        metric(format!("Na {parcel_id}"), format!("{on_parcel}")),
                        metric("Prioridade", top_title.to_string()),
                    ],
                    duration_ms,
                }
            }
            "rastrear_frio_sazonal" => {
                let hf = val["summary"]["hf_le_7_2"].as_u64().unwrap_or(0);
                let utah = val["summary"]["utah_modified_cu"].as_f64().unwrap_or(0.0);
                let cp = val["summary"]["chill_portions_dynamic"].as_f64().unwrap_or(0.0);
                let frost_h = val["summary"]["frost_hours_le_2c"].as_u64().unwrap_or(0);
                let origin = val["data_origin"].as_str().unwrap_or("sazonal");
                CopilotEvidenceCard {
                    id,
                    step,
                    tool_name: tool_name.into(),
                    category: "frio".into(),
                    title: "Rastreador Sazonal de Frio".into(),
                    status: if hf >= 250 { "ok" } else { "warning" }.into(),
                    summary,
                    metrics: vec![
                        metric("Horas ≤7,2°C", format!("{hf} HF")),
                        metric("Utah Modif.", format!("{utah:.0} UC")),
                        metric("Dinâmico", format!("{cp:.1} CP")),
                        metric("Horas ≤2°C", format!("{frost_h}h")),
                        metric("Origem", origin.to_string()),
                    ],
                    duration_ms,
                }
            }
            "consultar_clima_ao_vivo" => {
                let ch = val["indices"]["chilling_hours_le_7_2"].as_u64().unwrap_or(0);
                let frost = val["indices"]["frost_risk"]["level"].as_str().unwrap_or("N/D");
                let mildew = val["indices"]["disease_models"]["grape_downy_mildew"]["level"]
                    .as_str()
                    .unwrap_or("N/D");
                let scab = val["indices"]["disease_models"]["apple_scab_mills"]["level"]
                    .as_str()
                    .unwrap_or("N/D");
                let high = |s: &str| {
                    let l = s.to_lowercase();
                    l.contains("alto") || l.contains("crit") || l.contains("sever")
                };
                let status = if high(frost) || high(mildew) || high(scab) {
                    "warning"
                } else {
                    "ok"
                };
                CopilotEvidenceCard {
                    id,
                    step,
                    tool_name: tool_name.into(),
                    category: "clima".into(),
                    title: "Clima & Modelos Fitossanitários".into(),
                    status: status.into(),
                    summary,
                    metrics: vec![
                        metric("HF Recorte", format!("{ch}h")),
                        metric("Geada", frost.to_string()),
                        metric("Míldio", mildew.to_string()),
                        metric("Sarna", scab.to_string()),
                    ],
                    duration_ms,
                }
            }
            "simular_margem_safra" => {
                let rev = val["summary"]["total_gross_revenue_brl"].as_f64().unwrap_or(0.0);
                let save = val["summary"]["vra_input_savings_brl"].as_f64().unwrap_or(0.0);
                let payback = val["summary"]["estimated_payback_days"].as_f64().unwrap_or(0.0);
                CopilotEvidenceCard {
                    id,
                    step,
                    tool_name: tool_name.into(),
                    category: "economia".into(),
                    title: "Simulador Econômico & ROI".into(),
                    status: "ok".into(),
                    summary,
                    metrics: vec![
                        metric("Receita Bruta", format!("R$ {rev:.0}")),
                        metric("Economia VRA", format!("R$ {save:.0}")),
                        metric("Payback ESP32", format!("{payback:.0} dias")),
                    ],
                    duration_ms,
                }
            }
            "otimizar_operacoes_vitigeoss" => {
                let days = val["summary"]["makespan_days"].as_f64().unwrap_or(0.0);
                let tasks = val["schedule"].as_array().map(|a| a.len()).unwrap_or(0);
                let env_idx = val["summary"]["total_environmental_index"].as_f64().unwrap_or(0.0);
                CopilotEvidenceCard {
                    id,
                    step,
                    tool_name: tool_name.into(),
                    category: "otimizacao".into(),
                    title: "Otimizador VitiGEOSS".into(),
                    status: "ok".into(),
                    summary,
                    metrics: vec![
                        metric("Operações", format!("{tasks}")),
                        metric("Makespan", format!("{days:.1} dias")),
                        metric("Índice Amb.", format!("{env_idx:.2}")),
                    ],
                    duration_ms,
                }
            }
            "diagnosticar_nos_edge" => {
                let count = val["count"].as_u64().unwrap_or(0);
                let online = val["nodes"]
                    .as_array()
                    .map(|a| a.iter().filter(|n| n["is_stale"].as_bool() == Some(false)).count())
                    .unwrap_or(0);
                CopilotEvidenceCard {
                    id,
                    step,
                    tool_name: tool_name.into(),
                    category: "edge".into(),
                    title: "Telemetria Edge LoRaWAN/MQTT".into(),
                    status: if count > 0 { "ok" } else { "warning" }.into(),
                    summary,
                    metrics: vec![
                        metric("Nós Monitorados", format!("{count}")),
                        metric("Ativos Recentes", format!("{online}")),
                        metric("Plano RF", "AU915-SB2"),
                    ],
                    duration_ms,
                }
            }
            "auditar_seguranca_sistema" => {
                let score = val["security_score_pct"].as_u64().unwrap_or(0);
                let level = val["readiness_level"].as_str().unwrap_or("N/D");
                let chain_ok = val["audit_chain"]["valid"].as_bool().unwrap_or(false);
                let status = if score >= 80 && chain_ok {
                    "ok"
                } else if score >= 60 {
                    "warning"
                } else {
                    "critical"
                };
                CopilotEvidenceCard {
                    id,
                    step,
                    tool_name: tool_name.into(),
                    category: "seguranca".into(),
                    title: "Auditoria de Segurança & WAL".into(),
                    status: status.into(),
                    summary,
                    metrics: vec![
                        metric("Score", format!("{score}%")),
                        metric("Prontidão", level.to_string()),
                        metric("Cadeia SHA-256", if chain_ok { "Íntegra" } else { "Falha" }),
                    ],
                    duration_ms,
                }
            }
            "historico_comparativo_visao" => {
                let total = val["total_inspections"].as_u64().unwrap_or(0);
                let mean_y = val["comparative_summary"]["mean_yield_t_ha"]
                    .as_f64()
                    .unwrap_or(0.0);
                let mean_sev = val["comparative_summary"]["mean_canopy_severity_pct"]
                    .as_f64()
                    .unwrap_or(0.0);
                let max_hb = val["comparative_summary"]["highest_severity_hb_grade"]
                    .as_u64()
                    .unwrap_or(1);
                let top_sev_pid = val["comparative_summary"]["highest_severity_parcel_id"]
                    .as_str()
                    .unwrap_or("—");
                let status = if max_hb >= 6 {
                    "critical"
                } else if max_hb >= 4 {
                    "warning"
                } else {
                    "ok"
                };
                CopilotEvidenceCard {
                    id,
                    step,
                    tool_name: tool_name.into(),
                    category: "visao".into(),
                    title: "Visão Avançada & Horsfall-Barratt".into(),
                    status: status.into(),
                    summary,
                    metrics: vec![
                        metric("Inspeções", format!("{total}")),
                        metric("Média Prod.", format!("{mean_y:.2} t/ha")),
                        metric("Sev. Dossel", format!("{mean_sev:.1}%")),
                        metric("Maior HB", format!("Grau {max_hb} ({top_sev_pid})")),
                    ],
                    duration_ms,
                }
            }
            "prever_produtividade_ml" => {
                let r2 = val["model_cv"]["r2"].as_f64().unwrap_or(0.0);
                let rmse = val["model_cv"]["rmse_t_ha"].as_f64().unwrap_or(0.0);
                if let Some(pred) = val.get("prediction") {
                    let y = pred["predicted_yield_t_ha"].as_f64().unwrap_or(0.0);
                    let lo = pred["ci90_low_t_ha"].as_f64().unwrap_or(0.0);
                    let hi = pred["ci90_high_t_ha"].as_f64().unwrap_or(0.0);
                    let tons = pred["predicted_total_tons"].as_f64().unwrap_or(0.0);
                    let conf = pred["confidence_level"].as_str().unwrap_or("alta");
                    let status = if conf == "extrapolacao" { "warning" } else { "ok" };
                    CopilotEvidenceCard {
                        id,
                        step,
                        tool_name: tool_name.into(),
                        category: "ml".into(),
                        title: format!("Previsão ML Produtividade ({parcel_id})"),
                        status: status.into(),
                        summary,
                        metrics: vec![
                            metric("Previsto", format!("{y:.2} t/ha")),
                            metric("IC 90%", format!("{lo:.2}–{hi:.2} t/ha")),
                            metric("Safra Est.", format!("{tons:.1} t")),
                            metric("CV R² / RMSE", format!("{r2:.3} / {rmse:.2}")),
                        ],
                        duration_ms,
                    }
                } else {
                    let count = val["count"].as_u64().unwrap_or(0);
                    let tons = val["predicted_total_tons"].as_f64().unwrap_or(0.0);
                    CopilotEvidenceCard {
                        id,
                        step,
                        tool_name: tool_name.into(),
                        category: "ml".into(),
                        title: "Previsão ML Produtividade (Fazenda)".into(),
                        status: "ok".into(),
                        summary,
                        metrics: vec![
                            metric("Talhões", format!("{count}")),
                            metric("Safra Total", format!("{tons:.1} t")),
                            metric("CV R²", format!("{r2:.4}")),
                            metric("CV RMSE", format!("{rmse:.2} t/ha")),
                        ],
                        duration_ms,
                    }
                }
            }
            "treinar_modelo_produtividade_ml" => {
                let r2 = val["cv_metrics"]["r2"].as_f64().unwrap_or(0.0);
                let mae = val["cv_metrics"]["mae_t_ha"].as_f64().unwrap_or(0.0);
                let rmse = val["cv_metrics"]["rmse_t_ha"].as_f64().unwrap_or(0.0);
                let samples = val["sample_count"].as_u64().unwrap_or(0);
                let top_feat = val["feature_importance"]
                    .as_array()
                    .and_then(|a| a.first())
                    .and_then(|f| f["agronomic_label"].as_str())
                    .unwrap_or("—");
                CopilotEvidenceCard {
                    id,
                    step,
                    tool_name: tool_name.into(),
                    category: "ml".into(),
                    title: "Validação 5-Fold CV (Ridge + GBDS)".into(),
                    status: if r2 >= 0.85 { "ok" } else { "warning" }.into(),
                    summary,
                    metrics: vec![
                        metric("CV R²", format!("{r2:.4}")),
                        metric("MAE / RMSE", format!("{mae:.2} / {rmse:.2} t/ha")),
                        metric("Amostras", format!("{samples}")),
                        metric("Top Variável", top_feat.to_string()),
                    ],
                    duration_ms,
                }
            }
            "prever_risco_doencas_ml" => {
                let auc = val["macro_metrics"]["roc_auc"].as_f64().unwrap_or(0.0);
                let f1 = val["macro_metrics"]["f1"].as_f64().unwrap_or(0.0);
                if let Some(pred) = val.get("prediction") {
                    let top = pred["highest_risk_target"].as_str().unwrap_or("mildio");
                    let prob = pred["highest_probability_pct"].as_f64().unwrap_or(0.0);
                    let lvl = pred["overall_risk_level"].as_str().unwrap_or("baixo");
                    let status = if lvl == "critico" || lvl == "alto" {
                        "critical"
                    } else if lvl == "moderado" {
                        "warning"
                    } else {
                        "ok"
                    };
                    let mut ms = vec![
                        metric("Maior Risco", format!("{top} ({prob:.1}%)")),
                        metric("Nível 72h", lvl.to_uppercase()),
                        metric("Macro AUC", format!("{auc:.3}")),
                        metric("Macro F1", format!("{f1:.3}")),
                    ];
                    if let Some(targets) = pred["targets"].as_array() {
                        if let Some(t_m) = targets.iter().find(|t| t["target"].as_str() == Some("mildio")) {
                            ms[2] = metric("Míldio", format!("{:.1}%", t_m["probability_pct"].as_f64().unwrap_or(0.0)));
                        }
                        if let Some(t_d) = targets.iter().find(|t| t["target"].as_str() == Some("deficit_hidrico")) {
                            ms[3] = metric("Déficit", format!("{:.1}%", t_d["probability_pct"].as_f64().unwrap_or(0.0)));
                        }
                    }
                    CopilotEvidenceCard {
                        id,
                        step,
                        tool_name: tool_name.into(),
                        category: "ml".into(),
                        title: format!("Risco Probabilístico 72h ({parcel_id})"),
                        status: status.into(),
                        summary,
                        metrics: ms,
                        duration_ms,
                    }
                } else {
                    let count = val["count"].as_u64().unwrap_or(0);
                    CopilotEvidenceCard {
                        id,
                        step,
                        tool_name: tool_name.into(),
                        category: "ml".into(),
                        title: "Risco Probabilístico 72h (Fazenda)".into(),
                        status: "ok".into(),
                        summary,
                        metrics: vec![
                            metric("Talhões", format!("{count}")),
                            metric("Horizonte", "72h"),
                            metric("Macro AUC", format!("{auc:.4}")),
                            metric("Macro F1", format!("{f1:.4}")),
                        ],
                        duration_ms,
                    }
                }
            }
            "treinar_modelo_doencas_ml" => {
                let f1 = val["macro_f1"].as_f64().unwrap_or(0.0);
                let auc = val["macro_roc_auc"].as_f64().unwrap_or(0.0);
                let brier = val["macro_brier_calibrated"].as_f64().unwrap_or(0.0);
                let samples = val["sample_count"].as_u64().unwrap_or(0);
                CopilotEvidenceCard {
                    id,
                    step,
                    tool_name: tool_name.into(),
                    category: "ml".into(),
                    title: "Validação CV Classificadores L2 + Platt".into(),
                    status: if auc >= 0.85 { "ok" } else { "warning" }.into(),
                    summary,
                    metrics: vec![
                        metric("Macro ROC-AUC", format!("{auc:.4}")),
                        metric("Macro F1", format!("{f1:.4}")),
                        metric("Brier Calib.", format!("{brier:.4}")),
                        metric("Observações", format!("{samples}")),
                    ],
                    duration_ms,
                }
            }
            "listar_parcelas" => {
                let arr = val.as_array();
                let count = arr.map(|a| a.len()).unwrap_or(0);
                let total_ha: f64 = arr
                    .map(|a| a.iter().filter_map(|p| p["area_ha"].as_f64()).sum())
                    .unwrap_or(0.0);
                let top = arr.and_then(|a| {
                    a.iter().max_by(|x, y| {
                        x["disease_pct"]
                            .as_f64()
                            .unwrap_or(0.0)
                            .total_cmp(&y["disease_pct"].as_f64().unwrap_or(0.0))
                    })
                });
                let top_str = top
                    .map(|p| {
                        format!(
                            "{} ({:.1}%)",
                            p["code"].as_str().unwrap_or("?"),
                            p["disease_pct"].as_f64().unwrap_or(0.0)
                        )
                    })
                    .unwrap_or_else(|| "N/D".into());
                CopilotEvidenceCard {
                    id,
                    step,
                    tool_name: tool_name.into(),
                    category: "parcelas".into(),
                    title: "Panorama de Parcelas WebGIS".into(),
                    status: "ok".into(),
                    summary,
                    metrics: vec![
                        metric("Parcelas", format!("{count}")),
                        metric("Área Total", format!("{total_ha:.1} ha")),
                        metric("Maior Sintoma", top_str),
                    ],
                    duration_ms,
                }
            }
            _ if val.get("copilot_card").is_some() => {
                let c = &val["copilot_card"];
                CopilotEvidenceCard {
                    id,
                    step,
                    tool_name: tool_name.into(),
                    category: c["category"].as_str().unwrap_or("geral").into(),
                    title: c["title"].as_str().unwrap_or(tool_name).into(),
                    status: c["status"].as_str().unwrap_or("ok").into(),
                    summary,
                    metrics: c["metrics"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .map(|m| {
                                    metric(
                                        m["label"].as_str().unwrap_or(""),
                                        m["value"].as_str().unwrap_or(""),
                                    )
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                    duration_ms,
                }
            }
            _ => CopilotEvidenceCard {
                id,
                step,
                tool_name: tool_name.into(),
                category: "geral".into(),
                title: tool_name.to_string(),
                status: "ok".into(),
                summary,
                metrics: Vec::new(),
                duration_ms,
            },
        };
    };

    CopilotEvidenceCard {
        id,
        step,
        tool_name: tool_name.into(),
        category: "erro".into(),
        title: format!("Falha em {tool_name}"),
        status: "error".into(),
        summary: err_msg.clone(),
        metrics: vec![metric("Status", "Erro")],
        duration_ms,
    }
}

/// Sintetiza veredito estruturado (APROVADO / APROVADO_COM_RESSALVAS / BLOQUEADO / INFORMATIVO)
/// cruzando multiplas ferramentas MCP para perguntas compostas de decisao operacional.
pub fn synthesize_decision_verdict(
    message: &str,
    parcel_id: &str,
    executed: &[(String, Result<Value, String>)],
) -> Option<CopilotDecisionVerdict> {
    let norm = normalize_pt(message);
    let asks_spray_decision = contains_any(&norm, &["posso pulveriz", "pulveriz", "aplicar", "fungicida"]);
    let asks_harvest_decision = contains_any(&norm, &["posso colher", "colheita", "liberad"]);

    let find_ok = |tool: &str| -> Option<&Value> {
        executed
            .iter()
            .find(|(n, r)| n == tool && r.is_ok())
            .and_then(|(_, r)| r.as_ref().ok())
    };

    if asks_spray_decision {
        let win = find_ok("consultar_janelas_pulverizacao");
        let logs = find_ok("listar_manejo_campo");
        let alerts = find_ok("listar_alertas_ativos");
        let plan = find_ok("planejar_calda_pulverizacao");

        if win.is_none() && logs.is_none() && alerts.is_none() {
            return None;
        }

        let mut blockers: Vec<String> = Vec::new();
        let mut cautions: Vec<String> = Vec::new();
        let mut recommended_window: Option<String> = None;
        let mut signals = 0u8;

        if let Some(w) = win {
            signals += 1;
            let green = w["summary"]["green_hours"].as_u64().unwrap_or(0);
            let yellow = w["summary"]["yellow_hours"].as_u64().unwrap_or(0);
            let red = w["summary"]["red_hours"].as_u64().unwrap_or(0);
            let best_green = w["summary"]["next_green_window"]
                .as_object()
                .or_else(|| w["best_windows"].as_array().and_then(|a| a.first()).and_then(|v| v.as_object()));
            let best_yellow = w["summary"]["best_caution_window"]
                .as_object()
                .or_else(|| w["caution_windows"].as_array().and_then(|a| a.first()).and_then(|v| v.as_object()));

            if let Some(b) = best_green {
                let st = b.get("start_time").and_then(|v| v.as_str()).map(short_iso_window).unwrap_or_default();
                let en = b.get("end_time").and_then(|v| v.as_str()).map(short_iso_window).unwrap_or_default();
                let dur = b.get("duration_hours").and_then(|v| v.as_u64()).unwrap_or(0);
                let wind = b.get("max_wind_kmh").and_then(|v| v.as_f64()).unwrap_or(0.0);
                let nozzle = b.get("recommended_nozzle").and_then(|v| v.as_str()).unwrap_or("inducao de ar");
                recommended_window = Some(format!("{st} ate {en} ({dur}h verdes, vento max {wind:.1} km/h, bico {nozzle})"));
            } else if let Some(b) = best_yellow {
                let st = b.get("start_time").and_then(|v| v.as_str()).map(short_iso_window).unwrap_or_default();
                let dur = b.get("duration_hours").and_then(|v| v.as_u64()).unwrap_or(0);
                recommended_window = Some(format!("{st} ({dur}h amarelas — exige cautela e bico antideriva)"));
            }

            if green == 0 && yellow == 0 {
                blockers.push(format!(
                    "Sem janela climatica segura no horizonte ({red}h vermelhas por vento/chuva/Delta-T fora da faixa)."
                ));
            } else if green == 0 && yellow > 0 {
                cautions.push(format!(
                    "Nenhuma hora verde plena; apenas {yellow}h amarelas de cautela ({red}h vermelhas). Usar bico de inducao de ar e gota grossa."
                ));
            } else if red > green {
                cautions.push(format!(
                    "Ha {red}h improprias (vermelhas) no periodo — restringir a aplicacao estritamente ao bloco verde recomendado."
                ));
            }
        }

        if let Some(l) = logs.and_then(|v| v.as_array()) {
            signals += 1;
            let phi_entries: Vec<String> = l
                .iter()
                .filter(|x| x["phi_active"].as_bool() == Some(true))
                .map(|x| {
                    format!(
                        "{} (colheita liberada apos {})",
                        x["product_name"].as_str().unwrap_or("produto"),
                        x["harvest_safe_after"]
                            .as_str()
                            .map(short_iso_window)
                            .unwrap_or_else(|| "?".into())
                    )
                })
                .collect();
            if !phi_entries.is_empty() {
                cautions.push(format!(
                    "Carencia (PHI) ativa em {parcel_id}: {}. Nova aplicacao reiniciara o prazo de carencia e exige compatibilidade de principio ativo.",
                    phi_entries.join("; ")
                ));
            }
        }

        if let Some(al) = alerts.and_then(|v| v.as_array()) {
            signals += 1;
            let parcel_alerts: Vec<&Value> = al
                .iter()
                .filter(|a| {
                    a["parcel_id"]
                        .as_str()
                        .map(|p| p.eq_ignore_ascii_case(parcel_id))
                        .unwrap_or(false)
                })
                .collect();
            for a in parcel_alerts.iter().take(3) {
                let cat = a["category"].as_str().unwrap_or("geral").to_lowercase();
                let title = a["title"].as_str().unwrap_or("Alerta ativo");
                if cat.contains("geada") {
                    cautions.push(format!(
                        "Alerta de geada ativo em {parcel_id} ({title}) — evitar pulverizacao com folha molhada ou risco de congelamento."
                    ));
                } else {
                    cautions.push(format!(
                        "Alerta fitossanitario ativo em {parcel_id}: {title} (justifica prioridade na primeira janela verde)."
                    ));
                }
            }
        }

        if plan.is_some() {
            signals += 1;
        }

        let (verdict, headline) = if !blockers.is_empty() {
            (
                "BLOQUEADO".to_string(),
                format!("Pulverizacao em {parcel_id} bloqueada pelas condicoes atuais."),
            )
        } else if !cautions.is_empty() {
            (
                "APROVADO_COM_RESSALVAS".to_string(),
                format!("Pulverizacao em {parcel_id} viavel na janela verde, com ressalvas operacionais/PHI."),
            )
        } else {
            (
                "APROVADO".to_string(),
                format!("Pulverizacao em {parcel_id} liberada dentro das janelas verdes antideriva."),
            )
        };

        let confidence_pct = (60u8 + signals.saturating_mul(9)).min(96);
        return Some(CopilotDecisionVerdict {
            verdict,
            headline,
            parcel_id: parcel_id.to_string(),
            blockers,
            cautions,
            recommended_window,
            confidence_pct,
        });
    }

    if asks_harvest_decision {
        let logs = find_ok("listar_manejo_campo")?;
        let arr = logs.as_array()?;
        let phi_entries: Vec<String> = arr
            .iter()
            .filter(|x| x["phi_active"].as_bool() == Some(true))
            .map(|x| {
                format!(
                    "{} (liberado apos {})",
                    x["product_name"].as_str().unwrap_or("produto"),
                    x["harvest_safe_after"]
                        .as_str()
                        .map(short_iso_window)
                        .unwrap_or_else(|| "?".into())
                )
            })
            .collect();
        if !phi_entries.is_empty() {
            return Some(CopilotDecisionVerdict {
                verdict: "BLOQUEADO".into(),
                headline: format!("Colheita em {parcel_id} bloqueada por periodo de carencia (PHI) ativo."),
                parcel_id: parcel_id.to_string(),
                blockers: phi_entries,
                cautions: Vec::new(),
                recommended_window: None,
                confidence_pct: 95,
            });
        }
        return Some(CopilotDecisionVerdict {
            verdict: "APROVADO".into(),
            headline: format!("Parcela {parcel_id} sem carencia (PHI) ativa — liberada para colheita."),
            parcel_id: parcel_id.to_string(),
            blockers: Vec::new(),
            cautions: Vec::new(),
            recommended_window: None,
            confidence_pct: 92,
        });
    }

    None
}

fn synthesize_local_grounded_reply(
    parcel_id: &str,
    executed: &[(String, Result<Value, String>)],
    decision: Option<&CopilotDecisionVerdict>,
) -> String {
    let mut parts: Vec<String> = Vec::new();

    if let Some(dec) = decision {
        let mut lead = format!("Veredito ({}) — {}", dec.verdict, dec.headline);
        if let Some(ref win) = dec.recommended_window {
            lead.push_str(&format!(" Janela recomendada: {win}."));
        }
        if !dec.blockers.is_empty() {
            lead.push_str(&format!(" Impedimentos: {}.", dec.blockers.join(" ")));
        }
        if !dec.cautions.is_empty() {
            lead.push_str(&format!(" Ressalvas: {}.", dec.cautions.join(" ")));
        }
        parts.push(lead);
    }

    for (name, res) in executed {
        match res {
            Err(e) => parts.push(format!("Nao foi possivel consultar {name}: {e}")),
            Ok(val) => match name.as_str() {
                "listar_alertas_ativos" => {
                    if let Some(arr) = val.as_array() {
                        if arr.is_empty() {
                            parts.push("Nenhum alerta agronomico critico ou ativo no momento.".into());
                        } else {
                            let titles: Vec<String> = arr
                                .iter()
                                .take(4)
                                .map(|a| {
                                    format!(
                                        "[{} · {}] {}",
                                        a["severity"].as_str().unwrap_or("alto").to_uppercase(),
                                        a["parcel_id"].as_str().unwrap_or("?"),
                                        a["title"].as_str().unwrap_or("Alerta")
                                    )
                                })
                                .collect();
                            parts.push(format!(
                                "Ha {} alerta(s) ativo(s): {}.",
                                arr.len(),
                                titles.join("; ")
                            ));
                        }
                    }
                }
                "consultar_janelas_pulverizacao" => {
                    let green = val["summary"]["green_hours"].as_u64().unwrap_or(0);
                    let yellow = val["summary"]["yellow_hours"].as_u64().unwrap_or(0);
                    let red = val["summary"]["red_hours"].as_u64().unwrap_or(0);
                    let next_win = val["summary"]["next_green_window"]["start_time"]
                        .as_str()
                        .or_else(|| {
                            val["best_windows"]
                                .as_array()
                                .and_then(|a| a.first())
                                .and_then(|w| w["start_time"].as_str())
                        })
                        .map(short_iso_window)
                        .unwrap_or_else(|| "sem janela verde imediata".into());
                    parts.push(format!(
                        "Nas janelas antideriva da parcela {parcel_id} constam {green}h ideais (verdes), {yellow}h de cautela (amarelas) e {red}h improprias por vento/chuva/Delta-T (vermelhas), com proxima janela verde em {next_win}."
                    ));
                }
                "planejar_calda_pulverizacao" => {
                    let vol = val["gross_mix_volume_l"].as_f64().unwrap_or(0.0);
                    let tanks = val["total_tanks_count"].as_u64().unwrap_or(0);
                    let hrs = val["total_operation_hours"].as_f64().unwrap_or(0.0);
                    let cost = val["total_cost_brl"].as_f64().unwrap_or(0.0);
                    let saved_pct = val["vra_savings_pct"].as_f64().unwrap_or(0.0);
                    parts.push(format!(
                        "O plano de calda VRA encadeado para {parcel_id} estima {vol:.1} L em {tanks} tanque(s) ({hrs:.2}h de operacao, economia VRA de {saved_pct:.1}%, custo aproximado R$ {cost:.2})."
                    ));
                }
                "listar_manejo_campo" => {
                    if let Some(arr) = val.as_array() {
                        let active_phi: Vec<String> = arr
                            .iter()
                            .filter(|x| x["phi_active"].as_bool() == Some(true))
                            .map(|x| {
                                format!(
                                    "{} (liberado apos {})",
                                    x["product_name"].as_str().unwrap_or("produto"),
                                    x["harvest_safe_after"]
                                        .as_str()
                                        .map(short_iso_window)
                                        .unwrap_or_else(|| "?".into())
                                )
                            })
                            .collect();
                        if active_phi.is_empty() {
                            parts.push(format!(
                                "No caderno de campo da parcela {parcel_id} ({} registros), nao ha periodo de carencia (PHI) ativo — talhao liberado para colheita.",
                                arr.len()
                            ));
                        } else {
                            parts.push(format!(
                                "No caderno de campo de {parcel_id} ha carencia (PHI) ativa: {}.",
                                active_phi.join("; ")
                            ));
                        }
                    }
                }
                "rastrear_frio_sazonal" => {
                    let hf = val["summary"]["hf_le_7_2"].as_u64().unwrap_or(0);
                    let utah = val["summary"]["utah_modified_cu"].as_f64().unwrap_or(0.0);
                    let cp = val["summary"]["chill_portions_dynamic"].as_f64().unwrap_or(0.0);
                    parts.push(format!(
                        "O rastreador sazonal aponta {hf} Horas de Frio (<= 7,2 C), {utah:.0} unidades Utah modificadas e {cp:.1} Chill Portions acumuladas (referencias: Chardonnay 250 HF, Cabernet 350 HF, Gala 600 HF, Fuji 750 HF)."
                    ));
                }
                "consultar_clima_ao_vivo" => {
                    let ch = val["indices"]["chilling_hours_le_7_2"].as_u64().unwrap_or(0);
                    let frost = val["indices"]["frost_risk"]["level"].as_str().unwrap_or("N/D");
                    let mildew = val["indices"]["disease_models"]["grape_downy_mildew"]["level"]
                        .as_str()
                        .unwrap_or("N/D");
                    let scab = val["indices"]["disease_models"]["apple_scab_mills"]["level"]
                        .as_str()
                        .unwrap_or("N/D");
                    parts.push(format!(
                        "Clima recente/previsto (Open-Meteo): {ch} HF no recorte, risco de geada {frost}, mildio da videira {mildew} e sarna da macieira {scab}."
                    ));
                }
                "simular_margem_safra" => {
                    let rev = val["summary"]["total_gross_revenue_brl"].as_f64().unwrap_or(0.0);
                    let vra = val["summary"]["vra_input_savings_brl"].as_f64().unwrap_or(0.0);
                    let loss = val["summary"]["avoided_climate_disease_loss_brl"].as_f64().unwrap_or(0.0);
                    let payback = val["summary"]["estimated_payback_days"].as_f64().unwrap_or(0.0);
                    parts.push(format!(
                        "Na simulacao economica ilustrativa: receita bruta projetada de R$ {rev:.2}, economia VRA de R$ {vra:.2}, perda climatica/sanitaria evitada de R$ {loss:.2} e payback estimado de {payback:.0} dias para o hardware ESP32."
                    ));
                }
                "otimizar_operacoes_vitigeoss" => {
                    let days = val["summary"]["makespan_days"].as_f64().unwrap_or(0.0);
                    let env_idx = val["summary"]["total_environmental_index"].as_f64().unwrap_or(0.0);
                    parts.push(format!(
                        "O otimizador VitiGEOSS escalonou todas as operacoes em {days:.1} dias com indice ambiental {env_idx:.2}."
                    ));
                }
                "diagnosticar_nos_edge" => {
                    let count = val["count"].as_u64().unwrap_or(0);
                    parts.push(format!(
                        "Telemetria Edge: {count} no(s) LoRaWAN AU915 / MQTT cadastrados e monitorados quanto a RSSI, SNR e bateria."
                    ));
                }
                "auditar_seguranca_sistema" => {
                    let score = val["security_score_pct"].as_u64().unwrap_or(0);
                    let level = val["readiness_level"].as_str().unwrap_or("N/D");
                    let chain = if val["audit_chain"]["valid"].as_bool() == Some(true) {
                        "integra"
                    } else {
                        "com divergencia"
                    };
                    parts.push(format!(
                        "Auditoria interna de seguranca: pontuacao {score}% (nivel {level}, cadeia SHA-256 {chain})."
                    ));
                }
                "listar_parcelas" => {
                    if let Some(arr) = val.as_array() {
                        let total_ha: f64 = arr.iter().filter_map(|p| p["area_ha"].as_f64()).sum();
                        let crit = arr.iter().max_by(|a, b| {
                            a["disease_pct"]
                                .as_f64()
                                .unwrap_or(0.0)
                                .total_cmp(&b["disease_pct"].as_f64().unwrap_or(0.0))
                        });
                        let crit_note = crit
                            .map(|p| {
                                format!(
                                    "O talhao mais sensivel e {} (NDVI {:.2}, sintomas {:.1}%).",
                                    p["name"].as_str().unwrap_or("?"),
                                    p["ndvi_current"].as_f64().unwrap_or(0.0),
                                    p["disease_pct"].as_f64().unwrap_or(0.0)
                                )
                            })
                            .unwrap_or_default();
                        parts.push(format!(
                            "A propriedade monitora {} parcela(s) somando {:.1} ha. {}",
                            arr.len(),
                            total_ha,
                            crit_note
                        ));
                    }
                }
                _ => parts.push(summarize_tool_output(name, val)),
            },
        }
    }

    if parts.is_empty() {
        "Consulta concluida. Pergunte sobre alertas de geada, horas de frio, janelas de pulverizacao, caderno de campo, margem da safra ou sensores LoRaWAN/ESP32.".to_string()
    } else {
        parts.join(" ")
    }
}

/// Divide a resposta em blocos semanticos (2-4 palavras) para streaming progressivo SSE sem perda de caracteres UTF-8.
pub fn split_stream_chunks(text: &str) -> Vec<String> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut chunks = Vec::new();
    let mut current = String::new();
    let mut words_in_chunk = 0usize;

    for token in text.split_inclusive(char::is_whitespace) {
        current.push_str(token);
        words_in_chunk += 1;
        let ends_sentence = token.trim_end().ends_with(['.', ';', '!', '?']);
        if words_in_chunk >= 3 || ends_sentence {
            chunks.push(std::mem::take(&mut current));
            words_in_chunk = 0;
        }
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

/// Detecta Ollama local (Apple Silicon/Linux/Windows), provedor OpenAI-compativel, router local e modelo ONNX.
pub async fn detect_ai_providers(http: &reqwest::Client, cfg: &AppConfig) -> Value {
    let probe_client = reqwest::Client::builder()
        .timeout(Duration::from_millis(600))
        .build()
        .unwrap_or_else(|_| http.clone());

    let tags_url = format!("{}/api/tags", cfg.ollama_url.trim_end_matches('/'));
    let (ollama_reachable, installed_models) = match probe_client.get(&tags_url).send().await {
        Ok(resp) if resp.status().is_success() => {
            let body: Value = resp.json().await.unwrap_or_else(|_| json!({}));
            let models: Vec<String> = body["models"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|m| m["name"].as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            (true, models)
        }
        _ => (false, Vec::new()),
    };

    let onnx_status = crate::services::onnx_engine::probe_onnx_runtime_status(cfg);

    json!({
        "default_provider": cfg.llm_provider,
        "ollama": {
            "url": cfg.ollama_url,
            "reachable": ollama_reachable,
            "configured_model": cfg.ollama_model,
            "installed_models": installed_models
        },
        "openai_compatible": {
            "configured": cfg.openai_base_url.is_some() && cfg.openai_api_key.is_some(),
            "model": cfg.openai_model
        },
        "local_router": {
            "available": true,
            "mcp_tools_connected": crate::mcp::list_tools_schema()["tools"].as_array().map(|a| a.len()).unwrap_or(0),
            "mode": "react_multi_tool_orchestrator_v2",
            "streaming_sse": true
        },
        "onnx_vision": {
            "model_loaded": onnx_status.model_exists && onnx_status.model_onnx_header_valid,
            "model_exists": onnx_status.model_exists,
            "model_valid": onnx_status.model_onnx_header_valid,
            "model_path": onnx_status.model_path,
            "compiled_with_onnx_feature": onnx_status.compiled_with_onnx_feature,
            "compiled_with_coreml_feature": onnx_status.compiled_with_coreml_feature,
            "execution_provider_active": onnx_status.execution_provider_active,
            "session_ready": onnx_status.session_ready,
            "fallback_active": onnx_status.fallback_active
        }
    })
}

async fn try_ollama_chat(
    http: &reqwest::Client,
    cfg: &AppConfig,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
) -> Option<String> {
    let url = format!("{}/api/chat", cfg.ollama_url.trim_end_matches('/'));
    let body = json!({
        "model": model,
        "stream": false,
        "messages": [
            {"role": "system", "content": system_prompt},
            {"role": "user", "content": user_prompt}
        ]
    });
    let resp = http
        .post(&url)
        .timeout(Duration::from_secs(20))
        .json(&body)
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
    val["message"]["content"]
        .as_str()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Faz streaming real de tokens NDJSON do Ollama (`/api/chat` com `"stream": true`) para o canal SSE.
async fn try_ollama_stream(
    http: &reqwest::Client,
    cfg: &AppConfig,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    tx: &mpsc::Sender<CopilotStreamEvent>,
) -> Option<String> {
    let url = format!("{}/api/chat", cfg.ollama_url.trim_end_matches('/'));
    let body = json!({
        "model": model,
        "stream": true,
        "messages": [
            {"role": "system", "content": system_prompt},
            {"role": "user", "content": user_prompt}
        ]
    });
    let mut resp = http
        .post(&url)
        .timeout(Duration::from_secs(45))
        .json(&body)
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }

    let mut full = String::new();
    let mut line_buf = String::new();
    let mut token_idx = 0usize;

    while let Ok(Some(bytes)) = resp.chunk().await {
        let piece = String::from_utf8_lossy(&bytes);
        line_buf.push_str(&piece);
        while let Some(pos) = line_buf.find('\n') {
            let line = line_buf[..pos].trim().to_string();
            line_buf.drain(..=pos);
            if line.is_empty() {
                continue;
            }
            if let Ok(val) = serde_json::from_str::<Value>(&line) {
                if let Some(delta) = val["message"]["content"].as_str() {
                    if !delta.is_empty() {
                        full.push_str(delta);
                        let _ = tx
                            .send(CopilotStreamEvent {
                                event: "token",
                                data: json!({
                                    "delta": delta,
                                    "index": token_idx,
                                    "provider": "ollama",
                                    "model": model
                                }),
                            })
                            .await;
                        token_idx += 1;
                    }
                }
            }
        }
    }

    if !line_buf.trim().is_empty() {
        if let Ok(val) = serde_json::from_str::<Value>(line_buf.trim()) {
            if let Some(delta) = val["message"]["content"].as_str() {
                if !delta.is_empty() {
                    full.push_str(delta);
                    let _ = tx
                        .send(CopilotStreamEvent {
                            event: "token",
                            data: json!({
                                "delta": delta,
                                "index": token_idx,
                                "provider": "ollama",
                                "model": model
                            }),
                        })
                        .await;
                }
            }
        }
    }

    let trimmed = full.trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

async fn try_openai_compatible_chat(
    http: &reqwest::Client,
    cfg: &AppConfig,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
) -> Option<String> {
    let base = cfg.openai_base_url.as_deref()?;
    let key = cfg.openai_api_key.as_deref()?;
    let url = format!("{}/chat/completions", base.trim_end_matches('/'));
    let body = json!({
        "model": model,
        "temperature": 0.2,
        "messages": [
            {"role": "system", "content": system_prompt},
            {"role": "user", "content": user_prompt}
        ]
    });
    let resp = http
        .post(&url)
        .bearer_auth(key)
        .timeout(Duration::from_secs(20))
        .json(&body)
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
    val["choices"][0]["message"]["content"]
        .as_str()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

struct ReactExecutionOutcome {
    session_id: String,
    target_parcel: String,
    raw_results: Vec<(String, Result<Value, String>)>,
    traces: Vec<CopilotToolTrace>,
    react_steps: Vec<CopilotReactStep>,
    evidence_cards: Vec<CopilotEvidenceCard>,
    decision: Option<CopilotDecisionVerdict>,
    chained_followups: usize,
    grounded_fallback: String,
    system_prompt: String,
    llm_user_prompt: String,
    requested_provider: String,
    citations: Vec<Value>,
}

async fn execute_react_pipeline(
    db: &Database,
    http: &reqwest::Client,
    cfg: &AppConfig,
    req: &CopilotChatRequest,
    stream_tx: Option<&mpsc::Sender<CopilotStreamEvent>>,
) -> Result<ReactExecutionOutcome, String> {
    let msg = req.message.trim();
    if msg.is_empty() {
        return Err("Escreva uma pergunta agronomica para o Copiloto IA.".into());
    }
    let session_id = req
        .session_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("webgis-main")
        .to_string();

    let norm = normalize_pt(msg);
    let target_parcel = infer_parcel_id(&norm, req.parcel_id.as_deref());
    let max_steps = req.max_steps.unwrap_or(5).clamp(1, 6);
    let offline = req.offline.unwrap_or(false);
    let requested_provider = req
        .provider
        .as_deref()
        .unwrap_or(&cfg.llm_provider)
        .to_lowercase();

    let mut queue = build_initial_react_plan(msg, Some(&target_parcel), max_steps, offline);

    if let Some(tx) = stream_tx {
        let initial_names: Vec<String> = queue.iter().map(|q| q.tool_name.clone()).collect();
        let _ = tx
            .send(CopilotStreamEvent {
                event: "session_start",
                data: json!({
                    "session_id": session_id,
                    "parcel_id": target_parcel,
                    "requested_provider": requested_provider,
                    "max_steps": max_steps,
                    "offline": offline,
                    "planned_initial_tools": initial_names
                }),
            })
            .await;
    }

    let mut executed_names: Vec<String> = Vec::new();
    let mut raw_results: Vec<(String, Result<Value, String>)> = Vec::new();
    let mut traces: Vec<CopilotToolTrace> = Vec::new();
    let mut react_steps: Vec<CopilotReactStep> = Vec::new();
    let mut evidence_cards: Vec<CopilotEvidenceCard> = Vec::new();
    let mut chained_followups = 0usize;
    let mut cursor = 0usize;

    while cursor < queue.len() && react_steps.len() < max_steps {
        let planned = queue[cursor].clone();
        cursor += 1;

        if executed_names.iter().any(|n| n == &planned.tool_name) {
            continue;
        }
        let step_num = react_steps.len() + 1;

        if let Some(tx) = stream_tx {
            let _ = tx
                .send(CopilotStreamEvent {
                    event: "thought",
                    data: json!({
                        "step": step_num,
                        "phase": planned.phase,
                        "thought": planned.thought,
                        "tool_name": planned.tool_name,
                        "arguments": planned.arguments
                    }),
                })
                .await;
            let _ = tx
                .send(CopilotStreamEvent {
                    event: "tool_start",
                    data: json!({
                        "step": step_num,
                        "phase": planned.phase,
                        "tool_name": planned.tool_name,
                        "arguments": planned.arguments
                    }),
                })
                .await;
        }

        let step_t0 = Instant::now();
        let res = mcp::execute_tool(&planned.tool_name, &planned.arguments, db, http, cfg).await;
        let duration_ms = round2(step_t0.elapsed().as_secs_f64() * 1000.0);

        let (ok, observation) = match &res {
            Ok(val) => (true, summarize_tool_output(&planned.tool_name, val)),
            Err(err) => (false, err.clone()),
        };

        let evidence = build_evidence_card(step_num, &planned.tool_name, &target_parcel, &res, duration_ms);

        traces.push(CopilotToolTrace {
            name: planned.tool_name.clone(),
            ok,
            summary: observation.clone(),
            step: Some(step_num),
            phase: Some(planned.phase.clone()),
            thought: Some(planned.thought.clone()),
            duration_ms: Some(duration_ms),
        });

        let react_step = CopilotReactStep {
            step: step_num,
            phase: planned.phase.clone(),
            thought: planned.thought.clone(),
            tool_name: planned.tool_name.clone(),
            arguments: planned.arguments.clone(),
            ok,
            observation: observation.clone(),
            duration_ms,
            evidence: evidence.clone(),
        };

        if let Some(tx) = stream_tx {
            let _ = tx
                .send(CopilotStreamEvent {
                    event: "tool_result",
                    data: json!({
                        "step": step_num,
                        "phase": planned.phase,
                        "tool_name": planned.tool_name,
                        "ok": ok,
                        "summary": observation,
                        "observation": observation,
                        "duration_ms": duration_ms,
                        "evidence": evidence
                    }),
                })
                .await;
        }

        executed_names.push(planned.tool_name.clone());
        evidence_cards.push(evidence);
        react_steps.push(react_step);

        // Encadeamento dinamico ReAct com base na observacao recem-obtida
        let followups = derive_react_followups(
            msg,
            &target_parcel,
            offline,
            &executed_names,
            &planned.tool_name,
            &res,
        );
        for fu in followups {
            let already_queued = queue.iter().any(|q| q.tool_name == fu.tool_name);
            if !already_queued && (react_steps.len() + (queue.len() - cursor)) < max_steps {
                chained_followups += 1;
                if let Some(tx) = stream_tx {
                    let _ = tx
                        .send(CopilotStreamEvent {
                            event: "chain_planned",
                            data: json!({
                                "from_step": step_num,
                                "added_tool": fu.tool_name,
                                "reason": fu.thought
                            }),
                        })
                        .await;
                }
                queue.push(fu);
            }
        }

        raw_results.push((planned.tool_name, res));
    }

    let decision = synthesize_decision_verdict(msg, &target_parcel, &raw_results);
    if let (Some(tx), Some(dec)) = (stream_tx, decision.as_ref()) {
        let _ = tx
            .send(CopilotStreamEvent {
                event: "decision",
                data: serde_json::to_value(dec).unwrap_or_else(|_| json!({})),
            })
            .await;
    }

    let grounded_fallback =
        synthesize_local_grounded_reply(&target_parcel, &raw_results, decision.as_ref());
    // Sprint AI-9: citacoes RAG (BM25 local) injetadas automaticamente na resposta e no prompt do LLM
    let rag_hits = crate::services::copilot_ext::rag_citations(db, msg, &target_parcel);
    let grounded_fallback = crate::services::copilot_ext::append_citations(grounded_fallback, &rag_hits);
    if let (Some(tx), false) = (stream_tx, rag_hits.is_empty()) {
        let _ = tx
            .send(CopilotStreamEvent {
                event: "citations",
                data: json!({"citations": crate::services::copilot_ext::citations_json(&rag_hits)}),
            })
            .await;
    }

    let system_prompt = "Voce e o Copiloto Agronomico ReAct da plataforma VitiField Pro para viticultura e fruticultura de clima temperado. Responda em portugues claro, texto corrido sem tabelas, usando EXCLUSIVAMENTE os dados reais retornados pelas ferramentas MCP e os trechos recuperados da base de conhecimento abaixo, citando-os como [n]. Nunca invente numeros.".to_string();
    let context_block: Vec<String> = react_steps
        .iter()
        .map(|s| {
            format!(
                "- Passo {} [{}] {}: {} -> {}",
                s.step,
                s.phase,
                s.tool_name,
                s.thought,
                if s.ok {
                    s.observation.clone()
                } else {
                    format!("ERRO: {}", s.observation)
                }
            )
        })
        .collect();
    let verdict_line = decision
        .as_ref()
        .map(|d| format!("\nVeredito cruzado: {} — {}", d.verdict, d.headline))
        .unwrap_or_default();
    let llm_user_prompt = format!(
        "Pergunta do usuario: {msg}\nParcela em foco: {target_parcel}{verdict_line}\nTrilha ReAct de ferramentas MCP executadas:\n{}\nSintese base verificada: {grounded_fallback}{}",
        context_block.join("\n"),
        crate::services::copilot_ext::prompt_block(&rag_hits)
    );

    Ok(ReactExecutionOutcome {
        session_id,
        target_parcel,
        raw_results,
        traces,
        react_steps,
        evidence_cards,
        decision,
        chained_followups,
        grounded_fallback,
        system_prompt,
        llm_user_prompt,
        requested_provider,
        citations: crate::services::copilot_ext::citations_json(&rag_hits),
    })
}

fn persist_exchange(
    db: &Database,
    session_id: &str,
    user_msg: &str,
    resp: &CopilotChatResponse,
) {
    let tools_json = serde_json::to_string(&resp.tools_executed).unwrap_or_else(|_| "[]".into());
    let react_payload = CopilotReactTracePayload {
        react_steps: resp.react_steps.clone(),
        evidence_cards: resp.evidence_cards.clone(),
        decision: resp.decision.clone(),
        chained_followups: resp.chained_followups,
        citations: resp.citations.clone(),
    };
    let react_json = serde_json::to_string(&react_payload).unwrap_or_else(|_| "{}".into());

    let _ = db.insert_copilot_message(session_id, "user", user_msg, "user", "", "[]", "{}", 0.0);
    let _ = db.insert_copilot_message(
        session_id,
        "assistant",
        &resp.reply,
        &resp.provider_used,
        &resp.model_used,
        &tools_json,
        &react_json,
        resp.elapsed_ms,
    );
}

pub async fn run_copilot_chat(
    db: &Database,
    http: &reqwest::Client,
    cfg: &AppConfig,
    req: &CopilotChatRequest,
) -> Result<CopilotChatResponse, String> {
    let t0 = Instant::now();
    let outcome = execute_react_pipeline(db, http, cfg, req, None).await?;
    let _ = (&outcome.target_parcel, &outcome.raw_results);

    let mut provider_used = "local_grounded_router".to_string();
    let mut model_used = "vitifield-react-v2".to_string();
    let mut reply = outcome.grounded_fallback;

    if outcome.requested_provider == "ollama" || outcome.requested_provider == "auto" {
        let status = detect_ai_providers(http, cfg).await;
        if status["ollama"]["reachable"].as_bool() == Some(true) {
            let chosen_model = req
                .model
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .map(|s| s.to_string())
                .or_else(|| {
                    status["ollama"]["installed_models"]
                        .as_array()
                        .and_then(|arr| {
                            if arr.iter().any(|m| m.as_str() == Some(cfg.ollama_model.as_str())) {
                                Some(cfg.ollama_model.clone())
                            } else {
                                arr.first().and_then(|m| m.as_str()).map(|s| s.to_string())
                            }
                        })
                });
            if let Some(m) = chosen_model {
                if let Some(llm_reply) = try_ollama_chat(
                    http,
                    cfg,
                    &m,
                    &outcome.system_prompt,
                    &outcome.llm_user_prompt,
                )
                .await
                {
                    reply = llm_reply;
                    provider_used = "ollama".into();
                    model_used = m;
                }
            }
        }
    }

    if provider_used == "local_grounded_router"
        && (outcome.requested_provider == "openai"
            || (outcome.requested_provider == "auto"
                && cfg.openai_base_url.is_some()
                && cfg.openai_api_key.is_some()))
    {
        let chosen_model = req
            .model
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&cfg.openai_model);
        if let Some(llm_reply) = try_openai_compatible_chat(
            http,
            cfg,
            chosen_model,
            &outcome.system_prompt,
            &outcome.llm_user_prompt,
        )
        .await
        {
            reply = llm_reply;
            provider_used = "openai_compatible".into();
            model_used = chosen_model.to_string();
        }
    }

    let elapsed_ms = round2(t0.elapsed().as_secs_f64() * 1000.0);
    let response = CopilotChatResponse {
        session_id: outcome.session_id.clone(),
        reply,
        provider_used,
        model_used,
        elapsed_ms,
        tools_executed: outcome.traces,
        react_steps: outcome.react_steps,
        evidence_cards: outcome.evidence_cards,
        decision: outcome.decision,
        chained_followups: outcome.chained_followups,
        citations: outcome.citations,
    };

    persist_exchange(db, &outcome.session_id, req.message.trim(), &response);
    Ok(response)
}

/// Executa o pipeline ReAct + sintese emitindo eventos SSE progressivos em tempo real.
pub async fn run_copilot_stream_task(
    db: Database,
    http: reqwest::Client,
    cfg: AppConfig,
    req: CopilotChatRequest,
    tx: mpsc::Sender<CopilotStreamEvent>,
) -> usize {
    let t0 = Instant::now();
    let outcome = match execute_react_pipeline(&db, &http, &cfg, &req, Some(&tx)).await {
        Ok(o) => o,
        Err(err) => {
            let _ = tx
                .send(CopilotStreamEvent {
                    event: "error",
                    data: json!({"detail": err}),
                })
                .await;
            return 0;
        }
    };

    let steps_count = outcome.react_steps.len();
    let mut provider_used = "local_grounded_router".to_string();
    let mut model_used = "vitifield-react-v2".to_string();
    let mut reply = String::new();
    let mut streamed_from_llm = false;

    if outcome.requested_provider == "ollama" || outcome.requested_provider == "auto" {
        let status = detect_ai_providers(&http, &cfg).await;
        if status["ollama"]["reachable"].as_bool() == Some(true) {
            let chosen_model = req
                .model
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .map(|s| s.to_string())
                .or_else(|| {
                    status["ollama"]["installed_models"]
                        .as_array()
                        .and_then(|arr| {
                            if arr.iter().any(|m| m.as_str() == Some(cfg.ollama_model.as_str())) {
                                Some(cfg.ollama_model.clone())
                            } else {
                                arr.first().and_then(|m| m.as_str()).map(|s| s.to_string())
                            }
                        })
                });
            if let Some(m) = chosen_model {
                if let Some(llm_reply) = try_ollama_stream(
                    &http,
                    &cfg,
                    &m,
                    &outcome.system_prompt,
                    &outcome.llm_user_prompt,
                    &tx,
                )
                .await
                {
                    reply = llm_reply;
                    provider_used = "ollama".into();
                    model_used = m;
                    streamed_from_llm = true;
                }
            }
        }
    }

    if !streamed_from_llm
        && (outcome.requested_provider == "openai"
            || (outcome.requested_provider == "auto"
                && cfg.openai_base_url.is_some()
                && cfg.openai_api_key.is_some()))
    {
        let chosen_model = req
            .model
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&cfg.openai_model);
        if let Some(llm_reply) = try_openai_compatible_chat(
            &http,
            &cfg,
            chosen_model,
            &outcome.system_prompt,
            &outcome.llm_user_prompt,
        )
        .await
        {
            reply = llm_reply;
            provider_used = "openai_compatible".into();
            model_used = chosen_model.to_string();
        }
    }

    if reply.is_empty() {
        reply = outcome.grounded_fallback;
    }

    if !streamed_from_llm {
        for (idx, chunk) in split_stream_chunks(&reply).into_iter().enumerate() {
            let _ = tx
                .send(CopilotStreamEvent {
                    event: "token",
                    data: json!({
                        "delta": chunk,
                        "index": idx,
                        "provider": provider_used,
                        "model": model_used
                    }),
                })
                .await;
        }
    }

    let elapsed_ms = round2(t0.elapsed().as_secs_f64() * 1000.0);
    let response = CopilotChatResponse {
        session_id: outcome.session_id.clone(),
        reply,
        provider_used,
        model_used,
        elapsed_ms,
        tools_executed: outcome.traces,
        react_steps: outcome.react_steps,
        evidence_cards: outcome.evidence_cards,
        decision: outcome.decision,
        chained_followups: outcome.chained_followups,
        citations: outcome.citations,
    };

    persist_exchange(&db, &outcome.session_id, req.message.trim(), &response);

    let _ = tx
        .send(CopilotStreamEvent {
            event: "done",
            data: serde_json::to_value(&response).unwrap_or_else(|_| json!({})),
        })
        .await;

    steps_count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_infer_parcel_id_variations() {
        assert_eq!(infer_parcel_id("posso pulverizar a p3 amanha?", None), "p3");
        assert_eq!(infer_parcel_id("qual a carencia da parcela 4?", None), "p4");
        assert_eq!(infer_parcel_id("como esta a cultivar fuji?", None), "p5");
        assert_eq!(infer_parcel_id("status do talhao vf-02", None), "p2");
        assert_eq!(infer_parcel_id("resumo geral", Some("p4")), "p4");
        assert_eq!(infer_parcel_id("resumo geral", None), "p1");
    }

    #[test]
    fn test_compound_spray_plan_and_dynamic_react_chaining() {
        let q = "Posso pulverizar a P3 amanha considerando vento, carencia e alertas?";
        let plan = build_initial_react_plan(q, Some("p1"), 5, true);
        let names: Vec<&str> = plan.iter().map(|p| p.tool_name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "consultar_janelas_pulverizacao",
                "listar_manejo_campo",
                "listar_alertas_ativos"
            ]
        );
        assert_eq!(plan[0].arguments["parcel_id"], "p3");
        assert_eq!(plan[0].arguments["hours"], 48);
        assert_eq!(plan[0].arguments["offline"], true);

        // Simulate observing green windows -> ReAct dynamically chains planejar_calda_pulverizacao
        let executed = vec![
            "consultar_janelas_pulverizacao".to_string(),
            "listar_manejo_campo".to_string(),
            "listar_alertas_ativos".to_string(),
        ];
        let win_val = json!({
            "summary": {"green_hours": 14, "yellow_hours": 8, "red_hours": 26}
        });
        let followups = derive_react_followups(
            q,
            "p3",
            true,
            &executed,
            "consultar_janelas_pulverizacao",
            &Ok(win_val),
        );
        assert_eq!(followups.len(), 1);
        assert_eq!(followups[0].tool_name, "planejar_calda_pulverizacao");
        assert_eq!(followups[0].phase, "chain_followup");
    }

    #[test]
    fn test_decision_verdict_blocked_vs_approved_with_cautions() {
        let q = "Posso pulverizar a P3 amanha considerando vento, carencia e alertas?";

        // Case 1: 0 green & 0 yellow hours -> BLOQUEADO
        let blocked_exec = vec![(
            "consultar_janelas_pulverizacao".to_string(),
            Ok(json!({
                "summary": {"green_hours": 0, "yellow_hours": 0, "red_hours": 48}
            })),
        )];
        let d_blk = synthesize_decision_verdict(q, "p3", &blocked_exec).unwrap();
        assert_eq!(d_blk.verdict, "BLOQUEADO");
        assert!(!d_blk.blockers.is_empty());

        // Case 2: Green hours + active PHI + active mildew alert on p3 -> APROVADO_COM_RESSALVAS
        let caution_exec = vec![
            (
                "consultar_janelas_pulverizacao".to_string(),
                Ok(json!({
                    "summary": {
                        "green_hours": 12,
                        "yellow_hours": 6,
                        "red_hours": 30,
                        "next_green_window": {
                            "start_time": "2026-12-06T06:00:00Z",
                            "end_time": "2026-12-06T10:00:00Z",
                            "duration_hours": 4,
                            "max_wind_kmh": 6.4,
                            "recommended_nozzle": "AIXR 11002"
                        }
                    }
                })),
            ),
            (
                "listar_manejo_campo".to_string(),
                Ok(json!([
                    {"product_name": "Calda Bordalesa", "phi_active": true, "harvest_safe_after": "2026-12-10T12:00:00Z"}
                ])),
            ),
            (
                "listar_alertas_ativos".to_string(),
                Ok(json!([
                    {"parcel_id": "p3", "category": "mildio", "severity": "alto", "title": "Risco Alto de Mildio em P3"}
                ])),
            ),
        ];
        let d_caut = synthesize_decision_verdict(q, "p3", &caution_exec).unwrap();
        assert_eq!(d_caut.verdict, "APROVADO_COM_RESSALVAS");
        assert!(d_caut.recommended_window.as_deref().unwrap().contains("AIXR 11002"));
        assert!(d_caut.cautions.len() >= 2);
    }

    #[test]
    fn test_evidence_cards_match_real_tool_schemas() {
        let chill = json!({
            "data_origin": "synthetic_fallback",
            "summary": {
                "hf_le_7_2": 412,
                "utah_modified_cu": 510.5,
                "chill_portions_dynamic": 34.2,
                "frost_hours_le_2c": 22
            }
        });
        let card = build_evidence_card(1, "rastrear_frio_sazonal", "p1", &Ok(chill), 1.4);
        assert_eq!(card.status, "ok");
        assert!(card.metrics.iter().any(|m| m.value == "412 HF"));

        let sec = json!({
            "security_score_pct": 85,
            "readiness_level": "pronto_com_ressalvas",
            "audit_chain": {"valid": true}
        });
        let sec_card = build_evidence_card(2, "auditar_seguranca_sistema", "p1", &Ok(sec), 0.9);
        assert_eq!(sec_card.status, "ok");
        assert!(sec_card.metrics.iter().any(|m| m.value == "85%"));

        let err_card = build_evidence_card(3, "listar_alertas_ativos", "p1", &Err("db erro".into()), 0.2);
        assert_eq!(err_card.status, "error");
    }

    #[test]
    fn test_split_stream_chunks_lossless_utf8() {
        let original = "Veredito (APROVADO_COM_RESSALVAS) — Pulverização em P3 liberada às 06h00; atenção à carência PHI e míldio!";
        let chunks = split_stream_chunks(original);
        assert!(chunks.len() >= 4);
        let joined: String = chunks.concat();
        assert_eq!(joined, original);
    }
}
