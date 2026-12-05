//! Sprint AI-7 (v6.7.0) — Laboratorio de ML & Simulador What-If em Rust puro.
//!
//! Este modulo combina os dois motores ML ja treinados da plataforma (regressao de produtividade
//! Ridge L2 + GBDS e classificadores logisticos L2 + Platt de doencas/estresse 72h) para:
//!
//! 1. Montar um **catalogo de modelos** com metricas de validacao cruzada, nota de qualidade (A-D),
//!    variaveis mais importantes, endpoints e ferramentas MCP associadas.
//! 2. Executar **simulacoes de cenarios climaticos e agronomicos (what-if)** sobre o vetor de
//!    entrada AO VIVO de cada talhao, com acoplamentos fisicos explicitos:
//!    - graus-dia (GDD) recalculados a partir do delta de temperatura x dias efetivos de estacao;
//!    - VPD recalculado pela equacao de Tetens preservando a calibracao do sensor (razao);
//!    - chuva aplicada como variacao relativa (%) tanto na safra quanto na janela 72h;
//!    - NDRE acompanhando o NDVI (fator 0,6) para manter coerencia espectral.
//! 3. Calcular **curva de sensibilidade termica** (-4 a +4 C) e **diagrama tornado** (analise
//!    um-fator-por-vez) para mostrar quais alavancas mais movem produtividade e risco.
//!
//! Todas as entradas resultantes sao recortadas (clamp) para a faixa fisica aceita pelos modelos e
//! cada recorte e reportado em `clamped_fields`, evitando extrapolacao silenciosa.

use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::db::Database;
use crate::models::Parcel;
use crate::services::ml_disease::{self, DiseaseFeatureInput, TrainedDiseaseSuite};
use crate::services::ml_yield::{self, TrainedYieldModel, YieldFeatureInput};

/// Fracao de dias da estacao com temperatura media acima da base 10 C (resposta efetiva do GDD).
pub const GDD_EFFECTIVE_DAY_FACTOR: f64 = 0.85;
/// Duracao de referencia da estacao de crescimento (dias). Variaveis de safra (medias sazonais de chuva,
/// solo e vigor) recebem o delta do evento ponderado por min(1, season_days / 150): um evento de 21 dias
/// altera apenas a fracao correspondente da media da safra. O modelo 72h recebe o delta integral.
pub const SEASON_REFERENCE_DAYS: f64 = 150.0;
/// Fator de acoplamento NDRE/NDVI (bandas red-edge respondem ~60% da variacao de NDVI em dossel).
pub const NDRE_NDVI_COUPLING: f64 = 0.6;
/// Precos de referencia configuraveis (R$/t) usados apenas quando o cliente nao informa preco.
pub const DEFAULT_PRICE_BRL_PER_TON_UVA: f64 = 3500.0;
pub const DEFAULT_PRICE_BRL_PER_TON_MACA: f64 = 2200.0;

pub fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

pub fn round4(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}

