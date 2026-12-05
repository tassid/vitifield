use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::config::AppConfig;
use crate::db::Database;
use crate::mcp;
use crate::models::{CopilotChatRequest, CopilotChatResponse, CopilotToolTrace};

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

fn infer_parcel_id(norm: &str, fallback: Option<&str>) -> String {
    for (needle, pid) in [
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

fn push_unique_tool(plan: &mut Vec<(String, Value)>, name: &str, args: Value) {
    if !plan.iter().any(|(n, _)| n == name) && plan.len() < 4 {
        plan.push((name.to_string(), args));
    }
}

/// Planeja de 1 a 4 ferramentas MCP reais conforme a intencao agronomica da pergunta.
pub fn plan_mcp_tools(message: &str, parcel_id_opt: Option<&str>) -> Vec<(String, Value)> {
    let norm = normalize_pt(message);
    let pid = infer_parcel_id(&norm, parcel_id_opt);
    let mut plan: Vec<(String, Value)> = Vec::new();

    if contains_any(&norm, &["alerta", "critico", "geada", "emergencia", "risco"]) {
        push_unique_tool(&mut plan, "listar_alertas_ativos", json!({"only_active": true}));
    }
    if contains_any(
        &norm,
        &["pulveriz", "calda", "deriva", "vento", "janela", "aplicar", "tanque", "fungicida"],
    ) {
        push_unique_tool(
            &mut plan,
            "consultar_janelas_pulverizacao",
            json!({"parcel_id": pid, "hours": 72}),
        );
        push_unique_tool(
            &mut plan,
            "planejar_calda_pulverizacao",
            json!({"parcel_id": pid, "tank_capacity_l": 400.0, "include_weather_windows": false}),
        );
    }
    if contains_any(&norm, &["carencia", "phi", "caderno", "manejo", "colheita", "aplicacao"]) {
        push_unique_tool(&mut plan, "listar_manejo_campo", json!({"parcel_id": pid, "limit": 10}));
    }
    if contains_any(&norm, &["frio", "dormencia", "inverno", "utah", "brotacao", "sazonal"]) {
        push_unique_tool(&mut plan, "rastrear_frio_sazonal", json!({}));
    }
    if contains_any(&norm, &["clima", "tempo", "chuva", "previsao", "mildio", "sarna", "umidade"]) {
        push_unique_tool(&mut plan, "consultar_clima_ao_vivo", json!({"past_days": 5, "forecast_days": 5}));
    }
    if contains_any(&norm, &["margem", "roi", "lucro", "receita", "payback", "economia", "financeiro", "custo"]) {
        push_unique_tool(&mut plan, "simular_margem_safra", json!({"esp32_nodes_count": 2}));
    }
    if contains_any(&norm, &["otimiz", "equipe", "cronograma", "agenda", "vitigeoss"]) {
        let prio = if norm.contains("ambient") || norm.contains("impacto") {
            "environment"
        } else if norm.contains("prazo") || norm.contains("rapido") {
            "time"
        } else {
            "balanced"
        };
        push_unique_tool(&mut plan, "otimizar_operacoes_vitigeoss", json!({"priority": prio}));
    }
    if contains_any(&norm, &["satelite", "sentinel", "ndvi", "ndre", "imagem", "vigor"]) {
        push_unique_tool(&mut plan, "listar_parcelas", json!({}));
    }
    if contains_any(&norm, &["edge", "lora", "esp32", "sensor", "estacao", "bateria", "rssi", "mqtt"]) {
        push_unique_tool(&mut plan, "diagnosticar_nos_edge", json!({"stale_after_min": 60}));
    }
    if contains_any(&norm, &["seguranca", "auditoria", "jwt", "chave", "backup", "saude"]) {
        push_unique_tool(&mut plan, "auditar_seguranca_sistema", json!({}));
    }
    if contains_any(&norm, &["parcela", "talhao", "talhoes", "uva", "maca", "cultivar", "resumo", "geral", "status"])
        || plan.is_empty()
    {
        push_unique_tool(&mut plan, "listar_parcelas", json!({}));
        push_unique_tool(&mut plan, "listar_alertas_ativos", json!({"only_active": true}));
    }

    plan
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
            let hf = val["accumulated"]["chilling_hours_le_7_2"]
                .as_f64()
                .or_else(|| val["chilling_hours_le_7_2"].as_f64())
                .unwrap_or(0.0);
            let src = val["source"].as_str().unwrap_or("sazonal");
            format!("Acumulo sazonal ({src}): {hf:.0} HF registradas")
        }
        "consultar_janelas_pulverizacao" => {
            let green = val["summary"]["green_hours"].as_u64().unwrap_or(0);
            let yellow = val["summary"]["yellow_hours"].as_u64().unwrap_or(0);
            let red = val["summary"]["red_hours"].as_u64().unwrap_or(0);
            format!("Janelas 72h: {green}h verdes, {yellow}h amarelas, {red}h vermelhas")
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
            let score = val["score"].as_u64().unwrap_or(0);
            let grade = val["grade"].as_str().unwrap_or("N/D");
            format!("Auditoria de seguranca: nota {score}/100 ({grade})")
        }
        _ => "Ferramenta executada com sucesso".to_string(),
    }
}

