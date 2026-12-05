//! Sprint AI-8 (v6.8.0): Deteccao nao-supervisionada de anomalias em sensores IoT e clima.
//!
//! Detectores 100% Rust, sem rotulos de treino:
//! - **Faixa plausivel**: valores fisicamente impossiveis para clima temperado de altitude.
//! - **Z-score robusto (MAD)**: `z = 0,6745 (x - mediana) / MAD` (Iglewicz & Hoaglin), limiar padrao 3,5;
//!   se MAD = 0 usa `1,253314 x desvio absoluto medio`.
//! - **Pico irreal / salto em degrau**: taxa de variacao por hora acima do limite fisico da variavel;
//!   pico quando o sinal vai e volta, degrau quando muda de patamar e permanece.
//! - **Sensor congelado**: sequencia de leituras identicas mais longa que o permitido.
//! - **Deriva**: residuo da estacao contra o consenso (mediana horaria) das demais estacoes, com
//!   inclinacao de Theil-Sen e tau de Kendall (tendencia monotona do residuo ao longo do tempo).
//! - **Lacuna de transmissao**: intervalo entre leituras muito maior que a cadencia nominal.
//!
//! Cada estacao (talhao + origem) recebe um escore de confiabilidade 0-100.

use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::models::IoTReadingOut;

pub const DEFAULT_MAD_THRESHOLD: f64 = 3.5;
pub const DEFAULT_FROZEN_MIN_RUN: usize = 6;
pub const DEFAULT_DRIFT_MIN_POINTS: usize = 12;
pub const DEFAULT_WINDOW_HOURS: f64 = 168.0;
pub const MIN_READINGS_FOR_STATS: usize = 8;
const MAD_TO_SIGMA: f64 = 0.6745;
const MEAN_AD_FACTOR: f64 = 1.253314;
const DRIFT_MIN_TAU: f64 = 0.5;
const HAMPEL_HALF_WINDOW: usize = 3;
const EDGE_THRESHOLD_FACTOR: f64 = 1.5;
pub const MAX_INLINE_READINGS: usize = 5000;

/// Descricao fisica de cada variavel monitorada.
#[derive(Clone, Copy, Debug)]
pub struct VariableSpec {
    pub key: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    pub plausible_min: f64,
    pub plausible_max: f64,
    /// Variacao maxima fisicamente plausivel por hora (pico/degrau acima disso)
    pub max_rate_per_h: f64,
    /// Aplicar Z-score robusto (variaveis com distribuicao continua)
    pub use_mad: bool,
    /// Multiplicador da sequencia minima para sensor congelado (0 = nao avaliar)
    pub frozen_run_factor: usize,
    /// Valores a partir dos quais leituras repetidas sao legitimas (ex.: UR saturada em 100%)
    pub frozen_ignore_at_or_above: f64,
    /// Deriva acumulada minima no periodo para sinalizar (0 = nao avaliar)
    pub drift_threshold: f64,
    /// Piso do MAD dos residuos (resolucao/ruido tipico do sensor)
    pub mad_floor: f64,
}

pub const VARIABLES: [VariableSpec; 5] = [
    VariableSpec {
        key: "temperature_c",
        label: "Temperatura do Ar",
        unit: "°C",
        plausible_min: -15.0,
        plausible_max: 45.0,
        max_rate_per_h: 6.0,
        use_mad: true,
        frozen_run_factor: 1,
        frozen_ignore_at_or_above: f64::INFINITY,
        drift_threshold: 1.5,
        mad_floor: 0.3,
    },
    VariableSpec {
        key: "relative_humidity_pct",
        label: "Umidade Relativa",
        unit: "%",
        plausible_min: 5.0,
        plausible_max: 100.0,
        max_rate_per_h: 30.0,
        use_mad: true,
        frozen_run_factor: 1,
        frozen_ignore_at_or_above: 99.5,
        drift_threshold: 8.0,
        mad_floor: 1.5,
    },
    VariableSpec {
        key: "soil_moisture_pct",
        label: "Umidade do Solo",
        unit: "%",
        plausible_min: 2.0,
        plausible_max: 70.0,
        max_rate_per_h: 18.0,
        use_mad: true,
        frozen_run_factor: 2,
        frozen_ignore_at_or_above: f64::INFINITY,
        drift_threshold: 6.0,
        mad_floor: 0.5,
    },
    VariableSpec {
        key: "leaf_wetness_hours",
        label: "Molhamento Foliar",
        unit: "h",
        plausible_min: 0.0,
        plausible_max: 240.0,
        max_rate_per_h: f64::INFINITY,
        use_mad: false,
        frozen_run_factor: 0,
        frozen_ignore_at_or_above: f64::INFINITY,
        drift_threshold: 0.0,
        mad_floor: 0.0,
    },
    VariableSpec {
        key: "precipitation_mm",
        label: "Precipitação",
        unit: "mm",
        plausible_min: 0.0,
        plausible_max: 150.0,
        max_rate_per_h: f64::INFINITY,
        use_mad: false,
        frozen_run_factor: 0,
        frozen_ignore_at_or_above: f64::INFINITY,
        drift_threshold: 0.0,
        mad_floor: 0.0,
    },
];

pub const KINDS: [(&str, &str); 6] = [
    ("fora_faixa_plausivel", "Valor fisicamente implausível"),
    ("outlier_mad", "Outlier robusto (Z-score MAD)"),
    ("pico_irreal", "Pico irreal (vai e volta)"),
    ("salto_degrau", "Salto em degrau (mudança de patamar)"),
    ("sensor_congelado", "Sensor congelado (leituras idênticas)"),
    ("deriva", "Deriva contra o consenso das estações"),
];
pub const KIND_GAP: (&str, &str) = ("lacuna_transmissao", "Lacuna de transmissão");
pub const SEVERITIES: [&str; 4] = ["baixa", "media", "alta", "critica"];

pub fn kind_label(kind: &str) -> &'static str {
    KINDS
        .iter()
        .chain(std::iter::once(&KIND_GAP))
        .find(|(k, _)| *k == kind)
        .map(|(_, l)| *l)
        .unwrap_or("Anomalia")
}

pub fn is_valid_kind(kind: &str) -> bool {
    kind == KIND_GAP.0 || KINDS.iter().any(|(k, _)| *k == kind)
}

pub fn severity_rank(s: &str) -> usize {
    SEVERITIES.iter().position(|x| *x == s).unwrap_or(0)
}

fn var_value(r: &IoTReadingOut, key: &str) -> f64 {
    match key {
        "temperature_c" => r.temperature_c,
        "relative_humidity_pct" => r.relative_humidity_pct,
        "soil_moisture_pct" => r.soil_moisture_pct,
        "leaf_wetness_hours" => r.leaf_wetness_hours,
        "precipitation_mm" => r.precipitation_mm,
        _ => f64::NAN,
    }
}