// ---------------------------------------------------------------------------------------------
// Cenarios
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct WhatIfRequest {
    /// Talhao alvo. Ausente => simula todos os talhoes da fazenda.
    pub parcel_id: Option<String>,
    /// Cenario pre-definido (ver `scenario_presets`). Campos explicitos sobrescrevem o preset.
    pub preset: Option<String>,
    pub temperature_delta_c: Option<f64>,
    pub humidity_delta_pct: Option<f64>,
    pub rainfall_delta_pct: Option<f64>,
    pub leaf_wetness_delta_h: Option<f64>,
    pub soil_moisture_delta_pct: Option<f64>,
    pub chilling_hours_delta: Option<f64>,
    pub ndvi_delta: Option<f64>,
    pub disease_severity_delta_pct: Option<f64>,
    pub season_days: Option<f64>,
    pub include_sensitivity: Option<bool>,
    pub persist: Option<bool>,
    pub price_brl_per_ton: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScenarioDeltas {
    pub temperature_delta_c: f64,
    pub humidity_delta_pct: f64,
    pub rainfall_delta_pct: f64,
    pub leaf_wetness_delta_h: f64,
    pub soil_moisture_delta_pct: f64,
    pub chilling_hours_delta: f64,
    pub ndvi_delta: f64,
    pub disease_severity_delta_pct: f64,
    pub season_days: f64,
}

impl Default for ScenarioDeltas {
    fn default() -> Self {
        Self {
            temperature_delta_c: 0.0,
            humidity_delta_pct: 0.0,
            rainfall_delta_pct: 0.0,
            leaf_wetness_delta_h: 0.0,
            soil_moisture_delta_pct: 0.0,
            chilling_hours_delta: 0.0,
            ndvi_delta: 0.0,
            disease_severity_delta_pct: 0.0,
            season_days: 150.0,
        }
    }
}

impl ScenarioDeltas {
    pub fn is_neutral(&self) -> bool {
        let z = |v: f64| v.abs() < 1e-12;
        z(self.temperature_delta_c)
            && z(self.humidity_delta_pct)
            && z(self.rainfall_delta_pct)
            && z(self.leaf_wetness_delta_h)
            && z(self.soil_moisture_delta_pct)
            && z(self.chilling_hours_delta)
            && z(self.ndvi_delta)
            && z(self.disease_severity_delta_pct)
    }

    /// Valida limites de cada alavanca. Valores fora da faixa resultam em erro 400.
    pub fn validate(&self) -> Result<(), String> {
        let checks: [(&str, f64, f64, f64); 9] = [
            ("temperature_delta_c", self.temperature_delta_c, -8.0, 8.0),
            ("humidity_delta_pct", self.humidity_delta_pct, -50.0, 50.0),
            ("rainfall_delta_pct", self.rainfall_delta_pct, -95.0, 300.0),
            ("leaf_wetness_delta_h", self.leaf_wetness_delta_h, -72.0, 72.0),
            ("soil_moisture_delta_pct", self.soil_moisture_delta_pct, -40.0, 40.0),
            ("chilling_hours_delta", self.chilling_hours_delta, -1500.0, 1500.0),
            ("ndvi_delta", self.ndvi_delta, -0.5, 0.5),
            ("disease_severity_delta_pct", self.disease_severity_delta_pct, -100.0, 100.0),
            ("season_days", self.season_days, 1.0, 365.0),
        ];
        for (name, v, lo, hi) in checks {
            if !v.is_finite() || v < lo || v > hi {
                return Err(format!(
                    "Parametro {name} fora da faixa permitida [{lo}, {hi}] (recebido {v})."
                ));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScenarioPreset {
    pub key: String,
    pub label: String,
    pub description: String,
    pub deltas: ScenarioDeltas,
}

fn preset(key: &str, label: &str, description: &str, d: ScenarioDeltas) -> ScenarioPreset {
    ScenarioPreset {
        key: key.to_string(),
        label: label.to_string(),
        description: description.to_string(),
        deltas: d,
    }
}

/// Cenarios climaticos pre-definidos para fruticultura de clima temperado de altitude.
pub fn scenario_presets() -> Vec<ScenarioPreset> {
    vec![
        preset(
            "baseline",
            "Condição Atual (Baseline)",
            "Sem alteração: reproduz a previsão ao vivo de cada talhão.",
            ScenarioDeltas::default(),
        ),
        preset(
            "onda_calor",
            "Onda de Calor de Verão",
            "+4 °C por 21 dias, umidade -15 pp, chuva -40%, molhamento -10 h, solo -8 pp e leve perda de vigor.",
            ScenarioDeltas {
                temperature_delta_c: 4.0,
                humidity_delta_pct: -15.0,
                rainfall_delta_pct: -40.0,
                leaf_wetness_delta_h: -10.0,
                soil_moisture_delta_pct: -8.0,
                ndvi_delta: -0.04,
                season_days: 21.0,
                ..ScenarioDeltas::default()
            },
        ),
        preset(
            "primavera_chuvosa",
            "Primavera Chuvosa (El Niño)",
            "-1,5 °C por 45 dias, umidade +12 pp, chuva +80%, molhamento +20 h, solo +6 pp e +3 pp de severidade foliar.",
            ScenarioDeltas {
                temperature_delta_c: -1.5,
                humidity_delta_pct: 12.0,
                rainfall_delta_pct: 80.0,
                leaf_wetness_delta_h: 20.0,
                soil_moisture_delta_pct: 6.0,
                disease_severity_delta_pct: 3.0,
                season_days: 45.0,
                ..ScenarioDeltas::default()
            },
        ),
        preset(
            "seca_prolongada",
            "Seca Prolongada (La Niña)",
            "+2 °C por 60 dias, umidade -20 pp, chuva -70%, molhamento -16 h, solo -12 pp e NDVI -0,08.",
            ScenarioDeltas {
                temperature_delta_c: 2.0,
                humidity_delta_pct: -20.0,
                rainfall_delta_pct: -70.0,
                leaf_wetness_delta_h: -16.0,
                soil_moisture_delta_pct: -12.0,
                ndvi_delta: -0.08,
                season_days: 60.0,
                ..ScenarioDeltas::default()
            },
        ),
        preset(
            "inverno_ameno",
            "Inverno Ameno (Frio Insuficiente)",
            "-250 horas de frio, +1,5 °C nos 30 dias de brotação e leve redução de vigor por brotação desuniforme.",
            ScenarioDeltas {
                temperature_delta_c: 1.5,
                chilling_hours_delta: -250.0,
                ndvi_delta: -0.03,
                season_days: 30.0,
                ..ScenarioDeltas::default()
            },
        ),
        preset(
            "geada_tardia",
            "Geada Tardia na Brotação",
            "-3 °C por 7 dias, +80 horas de frio, NDVI -0,06 e +2 pp de dano foliar em tecidos jovens.",
            ScenarioDeltas {
                temperature_delta_c: -3.0,
                chilling_hours_delta: 80.0,
                ndvi_delta: -0.06,
                disease_severity_delta_pct: 2.0,
                season_days: 7.0,
                ..ScenarioDeltas::default()
            },
        ),
    ]
}

pub fn find_preset(key: &str) -> Option<ScenarioPreset> {
    let norm = key.trim().to_lowercase().replace(['-', ' '], "_");
    scenario_presets().into_iter().find(|p| p.key == norm)
}

/// Resolve o cenario efetivo: preset (opcional) + sobrescritas explicitas. Erros viram HTTP 400.
pub fn resolve_scenario(req: &WhatIfRequest) -> Result<(String, String, ScenarioDeltas), String> {
    let (key, label, mut d) = match req.preset.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => {
            let p = find_preset(raw).ok_or_else(|| {
                let keys: Vec<String> = scenario_presets().into_iter().map(|p| p.key).collect();
                format!(
                    "Preset de cenario '{raw}' desconhecido. Use um de: {}.",
                    keys.join(", ")
                )
            })?;
            (p.key, p.label, p.deltas)
        }
        None => (
            "personalizado".to_string(),
            "Cenário Personalizado".to_string(),
            ScenarioDeltas::default(),
        ),
    };
    let mut overridden = false;
    let mut set = |slot: &mut f64, v: Option<f64>| {
        if let Some(x) = v {
            *slot = x;
            overridden = true;
        }
    };
    set(&mut d.temperature_delta_c, req.temperature_delta_c);
    set(&mut d.humidity_delta_pct, req.humidity_delta_pct);
    set(&mut d.rainfall_delta_pct, req.rainfall_delta_pct);
    set(&mut d.leaf_wetness_delta_h, req.leaf_wetness_delta_h);
    set(&mut d.soil_moisture_delta_pct, req.soil_moisture_delta_pct);
    set(&mut d.chilling_hours_delta, req.chilling_hours_delta);
    set(&mut d.ndvi_delta, req.ndvi_delta);
    set(&mut d.disease_severity_delta_pct, req.disease_severity_delta_pct);
    if let Some(sd) = req.season_days {
        d.season_days = sd;
    }
    d.validate()?;
    let label = if overridden && key != "personalizado" {
        format!("{label} (ajustado)")
    } else {
        label
    };
    Ok((key, label, d))
}

// ---------------------------------------------------------------------------------------------
// Aplicacao fisica dos deltas sobre os vetores de entrada
// ---------------------------------------------------------------------------------------------

fn clamp_track(value: f64, lo: f64, hi: f64, name: &str, clamped: &mut Vec<String>) -> f64 {
    if value < lo || value > hi {
        if !clamped.iter().any(|c| c == name) {
            clamped.push(name.to_string());
        }
        value.clamp(lo, hi)
    } else {
        value
    }
}

/// Fracao da estacao afetada pelo evento (0..1).
pub fn season_fraction(d: &ScenarioDeltas) -> f64 {
    (d.season_days / SEASON_REFERENCE_DAYS).clamp(0.0, 1.0)
}

/// Aplica o cenario ao vetor de produtividade (safra), com GDD acoplado a temperatura.
pub fn apply_to_yield(
    base: &YieldFeatureInput,
    d: &ScenarioDeltas,
    clamped: &mut Vec<String>,
) -> YieldFeatureInput {
    let mut s = base.clone();
    let frac = season_fraction(d);
    let gdd_shift = d.temperature_delta_c * d.season_days * GDD_EFFECTIVE_DAY_FACTOR;
    s.gdd_accumulated = clamp_track(base.gdd_accumulated + gdd_shift, 100.0, 4500.0, "gdd_accumulated", clamped);
    s.chilling_hours = clamp_track(
        base.chilling_hours + d.chilling_hours_delta,
        0.0,
        2500.0,
        "chilling_hours",
        clamped,
    );
    s.rainfall_mm = clamp_track(
        base.rainfall_mm * (1.0 + frac * d.rainfall_delta_pct / 100.0),
        20.0,
        3500.0,
        "rainfall_mm",
        clamped,
    );
    s.soil_moisture_pct = clamp_track(
        base.soil_moisture_pct + frac * d.soil_moisture_delta_pct,
        2.0,
        85.0,
        "soil_moisture_pct",
        clamped,
    );
    s.ndvi_mean = clamp_track(base.ndvi_mean + frac * d.ndvi_delta, 0.05, 0.99, "ndvi_mean", clamped);
    s.ndre_mean = clamp_track(
        base.ndre_mean + frac * d.ndvi_delta * NDRE_NDVI_COUPLING,
        0.02,
        0.95,
        "ndre_mean",
        clamped,
    );
    s.disease_severity_pct = clamp_track(
        base.disease_severity_pct + d.disease_severity_delta_pct,
        0.0,
        100.0,
        "disease_severity_pct",
        clamped,
    );
    s.gdd_accumulated = round2(s.gdd_accumulated);
    s.chilling_hours = round2(s.chilling_hours);
    s.rainfall_mm = round2(s.rainfall_mm);
    s.soil_moisture_pct = round2(s.soil_moisture_pct);
    s.ndvi_mean = round4(s.ndvi_mean);
    s.ndre_mean = round4(s.ndre_mean);
    s.disease_severity_pct = round2(s.disease_severity_pct);
    s
}

/// Aplica o cenario ao vetor epidemiologico 72h, recalculando VPD por Tetens (razao calibrada).
pub fn apply_to_disease(
    base: &DiseaseFeatureInput,
    d: &ScenarioDeltas,
    clamped: &mut Vec<String>,
) -> DiseaseFeatureInput {
    let mut s = base.clone();
    s.temperature_c = clamp_track(base.temperature_c + d.temperature_delta_c, -15.0, 50.0, "temperature_c", clamped);
    s.relative_humidity_pct = clamp_track(
        base.relative_humidity_pct + d.humidity_delta_pct,
        5.0,
        100.0,
        "relative_humidity_pct",
        clamped,
    );
    s.leaf_wetness_hours_72h = clamp_track(
        base.leaf_wetness_hours_72h + d.leaf_wetness_delta_h,
        0.0,
        72.0,
        "leaf_wetness_hours_72h",
        clamped,
    );
    s.precipitation_mm_72h = clamp_track(
        base.precipitation_mm_72h * (1.0 + d.rainfall_delta_pct / 100.0),
        0.0,
        600.0,
        "precipitation_mm_72h",
        clamped,
    );
    s.soil_moisture_pct = clamp_track(
        base.soil_moisture_pct + d.soil_moisture_delta_pct,
        2.0,
        85.0,
        "soil_moisture_pct",
        clamped,
    );
    s.ndvi_mean = clamp_track(base.ndvi_mean + d.ndvi_delta, 0.05, 0.99, "ndvi_mean", clamped);
    s.ndre_mean = clamp_track(
        base.ndre_mean + d.ndvi_delta * NDRE_NDVI_COUPLING,
        0.02,
        0.95,
        "ndre_mean",
        clamped,
    );
    s.prior_disease_pct = clamp_track(
        base.prior_disease_pct + d.disease_severity_delta_pct,
        0.0,
        100.0,
        "prior_disease_pct",
        clamped,
    );
    // VPD: preserva o fator de calibracao observado (vpd_base / tetens_base) e aplica ao novo estado.
    let tetens_base = ml_disease::compute_vpd_kpa(base.temperature_c, base.relative_humidity_pct);
    let tetens_new = ml_disease::compute_vpd_kpa(s.temperature_c, s.relative_humidity_pct);
    let calib = if tetens_base > 0.011 && base.vpd_kpa > 0.0 {
        (base.vpd_kpa / tetens_base).clamp(0.25, 4.0)
    } else {
        1.0
    };
    s.vpd_kpa = round4(clamp_track(tetens_new * calib, 0.01, 8.0, "vpd_kpa", clamped));
    s.temperature_c = round2(s.temperature_c);
    s.relative_humidity_pct = round2(s.relative_humidity_pct);
    s.leaf_wetness_hours_72h = round2(s.leaf_wetness_hours_72h);
    s.precipitation_mm_72h = round2(s.precipitation_mm_72h);
    s.soil_moisture_pct = round2(s.soil_moisture_pct);
    s.ndvi_mean = round4(s.ndvi_mean);
    s.ndre_mean = round4(s.ndre_mean);
    s.prior_disease_pct = round2(s.prior_disease_pct);
    s
}

// ---------------------------------------------------------------------------------------------
// Guarda de dominio de treino (evita extrapolacao linear fora do historico)
// ---------------------------------------------------------------------------------------------

/// Largura do dominio seguro do modelo de produtividade: media ± K desvios-padrao do historico.
pub const TRAINING_DOMAIN_SIGMAS: f64 = 2.5;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DomainGuard {
    pub field: String,
    pub requested: f64,
    pub used: f64,
    pub train_low: f64,
    pub train_high: f64,
}

/// Recorta as variaveis do cenario ao dominio observado no treino (media ± 2,5 sigma), sem nunca
/// recortar alem do proprio valor de baseline (garante delta zero no cenario neutro).
/// O componente Ridge e linear: fora do historico ele extrapola sem limite, por isso o recorte.
pub fn guard_yield_domain(
    ym: &TrainedYieldModel,
    base: &YieldFeatureInput,
    scen: &YieldFeatureInput,
    guards: &mut Vec<DomainGuard>,
) -> YieldFeatureInput {
    let mut out = scen.clone();
    let k = TRAINING_DOMAIN_SIGMAS;
    // offset converte do espaco da feature para o valor bruto (ex.: anomalia de GDD + referencia da cultura)
    let mut guard = |field: &str, idx: usize, offset: f64, b: f64, s: f64| -> f64 {
        let lo = (offset + ym.scaler.means[idx] - k * ym.scaler.stds[idx]).min(b);
        let hi = (offset + ym.scaler.means[idx] + k * ym.scaler.stds[idx]).max(b);
        if s < lo || s > hi {
            let used = s.clamp(lo, hi);
            guards.push(DomainGuard {
                field: field.to_string(),
                requested: round4(s),
                used: round4(used),
                train_low: round4(lo),
                train_high: round4(hi),
            });
            used
        } else {
            s
        }
    };
    out.ndvi_mean = guard("ndvi_mean", 1, 0.0, base.ndvi_mean, scen.ndvi_mean);
    out.ndre_mean = guard("ndre_mean", 2, 0.0, base.ndre_mean, scen.ndre_mean);
    out.gdd_accumulated = guard("gdd_accumulated", 4, ml_yield::crop_gdd_reference(&base.crop_type), base.gdd_accumulated, scen.gdd_accumulated);
    out.rainfall_mm = guard("rainfall_mm", 5, 0.0, base.rainfall_mm, scen.rainfall_mm);
    out.disease_severity_pct = guard("disease_severity_pct", 7, 0.0, base.disease_severity_pct, scen.disease_severity_pct);
    out.soil_moisture_pct = guard("soil_moisture_pct", 9, 0.0, base.soil_moisture_pct, scen.soil_moisture_pct);
    out
}

// ---------------------------------------------------------------------------------------------
// Resultados
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DriverShift {
    pub feature_key: String,
    pub label: String,
    pub baseline_contribution_t_ha: f64,
    pub scenario_contribution_t_ha: f64,
    pub delta_t_ha: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct YieldScenarioOutcome {
    pub baseline_t_ha: f64,
    pub scenario_t_ha: f64,
    pub delta_t_ha: f64,
    pub delta_pct: f64,
    pub baseline_ci90_t_ha: [f64; 2],
    pub scenario_ci90_t_ha: [f64; 2],
    pub baseline_total_tons: Option<f64>,
    pub scenario_total_tons: Option<f64>,
    pub delta_tons: Option<f64>,
    pub price_brl_per_ton: f64,
    pub revenue_delta_brl: Option<f64>,
    pub scenario_confidence: String,
    pub driver_shifts: Vec<DriverShift>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiseaseScenarioOutcome {
    pub target: String,
    pub label: String,
    pub baseline_pct: f64,
    pub scenario_pct: f64,
    pub delta_pp: f64,
    pub baseline_risk: String,
    pub scenario_risk: String,
    pub baseline_alert: bool,
    pub scenario_alert: bool,
    pub alert_flip: String, // "novo_alerta" | "alerta_removido" | "sem_mudanca"
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SensitivityPoint {
    pub temperature_delta_c: f64,
    pub yield_t_ha: f64,
    pub mildio_pct: f64,
    pub sarna_pct: f64,
    pub deficit_hidrico_pct: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TornadoBar {
    pub lever: String,
    pub label: String,
    pub step_label: String,
    pub yield_low_t_ha: f64,
    pub yield_high_t_ha: f64,
    pub yield_swing_t_ha: f64,
    pub max_risk_low_pct: f64,
    pub max_risk_high_pct: f64,
    pub risk_swing_pp: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScenarioInputs {
    pub yield_baseline: YieldFeatureInput,
    pub yield_scenario: YieldFeatureInput,
    pub disease_baseline: DiseaseFeatureInput,
    pub disease_scenario: DiseaseFeatureInput,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ParcelWhatIfOutcome {
    pub parcel_id: Option<String>,
    pub parcel_code: Option<String>,
    pub parcel_name: Option<String>,
    pub crop_type: String,
    pub cultivar: String,
    pub area_ha: Option<f64>,
    #[serde(rename = "yield")]
    pub yield_outcome: YieldScenarioOutcome,
    pub disease: Vec<DiseaseScenarioOutcome>,
    pub highest_scenario_risk_target: String,
    pub highest_scenario_risk_pct: f64,
    pub clamped_fields: Vec<String>,
    pub domain_guarded: Vec<DomainGuard>,
    pub inputs: ScenarioInputs,
    pub sensitivity: Vec<SensitivityPoint>,
    pub tornado: Vec<TornadoBar>,
    pub recommendations: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FarmWhatIfSummary {
    pub parcels_simulated: usize,
    pub baseline_total_tons: f64,
    pub scenario_total_tons: f64,
    pub delta_tons: f64,
    pub delta_pct: f64,
    pub revenue_delta_brl: f64,
    pub new_alerts: usize,
    pub removed_alerts: usize,
    pub worst_parcel: Option<String>,
    pub worst_parcel_delta_pct: Option<f64>,
    pub highest_risk_parcel: Option<String>,
    pub highest_risk_pct: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WhatIfModelsInfo {
    pub yield_model_id: String,
    pub yield_cv_r2: f64,
    pub yield_cv_rmse_t_ha: f64,
    pub disease_model_id: String,
    pub disease_macro_roc_auc: f64,
    pub disease_macro_f1: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WhatIfResponse {
    pub scenario_key: String,
    pub scenario_label: String,
    pub deltas: ScenarioDeltas,
    pub farm: FarmWhatIfSummary,
    pub parcels: Vec<ParcelWhatIfOutcome>,
    pub models: WhatIfModelsInfo,
    pub compute_us: u64,
    pub run_id: Option<i64>,
}

fn disease_probs(pred: &ml_disease::ParcelDiseasePredictionOut) -> (f64, f64, f64) {
    let get = |k: &str| {
        pred.targets
            .iter()
            .find(|t| t.target == k)
            .map(|t| t.probability_pct)
            .unwrap_or(0.0)
    };
    (get("mildio"), get("sarna"), get("deficit_hidrico"))
}

fn max_risk(pred: &ml_disease::ParcelDiseasePredictionOut) -> f64 {
    pred.targets
        .iter()
        .map(|t| t.probability_pct)
        .fold(0.0_f64, f64::max)
}

pub fn default_price_for(crop_type: &str) -> f64 {
    if crop_type == "maca" {
        DEFAULT_PRICE_BRL_PER_TON_MACA
    } else {
        DEFAULT_PRICE_BRL_PER_TON_UVA
    }
}

struct LeverSpec {
    key: &'static str,
    label: &'static str,
    step_label: &'static str,
    apply: fn(&mut ScenarioDeltas, f64),
    step: f64,
}

fn lever_specs() -> Vec<LeverSpec> {
    vec![
        LeverSpec { key: "temperature_delta_c", label: "Temperatura", step_label: "±2 °C", step: 2.0, apply: |d, v| d.temperature_delta_c += v },
        LeverSpec { key: "humidity_delta_pct", label: "Umidade Relativa", step_label: "±10 pp", step: 10.0, apply: |d, v| d.humidity_delta_pct += v },
        LeverSpec { key: "rainfall_delta_pct", label: "Chuva", step_label: "±30%", step: 30.0, apply: |d, v| d.rainfall_delta_pct += v },
        LeverSpec { key: "leaf_wetness_delta_h", label: "Molhamento Foliar", step_label: "±12 h", step: 12.0, apply: |d, v| d.leaf_wetness_delta_h += v },
        LeverSpec { key: "soil_moisture_delta_pct", label: "Umidade do Solo", step_label: "±6 pp", step: 6.0, apply: |d, v| d.soil_moisture_delta_pct += v },
        LeverSpec { key: "chilling_hours_delta", label: "Horas de Frio", step_label: "±150 HF", step: 150.0, apply: |d, v| d.chilling_hours_delta += v },
        LeverSpec { key: "ndvi_delta", label: "Vigor (NDVI)", step_label: "±0,05", step: 0.05, apply: |d, v| d.ndvi_delta += v },
        LeverSpec { key: "disease_severity_delta_pct", label: "Severidade Foliar", step_label: "±3 pp", step: 3.0, apply: |d, v| d.disease_severity_delta_pct += v },
    ]
}

/// Avalia ambos os modelos para um conjunto de deltas (sem efeitos colaterais).
fn evaluate(
    ym: &TrainedYieldModel,
    ds: &TrainedDiseaseSuite,
    base_y: &YieldFeatureInput,
    base_d: &DiseaseFeatureInput,
    d: &ScenarioDeltas,
) -> Result<(f64, ml_disease::ParcelDiseasePredictionOut), String> {
    let mut scratch = Vec::new();
    let y_in = apply_to_yield(base_y, d, &mut scratch);
    let d_in = apply_to_disease(base_d, d, &mut scratch);
    let mut guards = Vec::new();
    let y_model = guard_yield_domain(ym, base_y, &y_in, &mut guards);
    let y = ym.predict(&y_model, None)?.predicted_yield_t_ha;
    let p = ds.predict(&d_in, None)?;
    Ok((y, p))
}

fn build_recommendations(
    crop_type: &str,
    yo: &YieldScenarioOutcome,
    dis: &[DiseaseScenarioOutcome],
    clamped: &[String],
) -> Vec<String> {
    let mut recs = Vec::new();
    if yo.delta_pct <= -10.0 {
        recs.push(format!(
            "Queda projetada de {:.1}% na produtividade ({:.2} → {:.2} t/ha): revisar carga de frutos, nutrição e plano de colheita.",
            yo.delta_pct.abs(),
            yo.baseline_t_ha,
            yo.scenario_t_ha
        ));
    } else if yo.delta_pct >= 8.0 {
        recs.push(format!(
            "Ganho projetado de {:.1}% ({:.2} t/ha): antecipar logística de colheita, caixas e mão de obra.",
            yo.delta_pct, yo.scenario_t_ha
        ));
    }
    for o in dis {
        if !(o.scenario_alert || o.scenario_pct >= 50.0) {
            continue;
        }
        let txt = match (o.target.as_str(), crop_type) {
            ("mildio", "uva") => format!(
                "Míldio sobe para {:.1}% ({:+.1} pp): programar fungicida preventivo na próxima janela antideriva e reforçar inspeção de folhas novas.",
                o.scenario_pct, o.delta_pp
            ),
            ("sarna", "maca") => format!(
                "Sarna sobe para {:.1}% ({:+.1} pp): acompanhar períodos de Mills e proteger brotações após chuva.",
                o.scenario_pct, o.delta_pp
            ),
            ("deficit_hidrico", _) => format!(
                "Déficit hídrico em {:.1}% ({:+.1} pp): ajustar lâmina de irrigação e monitorar umidade do solo diariamente.",
                o.scenario_pct, o.delta_pp
            ),
            _ => continue,
        };
        recs.push(txt);
    }
    if yo.scenario_confidence == "extrapolacao" {
        recs.push(
            "Cenário fora da faixa histórica de treino (alavancagem alta): tratar a previsão como tendência, não como valor exato."
                .to_string(),
        );
    }
    if !clamped.is_empty() {
        recs.push(format!(
            "Variáveis recortadas ao limite físico do modelo: {}.",
            clamped.join(", ")
        ));
    }
    if recs.is_empty() {
        recs.push("Cenário dentro da faixa de segurança: nenhuma intervenção adicional indicada.".to_string());
    }
    recs
}

/// Simula um cenario para um talhao (ou vetor customizado sem talhao).
#[allow(clippy::too_many_arguments)]
pub fn simulate_parcel(
    ym: &TrainedYieldModel,
    ds: &TrainedDiseaseSuite,
    parcel: Option<&Parcel>,
    base_y: &YieldFeatureInput,
    base_d: &DiseaseFeatureInput,
    d: &ScenarioDeltas,
    include_sensitivity: bool,
    price_override: Option<f64>,
) -> Result<ParcelWhatIfOutcome, String> {
    let mut clamped = Vec::new();
    let y_in = apply_to_yield(base_y, d, &mut clamped);
    let d_in = apply_to_disease(base_d, d, &mut clamped);

    let mut domain_guarded = Vec::new();
    let y_model = guard_yield_domain(ym, base_y, &y_in, &mut domain_guarded);
    let yb = ym.predict(base_y, parcel)?;
    let ys = ym.predict(&y_model, parcel)?;
    let db = ds.predict(base_d, parcel)?;
    let dsc = ds.predict(&d_in, parcel)?;

    let price = price_override
        .filter(|p| p.is_finite() && *p > 0.0)
        .unwrap_or_else(|| default_price_for(&base_y.crop_type));
    let delta_t = ys.predicted_yield_t_ha - yb.predicted_yield_t_ha;
    let delta_pct = if yb.predicted_yield_t_ha.abs() > 1e-9 {
        delta_t / yb.predicted_yield_t_ha * 100.0
    } else {
        0.0
    };
    let delta_tons = match (yb.predicted_total_tons, ys.predicted_total_tons) {
        (Some(a), Some(b)) => Some(round2(b - a)),
        _ => None,
    };

    let mut driver_shifts: Vec<DriverShift> = ys
        .feature_contributions
        .iter()
        .filter(|c| c.feature_key != "is_apple")
        .map(|sc| {
            let bc = yb
                .feature_contributions
                .iter()
                .find(|b| b.feature_key == sc.feature_key)
                .map(|b| b.total_contribution_t_ha)
                .unwrap_or(0.0);
            DriverShift {
                feature_key: sc.feature_key.clone(),
                label: sc.agronomic_label.clone(),
                baseline_contribution_t_ha: round4(bc),
                scenario_contribution_t_ha: round4(sc.total_contribution_t_ha),
                delta_t_ha: round4(sc.total_contribution_t_ha - bc),
            }
        })
        .filter(|s| s.delta_t_ha.abs() > 1e-4)
        .collect();
    driver_shifts.sort_by(|a, b| {
        b.delta_t_ha
            .abs()
            .partial_cmp(&a.delta_t_ha.abs())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    driver_shifts.truncate(6);

    let yield_outcome = YieldScenarioOutcome {
        baseline_t_ha: yb.predicted_yield_t_ha,
        scenario_t_ha: ys.predicted_yield_t_ha,
        delta_t_ha: round2(delta_t),
        delta_pct: round2(delta_pct),
        baseline_ci90_t_ha: [yb.ci90_low_t_ha, yb.ci90_high_t_ha],
        scenario_ci90_t_ha: [ys.ci90_low_t_ha, ys.ci90_high_t_ha],
        baseline_total_tons: yb.predicted_total_tons,
        scenario_total_tons: ys.predicted_total_tons,
        delta_tons,
        price_brl_per_ton: round2(price),
        revenue_delta_brl: delta_tons.map(|t| round2(t * price)),
        scenario_confidence: ys.confidence_level.clone(),
        driver_shifts,
    };

    let disease: Vec<DiseaseScenarioOutcome> = dsc
        .targets
        .iter()
        .map(|s| {
            let b = db.targets.iter().find(|t| t.target == s.target);
            let (bp, br, ba) = b
                .map(|t| (t.probability_pct, t.risk_level.clone(), t.alert_positive))
                .unwrap_or((0.0, "baixo".to_string(), false));
            let flip = match (ba, s.alert_positive) {
                (false, true) => "novo_alerta",
                (true, false) => "alerta_removido",
                _ => "sem_mudanca",
            };
            DiseaseScenarioOutcome {
                target: s.target.clone(),
                label: s.short_label_pt.clone(),
                baseline_pct: bp,
                scenario_pct: s.probability_pct,
                delta_pp: round2(s.probability_pct - bp),
                baseline_risk: br,
                scenario_risk: s.risk_level.clone(),
                baseline_alert: ba,
                scenario_alert: s.alert_positive,
                alert_flip: flip.to_string(),
            }
        })
        .collect();

    let mut sensitivity = Vec::new();
    let mut tornado = Vec::new();
    if include_sensitivity {
        for step in -4..=4 {
            let mut dd = d.clone();
            dd.temperature_delta_c = (d.temperature_delta_c + step as f64).clamp(-8.0, 8.0);
            let (y, p) = evaluate(ym, ds, base_y, base_d, &dd)?;
            let (m, s, w) = disease_probs(&p);
            sensitivity.push(SensitivityPoint {
                temperature_delta_c: round2(dd.temperature_delta_c),
                yield_t_ha: y,
                mildio_pct: m,
                sarna_pct: s,
                deficit_hidrico_pct: w,
            });
        }
        for lever in lever_specs() {
            let mut lo = d.clone();
            (lever.apply)(&mut lo, -lever.step);
            let mut hi = d.clone();
            (lever.apply)(&mut hi, lever.step);
            let (y_lo, p_lo) = evaluate(ym, ds, base_y, base_d, &lo)?;
            let (y_hi, p_hi) = evaluate(ym, ds, base_y, base_d, &hi)?;
            let r_lo = max_risk(&p_lo);
            let r_hi = max_risk(&p_hi);
            tornado.push(TornadoBar {
                lever: lever.key.to_string(),
                label: lever.label.to_string(),
                step_label: lever.step_label.to_string(),
                yield_low_t_ha: y_lo,
                yield_high_t_ha: y_hi,
                yield_swing_t_ha: round2((y_hi - y_lo).abs()),
                max_risk_low_pct: r_lo,
                max_risk_high_pct: r_hi,
                risk_swing_pp: round2((r_hi - r_lo).abs()),
            });
        }
        tornado.sort_by(|a, b| {
            b.yield_swing_t_ha
                .partial_cmp(&a.yield_swing_t_ha)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    }

    let mut recommendations = build_recommendations(&base_y.crop_type, &yield_outcome, &disease, &clamped);
    if !domain_guarded.is_empty() {
        let names: Vec<&str> = domain_guarded.iter().map(|g| g.field.as_str()).collect();
        recommendations.push(format!(
            "Variáveis além do histórico de treino limitadas a média ± {TRAINING_DOMAIN_SIGMAS} desvios para evitar extrapolação: {}.",
            names.join(", ")
        ));
    }

    Ok(ParcelWhatIfOutcome {
        parcel_id: parcel.map(|p| p.id.clone()),
        parcel_code: parcel.map(|p| p.code.clone()),
        parcel_name: parcel.map(|p| p.name.clone()),
        crop_type: base_y.crop_type.clone(),
        cultivar: base_y.cultivar.clone(),
        area_ha: parcel.map(|p| p.area_ha),
        yield_outcome,
        disease,
        highest_scenario_risk_target: dsc.highest_risk_target.clone(),
        highest_scenario_risk_pct: dsc.highest_probability_pct,
        clamped_fields: clamped,
        domain_guarded,
        inputs: ScenarioInputs {
            yield_baseline: base_y.clone(),
            yield_scenario: y_in,
            disease_baseline: base_d.clone(),
            disease_scenario: d_in,
        },
        sensitivity,
        tornado,
        recommendations,
    })
}

pub fn summarize_farm(outcomes: &[ParcelWhatIfOutcome]) -> FarmWhatIfSummary {
    let mut base_t = 0.0;
    let mut scen_t = 0.0;
    let mut rev = 0.0;
    let mut new_alerts = 0;
    let mut removed = 0;
    let mut worst: Option<(String, f64)> = None;
    let mut risk: Option<(String, f64)> = None;
    for o in outcomes {
        base_t += o.yield_outcome.baseline_total_tons.unwrap_or(0.0);
        scen_t += o.yield_outcome.scenario_total_tons.unwrap_or(0.0);
        rev += o.yield_outcome.revenue_delta_brl.unwrap_or(0.0);
        new_alerts += o.disease.iter().filter(|d| d.alert_flip == "novo_alerta").count();
        removed += o.disease.iter().filter(|d| d.alert_flip == "alerta_removido").count();
        let name = o
            .parcel_code
            .clone()
            .or_else(|| o.parcel_id.clone())
            .unwrap_or_else(|| "vetor_customizado".to_string());
        if worst.as_ref().is_none_or(|(_, v)| o.yield_outcome.delta_pct < *v) {
            worst = Some((name.clone(), o.yield_outcome.delta_pct));
        }
        if risk.as_ref().is_none_or(|(_, v)| o.highest_scenario_risk_pct > *v) {
            risk = Some((
                format!("{name} ({})", o.highest_scenario_risk_target),
                o.highest_scenario_risk_pct,
            ));
        }
    }
    let delta = scen_t - base_t;
    FarmWhatIfSummary {
        parcels_simulated: outcomes.len(),
        baseline_total_tons: round2(base_t),
        scenario_total_tons: round2(scen_t),
        delta_tons: round2(delta),
        delta_pct: if base_t > 1e-9 { round2(delta / base_t * 100.0) } else { 0.0 },
        revenue_delta_brl: round2(rev),
        new_alerts,
        removed_alerts: removed,
        worst_parcel: worst.as_ref().map(|(n, _)| n.clone()),
        worst_parcel_delta_pct: worst.map(|(_, v)| v),
        highest_risk_parcel: risk.as_ref().map(|(n, _)| n.clone()),
        highest_risk_pct: risk.map(|(_, v)| v).unwrap_or(0.0),
    }
}

pub fn models_info(ym: &TrainedYieldModel, ds: &TrainedDiseaseSuite) -> WhatIfModelsInfo {
    WhatIfModelsInfo {
        yield_model_id: ym.model_id.clone(),
        yield_cv_r2: ym.cv_metrics.r2,
        yield_cv_rmse_t_ha: ym.cv_metrics.rmse_t_ha,
        disease_model_id: ds.model_id.clone(),
        disease_macro_roc_auc: ds.macro_roc_auc,
        disease_macro_f1: ds.macro_f1,
    }
}

// ---------------------------------------------------------------------------------------------
// Catalogo de modelos
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MetricKv {
    pub label: String,
    pub value: f64,
}

fn kv(label: &str, value: f64) -> MetricKv {
    MetricKv {
        label: label.to_string(),
        value,
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModelCatalogEntry {
    pub key: String,
    pub family: String, // "regressao" | "classificacao" | "visao"
    pub task: String,
    pub algorithm: String,
    pub engine: String,
    pub status: String,
    pub model_id: String,
    pub trained_at: String,
    pub train_elapsed_ms: f64,
    pub sample_count: usize,
    pub feature_count: usize,
    pub primary_metric: String,
    pub primary_value: f64,
    pub metrics: Vec<MetricKv>,
    pub quality_grade: String,
    pub quality_note: String,
    pub top_features: Vec<MetricKv>,
    pub endpoints: Vec<String>,
    pub mcp_tools: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OnnxCatalogInfo {
    pub compiled_with_onnx: bool,
    pub model_present: bool,
    pub model_valid: bool,
    pub model_path: String,
    pub execution_provider: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModelCatalogSummary {
    pub total_models: usize,
    pub trained_models: usize,
    pub grade_a_count: usize,
    pub best_regression_r2: f64,
    pub macro_classification_auc: f64,
    pub total_training_samples: usize,
    pub total_train_ms: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModelCatalog {
    pub generated_at: String,
    pub engine: String,
    pub summary: ModelCatalogSummary,
    pub models: Vec<ModelCatalogEntry>,
    pub presets: Vec<ScenarioPreset>,
}

/// Nota de qualidade para regressao com base no R2 out-of-fold.
pub fn regression_grade(r2: f64) -> (&'static str, &'static str) {
    if r2 >= 0.90 {
        ("A", "Excelente: explica >= 90% da variância fora da amostra.")
    } else if r2 >= 0.75 {
        ("B", "Bom: adequado para planejamento, revisar com mais safras.")
    } else if r2 >= 0.50 {
        ("C", "Moderado: usar como tendência; ampliar histórico.")
    } else {
        ("D", "Fraco: dados insuficientes ou ruidosos; não usar para decisão.")
    }
}

/// Nota de qualidade para classificacao com base em ROC-AUC e F1 out-of-fold.
pub fn classification_grade(auc: f64, f1: f64) -> (&'static str, &'static str) {
    if auc >= 0.90 && f1 >= 0.80 {
        ("A", "Excelente discriminação e equilíbrio precisão/recall.")
    } else if auc >= 0.80 && f1 >= 0.65 {
        ("B", "Boa discriminação; calibrar limiar conforme custo de falso alarme.")
    } else if auc >= 0.70 {
        ("C", "Discriminação moderada; registrar mais observações rotuladas.")
    } else {
        ("D", "Discriminação fraca; não usar para alerta automático.")
    }
}

pub fn build_model_catalog(
    ym: &TrainedYieldModel,
    ds: &TrainedDiseaseSuite,
    onnx: Option<&OnnxCatalogInfo>,
) -> ModelCatalog {
    let mut models = Vec::new();
    let top_yield: Vec<MetricKv> = ym
        .feature_importance
        .iter()
        .take(5)
        .map(|f| kv(&f.agronomic_label, f.combined_importance_pct))
        .collect();

    for row in &ym.model_comparison {
        let (grade, note) = regression_grade(row.r2);
        let (key, algorithm) = match row.model_name.as_str() {
            n if n.contains("ridge") && !n.contains("gbds") => ("produtividade_ridge", "Regressão Ridge L2 (Gauss-Jordan exato)"),
            n if n.contains("gbds") && !n.contains("ridge") => ("produtividade_gbds", "Gradient Boosted Decision Stumps"),
            _ => ("produtividade_hibrido", "Ensemble Ridge L2 + GBDS residual"),
        };
        models.push(ModelCatalogEntry {
            key: key.to_string(),
            family: "regressao".to_string(),
            task: "Produtividade da safra (t/ha) com IC 90% conformal".to_string(),
            algorithm: algorithm.to_string(),
            engine: "Rust puro (sem dependências de ML)".to_string(),
            status: if row.is_selected { "em_producao" } else { "comparativo" }.to_string(),
            model_id: ym.model_id.clone(),
            trained_at: ym.trained_at.clone(),
            train_elapsed_ms: ym.train_elapsed_ms,
            sample_count: ym.sample_count,
            feature_count: ml_yield::FEATURE_COUNT,
            primary_metric: "R² (5-fold OOF)".to_string(),
            primary_value: row.r2,
            metrics: vec![
                kv("R²", row.r2),
                kv("MAE (t/ha)", row.mae_t_ha),
                kv("RMSE (t/ha)", row.rmse_t_ha),
                kv("MAPE (%)", row.mape_pct),
            ],
            quality_grade: grade.to_string(),
            quality_note: note.to_string(),
            top_features: top_yield.clone(),
            endpoints: vec![
                "POST /api/v1/ml/yield/train".to_string(),
                "GET|POST /api/v1/ml/yield/predict".to_string(),
                "POST /api/v1/ml/import-history-csv".to_string(),
            ],
            mcp_tools: vec![
                "prever_produtividade_ml".to_string(),
                "treinar_modelo_produtividade_ml".to_string(),
            ],
        });
    }

    for c in &ds.classifiers {
        let m = &c.cv_metrics;
        let (grade, note) = classification_grade(m.roc_auc, m.f1_score);
        models.push(ModelCatalogEntry {
            key: format!("doenca_{}", c.target_key),
            family: "classificacao".to_string(),
            task: c.label_pt.clone(),
            algorithm: "Regressão Logística L2 (IRLS) + Calibração de Platt OOF".to_string(),
            engine: "Rust puro (sem dependências de ML)".to_string(),
            status: "em_producao".to_string(),
            model_id: ds.model_id.clone(),
            trained_at: ds.trained_at.clone(),
            train_elapsed_ms: ds.train_elapsed_ms,
            sample_count: m.sample_count,
            feature_count: ml_disease::DISEASE_FEATURE_COUNT,
            primary_metric: "ROC-AUC (OOF)".to_string(),
            primary_value: m.roc_auc,
            metrics: vec![
                kv("ROC-AUC", m.roc_auc),
                kv("F1", m.f1_score),
                kv("Precision", m.precision),
                kv("Recall", m.recall),
                kv("Brier calibrado", m.brier_score_calibrated),
                kv("Prevalência (%)", m.prevalence_pct),
            ],
            quality_grade: grade.to_string(),
            quality_note: note.to_string(),
            top_features: c
                .feature_importance
                .iter()
                .take(5)
                .map(|f| kv(&f.label, f.importance_pct))
                .collect(),
            endpoints: vec![
                "POST /api/v1/ml/train-disease".to_string(),
                "GET|POST /api/v1/ml/predict-disease".to_string(),
                "GET|POST /api/v1/ml/disease/observations".to_string(),
            ],
            mcp_tools: vec![
                "prever_risco_doencas_ml".to_string(),
                "treinar_modelo_doencas_ml".to_string(),
            ],
        });
    }

    if let Some(o) = onnx {
        let loaded = o.model_present && o.model_valid && o.compiled_with_onnx;
        models.push(ModelCatalogEntry {
            key: "visao_yolov8_onnx".to_string(),
            family: "visao".to_string(),
            task: "Detecção de cachos/frutos e lesões foliares (YOLOv8 [1,5,8400])".to_string(),
            algorithm: "YOLOv8 via ONNX Runtime (crate ort) + NMS IoU".to_string(),
            engine: if o.compiled_with_onnx {
                format!("ONNX Runtime ({})", o.execution_provider)
            } else {
                "Fallback determinístico Rust (binário sem feature onnx)".to_string()
            },
            status: if loaded { "em_producao" } else { "fallback" }.to_string(),
            model_id: o.model_path.clone(),
            trained_at: String::new(),
            train_elapsed_ms: 0.0,
            sample_count: 0,
            feature_count: 0,
            primary_metric: "Modelo carregado".to_string(),
            primary_value: if loaded { 1.0 } else { 0.0 },
            metrics: vec![
                kv("Arquivo presente", if o.model_present { 1.0 } else { 0.0 }),
                kv("Cabeçalho ONNX válido", if o.model_valid { 1.0 } else { 0.0 }),
            ],
            quality_grade: if loaded { "A" } else { "N/D" }.to_string(),
            quality_note: if loaded {
                "Modelo neural carregado e pronto para inferência.".to_string()
            } else {
                "Sem modelo .onnx carregado: análises de visão usam o fallback determinístico.".to_string()
            },
            top_features: Vec::new(),
            endpoints: vec![
                "POST /api/v1/vision/analyze".to_string(),
                "GET /api/v1/vision/onnx/status".to_string(),
            ],
            mcp_tools: vec!["diagnosticar_motor_onnx".to_string()],
        });
    }

    let trained = models.iter().filter(|m| m.status != "fallback").count();
    let summary = ModelCatalogSummary {
        total_models: models.len(),
        trained_models: trained,
        grade_a_count: models.iter().filter(|m| m.quality_grade == "A").count(),
        best_regression_r2: ym
            .model_comparison
            .iter()
            .map(|r| r.r2)
            .fold(f64::NEG_INFINITY, f64::max)
            .max(ym.cv_metrics.r2),
        macro_classification_auc: ds.macro_roc_auc,
        total_training_samples: ym.sample_count + ds.sample_count,
        total_train_ms: round4(ym.train_elapsed_ms + ds.train_elapsed_ms),
    };

    ModelCatalog {
        generated_at: chrono::Utc::now().to_rfc3339(),
        engine: "VitiField ML Lab (Rust puro)".to_string(),
        summary,
        models,
        presets: scenario_presets(),
    }
}

// ---------------------------------------------------------------------------------------------
// Integracao com o banco (entradas ao vivo e treino)
// ---------------------------------------------------------------------------------------------

/// Vetor de produtividade ao vivo de um talhao (visao + IoT + ultima safra).
pub fn live_yield_input(db: &Database, parcel: &Parcel) -> Result<YieldFeatureInput, String> {
    let latest_vis = db
        .list_vision_logs_filtered(Some(&parcel.id), 1)
        .ok()
        .and_then(|v| v.into_iter().next())
        .map(|l| l.clusters_per_plant)
        .filter(|&c| c > 0.5);
    let latest_soil = db
        .list_iot(50)
        .ok()
        .and_then(|v| v.into_iter().find(|r| r.parcel_id == parcel.id))
        .map(|r| r.soil_moisture_pct);
    let latest_hist = db
        .list_harvest_history(Some(&parcel.id), None, 1)
        .ok()
        .and_then(|v| v.into_iter().next());
    ml_yield::build_live_feature_input_for_parcel(parcel, latest_vis, latest_soil, latest_hist.as_ref(), None)
}

/// Vetor epidemiologico 72h ao vivo de um talhao (IoT + visao + cadastro).
pub fn live_disease_input(db: &Database, parcel: &Parcel) -> Result<DiseaseFeatureInput, String> {
    let recent_iot = db.list_iot(100).unwrap_or_default();
    let latest_vis = db
        .list_vision_logs_filtered(Some(&parcel.id), 1)
        .ok()
        .and_then(|v| v.into_iter().next())
        .map(|l| l.canopy_severity_pct);
    ml_disease::build_live_disease_input_for_parcel(parcel, &recent_iot, latest_vis, None)
}

/// Treina ambos os motores a partir do banco (usado por MCP e pelo re-treino em lote).
pub fn train_models_from_db(db: &Database) -> Result<(TrainedYieldModel, TrainedDiseaseSuite), String> {
    let records = db.list_harvest_history(None, None, 5000)?;
    let parcels = db.list_parcels()?;
    let ym = ml_yield::train_yield_model(&records, &parcels, &ml_yield::YieldTrainingConfig::default())?;
    let obs = db.list_disease_observations(None, None, 5000)?;
    let ds = ml_disease::train_disease_suite(&obs, &ml_disease::DiseaseTrainingConfig::default())?;
    Ok((ym, ds))
}

/// Executa a simulacao completa (um talhao ou fazenda inteira) a partir do banco.
pub fn run_what_if(
    db: &Database,
    ym: &TrainedYieldModel,
    ds: &TrainedDiseaseSuite,
    req: &WhatIfRequest,
) -> Result<WhatIfResponse, WhatIfError> {
    let t0 = Instant::now();
    let (key, label, deltas) = resolve_scenario(req).map_err(WhatIfError::BadRequest)?;
    if let Some(p) = req.price_brl_per_ton {
        if !p.is_finite() || p <= 0.0 || p > 100_000.0 {
            return Err(WhatIfError::BadRequest(
                "price_brl_per_ton deve estar entre 0 e 100000 R$/t.".to_string(),
            ));
        }
    }
    let include_sens = req.include_sensitivity.unwrap_or(true);
    let parcels: Vec<Parcel> = match req.parcel_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(pid) => vec![db
            .get_parcel(pid)
            .map_err(WhatIfError::Internal)?
            .ok_or_else(|| WhatIfError::NotFound(format!("Parcela '{pid}' nao encontrada.")))?],
        None => db.list_parcels().map_err(WhatIfError::Internal)?,
    };
    if parcels.is_empty() {
        return Err(WhatIfError::NotFound("Nenhuma parcela cadastrada para simular.".to_string()));
    }
    let mut outcomes = Vec::with_capacity(parcels.len());
    for p in &parcels {
        let by = live_yield_input(db, p).map_err(WhatIfError::BadRequest)?;
        let bd = live_disease_input(db, p).map_err(WhatIfError::BadRequest)?;
        let o = simulate_parcel(ym, ds, Some(p), &by, &bd, &deltas, include_sens, req.price_brl_per_ton)
            .map_err(WhatIfError::BadRequest)?;
        outcomes.push(o);
    }
    let farm = summarize_farm(&outcomes);
    Ok(WhatIfResponse {
        scenario_key: key,
        scenario_label: label,
        deltas,
        farm,
        parcels: outcomes,
        models: models_info(ym, ds),
        compute_us: t0.elapsed().as_micros() as u64,
        run_id: None,
    })
}

#[derive(Debug)]
pub enum WhatIfError {
    BadRequest(String),
    NotFound(String),
    Internal(String),
}

impl std::fmt::Display for WhatIfError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WhatIfError::BadRequest(m) | WhatIfError::NotFound(m) | WhatIfError::Internal(m) => {
                write!(f, "{m}")
            }
        }
    }
}

/// Linha persistida do historico de simulacoes (tabela `ml_whatif_runs`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WhatIfRunOut {
    pub id: i64,
    pub scenario_key: String,
    pub scenario_label: String,
    pub parcel_scope: String,
    pub deltas: serde_json::Value,
    pub baseline_total_tons: f64,
    pub scenario_total_tons: f64,
    pub delta_pct: f64,
    pub revenue_delta_brl: f64,
    pub highest_risk_parcel: String,
    pub highest_risk_pct: f64,
    pub new_alerts: i64,
    pub compute_us: i64,
    pub actor: String,
    pub created_at: String,
}

// ---------------------------------------------------------------------------------------------
// Testes
// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (Database, TrainedYieldModel, TrainedDiseaseSuite) {
        let db = Database::open_in_memory().expect("db memoria");
        let (ym, ds) = train_models_from_db(&db).expect("treino");
        (db, ym, ds)
    }

    #[test]
    fn neutral_scenario_reproduces_baseline_exactly() {
        let (db, ym, ds) = setup();
        let p = db.get_parcel("p1").unwrap().unwrap();
        let by = live_yield_input(&db, &p).unwrap();
        let bd = live_disease_input(&db, &p).unwrap();
        let d = ScenarioDeltas::default();
        assert!(d.is_neutral());
        let o = simulate_parcel(&ym, &ds, Some(&p), &by, &bd, &d, true, None).unwrap();
        assert!(o.yield_outcome.delta_t_ha.abs() < 1e-9, "{:?}", o.yield_outcome);
        for dis in &o.disease {
            assert!(dis.delta_pp.abs() < 0.02, "{dis:?}");
            assert_eq!(dis.alert_flip, "sem_mudanca");
        }
        assert!(o.clamped_fields.is_empty());
        assert_eq!(o.sensitivity.len(), 9);
        assert_eq!(o.tornado.len(), 8);
        // A curva de sensibilidade em delta 0 coincide com o baseline
        let mid = o.sensitivity.iter().find(|s| s.temperature_delta_c == 0.0).unwrap();
        assert!((mid.yield_t_ha - o.yield_outcome.baseline_t_ha).abs() < 1e-9);
    }

    #[test]
    fn gdd_and_vpd_are_physically_coupled_to_temperature() {
        let (db, _ym, _ds) = setup();
        let p = db.get_parcel("p2").unwrap().unwrap();
        let by = live_yield_input(&db, &p).unwrap();
        let bd = live_disease_input(&db, &p).unwrap();
        let d = ScenarioDeltas { temperature_delta_c: 2.0, season_days: 150.0, ..Default::default() };
        let mut cl = Vec::new();
        let ys = apply_to_yield(&by, &d, &mut cl);
        let expected = by.gdd_accumulated + 2.0 * 150.0 * GDD_EFFECTIVE_DAY_FACTOR;
        assert!((ys.gdd_accumulated - expected.clamp(100.0, 4500.0)).abs() < 0.011);
        let ds_in = apply_to_disease(&bd, &d, &mut cl);
        assert!(ds_in.vpd_kpa > bd.vpd_kpa, "VPD deve subir com +2 C a UR constante");
        // Umidade maior reduz VPD
        let d2 = ScenarioDeltas { humidity_delta_pct: 10.0, ..Default::default() };
        let wet = apply_to_disease(&bd, &d2, &mut cl);
        assert!(wet.vpd_kpa < bd.vpd_kpa);
    }

    #[test]
    fn rainy_spring_raises_mildew_and_drought_raises_water_deficit() {
        let (db, ym, ds) = setup();
        let p = db.get_parcel("p1").unwrap().unwrap();
        let by = live_yield_input(&db, &p).unwrap();
        let bd = live_disease_input(&db, &p).unwrap();
        let rainy = find_preset("primavera_chuvosa").unwrap().deltas;
        let dry = find_preset("seca_prolongada").unwrap().deltas;
        let o_r = simulate_parcel(&ym, &ds, Some(&p), &by, &bd, &rainy, false, None).unwrap();
        let o_d = simulate_parcel(&ym, &ds, Some(&p), &by, &bd, &dry, false, None).unwrap();
        let get = |o: &ParcelWhatIfOutcome, k: &str| o.disease.iter().find(|x| x.target == k).unwrap().clone();
        assert!(get(&o_r, "mildio").delta_pp > 0.0, "{:?}", get(&o_r, "mildio"));
        assert!(get(&o_d, "deficit_hidrico").delta_pp > 0.0, "{:?}", get(&o_d, "deficit_hidrico"));
        assert!(get(&o_d, "mildio").scenario_pct < get(&o_r, "mildio").scenario_pct);
        assert!(o_r.sensitivity.is_empty() && o_r.tornado.is_empty());
    }

    #[test]
    fn extreme_values_are_clamped_and_reported() {
        let (db, ym, ds) = setup();
        let p = db.get_parcel("p3").unwrap().unwrap();
        let by = live_yield_input(&db, &p).unwrap();
        let bd = live_disease_input(&db, &p).unwrap();
        let d = ScenarioDeltas {
            humidity_delta_pct: 50.0,
            leaf_wetness_delta_h: 72.0,
            ndvi_delta: 0.5,
            ..Default::default()
        };
        let o = simulate_parcel(&ym, &ds, Some(&p), &by, &bd, &d, false, None).unwrap();
        assert!(o.clamped_fields.iter().any(|c| c == "relative_humidity_pct"));
        assert!(o.clamped_fields.iter().any(|c| c == "leaf_wetness_hours_72h"));
        assert!(o.inputs.disease_scenario.relative_humidity_pct <= 100.0);
        assert!(o.inputs.yield_scenario.ndvi_mean <= 0.99);
        assert!(o.recommendations.iter().any(|r| r.contains("recortadas")));
    }

    #[test]
    fn resolve_scenario_validates_and_merges_overrides() {
        let req = WhatIfRequest {
            preset: Some("onda-calor".into()),
            temperature_delta_c: Some(5.0),
            ..Default::default()
        };
        let (key, label, d) = resolve_scenario(&req).unwrap();
        assert_eq!(key, "onda_calor");
        assert!(label.contains("ajustado"));
        assert_eq!(d.temperature_delta_c, 5.0);
        assert_eq!(d.rainfall_delta_pct, -40.0);

        let bad = WhatIfRequest { temperature_delta_c: Some(12.0), ..Default::default() };
        assert!(resolve_scenario(&bad).unwrap_err().contains("temperature_delta_c"));
        let nan = WhatIfRequest { rainfall_delta_pct: Some(f64::NAN), ..Default::default() };
        assert!(resolve_scenario(&nan).is_err());
        let unknown = WhatIfRequest { preset: Some("furacao".into()), ..Default::default() };
        assert!(resolve_scenario(&unknown).unwrap_err().contains("desconhecido"));
    }

    #[test]
    fn farm_run_aggregates_tons_and_revenue_consistently() {
        let (db, ym, ds) = setup();
        let req = WhatIfRequest { preset: Some("seca_prolongada".into()), include_sensitivity: Some(false), ..Default::default() };
        let r = run_what_if(&db, &ym, &ds, &req).unwrap();
        assert_eq!(r.parcels.len(), 5);
        let sum_delta: f64 = r.parcels.iter().filter_map(|p| p.yield_outcome.delta_tons).sum();
        assert!((sum_delta - r.farm.delta_tons).abs() < 0.06, "{sum_delta} vs {}", r.farm.delta_tons);
        let sum_rev: f64 = r.parcels.iter().filter_map(|p| p.yield_outcome.revenue_delta_brl).sum();
        assert!((sum_rev - r.farm.revenue_delta_brl).abs() < 1.0);
        assert!(r.farm.worst_parcel.is_some());
        // Precos diferenciados por cultura
        let uva = r.parcels.iter().find(|p| p.crop_type == "uva").unwrap();
        let maca = r.parcels.iter().find(|p| p.crop_type == "maca").unwrap();
        assert_eq!(uva.yield_outcome.price_brl_per_ton, DEFAULT_PRICE_BRL_PER_TON_UVA);
        assert_eq!(maca.yield_outcome.price_brl_per_ton, DEFAULT_PRICE_BRL_PER_TON_MACA);
    }

    #[test]
    fn run_what_if_maps_errors_to_http_classes() {
        let (db, ym, ds) = setup();
        let nf = WhatIfRequest { parcel_id: Some("nao-existe".into()), ..Default::default() };
        assert!(matches!(run_what_if(&db, &ym, &ds, &nf), Err(WhatIfError::NotFound(_))));
        let bad = WhatIfRequest { price_brl_per_ton: Some(-5.0), ..Default::default() };
        assert!(matches!(run_what_if(&db, &ym, &ds, &bad), Err(WhatIfError::BadRequest(_))));
    }

    #[test]
    fn catalog_contains_all_models_with_grades() {
        let (_db, ym, ds) = setup();
        let onnx = OnnxCatalogInfo {
            compiled_with_onnx: false,
            model_present: false,
            model_valid: false,
            model_path: "models/vitifield_yolov8n.onnx".into(),
            execution_provider: "cpu".into(),
        };
        let cat = build_model_catalog(&ym, &ds, Some(&onnx));
        assert_eq!(cat.models.len(), ym.model_comparison.len() + 3 + 1);
        assert!(cat.models.iter().any(|m| m.key == "doenca_mildio"));
        assert!(cat.models.iter().any(|m| m.key == "produtividade_hibrido" && m.status == "em_producao"));
        let vis = cat.models.iter().find(|m| m.key == "visao_yolov8_onnx").unwrap();
        assert_eq!(vis.status, "fallback");
        assert_eq!(cat.summary.trained_models, cat.models.len() - 1);
        assert!(cat.summary.best_regression_r2 > 0.9);
        assert_eq!(cat.presets.len(), 6);
        for m in cat.models.iter().filter(|m| m.family != "visao") {
            assert!(["A", "B", "C", "D"].contains(&m.quality_grade.as_str()));
        }
    }

    #[test]
    fn domain_guard_bounds_extrapolation_and_keeps_neutral_exact() {
        let (db, ym, ds) = setup();
        let p = db.get_parcel("p1").unwrap().unwrap();
        let by = live_yield_input(&db, &p).unwrap();
        let bd = live_disease_input(&db, &p).unwrap();
        // Neutro: nenhuma guarda
        let mut g0 = Vec::new();
        let same = guard_yield_domain(&ym, &by, &by, &mut g0);
        assert!(g0.is_empty());
        assert_eq!(same.gdd_accumulated, by.gdd_accumulated);
        // +8 C durante 365 dias => GDD muito acima do historico: guarda ativa e limita o valor usado
        let d = ScenarioDeltas { temperature_delta_c: 8.0, season_days: 365.0, ..Default::default() };
        let o = simulate_parcel(&ym, &ds, Some(&p), &by, &bd, &d, false, None).unwrap();
        let g = o.domain_guarded.iter().find(|g| g.field == "gdd_accumulated").expect("guarda GDD");
        assert!(g.requested > g.used && (g.used - g.train_high).abs() < 1e-6);
        assert!(g.train_high >= by.gdd_accumulated);
        // O pedido fisico permanece visivel nas entradas (transparencia)
        assert!((o.inputs.yield_scenario.gdd_accumulated - g.requested).abs() < 0.01);
        assert!(o.recommendations.iter().any(|r| r.contains("histórico de treino")));
        // Com a guarda, o resultado coincide com a previsao no limite do dominio
        let mut at_edge = o.inputs.yield_scenario.clone();
        at_edge.gdd_accumulated = g.used;
        let mut g2 = Vec::new();
        let at_edge = guard_yield_domain(&ym, &by, &at_edge, &mut g2);
        let edge_pred = ym.predict(&at_edge, Some(&p)).unwrap().predicted_yield_t_ha;
        assert!((edge_pred - o.yield_outcome.scenario_t_ha).abs() < 1e-9);
    }

    #[test]
    fn short_events_dilute_season_averages_but_not_72h_window() {
        let (db, _ym, _ds) = setup();
        let p = db.get_parcel("p2").unwrap().unwrap();
        let by = live_yield_input(&db, &p).unwrap();
        let bd = live_disease_input(&db, &p).unwrap();
        let heat = find_preset("onda_calor").unwrap().deltas; // 21 dias, chuva -40%
        let mut cl = Vec::new();
        let ys = apply_to_yield(&by, &heat, &mut cl);
        let ds_in = apply_to_disease(&bd, &heat, &mut cl);
        let frac = 21.0 / SEASON_REFERENCE_DAYS;
        assert!((ys.rainfall_mm - by.rainfall_mm * (1.0 - 0.40 * frac)).abs() < 0.011);
        assert!((ys.soil_moisture_pct - (by.soil_moisture_pct - 8.0 * frac)).abs() < 0.011);
        assert!((ds_in.precipitation_mm_72h - bd.precipitation_mm_72h * 0.60).abs() < 0.011);
        assert!((ds_in.soil_moisture_pct - (bd.soil_moisture_pct - 8.0)).abs() < 0.011);
        // Estacao inteira (>= 150 dias) aplica o delta integral
        let full = ScenarioDeltas { rainfall_delta_pct: -40.0, season_days: 200.0, ..Default::default() };
        let yf = apply_to_yield(&by, &full, &mut cl);
        assert!((yf.rainfall_mm - by.rainfall_mm * 0.60).abs() < 0.011);
    }

    #[test]
    fn presets_carry_realistic_event_durations() {
        let dur = |k: &str| find_preset(k).unwrap().deltas.season_days;
        assert_eq!(dur("onda_calor"), 21.0);
        assert_eq!(dur("geada_tardia"), 7.0);
        assert_eq!(dur("seca_prolongada"), 60.0);
        assert_eq!(dur("baseline"), 150.0);
        for p in scenario_presets() {
            p.deltas.validate().unwrap();
        }
    }

    #[test]
    fn grade_thresholds_are_monotonic() {
        assert_eq!(regression_grade(0.95).0, "A");
        assert_eq!(regression_grade(0.80).0, "B");
        assert_eq!(regression_grade(0.60).0, "C");
        assert_eq!(regression_grade(0.10).0, "D");
        assert_eq!(classification_grade(0.95, 0.9).0, "A");
        assert_eq!(classification_grade(0.85, 0.7).0, "B");
        assert_eq!(classification_grade(0.75, 0.2).0, "C");
        assert_eq!(classification_grade(0.55, 0.9).0, "D");
    }
}