fn synthesize_local_grounded_reply(
    parcel_id: &str,
    executed: &[(String, Result<Value, String>)],
) -> String {
    let mut parts: Vec<String> = Vec::new();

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
                    let next_win = val["best_windows"]
                        .as_array()
                        .and_then(|a| a.first())
                        .and_then(|w| w["start_time"].as_str())
                        .unwrap_or("sem janela verde imediata");
                    parts.push(format!(
                        "Para a parcela {parcel_id} nas proximas 72h ha {green}h ideais (verdes), {yellow}h de atencao (amarelas) e {red}h improprias por deriva/chuva (vermelhas); proxima janela recomendada: {next_win}."
                    ));
                }
                "planejar_calda_pulverizacao" => {
                    let vol = val["gross_mix_volume_l"].as_f64().unwrap_or(0.0);
                    let tanks = val["total_tanks_count"].as_u64().unwrap_or(0);
                    let hrs = val["total_operation_hours"].as_f64().unwrap_or(0.0);
                    let cost = val["total_cost_brl"].as_f64().unwrap_or(0.0);
                    parts.push(format!(
                        "O plano de calda VRA para {parcel_id} estima {vol:.1} L em {tanks} tanque(s) ({hrs:.2}h de operacao, custo aproximado R$ {cost:.2})."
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
                                    x["harvest_safe_after"].as_str().unwrap_or("?")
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
                                "Atencao a carencia (PHI) ativa em {parcel_id}: {}.",
                                active_phi.join("; ")
                            ));
                        }
                    }
                }
                "rastrear_frio_sazonal" => {
                    let hf = val["accumulated"]["chilling_hours_le_7_2"]
                        .as_f64()
                        .or_else(|| val["chilling_hours_le_7_2"].as_f64())
                        .unwrap_or(0.0);
                    let utah = val["accumulated"]["utah_chill_units"]
                        .as_f64()
                        .or_else(|| val["utah_chill_units"].as_f64())
                        .unwrap_or(0.0);
                    parts.push(format!(
                        "O rastreador sazonal aponta {hf:.0} Horas de Frio (<= 7,2 C) e {utah:.0} unidades Utah acumuladas; avalie o progresso por cultivar (Chardonnay 250 HF, Cabernet 350 HF, Gala 600 HF, Fuji 750 HF)."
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
                    let cost = val["summary"]["total_cost_eur"].as_f64().unwrap_or(0.0);
                    let env_idx = val["summary"]["total_environmental_index"].as_f64().unwrap_or(0.0);
                    parts.push(format!(
                        "O otimizador VitiGEOSS escalonou todas as operacoes em {days:.1} dias (custo operacional {cost:.0} e indice ambiental {env_idx:.2})."
                    ));
                }
                "diagnosticar_nos_edge" => {
                    let count = val["count"].as_u64().unwrap_or(0);
                    parts.push(format!(
                        "Telemetria Edge: {count} no(s) LoRaWAN AU915 / MQTT cadastrados e monitorados quanto a RSSI, SNR e bateria."
                    ));
                }
                "auditar_seguranca_sistema" => {
                    let score = val["score"].as_u64().unwrap_or(0);
                    let grade = val["grade"].as_str().unwrap_or("N/D");
                    parts.push(format!(
                        "Auditoria interna de seguranca: pontuacao {score}/100 (conceito {grade})."
                    ));
                }
                "listar_parcelas" => {
                    if let Some(arr) = val.as_array() {
                        let total_ha: f64 = arr.iter().filter_map(|p| p["area_ha"].as_f64()).sum();
                        let crit = arr
                            .iter()
                            .max_by(|a, b| {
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
            "mcp_tools_connected": 32,
            "mode": "grounded_agronomic_orchestrator"
        },
        "onnx_vision": {
            "model_loaded": cfg.onnx_model_path.exists(),
            "model_path": cfg.onnx_model_path.to_string_lossy()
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

pub async fn run_copilot_chat(
    db: &Database,
    http: &reqwest::Client,
    cfg: &AppConfig,
    req: &CopilotChatRequest,
) -> Result<CopilotChatResponse, String> {
    let t0 = Instant::now();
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
    let planned = plan_mcp_tools(msg, Some(&target_parcel));

    let mut raw_results: Vec<(String, Result<Value, String>)> = Vec::with_capacity(planned.len());
    let mut traces: Vec<CopilotToolTrace> = Vec::with_capacity(planned.len());

    for (tool_name, tool_args) in planned {
        let res = mcp::execute_tool(&tool_name, &tool_args, db, http, cfg).await;
        match &res {
            Ok(val) => traces.push(CopilotToolTrace {
                name: tool_name.clone(),
                ok: true,
                summary: summarize_tool_output(&tool_name, val),
            }),
            Err(err) => traces.push(CopilotToolTrace {
                name: tool_name.clone(),
                ok: false,
                summary: err.clone(),
            }),
        }
        raw_results.push((tool_name, res));
    }

    let grounded_fallback = synthesize_local_grounded_reply(&target_parcel, &raw_results);
    let requested_provider = req
        .provider
        .as_deref()
        .unwrap_or(&cfg.llm_provider)
        .to_lowercase();

    let system_prompt = "Voce e o Copiloto Agronomico da plataforma VitiField Pro para viticultura e fruticultura de clima temperado. Responda em portugues claro, texto corrido sem tabelas, usando EXCLUSIVAMENTE os dados reais retornados pelas ferramentas MCP abaixo. Nunca invente numeros.";
    let context_block: Vec<String> = traces
        .iter()
        .map(|t| format!("- {} ({}): {}", t.name, if t.ok { "ok" } else { "erro" }, t.summary))
        .collect();
    let llm_user_prompt = format!(
        "Pergunta do usuario: {msg}\nParcela em foco: {target_parcel}\nDados reais retornados pelas ferramentas MCP:\n{}\nSintese base verificada: {grounded_fallback}",
        context_block.join("\n")
    );

    let mut provider_used = "local_grounded_router".to_string();
    let mut model_used = "vitifield-grounded-v1".to_string();
    let mut reply = grounded_fallback;

    if requested_provider == "ollama" || requested_provider == "auto" {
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
                if let Some(llm_reply) = try_ollama_chat(http, cfg, &m, system_prompt, &llm_user_prompt).await {
                    reply = llm_reply;
                    provider_used = "ollama".into();
                    model_used = m;
                }
            }
        }
    }

    if provider_used == "local_grounded_router"
        && (requested_provider == "openai"
            || (requested_provider == "auto" && cfg.openai_base_url.is_some() && cfg.openai_api_key.is_some()))
    {
        let chosen_model = req
            .model
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&cfg.openai_model);
        if let Some(llm_reply) =
            try_openai_compatible_chat(http, cfg, chosen_model, system_prompt, &llm_user_prompt).await
        {
            reply = llm_reply;
            provider_used = "openai_compatible".into();
            model_used = chosen_model.to_string();
        }
    }

    let elapsed_ms = ((t0.elapsed().as_secs_f64() * 1000.0) * 100.0).round() / 100.0;
    let tools_json = serde_json::to_string(&traces).unwrap_or_else(|_| "[]".into());
    let _ = db.insert_copilot_message(&session_id, "user", msg, "user", "", "[]", 0.0);
    let _ = db.insert_copilot_message(
        &session_id,
        "assistant",
        &reply,
        &provider_used,
        &model_used,
        &tools_json,
        elapsed_ms,
    );

    Ok(CopilotChatResponse {
        session_id,
        reply,
        provider_used,
        model_used,
        elapsed_ms,
        tools_executed: traces,
    })
}