/// Leitura enviada diretamente no corpo do scan (verificacao de qualidade antes da ingestao).
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct InlineReading {
    pub parcel_id: String,
    pub recorded_at: String,
    pub temperature_c: f64,
    pub relative_humidity_pct: f64,
    pub soil_moisture_pct: f64,
    #[serde(default)]
    pub leaf_wetness_hours: f64,
    #[serde(default)]
    pub precipitation_mm: f64,
    #[serde(default)]
    pub source: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ScanRequest {
    pub parcel_id: Option<String>,
    pub hours: Option<f64>,
    pub mad_threshold: Option<f64>,
    pub frozen_min_run: Option<usize>,
    pub drift_min_points: Option<usize>,
    pub persist: Option<bool>,
    pub create_alerts: Option<bool>,
    pub readings: Option<Vec<InlineReading>>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ScanConfig {
    pub mad_threshold: f64,
    pub frozen_min_run: usize,
    pub drift_min_points: usize,
    pub window_hours: f64,
}

impl Default for ScanConfig {
    fn default() -> Self {
        Self {
            mad_threshold: DEFAULT_MAD_THRESHOLD,
            frozen_min_run: DEFAULT_FROZEN_MIN_RUN,
            drift_min_points: DEFAULT_DRIFT_MIN_POINTS,
            window_hours: DEFAULT_WINDOW_HOURS,
        }
    }
}

impl ScanRequest {
    /// Valida parametros e devolve a configuracao efetiva (erro = HTTP 400).
    pub fn to_config(&self) -> Result<ScanConfig, String> {
        let mut c = ScanConfig::default();
        if let Some(h) = self.hours {
            if !h.is_finite() || !(1.0..=2160.0).contains(&h) {
                return Err("hours deve estar entre 1 e 2160 (90 dias).".into());
            }
            c.window_hours = h;
        }
        if let Some(t) = self.mad_threshold {
            if !t.is_finite() || !(2.5..=10.0).contains(&t) {
                return Err("mad_threshold deve estar entre 2.5 e 10.".into());
            }
            c.mad_threshold = t;
        }
        if let Some(n) = self.frozen_min_run {
            if !(3..=96).contains(&n) {
                return Err("frozen_min_run deve estar entre 3 e 96 leituras.".into());
            }
            c.frozen_min_run = n;
        }
        if let Some(n) = self.drift_min_points {
            if !(6..=500).contains(&n) {
                return Err("drift_min_points deve estar entre 6 e 500.".into());
            }
            c.drift_min_points = n;
        }
        if let Some(r) = &self.readings {
            if r.is_empty() || r.len() > MAX_INLINE_READINGS {
                return Err(format!("readings deve conter entre 1 e {MAX_INLINE_READINGS} leituras."));
            }
            for (i, x) in r.iter().enumerate() {
                if x.parcel_id.trim().is_empty() {
                    return Err(format!("readings[{i}].parcel_id vazio."));
                }
                if DateTime::parse_from_rfc3339(x.recorded_at.trim()).is_err() {
                    return Err(format!("readings[{i}].recorded_at invalido (esperado RFC3339)."));
                }
                let vals = [x.temperature_c, x.relative_humidity_pct, x.soil_moisture_pct, x.leaf_wetness_hours, x.precipitation_mm];
                if vals.iter().any(|v| !v.is_finite()) {
                    return Err(format!("readings[{i}] contem valor nao numerico."));
                }
            }
        }
        Ok(c)
    }
}

pub fn inline_to_readings(items: &[InlineReading]) -> Vec<IoTReadingOut> {
    items
        .iter()
        .enumerate()
        .map(|(i, x)| IoTReadingOut {
            id: -(i as i64) - 1,
            parcel_id: x.parcel_id.trim().to_string(),
            recorded_at: x.recorded_at.trim().to_string(),
            temperature_c: x.temperature_c,
            relative_humidity_pct: x.relative_humidity_pct,
            soil_moisture_pct: x.soil_moisture_pct,
            leaf_wetness_hours: x.leaf_wetness_hours,
            precipitation_mm: x.precipitation_mm,
            source: x
                .source
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "inline".to_string()),
        })
        .collect()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Anomaly {
    pub station_id: String,
    pub parcel_id: String,
    pub source: String,
    pub variable: String,
    pub variable_label: String,
    pub unit: String,
    pub kind: String,
    pub kind_label: String,
    pub severity: String,
    pub recorded_at: String,
    pub end_at: Option<String>,
    pub reading_id: Option<i64>,
    pub value: f64,
    pub expected: Option<f64>,
    pub score: f64,
    pub message: String,
    pub recommended_action: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VariableHealth {
    pub variable: String,
    pub label: String,
    pub readings: usize,
    pub median: f64,
    pub mad: f64,
    pub last_value: f64,
    pub anomalies: usize,
    pub status: String,
    pub drift_per_day: Option<f64>,
    pub drift_tau: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StationReliability {
    pub station_id: String,
    pub parcel_id: String,
    pub source: String,
    pub readings: usize,
    pub first_at: String,
    pub last_at: String,
    pub span_hours: f64,
    pub nominal_interval_min: f64,
    pub completeness_pct: f64,
    pub flagged_readings: usize,
    pub anomalies: usize,
    pub reliability_score: f64,
    pub reliability_label: String,
    pub confidence: String,
    pub variables: Vec<VariableHealth>,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct AnomalySummary {
    pub readings_analyzed: usize,
    pub stations: usize,
    pub stations_reliable: usize,
    pub stations_attention: usize,
    pub stations_unreliable: usize,
    pub mean_reliability: f64,
    pub worst_station: Option<String>,
    pub worst_score: f64,
    pub anomalies_total: usize,
    pub by_kind: BTreeMap<String, usize>,
    pub by_severity: BTreeMap<String, usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AnomalyReport {
    pub engine: String,
    pub generated_at: String,
    pub window_hours: f64,
    pub window_end: Option<String>,
    pub config: serde_json::Value,
    pub summary: AnomalySummary,
    pub stations: Vec<StationReliability>,
    pub anomalies: Vec<Anomaly>,
    pub compute_us: u64,
    pub scan_id: Option<i64>,
    pub alerts_created: usize,
}

// ---------------------------------------------------------------------------
// Estatistica robusta
// ---------------------------------------------------------------------------

pub fn median(values: &[f64]) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }
    let mut v: Vec<f64> = values.iter().copied().filter(|x| x.is_finite()).collect();
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    }
}

/// Mediana dos desvios absolutos (MAD) e desvio absoluto medio em torno da mediana.
pub fn mad(values: &[f64], med: f64) -> (f64, f64) {
    if values.is_empty() {
        return (0.0, 0.0);
    }
    let dev: Vec<f64> = values.iter().map(|x| (x - med).abs()).collect();
    let mean_ad = dev.iter().sum::<f64>() / dev.len() as f64;
    (median(&dev), mean_ad)
}

/// Z-score robusto modificado (Iglewicz & Hoaglin). `None` quando a serie e constante.
pub fn robust_z(x: f64, med: f64, mad_v: f64, mean_ad: f64) -> Option<f64> {
    if mad_v > 1e-12 {
        Some(MAD_TO_SIGMA * (x - med) / mad_v)
    } else if mean_ad > 1e-12 {
        Some((x - med) / (MEAN_AD_FACTOR * mean_ad))
    } else {
        None
    }
}

/// Inclinacao de Theil-Sen (mediana das inclinacoes par-a-par), robusta a ate ~29% de outliers.
pub fn theil_sen_slope(t: &[f64], y: &[f64]) -> Option<f64> {
    let n = t.len().min(y.len());
    if n < 3 {
        return None;
    }
    let stride = n.div_ceil(300).max(1);
    let idx: Vec<usize> = (0..n).step_by(stride).collect();
    let mut slopes = Vec::with_capacity(idx.len() * idx.len() / 2);
    for (a, &i) in idx.iter().enumerate() {
        for &j in &idx[a + 1..] {
            let dt = t[j] - t[i];
            if dt.abs() > 1e-9 {
                slopes.push((y[j] - y[i]) / dt);
            }
        }
    }
    if slopes.is_empty() {
        None
    } else {
        Some(median(&slopes))
    }
}

/// Tau-b de Kendall entre tempo e residuo (tendencia monotona).
pub fn kendall_tau(t: &[f64], y: &[f64]) -> f64 {
    let n = t.len().min(y.len());
    if n < 3 {
        return 0.0;
    }
    let stride = n.div_ceil(300).max(1);
    let idx: Vec<usize> = (0..n).step_by(stride).collect();
    let (mut conc, mut disc, mut tie_t, mut tie_y) = (0i64, 0i64, 0i64, 0i64);
    for (a, &i) in idx.iter().enumerate() {
        for &j in &idx[a + 1..] {
            let dt = t[j] - t[i];
            let dy = y[j] - y[i];
            let st = if dt.abs() < 1e-12 { 0 } else { dt.signum() as i64 };
            let sy = if dy.abs() < 1e-12 { 0 } else { dy.signum() as i64 };
            match (st, sy) {
                (0, 0) => {}
                (0, _) => tie_t += 1,
                (_, 0) => tie_y += 1,
                _ if st == sy => conc += 1,
                _ => disc += 1,
            }
        }
    }
    let n0 = (conc + disc + tie_t) as f64;
    let n1 = (conc + disc + tie_y) as f64;
    if n0 <= 0.0 || n1 <= 0.0 {
        0.0
    } else {
        (conc - disc) as f64 / (n0 * n1).sqrt()
    }
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

fn round4(x: f64) -> f64 {
    (x * 10_000.0).round() / 10_000.0
}

fn parse_ts(s: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s.trim()).ok().map(|d| d.with_timezone(&Utc))
}

// ---------------------------------------------------------------------------
// Varredura
// ---------------------------------------------------------------------------

struct StationSeries<'a> {
    station_id: String,
    parcel_id: String,
    source: String,
    rows: Vec<(&'a IoTReadingOut, DateTime<Utc>)>,
}

fn group_stations(readings: &[IoTReadingOut]) -> Vec<StationSeries<'_>> {
    let mut map: BTreeMap<String, StationSeries<'_>> = BTreeMap::new();
    for (i, r) in readings.iter().enumerate() {
        // Timestamps invalidos recebem ordem sintetica (1 h por indice) para nao derrubar a analise.
        let ts = parse_ts(&r.recorded_at)
            .unwrap_or_else(|| DateTime::<Utc>::UNIX_EPOCH + Duration::hours(i as i64));
        let sid = format!("{}:{}", r.parcel_id, r.source);
        map.entry(sid.clone())
            .or_insert_with(|| StationSeries {
                station_id: sid,
                parcel_id: r.parcel_id.clone(),
                source: r.source.clone(),
                rows: Vec::new(),
            })
            .rows
            .push((r, ts));
    }
    let mut out: Vec<StationSeries<'_>> = map.into_values().collect();
    for s in &mut out {
        s.rows.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.id.cmp(&b.0.id)));
    }
    out
}

fn action_for(kind: &str, var: &VariableSpec) -> String {
    match kind {
        "fora_faixa_plausivel" => format!("Inspecionar o sensor de {} em campo e descartar a leitura dos modelos de risco.", var.label),
        "outlier_mad" => format!("Conferir {} com estacao vizinha antes de usar a leitura em alertas.", var.label),
        "pico_irreal" => format!("Verificar conexao/aterramento do sensor de {}; possivel ruido eletrico ou falha de transmissao.", var.label),
        "salto_degrau" => format!("Confirmar se houve troca, recalibracao ou deslocamento fisico do sensor de {}.", var.label),
        "sensor_congelado" => format!("Reiniciar o no IoT e verificar se o sensor de {} esta travado (firmware ou cabo).", var.label),
        "deriva" => format!("Recalibrar o sensor de {} contra padrao de referencia; deriva acumulada compromete os modelos de doenca.", var.label),
        _ => "Verificar bateria, sinal LoRaWAN/MQTT e gateway da estacao.".to_string(),
    }
}

#[allow(clippy::too_many_arguments)]
fn push_anomaly(
    out: &mut Vec<Anomaly>,
    st: &StationSeries<'_>,
    var: &VariableSpec,
    kind: &str,
    severity: &str,
    row: (&IoTReadingOut, DateTime<Utc>),
    end_at: Option<String>,
    value: f64,
    expected: Option<f64>,
    score: f64,
    message: String,
) {
    out.push(Anomaly {
        station_id: st.station_id.clone(),
        parcel_id: st.parcel_id.clone(),
        source: st.source.clone(),
        variable: var.key.to_string(),
        variable_label: var.label.to_string(),
        unit: var.unit.to_string(),
        kind: kind.to_string(),
        kind_label: kind_label(kind).to_string(),
        severity: severity.to_string(),
        recorded_at: row.0.recorded_at.clone(),
        end_at,
        reading_id: if row.0.id > 0 { Some(row.0.id) } else { None },
        value: round4(value),
        expected: expected.map(round4),
        score: round4(score),
        message,
        recommended_action: action_for(kind, var),
    });
}

/// Consenso horario (mediana por hora) de cada variavel por estacao: hora -> (estacao -> valor medio).
type HourlyBins = HashMap<i64, HashMap<String, (f64, usize)>>;

fn hourly_bins(stations: &[StationSeries<'_>], var: &VariableSpec) -> HourlyBins {
    let mut bins: HourlyBins = HashMap::new();
    for st in stations {
        for (r, ts) in &st.rows {
            let v = var_value(r, var.key);
            if !v.is_finite() || v < var.plausible_min || v > var.plausible_max {
                continue;
            }
            let h = ts.timestamp().div_euclid(3600);
            let e = bins.entry(h).or_default().entry(st.station_id.clone()).or_insert((0.0, 0));
            e.0 += v;
            e.1 += 1;
        }
    }
    bins
}

/// Estimativa local robusta de cada ponto (sem usar o proprio ponto quando possivel):
/// mediana movel centrada (janela 7) no interior e extrapolacao Theil-Sen dos vizinhos nas bordas.
fn local_estimates(th: &[f64], series: &[f64], usable: &dyn Fn(usize) -> bool) -> Vec<f64> {
    let n = series.len();
    (0..n)
        .map(|i| {
            let interior = i >= HAMPEL_HALF_WINDOW && i + HAMPEL_HALF_WINDOW < n;
            if interior {
                let w: Vec<f64> = (i - HAMPEL_HALF_WINDOW..=i + HAMPEL_HALF_WINDOW)
                    .filter(|&j| usable(j))
                    .map(|j| series[j])
                    .collect();
                return median(&w);
            }
            let k = HAMPEL_HALF_WINDOW * 2;
            let neigh: Vec<usize> = if i < HAMPEL_HALF_WINDOW {
                (i + 1..n).filter(|&j| usable(j)).take(k).collect()
            } else {
                (0..i).rev().filter(|&j| usable(j)).take(k).collect()
            };
            if neigh.len() < 3 {
                return f64::NAN;
            }
            let tt: Vec<f64> = neigh.iter().map(|&j| th[j]).collect();
            let yy: Vec<f64> = neigh.iter().map(|&j| series[j]).collect();
            let slope = theil_sen_slope(&tt, &yy).unwrap_or(0.0);
            let icpt = median(&tt.iter().zip(&yy).map(|(t, y)| y - slope * t).collect::<Vec<_>>());
            let near = neigh[0];
            let pred_line = icpt + slope * th[i];
            let pred_near = series[near] + slope * (th[i] - th[near]);
            (pred_line + pred_near) / 2.0
        })
        .collect()
}

/// Sinal comum (meteorologico) por variavel e hora: residuos Hampel e variacoes de cada estacao.
#[derive(Default)]
struct CommonSignal {
    /// hora -> [(estacao, residuo contra a estimativa local)]
    resid: HashMap<i64, Vec<(String, f64)>>,
    /// hora -> [(estacao, variacao contra a leitura anterior)]
    diff: HashMap<i64, Vec<(String, f64)>>,
}

impl CommonSignal {
    fn others_median(map: &HashMap<i64, Vec<(String, f64)>>, hour: i64, me: &str) -> Option<f64> {
        let v: Vec<f64> = map
            .get(&hour)?
            .iter()
            .filter(|(s, _)| s != me)
            .map(|(_, x)| *x)
            .collect();
        if v.len() >= 2 {
            Some(median(&v))
        } else {
            None
        }
    }
}

fn common_signals(stations: &[StationSeries<'_>]) -> HashMap<&'static str, CommonSignal> {
    let mut out: HashMap<&'static str, CommonSignal> = HashMap::new();
    if stations.len() < 3 {
        return out;
    }
    for var in VARIABLES.iter().filter(|v| v.use_mad) {
        let cs = out.entry(var.key).or_default();
        for st in stations {
            let series: Vec<f64> = st.rows.iter().map(|(r, _)| var_value(r, var.key)).collect();
            let ok: Vec<bool> = series
                .iter()
                .map(|v| v.is_finite() && *v >= var.plausible_min && *v <= var.plausible_max)
                .collect();
            let th: Vec<f64> = st.rows.iter().map(|(_, t)| t.timestamp() as f64 / 3600.0).collect();
            let est = local_estimates(&th, &series, &|j| ok[j]);
            for (i, (_, ts)) in st.rows.iter().enumerate() {
                let h = ts.timestamp().div_euclid(3600);
                if ok[i] && est[i].is_finite() {
                    cs.resid.entry(h).or_default().push((st.station_id.clone(), series[i] - est[i]));
                }
                if i > 0 && ok[i] && ok[i - 1] {
                    cs.diff.entry(h).or_default().push((st.station_id.clone(), series[i] - series[i - 1]));
                }
            }
        }
    }
    out
}

/// Executa todos os detectores sobre as leituras informadas.
pub fn scan_readings(readings: &[IoTReadingOut], cfg: &ScanConfig) -> AnomalyReport {
    let t0 = Instant::now();
    // Janela temporal relativa a leitura mais recente (funciona tambem para historicos importados).
    let latest = readings.iter().filter_map(|r| parse_ts(&r.recorded_at)).max();
    let window: Vec<IoTReadingOut> = match latest {
        Some(end) => {
            let start = end - Duration::seconds((cfg.window_hours * 3600.0) as i64);
            readings
                .iter()
                .filter(|r| parse_ts(&r.recorded_at).map(|t| t >= start).unwrap_or(true))
                .cloned()
                .collect()
        }
        None => readings.to_vec(),
    };
    let stations = group_stations(&window);

    // Consenso para deriva (precisa de >= 3 estacoes para um consenso robusto das demais)
    let consensus: HashMap<&str, HourlyBins> = if stations.len() >= 3 {
        VARIABLES
            .iter()
            .filter(|v| v.drift_threshold > 0.0)
            .map(|v| (v.key, hourly_bins(&stations, v)))
            .collect()
    } else {
        HashMap::new()
    };

    let commons = common_signals(&stations);
    let mut anomalies: Vec<Anomaly> = Vec::new();
    let mut station_out: Vec<StationReliability> = Vec::new();

    for st in &stations {
        let n = st.rows.len();
        let mut flagged = vec![false; n];
        let mut notes: Vec<String> = Vec::new();
        let before = anomalies.len();
        let mut frozen_runs = 0usize;
        let mut drift_vars = 0usize;
        let mut step_count = 0usize;

        // Cadencia nominal e lacunas
        let gaps_h: Vec<f64> = st
            .rows
            .windows(2)
            .map(|w| (w[1].1 - w[0].1).num_seconds() as f64 / 3600.0)
            .collect();
        let nominal_h = {
            let pos: Vec<f64> = gaps_h.iter().copied().filter(|g| *g > 1e-6).collect();
            if pos.is_empty() { 1.0 } else { median(&pos) }
        };
        let gap_limit_h = (nominal_h * 4.0).max(3.0);
        let mut gap_count = 0usize;
        let mut missing_slots = 0.0;
        for (i, g) in gaps_h.iter().enumerate() {
            if *g > gap_limit_h {
                gap_count += 1;
                missing_slots += (g / nominal_h - 1.0).max(0.0);
                let var = &VARIABLES[0];
                push_anomaly(
                    &mut anomalies, st, var, KIND_GAP.0,
                    if *g > 24.0 { "media" } else { "baixa" },
                    st.rows[i], Some(st.rows[i + 1].0.recorded_at.clone()),
                    *g, Some(nominal_h), g / nominal_h,
                    format!("{}: {:.1} h sem transmissao (cadencia nominal {:.0} min).", st.station_id, g, nominal_h * 60.0),
                );
                // lacunas valem para a estacao, nao para a temperatura especificamente
                if let Some(last) = anomalies.last_mut() {
                    last.variable = "estacao".into();
                    last.variable_label = "Estação (transmissão)".into();
                    last.unit = "h".into();
                    last.recommended_action = action_for(KIND_GAP.0, var);
                }
            }
        }
        let span_h = if n >= 2 { (st.rows[n - 1].1 - st.rows[0].1).num_seconds() as f64 / 3600.0 } else { 0.0 };
        let expected_slots = n as f64 + missing_slots;
        let completeness = if expected_slots > 0.0 { 100.0 * n as f64 / expected_slots } else { 100.0 };

        let mut var_health: Vec<VariableHealth> = Vec::new();
        for var in VARIABLES.iter() {
            let series: Vec<f64> = st.rows.iter().map(|(r, _)| var_value(r, var.key)).collect();
            let var_before = anomalies.len();

            // 1. Faixa plausivel
            let mut in_range = vec![true; n];
            for i in 0..n {
                let v = series[i];
                if !v.is_finite() || v < var.plausible_min || v > var.plausible_max {
                    in_range[i] = false;
                    flagged[i] = true;
                    push_anomaly(
                        &mut anomalies, st, var, "fora_faixa_plausivel", "critica", st.rows[i], None, v, None,
                        if v < var.plausible_min { var.plausible_min - v } else { v - var.plausible_max },
                        format!("{} = {:.2} {} fora da faixa plausivel [{:.0}, {:.0}] {}.", var.label, v, var.unit, var.plausible_min, var.plausible_max, var.unit),
                    );
                }
            }
            let valid: Vec<f64> = series.iter().zip(&in_range).filter(|(_, ok)| **ok).map(|(v, _)| *v).collect();
            let med = median(&valid);
            let (mad_v, _) = mad(&valid, if med.is_finite() { med } else { 0.0 });

            let th: Vec<f64> = st.rows.iter().map(|(_, t)| t.timestamp() as f64 / 3600.0).collect();
            let hour_of = |i: usize| st.rows[i].1.timestamp().div_euclid(3600);
            let common = commons.get(var.key);

            // 2. Picos irreais e saltos em degrau (taxa por hora)
            let mut spike_idx = vec![false; n];
            if var.max_rate_per_h.is_finite() && n >= 3 {
                let rate = |a: usize, b: usize| -> f64 {
                    let dh = ((st.rows[b].1 - st.rows[a].1).num_seconds() as f64 / 3600.0).max(0.25);
                    (series[b] - series[a]) / dh
                };
                let mut i = 1;
                while i < n {
                    if !(in_range[i] && in_range[i - 1]) {
                        i += 1;
                        continue;
                    }
                    let r_in = rate(i - 1, i);
                    if r_in.abs() > var.max_rate_per_h {
                        let returns = i + 1 < n && in_range[i + 1] && {
                            let r_out = rate(i, i + 1);
                            r_out.abs() > var.max_rate_per_h * 0.5 && r_out.signum() != r_in.signum()
                        };
                        let jump = series[i] - series[i - 1];
                        // Frente meteorologica: as demais estacoes variaram no mesmo sentido na mesma hora
                        let weather_front = common
                            .and_then(|c| CommonSignal::others_median(&c.diff, hour_of(i), &st.station_id))
                            .map(|m| m.signum() == jump.signum() && m.abs() >= 0.5 * jump.abs())
                            .unwrap_or(false);
                        if weather_front {
                            i += 1;
                            continue;
                        }
                        if returns {
                            spike_idx[i] = true;
                            flagged[i] = true;
                            let sev = if r_in.abs() > var.max_rate_per_h * 3.0 { "alta" } else { "media" };
                            push_anomaly(
                                &mut anomalies, st, var, "pico_irreal", sev, st.rows[i], None, series[i], Some(series[i - 1]),
                                r_in.abs() / var.max_rate_per_h,
                                format!("{} saltou {:+.2} {} e voltou na leitura seguinte ({:.1} {}/h; limite fisico {:.0}).", var.label, jump, var.unit, r_in.abs(), var.unit, var.max_rate_per_h),
                            );
                            i += 2;
                            continue;
                        }
                        // Chuva pode elevar a umidade do solo rapidamente: degrau positivo com chuva > 2 mm e legitimo
                        let rain_here = st.rows[i].0.precipitation_mm + st.rows[i - 1].0.precipitation_mm;
                        let legit_rain = (var.key == "soil_moisture_pct" && jump > 0.0 && rain_here > 2.0)
                            || (var.key == "relative_humidity_pct"
                                && (series[i] >= 99.5 || series[i - 1] >= 99.5 || rain_here > 0.5));
                        if !legit_rain {
                            step_count += 1;
                            flagged[i] = true;
                            push_anomaly(
                                &mut anomalies, st, var, "salto_degrau", "media", st.rows[i], None, series[i], Some(series[i - 1]),
                                r_in.abs() / var.max_rate_per_h,
                                format!("{} mudou de patamar {:+.2} {} ({:.1} {}/h) e permaneceu no novo nivel.", var.label, jump, var.unit, r_in.abs(), var.unit),
                            );
                        }
                    }
                    i += 1;
                }
            }

            // 3. Sensor congelado (antes do MAD: leituras travadas nao entram na estimativa local)
            let mut frozen_idx = vec![false; n];
            if var.frozen_run_factor > 0 {
                let min_run = cfg.frozen_min_run * var.frozen_run_factor;
                let mut start = 0usize;
                for i in 1..=n {
                    let same = i < n && in_range[i] && in_range[i - 1] && (series[i] - series[i - 1]).abs() <= 1e-9;
                    if !same {
                        let len = i - start;
                        if len >= min_run && series[start] < var.frozen_ignore_at_or_above {
                            frozen_runs += 1;
                            let hours = (st.rows[i - 1].1 - st.rows[start].1).num_seconds() as f64 / 3600.0;
                            for (f, z) in flagged[start..i].iter_mut().zip(frozen_idx[start..i].iter_mut()) {
                                *f = true;
                                *z = true;
                            }
                            push_anomaly(
                                &mut anomalies, st, var, "sensor_congelado",
                                if len >= min_run * 2 { "alta" } else { "media" },
                                st.rows[start], Some(st.rows[i - 1].0.recorded_at.clone()), series[start], None, len as f64,
                                format!("{} travado em {:.2} {} por {} leituras consecutivas ({:.1} h).", var.label, series[start], var.unit, len, hours),
                            );
                        }
                        start = i;
                    }
                }
            }

            // 4. Z-score robusto (MAD) estilo Hampel: residuo contra a estimativa local, descontado o sinal
            //    comum das demais estacoes na mesma hora (frentes frias, ciclo diario nas bordas).
            if var.use_mad && valid.len() >= MIN_READINGS_FOR_STATS {
                let usable = |j: usize| in_range[j] && !spike_idx[j] && !frozen_idx[j];
                let local = local_estimates(&th, &series, &usable);
                let adj: Vec<f64> = (0..n)
                    .map(|i| {
                        if !usable(i) || !local[i].is_finite() {
                            return f64::NAN;
                        }
                        let r = series[i] - local[i];
                        let c = common
                            .and_then(|c| CommonSignal::others_median(&c.resid, hour_of(i), &st.station_id))
                            .unwrap_or(0.0);
                        r - c
                    })
                    .collect();
                let resid: Vec<f64> = adj.iter().copied().filter(|x| x.is_finite()).collect();
                let rmed = median(&resid);
                let (rmad, _) = mad(&resid, if rmed.is_finite() { rmed } else { 0.0 });
                let rmad = rmad.max(var.mad_floor);
                for i in 0..n {
                    if !adj[i].is_finite() {
                        continue;
                    }
                    let interior = i >= HAMPEL_HALF_WINDOW && i + HAMPEL_HALF_WINDOW < n;
                    let thr = if interior { cfg.mad_threshold } else { cfg.mad_threshold * EDGE_THRESHOLD_FACTOR };
                    if let Some(z) = robust_z(adj[i], rmed, rmad, 0.0) {
                        if z.abs() > thr {
                            flagged[i] = true;
                            let expected = series[i] - adj[i];
                            let sev = if z.abs() >= thr * 2.0 { "alta" } else { "media" };
                            push_anomaly(
                                &mut anomalies, st, var, "outlier_mad", sev, st.rows[i], None, series[i], Some(expected), z,
                                format!("{} = {:.2} {} com Z robusto {:+.2} contra o esperado {:.2} (mediana local + sinal comum das estacoes; MAD residual {:.3}; limiar {:.1}).", var.label, series[i], var.unit, z, expected, rmad, thr),
                            );
                        }
                    }
                }
            }

            // 5. Deriva contra o consenso das demais estacoes
            let mut drift_per_day = None;
            let mut drift_tau = None;
            if let Some(bins) = consensus.get(var.key) {
                let mut tt: Vec<f64> = Vec::new();
                let mut rr: Vec<f64> = Vec::new();
                let mut hours: Vec<&i64> = bins.keys().collect();
                hours.sort();
                for h in hours {
                    let b = &bins[h];
                    let Some(own) = b.get(&st.station_id) else { continue };
                    let others: Vec<f64> = b
                        .iter()
                        .filter(|(k, _)| **k != st.station_id)
                        .map(|(_, (s, c))| s / *c as f64)
                        .collect();
                    if others.len() < 2 {
                        continue;
                    }
                    tt.push(*h as f64);
                    rr.push(own.0 / own.1 as f64 - median(&others));
                }
                if tt.len() >= cfg.drift_min_points {
                    if let Some(slope_h) = theil_sen_slope(&tt, &rr) {
                        let tau = kendall_tau(&tt, &rr);
                        let span = tt[tt.len() - 1] - tt[0];
                        let total = slope_h * span;
                        drift_per_day = Some(round4(slope_h * 24.0));
                        drift_tau = Some(round4(tau));
                        // Deriva e gradual: as duas metades do periodo precisam inclinar no mesmo sentido
                        // (um degrau unico, como infiltracao apos chuva, deixa cada metade plana).
                        let mid = tt.len() / 2;
                        let half_ok = |a: &[f64], b: &[f64]| -> Option<f64> {
                            let s = theil_sen_slope(a, b)?;
                            let sp = a[a.len() - 1] - a[0];
                            Some(s * sp)
                        };
                        let gradual = match (half_ok(&tt[..mid], &rr[..mid]), half_ok(&tt[mid..], &rr[mid..])) {
                            (Some(a), Some(b)) => {
                                a.signum() == total.signum()
                                    && b.signum() == total.signum()
                                    && a.abs() >= var.drift_threshold * 0.25
                                    && b.abs() >= var.drift_threshold * 0.25
                            }
                            _ => false,
                        };
                        if total.abs() >= var.drift_threshold && tau.abs() >= DRIFT_MIN_TAU && span >= 6.0 && gradual {
                            drift_vars += 1;
                            let last = st.rows[n - 1];
                            push_anomaly(
                                &mut anomalies, st, var, "deriva",
                                if total.abs() >= var.drift_threshold * 2.0 { "alta" } else { "media" },
                                st.rows[0], Some(last.0.recorded_at.clone()), total, Some(0.0), tau,
                                format!("{} deriva {:+.2} {} em {:.0} h contra o consenso das estacoes ({:+.2} {}/dia, tau de Kendall {:+.2}).", var.label, total, var.unit, span, slope_h * 24.0, var.unit, tau),
                            );
                        }
                    }
                }
            }

            let count = anomalies.len() - var_before;
            let status = if anomalies[var_before..].iter().any(|a| a.severity == "critica") {
                "falha"
            } else if count > 0 {
                "suspeito"
            } else if valid.len() < MIN_READINGS_FOR_STATS {
                "dados_insuficientes"
            } else {
                "ok"
            };
            var_health.push(VariableHealth {
                variable: var.key.into(),
                label: var.label.into(),
                readings: n,
                median: if med.is_finite() { round4(med) } else { 0.0 },
                mad: round4(mad_v),
                last_value: series.last().copied().map(round4).unwrap_or(0.0),
                anomalies: count,
                status: status.into(),
                drift_per_day,
                drift_tau,
            });
        }

        // Escore de confiabilidade 0-100
        let flagged_n = flagged.iter().filter(|f| **f).count();
        let flagged_frac = if n > 0 { flagged_n as f64 / n as f64 } else { 0.0 };
        let critical = anomalies[before..].iter().filter(|a| a.severity == "critica").count();
        let mut score = 100.0 * (1.0 - flagged_frac);
        score -= (frozen_runs as f64 * 20.0).min(40.0);
        score -= (drift_vars as f64 * 25.0).min(50.0);
        score -= (critical as f64 * 5.0).min(25.0);
        score -= (step_count as f64 * 5.0).min(15.0);
        score -= ((100.0 - completeness) * 0.3).min(15.0);
        let score = round2(score.clamp(0.0, 100.0));
        let confidence = if n < MIN_READINGS_FOR_STATS {
            notes.push(format!("Apenas {n} leitura(s): Z-score MAD exige pelo menos {MIN_READINGS_FOR_STATS}; avaliada so a faixa plausivel."));
            "baixa"
        } else if consensus.is_empty() {
            notes.push("Menos de 3 estacoes no periodo: deriva contra consenso nao avaliada.".into());
            "media"
        } else {
            "alta"
        };
        if gap_count > 0 {
            notes.push(format!("{gap_count} lacuna(s) de transmissao acima de {gap_limit_h:.1} h."));
        }
        let label = if score >= 90.0 {
            "confiavel"
        } else if score >= 70.0 {
            "atencao"
        } else {
            "nao_confiavel"
        };
        station_out.push(StationReliability {
            station_id: st.station_id.clone(),
            parcel_id: st.parcel_id.clone(),
            source: st.source.clone(),
            readings: n,
            first_at: st.rows.first().map(|r| r.0.recorded_at.clone()).unwrap_or_default(),
            last_at: st.rows.last().map(|r| r.0.recorded_at.clone()).unwrap_or_default(),
            span_hours: round2(span_h),
            nominal_interval_min: round2(nominal_h * 60.0),
            completeness_pct: round2(completeness),
            flagged_readings: flagged_n,
            anomalies: anomalies.len() - before,
            reliability_score: score,
            reliability_label: label.into(),
            confidence: confidence.into(),
            variables: var_health,
            notes,
        });
    }

    // Ordena anomalias: severidade desc, depois tempo desc
    anomalies.sort_by(|a, b| {
        severity_rank(&b.severity)
            .cmp(&severity_rank(&a.severity))
            .then(b.recorded_at.cmp(&a.recorded_at))
    });
    station_out.sort_by(|a, b| a.reliability_score.partial_cmp(&b.reliability_score).unwrap_or(std::cmp::Ordering::Equal));

    let summary = summarize(&station_out, &anomalies, window.len());
    AnomalyReport {
        engine: "vitifield-ml-anomaly-mad-theilsen-v1".into(),
        generated_at: Utc::now().to_rfc3339(),
        window_hours: cfg.window_hours,
        window_end: latest.map(|d| d.to_rfc3339()),
        config: serde_json::to_value(cfg).unwrap_or_default(),
        summary,
        stations: station_out,
        anomalies,
        compute_us: t0.elapsed().as_micros() as u64,
        scan_id: None,
        alerts_created: 0,
    }
}

pub fn summarize(stations: &[StationReliability], anomalies: &[Anomaly], readings: usize) -> AnomalySummary {
    let mut s = AnomalySummary {
        readings_analyzed: readings,
        stations: stations.len(),
        anomalies_total: anomalies.len(),
        worst_score: 100.0,
        ..Default::default()
    };
    for st in stations {
        match st.reliability_label.as_str() {
            "confiavel" => s.stations_reliable += 1,
            "atencao" => s.stations_attention += 1,
            _ => s.stations_unreliable += 1,
        }
        if st.reliability_score < s.worst_score || s.worst_station.is_none() {
            s.worst_score = st.reliability_score;
            s.worst_station = Some(st.station_id.clone());
        }
    }
    s.mean_reliability = if stations.is_empty() {
        100.0
    } else {
        round2(stations.iter().map(|x| x.reliability_score).sum::<f64>() / stations.len() as f64)
    };
    for a in anomalies {
        *s.by_kind.entry(a.kind.clone()).or_default() += 1;
        *s.by_severity.entry(a.severity.clone()).or_default() += 1;
    }
    s
}

/// Filtros de consulta (GET /api/v1/ml/anomalies).
pub fn filter_report(report: &mut AnomalyReport, parcel: Option<&str>, kind: Option<&str>, min_severity: Option<&str>, limit: usize) {
    if let Some(p) = parcel {
        report.stations.retain(|s| s.parcel_id == p);
        report.anomalies.retain(|a| a.parcel_id == p);
    }
    if let Some(k) = kind {
        report.anomalies.retain(|a| a.kind == k);
    }
    if let Some(sv) = min_severity {
        let r = severity_rank(sv);
        report.anomalies.retain(|a| severity_rank(&a.severity) >= r);
    }
    let readings = report.stations.iter().map(|s| s.readings).sum();
    report.summary = summarize(&report.stations, &report.anomalies, readings);
    report.anomalies.truncate(limit);
}

#[derive(Debug)]
pub enum ScanError {
    BadRequest(String),
    NotFound(String),
    Internal(String),
}

impl std::fmt::Display for ScanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ScanError::BadRequest(m) | ScanError::NotFound(m) | ScanError::Internal(m) => f.write_str(m),
        }
    }
}

/// Limite de leituras lidas do banco por varredura (protege latencia e memoria).
pub const MAX_DB_READINGS: usize = 50_000;

/// Varre o historico `iot_readings` do banco (opcionalmente de um talhao).
pub fn scan_database(
    db: &crate::db::Database,
    parcel_id: Option<&str>,
    cfg: &ScanConfig,
) -> Result<AnomalyReport, ScanError> {
    let pid = parcel_id.map(str::trim).filter(|s| !s.is_empty());
    if let Some(p) = pid {
        match db.get_parcel(p) {
            Ok(Some(_)) => {}
            Ok(None) => return Err(ScanError::NotFound(format!("Parcela '{p}' nao encontrada."))),
            Err(e) => return Err(ScanError::Internal(e)),
        }
    }
    let readings = db
        .list_iot_filtered(pid, MAX_DB_READINGS)
        .map_err(ScanError::Internal)?;
    Ok(scan_readings(&readings, cfg))
}

/// Cria (sem duplicar) alertas de sensor para estacoes abaixo de 90 pontos com anomalia alta ou critica.
pub fn create_station_alerts(
    db: &crate::db::Database,
    rep: &AnomalyReport,
) -> Vec<crate::models::AlertOut> {
    let active = db.list_alerts(true).unwrap_or_default();
    let mut out = Vec::new();
    for st in rep.stations.iter().filter(|s| s.reliability_label != "confiavel") {
        let serious: Vec<&Anomaly> = rep
            .anomalies
            .iter()
            .filter(|a| a.station_id == st.station_id && severity_rank(&a.severity) >= 2)
            .collect();
        if serious.is_empty() {
            continue;
        }
        let title = if st.reliability_label == "nao_confiavel" {
            format!("Sensor IoT não confiável em {} ({})", st.parcel_id, st.source)
        } else {
            format!("Sensor IoT sob suspeita em {} ({})", st.parcel_id, st.source)
        };
        if active.iter().any(|a| a.parcel_id == st.parcel_id && a.title == title) {
            continue;
        }
        let critical = serious.iter().any(|a| a.severity == "critica");
        let mut kinds: Vec<&str> = serious.iter().map(|a| a.kind_label.as_str()).collect();
        kinds.sort();
        kinds.dedup();
        let msg = format!(
            "Escore de confiabilidade {:.0}/100 com {} anomalia(s) grave(s): {}. Leituras desta estação podem distorcer alertas de míldio, sarna e geada até a inspeção do sensor.",
            st.reliability_score,
            serious.len(),
            kinds.join(", ")
        );
        if let Ok(a) = db.insert_alert(&st.parcel_id, "sensor", if critical { "critico" } else { "alto" }, &title, &msg) {
            out.push(a);
        }
    }
    out
}

/// Resumo persistido de uma varredura (tabela `ml_anomaly_scans`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AnomalyScanOut {
    pub id: i64,
    pub scope: String,
    pub readings_analyzed: i64,
    pub stations_count: i64,
    pub anomalies_count: i64,
    pub critical_count: i64,
    pub mean_reliability: f64,
    pub worst_station: String,
    pub worst_score: f64,
    pub stations: serde_json::Value,
    pub compute_us: i64,
    pub actor: String,
    pub created_at: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(parcel: &str, h: i64, t: f64, rh: f64, soil: f64) -> IoTReadingOut {
        let base = DateTime::parse_from_rfc3339("2026-11-01T00:00:00Z").unwrap().with_timezone(&Utc);
        IoTReadingOut {
            id: h + 1,
            parcel_id: parcel.into(),
            recorded_at: (base + Duration::hours(h)).to_rfc3339(),
            temperature_c: t,
            relative_humidity_pct: rh,
            soil_moisture_pct: soil,
            leaf_wetness_hours: 0.0,
            precipitation_mm: 0.0,
            source: "esp32".into(),
        }
    }

    fn diurnal(parcel: &str, hours: i64, offset: f64) -> Vec<IoTReadingOut> {
        (0..hours)
            .map(|h| {
                let ang = (h % 24) as f64 / 24.0 * std::f64::consts::TAU;
                let t = 18.0 + offset + 6.0 * ang.sin() + ((h * 7) % 5) as f64 * 0.05;
                let rh = 70.0 - 15.0 * ang.sin() + ((h * 3) % 7) as f64 * 0.1;
                let soil = 30.0 - h as f64 * 0.02 + ((h * 5) % 3) as f64 * 0.05;
                mk(parcel, h, t, rh, soil)
            })
            .collect()
    }

    #[test]
    fn robust_statistics_basics() {
        let v = [1.0, 2.0, 3.0, 4.0, 100.0];
        assert_eq!(median(&v), 3.0);
        let (m, _) = mad(&v, 3.0);
        assert_eq!(m, 1.0);
        let z = robust_z(100.0, 3.0, m, 0.0).unwrap();
        assert!(z > 60.0);
        assert!(robust_z(5.0, 5.0, 0.0, 0.0).is_none());
        let t: Vec<f64> = (0..20).map(|i| i as f64).collect();
        let y: Vec<f64> = t.iter().map(|x| 2.0 * x + 1.0).collect();
        assert!((theil_sen_slope(&t, &y).unwrap() - 2.0).abs() < 1e-9);
        assert!((kendall_tau(&t, &y) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn clean_series_is_reliable() {
        let mut r = diurnal("p1", 72, 0.0);
        r.extend(diurnal("p2", 72, 1.0));
        r.extend(diurnal("p3", 72, -1.0));
        let rep = scan_readings(&r, &ScanConfig::default());
        assert_eq!(rep.summary.stations, 3);
        for s in &rep.stations {
            assert!(s.reliability_score >= 90.0, "{} score {}", s.station_id, s.reliability_score);
            assert_eq!(s.confidence, "alta");
        }
        assert_eq!(rep.summary.anomalies_total, 0, "{:?}", rep.anomalies);
    }

    #[test]
    fn detects_spike_frozen_range_and_drift() {
        let mut p1 = diurnal("p1", 72, 0.0);
        p1[30].temperature_c += 15.0; // pico irreal
        let mut p2 = diurnal("p2", 72, 1.0);
        for r in p2.iter_mut().skip(20).take(10) {
            r.relative_humidity_pct = 63.3; // congelado 10 leituras
        }
        let mut p3 = diurnal("p3", 72, -1.0);
        for (i, r) in p3.iter_mut().enumerate() {
            r.temperature_c += i as f64 * 0.06; // deriva ~4,3 C em 72 h
        }
        let mut p4 = diurnal("p4", 72, 0.5);
        p4[40].soil_moisture_pct = 95.0; // fora da faixa plausivel
        p4[50].temperature_c += 4.5; // outlier pontual abaixo do limite de taxa
        let mut all = p1;
        all.extend(p2);
        all.extend(p3);
        all.extend(p4);
        let rep = scan_readings(&all, &ScanConfig::default());
        let has = |pid: &str, kind: &str, var: &str| rep.anomalies.iter().any(|a| a.parcel_id == pid && a.kind == kind && a.variable == var);
        assert!(has("p1", "pico_irreal", "temperature_c"), "{:#?}", rep.anomalies);
        assert!(has("p2", "sensor_congelado", "relative_humidity_pct"));
        assert!(has("p3", "deriva", "temperature_c"));
        assert!(has("p4", "fora_faixa_plausivel", "soil_moisture_pct"));
        assert!(has("p4", "outlier_mad", "temperature_c"));
        // nenhuma falsa deriva nas estacoes saudaveis
        assert!(!has("p1", "deriva", "temperature_c"));
        assert!(!has("p4", "deriva", "temperature_c"));
        let score = |pid: &str| rep.stations.iter().find(|s| s.parcel_id == pid).unwrap().reliability_score;
        assert!(score("p3") < 80.0);
        assert!(score("p2") < 85.0);
        assert!(score("p1") > score("p3"));
        assert_eq!(rep.anomalies[0].severity, "critica");
    }

    #[test]
    fn step_rain_and_saturation_are_not_false_positives() {
        let mut p1 = diurnal("p1", 48, 0.0);
        p1[20].precipitation_mm = 18.0;
        for r in p1.iter_mut().skip(20) {
            r.soil_moisture_pct += 22.0; // infiltracao apos chuva: legitima
        }
        for r in p1.iter_mut().skip(30).take(10) {
            r.relative_humidity_pct = 100.0; // saturacao: legitima
        }
        let rep = scan_readings(&p1, &ScanConfig::default());
        assert!(!rep.anomalies.iter().any(|a| a.kind == "salto_degrau"), "{:#?}", rep.anomalies);
        assert!(!rep.anomalies.iter().any(|a| a.kind == "sensor_congelado"));
        let mut p2 = diurnal("p2", 48, 0.0);
        for r in p2.iter_mut().skip(24) {
            r.soil_moisture_pct -= 25.0; // queda brusca sem explicacao fisica
        }
        let rep2 = scan_readings(&p2, &ScanConfig::default());
        assert!(rep2.anomalies.iter().any(|a| a.kind == "salto_degrau" && a.variable == "soil_moisture_pct"));
    }

    #[test]
    fn weather_front_and_rain_step_are_not_sensor_faults() {
        // Frente fria derruba 9 C em 1 h em todas as estacoes: e clima, nao defeito
        let mut all = Vec::new();
        for (pid, off) in [("p1", 0.0), ("p2", 0.7), ("p3", -0.4), ("p4", 0.3)] {
            let mut s = diurnal(pid, 72, off);
            for r in s.iter_mut().skip(40) {
                r.temperature_c -= 9.0;
            }
            if pid == "p3" {
                s[30].precipitation_mm = 25.0;
                for r in s.iter_mut().skip(30) {
                    r.soil_moisture_pct += 14.0; // degrau legitimo apos chuva so em p3
                }
            }
            all.extend(s);
        }
        let rep = scan_readings(&all, &ScanConfig::default());
        assert!(!rep.anomalies.iter().any(|a| a.variable == "temperature_c"), "{:#?}", rep.anomalies);
        assert!(!rep.anomalies.iter().any(|a| a.kind == "deriva"), "{:#?}", rep.anomalies);
        assert!(rep.stations.iter().all(|s| s.reliability_score >= 90.0));
    }

    #[test]
    fn gaps_window_and_validation() {
        let mut p = diurnal("p1", 48, 0.0);
        p.drain(10..20); // lacuna de 11 h
        let rep = scan_readings(&p, &ScanConfig::default());
        assert!(rep.anomalies.iter().any(|a| a.kind == "lacuna_transmissao"));
        assert!(rep.stations[0].completeness_pct < 90.0);
        let cfg = ScanConfig { window_hours: 12.0, ..Default::default() };
        let rep2 = scan_readings(&diurnal("p1", 48, 0.0), &cfg);
        assert_eq!(rep2.summary.readings_analyzed, 13);
        assert!(ScanRequest { mad_threshold: Some(1.0), ..Default::default() }.to_config().is_err());
        assert!(ScanRequest { hours: Some(0.0), ..Default::default() }.to_config().is_err());
        assert!(ScanRequest { frozen_min_run: Some(2), ..Default::default() }.to_config().is_err());
        assert!(ScanRequest { readings: Some(vec![]), ..Default::default() }.to_config().is_err());
        let single = scan_readings(&diurnal("p9", 1, 0.0), &ScanConfig::default());
        assert_eq!(single.stations[0].confidence, "baixa");
        assert!(is_valid_kind("deriva") && is_valid_kind("lacuna_transmissao") && !is_valid_kind("x"));
    }
}
