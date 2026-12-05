use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::config::AppConfig;
use crate::models::Parcel;
use crate::services::geo::{build_management_subzones, extract_rings_from_geojson_geom, ring_centroid};

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

// ============================================================================
// Psychrometric & Anti-Drift Physics (Stull Wet-Bulb, Magnus Dew Point, VPD)
// ============================================================================

/// Temperatura de bulbo umido via equacao empirica de Stull (2011), valida para UR 5..99% e T -20..50 C.
pub fn wet_bulb_stull_c(temp_c: f64, rh_pct: f64) -> f64 {
    let rh = rh_pct.clamp(5.0, 100.0);
    let t = temp_c;
    t * (0.151977 * (rh + 8.313659).sqrt()).atan()
        + (t + rh).atan()
        - (rh - 1.676331).atan()
        + 0.00391838 * rh.powf(1.5) * (0.023101 * rh).atan()
        - 4.686035
}

/// Delta-T (T_seco - T_umido): indicador classico de evaporacao de gotas na pulverizacao.
/// Ideal: 2.0 a 8.0 C; cautela: 8.0 a 10.0 C ou < 2.0 C; critico: > 10.0 C.
pub fn compute_delta_t_c(temp_c: f64, rh_pct: f64) -> f64 {
    round2((temp_c - wet_bulb_stull_c(temp_c, rh_pct)).max(0.0))
}

/// Ponto de orvalho via formula de Magnus-Tetens.
pub fn compute_dew_point_c(temp_c: f64, rh_pct: f64) -> f64 {
    let rh = rh_pct.clamp(1.0, 100.0);
    let a = 17.625;
    let b = 243.04;
    let gamma = (rh / 100.0).ln() + (a * temp_c) / (b + temp_c);
    round2((b * gamma) / (a - gamma))
}

/// Deficit de Pressao de Vapor (VPD em kPa).
pub fn compute_vpd_kpa(temp_c: f64, rh_pct: f64) -> f64 {
    let rh = rh_pct.clamp(0.0, 100.0);
    let es = 0.6108 * ((17.27 * temp_c) / (temp_c + 237.3)).exp();
    round2((es * (1.0 - rh / 100.0)).max(0.0))
}

// ============================================================================
// Data Models: Weather Windows & Spray Mix Plan
// ============================================================================

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SprayWindowQuery {
    pub parcel_id: Option<String>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub altitude_m: Option<i32>,
    #[serde(default = "default_window_hours")]
    pub hours: usize,
    #[serde(default)]
    pub offline: bool,
}

fn default_window_hours() -> usize {
    72
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SprayHourPoint {
    pub index: usize,
    pub time: String,
    pub temp_c: f64,
    pub rh_pct: f64,
    pub wind_kmh: f64,
    pub wind_gusts_kmh: f64,
    pub precip_mm: f64,
    pub precip_prob_pct: f64,
    pub delta_t_c: f64,
    pub dew_point_c: f64,
    pub vpd_kpa: f64,
    pub status: String, // "verde" | "amarela" | "vermelha"
    pub status_label: String,
    pub drift_risk_score: u32,
    pub inversion_risk: bool,
    pub recommended_nozzle: String,
    pub limiting_factors: Vec<String>,
    pub advisories: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SprayWindowBlock {
    pub start_time: String,
    pub end_time: String,
    pub start_index: usize,
    pub end_index: usize,
    pub duration_hours: usize,
    pub classification: String, // "verde" | "amarela"
    pub avg_wind_kmh: f64,
    pub max_wind_kmh: f64,
    pub avg_rh_pct: f64,
    pub avg_temp_c: f64,
    pub avg_delta_t_c: f64,
    pub max_precip_prob_pct: f64,
    pub suitability_score: u32,
    pub recommended_nozzle: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SprayWindowsSummary {
    pub total_hours: usize,
    pub green_hours: usize,
    pub yellow_hours: usize,
    pub red_hours: usize,
    pub green_pct: f64,
    pub yellow_pct: f64,
    pub red_pct: f64,
    pub current_status: String,
    pub current_label: String,
    pub next_green_window: Option<SprayWindowBlock>,
    pub best_green_window: Option<SprayWindowBlock>,
    pub best_caution_window: Option<SprayWindowBlock>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SprayWindowsReport {
    pub source: String,
    pub data_origin: String, // "open_meteo_live" | "synthetic_fallback"
    pub live: bool,
    pub is_synthetic: bool,
    pub generated_at: String,
    pub parcel_id: Option<String>,
    pub parcel_code: Option<String>,
    pub coordinates: Value,
    pub altitude_adjustment_c: f64,
    pub thresholds: Value,
    pub summary: SprayWindowsSummary,
    pub best_windows: Vec<SprayWindowBlock>,
    pub caution_windows: Vec<SprayWindowBlock>,
    pub hourly: Vec<SprayHourPoint>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SprayProductInput {
    pub name: String,
    #[serde(default = "default_formulation")]
    pub formulation: String, // WG, WP, SC, EC, SL, AD, PH
    pub dose_value: f64,
    #[serde(default = "default_dose_basis")]
    pub dose_basis: String, // "per_ha" | "per_100l" | "pct_vv"
    #[serde(default = "default_product_unit")]
    pub unit: String, // "g" | "kg" | "mL" | "L"
    #[serde(default)]
    pub unit_price_brl: f64,
    #[serde(default)]
    pub phi_days: i64,
}

fn default_formulation() -> String {
    "WG".into()
}
fn default_dose_basis() -> String {
    "per_ha".into()
}
fn default_product_unit() -> String {
    "kg".into()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SprayPlanRequest {
    pub parcel_id: Option<String>,
    pub custom_area_ha: Option<f64>,
    pub crop_type: Option<String>,
    #[serde(default = "default_volume_mode")]
    pub volume_mode: String, // "vra_subzones" | "uniform" | "trv"
    #[serde(default = "default_vra_grid")]
    pub vra_rows: usize,
    #[serde(default = "default_vra_grid")]
    pub vra_cols: usize,
    pub base_volume_l_ha: Option<f64>,
    pub canopy_height_m: Option<f64>,
    pub canopy_width_m: Option<f64>,
    pub row_spacing_m: Option<f64>,
    #[serde(default = "default_tank_capacity")]
    pub tank_capacity_l: f64,
    #[serde(default = "default_dead_volume")]
    pub dead_volume_l: f64,
    #[serde(default = "default_safety_margin")]
    pub safety_margin_pct: f64,
    #[serde(default = "default_work_rate")]
    pub work_rate_ha_h: f64,
    #[serde(default = "default_refill_min")]
    pub refill_time_min: f64,
    #[serde(default)]
    pub products: Vec<SprayProductInput>,
    #[serde(default = "default_true")]
    pub include_weather_windows: bool,
    #[serde(default = "default_window_hours")]
    pub hours: usize,
    #[serde(default)]
    pub offline: bool,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub altitude_m: Option<i32>,
    #[serde(default)]
    pub save_plan: bool,
    #[serde(default)]
    pub notes: String,
}

fn default_volume_mode() -> String {
    "vra_subzones".into()
}
fn default_vra_grid() -> usize {
    2
}
fn default_tank_capacity() -> f64 {
    400.0
}
fn default_dead_volume() -> f64 {
    12.0
}
fn default_safety_margin() -> f64 {
    5.0
}
fn default_work_rate() -> f64 {
    1.6
}
fn default_refill_min() -> f64 {
    18.0
}
fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SprayZoneBreakdown {
    pub zone_id: String,
    pub area_ha: f64,
    pub ndvi_zone: f64,
    pub spray_l_ha: f64,
    pub mix_volume_l: f64,
    pub priority_label: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SprayProductCalculated {
    pub name: String,
    pub formulation: String,
    pub mixing_order_rank: u8,
    pub mixing_stage: String,
    pub dose_value: f64,
    pub dose_basis: String,
    pub unit: String,
    pub total_amount: f64,
    pub per_full_tank_amount: f64,
    pub per_partial_tank_amount: f64,
    pub total_cost_brl: f64,
    pub cost_per_ha_brl: f64,
    pub phi_days: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MixingStep {
    pub step: usize,
    pub stage: String,
    pub instruction: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TankLoadSummary {
    pub load_number: usize,
    pub kind: String, // "completo" | "parcial_final"
    pub mix_volume_l: f64,
    pub load_pct_of_effective: f64,
    pub area_covered_ha: f64,
    pub products: Vec<Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SprayPlanResult {
    pub generated_at: String,
    pub parcel_id: Option<String>,
    pub parcel_code: Option<String>,
    pub parcel_name: Option<String>,
    pub crop_type: String,
    pub cultivar: Option<String>,
    pub volume_mode: String,
    pub total_area_ha: f64,
    pub trv_m3_ha: Option<f64>,
    pub weighted_volume_l_ha: f64,
    pub uniform_reference_l_ha: f64,
    pub net_mix_volume_l: f64,
    pub safety_margin_pct: f64,
    pub gross_mix_volume_l: f64,
    pub vra_water_saved_l: f64,
    pub vra_savings_pct: f64,
    pub tank_capacity_l: f64,
    pub dead_volume_l: f64,
    pub effective_tank_l: f64,
    pub full_tanks_count: usize,
    pub partial_tank_l: f64,
    pub total_tanks_count: usize,
    pub work_rate_ha_h: f64,
    pub refill_time_min: f64,
    pub spray_time_hours: f64,
    pub refill_time_hours: f64,
    pub total_operation_hours: f64,
    pub total_products_cost_brl: f64,
    pub cost_per_ha_brl: f64,
    pub max_phi_days: i64,
    pub harvest_safe_after_estimate: String,
    pub used_default_recipe: bool,
    pub zones: Vec<SprayZoneBreakdown>,
    pub products: Vec<SprayProductCalculated>,
    pub mixing_sequence: Vec<MixingStep>,
    pub tank_loads: Vec<TankLoadSummary>,
    pub operational_verdict: String,
    pub operational_recommendation: String,
    pub fits_single_green_window: Option<bool>,
    pub recommended_window: Option<SprayWindowBlock>,
    pub weather_windows: Option<SprayWindowsReport>,
    pub saved_plan_id: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SavedSprayPlanOut {
    pub id: i64,
    pub parcel_id: String,
    pub created_by: String,
    pub created_at: String,
    pub volume_mode: String,
    pub area_ha: f64,
    pub gross_mix_volume_l: f64,
    pub tank_capacity_l: f64,
    pub total_tanks_count: i64,
    pub total_operation_hours: f64,
    pub total_cost_brl: f64,
    pub max_phi_days: i64,
    pub operational_verdict: String,
    pub recommended_window_start: Option<String>,
    pub recommended_window_end: Option<String>,
    pub notes: String,
    pub plan_json: Value,
}

// ============================================================================
// Core Classification & Window Aggregation
// ============================================================================

#[allow(clippy::too_many_arguments)]
pub fn classify_spray_hour(
    index: usize,
    time: String,
    temp_c: f64,
    rh_pct: f64,
    wind_kmh: f64,
    wind_gusts_kmh: f64,
    precip_mm: f64,
    precip_prob_pct: f64,
) -> SprayHourPoint {
    let temp = round1(temp_c);
    let rh = round1(rh_pct.clamp(0.0, 100.0));
    let wind = round1(wind_kmh.max(0.0));
    let gusts = round1(wind_gusts_kmh.max(wind));
    let precip = round2(precip_mm.max(0.0));
    let pprob = round1(precip_prob_pct.clamp(0.0, 100.0));

    let delta_t = compute_delta_t_c(temp, rh);
    let dew_point = compute_dew_point_c(temp, rh);
    let vpd = compute_vpd_kpa(temp, rh);

    let mut red_reasons: Vec<String> = Vec::new();
    let mut yellow_reasons: Vec<String> = Vec::new();
    let mut advisories: Vec<String> = Vec::new();

    // Vento medio (meta verde: < 10 km/h)
    if wind >= 15.0 {
        red_reasons.push(format!("Vento forte ({wind} km/h >= 15 km/h — alta deriva)"));
    } else if wind >= 10.0 {
        yellow_reasons.push(format!("Vento moderado ({wind} km/h entre 10 e 15 km/h)"));
    }

    // Rajadas
    if gusts >= 22.0 {
        red_reasons.push(format!("Rajadas fortes ({gusts} km/h >= 22 km/h)"));
    } else if gusts >= 15.0 {
        yellow_reasons.push(format!("Rajadas moderadas ({gusts} km/h entre 15 e 22 km/h)"));
    }

    // Umidade relativa (meta verde: > 55%)
    if rh < 45.0 {
        red_reasons.push(format!("Umidade critica ({rh}% < 45% — evaporacao rapida de gotas)"));
    } else if rh <= 55.0 {
        yellow_reasons.push(format!("Umidade marginal ({rh}% <= 55%)"));
    }

    // Temperatura (meta verde: < 28 C e > 4 C)
    if temp >= 30.0 {
        red_reasons.push(format!("Temperatura excessiva ({temp} C >= 30 C — risco de volatilizacao/fitotoxidez)"));
    } else if temp >= 28.0 {
        yellow_reasons.push(format!("Temperatura elevada ({temp} C entre 28 e 30 C)"));
    } else if temp <= 2.0 {
        red_reasons.push(format!("Risco de geada/frio extremo ({temp} C <= 2 C)"));
    } else if temp <= 4.0 {
        yellow_reasons.push(format!("Temperatura muito baixa ({temp} C <= 4 C)"));
    }

    // Chuva / lavagem de calda
    if precip >= 0.5 {
        red_reasons.push(format!("Precipitacao prevista ({precip} mm >= 0.5 mm — lavagem de calda)"));
    } else if precip >= 0.1 {
        yellow_reasons.push(format!("Garoa leve prevista ({precip} mm)"));
    }
    if pprob >= 60.0 {
        red_reasons.push(format!("Probabilidade de chuva alta ({pprob}% >= 60%)"));
    } else if pprob >= 25.0 {
        yellow_reasons.push(format!("Probabilidade moderada de chuva ({pprob}% >= 25%)"));
    }

    // Delta-T psicrometrico
    if delta_t > 10.0 {
        red_reasons.push(format!("Delta-T critico ({delta_t} C > 10 C — evaporacao severa)"));
    } else if delta_t > 8.0 {
        yellow_reasons.push(format!("Delta-T elevado ({delta_t} C entre 8 e 10 C)"));
    }

    // Inversao termica (vento quase nulo + ar saturado/frio)
    let inversion_risk = wind < 2.0 && delta_t < 2.0;
    if inversion_risk {
        advisories.push("Vento < 2 km/h e Delta-T < 2 C: monitorar possivel inversao termica local.".into());
    }
    if rh >= 95.0 && precip < 0.1 {
        advisories.push("UR >= 95%: risco de escorrimento por orvalho intenso na folhagem.".into());
    }

    // Score de risco de deriva/perda (0..100)
    let wind_score = ((wind / 18.0).clamp(0.0, 1.0) * 35.0) + (((gusts - 10.0).max(0.0) / 18.0).clamp(0.0, 1.0) * 15.0);
    let rh_score = ((70.0 - rh).max(0.0) / 40.0).clamp(0.0, 1.0) * 20.0;
    let temp_score = if temp > 22.0 {
        ((temp - 22.0) / 12.0).clamp(0.0, 1.0) * 15.0
    } else if temp < 5.0 {
        ((5.0 - temp) / 5.0).clamp(0.0, 1.0) * 15.0
    } else {
        0.0
    };
    let rain_score = ((precip / 1.5).clamp(0.0, 1.0) * 25.0).max((pprob / 100.0) * 18.0);
    let dt_score = ((delta_t - 6.0).max(0.0) / 6.0).clamp(0.0, 1.0) * 10.0;
    let drift_risk_score = (wind_score + rh_score + temp_score + rain_score + dt_score)
        .round()
        .clamp(0.0, 100.0) as u32;

    let (status, status_label, recommended_nozzle, limiting_factors) = if !red_reasons.is_empty() {
        let mut all = red_reasons;
        all.extend(yellow_reasons);
        (
            "vermelha".to_string(),
            "Proibida (Alto risco de deriva/lavagem)".to_string(),
            "Suspender pulverizacao — aguardar janela segura".to_string(),
            all,
        )
    } else if !yellow_reasons.is_empty() {
        (
            "amarela".to_string(),
            "Cautela (Janela marginal)".to_string(),
            "Bico de inducao de ar / gota grossa (AIXR ou TVI) + adjuvante antideriva".to_string(),
            yellow_reasons,
        )
    } else {
        (
            "verde".to_string(),
            "Otima (Sem deriva)".to_string(),
            "Bico conico vazio ou leque gota media (pressao nominal calibrada)".to_string(),
            Vec::new(),
        )
    };

    SprayHourPoint {
        index,
        time,
        temp_c: temp,
        rh_pct: rh,
        wind_kmh: wind,
        wind_gusts_kmh: gusts,
        precip_mm: precip,
        precip_prob_pct: pprob,
        delta_t_c: delta_t,
        dew_point_c: dew_point,
        vpd_kpa: vpd,
        status,
        status_label,
        drift_risk_score,
        inversion_risk,
        recommended_nozzle,
        limiting_factors,
        advisories,
    }
}

fn build_contiguous_blocks(hourly: &[SprayHourPoint], target_status: &str) -> Vec<SprayWindowBlock> {
    let mut blocks = Vec::new();
    let mut i = 0usize;
    while i < hourly.len() {
        if hourly[i].status != target_status {
            i += 1;
            continue;
        }
        let start = i;
        while i < hourly.len() && hourly[i].status == target_status {
            i += 1;
        }
        let end = i - 1;
        let slice = &hourly[start..=end];
        let count = slice.len() as f64;
        let avg_wind = round1(slice.iter().map(|h| h.wind_kmh).sum::<f64>() / count);
        let max_wind = round1(slice.iter().map(|h| h.wind_kmh).fold(0.0_f64, f64::max));
        let avg_rh = round1(slice.iter().map(|h| h.rh_pct).sum::<f64>() / count);
        let avg_temp = round1(slice.iter().map(|h| h.temp_c).sum::<f64>() / count);
        let avg_dt = round2(slice.iter().map(|h| h.delta_t_c).sum::<f64>() / count);
        let max_pprob = round1(slice.iter().map(|h| h.precip_prob_pct).fold(0.0_f64, f64::max));
        let avg_risk = slice.iter().map(|h| h.drift_risk_score as f64).sum::<f64>() / count;
        let duration_bonus = ((slice.len() as f64).min(8.0) / 8.0) * 12.0;
        let suitability = (100.0 - avg_risk + duration_bonus).round().clamp(1.0, 100.0) as u32;

        let nozzle = if target_status == "verde" {
            "Bico conico vazio ou leque gota media (pressao nominal calibrada)".to_string()
        } else {
            "Bico de inducao de ar / gota grossa (AIXR ou TVI) + adjuvante antideriva".to_string()
        };

        blocks.push(SprayWindowBlock {
            start_time: hourly[start].time.clone(),
            end_time: hourly[end].time.clone(),
            start_index: start,
            end_index: end,
            duration_hours: slice.len(),
            classification: target_status.to_string(),
            avg_wind_kmh: avg_wind,
            max_wind_kmh: max_wind,
            avg_rh_pct: avg_rh,
            avg_temp_c: avg_temp,
            avg_delta_t_c: avg_dt,
            max_precip_prob_pct: max_pprob,
            suitability_score: suitability,
            recommended_nozzle: nozzle,
        });
    }
    blocks
}

pub fn build_synthetic_hourly_forecast(hours: usize, altitude_adj_c: f64) -> Vec<SprayHourPoint> {
    let base = Utc::now();
    let mut out = Vec::with_capacity(hours);
    for idx in 0..hours {
        let dt: DateTime<Utc> = base + Duration::hours(idx as i64);
        let hour_of_day = (idx % 24) as f64;
        let day = idx / 24;

        // Ciclo diurno realista dos Campos de Cima da Serra (Vacaria/RS):
        // Manhas (05h-10h) e fins de tarde (17h-21h) calmos e umidos -> janelas VERDES.
        // Tardes (12h-16h) mais quentes/secas/ventosas -> janelas AMARELAS/VERMELHAS.
        // Frente passageira na noite do Dia 2 (horas 36..43) -> chuva -> VERMELHA.
        let diurnal = ((hour_of_day - 8.0) * std::f64::consts::PI / 12.0).sin();
        let mut temp = 18.2 + 7.2 * diurnal + (day as f64) * 1.1 + altitude_adj_c;
        let mut rh = (74.0 - 18.0 * diurnal - (day as f64) * 2.0).clamp(40.0, 96.0);
        let mut wind = (6.8 + 4.8 * ((hour_of_day - 9.0) * std::f64::consts::PI / 12.0).sin().max(0.0)
            + (day as f64) * 0.8)
            .clamp(3.2, 18.0);
        let mut gusts = wind * 1.32;
        let mut precip = 0.0_f64;
        let mut pprob = 10.0_f64;

        // Pico quente/ventoso na tarde do dia 1 (horas 13..16)
        if (13..=15).contains(&(idx % 24)) && day == 0 {
            temp = 28.6 + altitude_adj_c;
            rh = 51.0;
            wind = 12.4;
            gusts = 17.5;
        }
        // Frente de chuva com vento forte entre horas 36..43
        if (36..=43).contains(&idx) {
            temp = 15.8 + altitude_adj_c;
            rh = 91.0;
            wind = 17.2;
            gusts = 25.0;
            precip = 2.4;
            pprob = 82.0;
        }
        // Pico seco/quente na tarde do dia 2 (horas 61..64)
        if (61..=64).contains(&idx) {
            temp = 30.8 + altitude_adj_c;
            rh = 42.0;
            wind = 15.8;
            gusts = 23.0;
        }

        let time_str = dt.format("%Y-%m-%dT%H:00").to_string();
        out.push(classify_spray_hour(
            idx, time_str, temp, rh, wind, gusts, precip, pprob,
        ));
    }
    out
}

pub fn resolve_parcel_coords(parcel: Option<&Parcel>, lat: Option<f64>, lon: Option<f64>, alt: Option<i32>, cfg: &AppConfig) -> (f64, f64, i32) {
    let parcel_centroid = parcel.and_then(|p| {
        let rings = extract_rings_from_geojson_geom(&p.geometry);
        if !rings.is_empty() {
            let c = ring_centroid(&rings[0]);
            Some((c[1], c[0])) // (lat, lon)
        } else if p.bbox.len() >= 4 {
            Some(((p.bbox[1] + p.bbox[3]) / 2.0, (p.bbox[0] + p.bbox[2]) / 2.0))
        } else {
            None
        }
    });

    let resolved_lat = lat
        .or_else(|| parcel_centroid.map(|c| c.0))
        .unwrap_or(cfg.default_lat);
    let resolved_lon = lon
        .or_else(|| parcel_centroid.map(|c| c.1))
        .unwrap_or(cfg.default_lon);
    let resolved_alt = alt
        .or_else(|| parcel.map(|p| p.altitude_m))
        .unwrap_or(cfg.default_altitude_m);

    (resolved_lat, resolved_lon, resolved_alt)
}

pub fn validate_window_coords(lat: f64, lon: f64, hours: usize) -> Result<(), String> {
    if !lat.is_finite() || !(-90.0..=90.0).contains(&lat) {
        return Err("Latitude invalida (esperado entre -90 e 90).".into());
    }
    if !lon.is_finite() || !(-180.0..=180.0).contains(&lon) {
        return Err("Longitude invalida (esperado entre -180 e 180).".into());
    }
    if !(12..=168).contains(&hours) {
        return Err("Parametro 'hours' deve estar entre 12 e 168 horas.".into());
    }
    Ok(())
}

pub async fn fetch_spray_windows(
    http: &reqwest::Client,
    cfg: &AppConfig,
    parcel: Option<&Parcel>,
    query: &SprayWindowQuery,
) -> Result<SprayWindowsReport, String> {
    let (lat, lon, altitude_m) = resolve_parcel_coords(parcel, query.lat, query.lon, query.altitude_m, cfg);
    validate_window_coords(lat, lon, query.hours)?;

    let altitude_adj_c = round2(-0.0065 * ((altitude_m - cfg.default_altitude_m) as f64));
    let forecast_days = query.hours.div_ceil(24).clamp(1, 7);

    let (source, data_origin, live, is_synthetic, hourly) = if query.offline {
        (
            "Perfil sintetico deterministico (modo offline ativado)".to_string(),
            "synthetic_fallback".to_string(),
            false,
            true,
            build_synthetic_hourly_forecast(query.hours, altitude_adj_c),
        )
    } else {
        let url = format!(
            "{}?latitude={:.5}&longitude={:.5}&hourly=temperature_2m,relative_humidity_2m,wind_speed_10m,wind_gusts_10m,precipitation,precipitation_probability&wind_speed_unit=kmh&forecast_days={}&timezone=America%2FSao_Paulo",
            cfg.open_meteo_url, lat, lon, forecast_days
        );
        match http.get(&url).send().await {
            Ok(resp) if resp.status().is_success() => match resp.json::<Value>().await {
                Ok(data) => {
                    let h = data.get("hourly").cloned().unwrap_or_else(|| json!({}));
                    let get_vec = |k: &str| -> Vec<f64> {
                        h.get(k)
                            .and_then(|v| v.as_array())
                            .map(|arr| arr.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect())
                            .unwrap_or_default()
                    };
                    let times: Vec<String> = h
                        .get("time")
                        .and_then(|v| v.as_array())
                        .map(|arr| {
                            arr.iter()
                                .map(|x| x.as_str().unwrap_or("").to_string())
                                .collect()
                        })
                        .unwrap_or_default();
                    let temps = get_vec("temperature_2m");
                    let rhs = get_vec("relative_humidity_2m");
                    let winds = get_vec("wind_speed_10m");
                    let gusts = get_vec("wind_gusts_10m");
                    let precips = get_vec("precipitation");
                    let pprobs = get_vec("precipitation_probability");

                    let n = times.len().min(temps.len()).min(query.hours);
                    if n == 0 {
                        (
                            "Fallback sintetico (Open-Meteo retornou serie vazia)".to_string(),
                            "synthetic_fallback".to_string(),
                            false,
                            true,
                            build_synthetic_hourly_forecast(query.hours, altitude_adj_c),
                        )
                    } else {
                        let mut pts = Vec::with_capacity(n);
                        for i in 0..n {
                            let t = temps[i] + altitude_adj_c;
                            let rh = rhs.get(i).copied().unwrap_or(65.0);
                            let w = winds.get(i).copied().unwrap_or(6.0);
                            let g = gusts.get(i).copied().unwrap_or(w * 1.25);
                            let pr = precips.get(i).copied().unwrap_or(0.0);
                            let pp = pprobs.get(i).copied().unwrap_or(if pr >= 0.2 { 70.0 } else { 10.0 });
                            pts.push(classify_spray_hour(
                                i,
                                times[i].clone(),
                                t,
                                rh,
                                w,
                                g,
                                pr,
                                pp,
                            ));
                        }
                        (
                            "Open-Meteo Forecast API 72h (ao vivo)".to_string(),
                            "open_meteo_live".to_string(),
                            true,
                            false,
                            pts,
                        )
                    }
                }
                Err(e) => (
                    format!("Fallback sintetico (erro parse Open-Meteo: {e})"),
                    "synthetic_fallback".to_string(),
                    false,
                    true,
                    build_synthetic_hourly_forecast(query.hours, altitude_adj_c),
                ),
            },
            Ok(resp) => (
                format!("Fallback sintetico (Open-Meteo HTTP {})", resp.status()),
                "synthetic_fallback".to_string(),
                false,
                true,
                build_synthetic_hourly_forecast(query.hours, altitude_adj_c),
            ),
            Err(e) => (
                format!("Fallback sintetico (rede indisponivel: {e})"),
                "synthetic_fallback".to_string(),
                false,
                true,
                build_synthetic_hourly_forecast(query.hours, altitude_adj_c),
            ),
        }
    };

    let total_hours = hourly.len();
    let green_hours = hourly.iter().filter(|h| h.status == "verde").count();
    let yellow_hours = hourly.iter().filter(|h| h.status == "amarela").count();
    let red_hours = hourly.iter().filter(|h| h.status == "vermelha").count();
    let denom = (total_hours.max(1)) as f64;

    let best_windows = build_contiguous_blocks(&hourly, "verde");
    let caution_windows = build_contiguous_blocks(&hourly, "amarela");

    let next_green_window = best_windows.first().cloned();
    let best_green_window = best_windows
        .iter()
        .max_by(|a, b| {
            a.duration_hours
                .cmp(&b.duration_hours)
                .then_with(|| a.suitability_score.cmp(&b.suitability_score))
        })
        .cloned();
    let best_caution_window = caution_windows
        .iter()
        .max_by(|a, b| {
            a.duration_hours
                .cmp(&b.duration_hours)
                .then_with(|| a.suitability_score.cmp(&b.suitability_score))
        })
        .cloned();

    let (current_status, current_label) = hourly
        .first()
        .map(|h| (h.status.clone(), h.status_label.clone()))
        .unwrap_or_else(|| ("vermelha".into(), "Sem dados".into()));

    Ok(SprayWindowsReport {
        source,
        data_origin,
        live,
        is_synthetic,
        generated_at: Utc::now().to_rfc3339(),
        parcel_id: parcel.map(|p| p.id.clone()),
        parcel_code: parcel.map(|p| p.code.clone()),
        coordinates: json!({
            "lat": round3(lat),
            "lon": round3(lon),
            "altitude_m": altitude_m
        }),
        altitude_adjustment_c: altitude_adj_c,
        thresholds: json!({
            "verde_otima": {
                "wind_kmh": "< 10.0",
                "wind_gusts_kmh": "< 15.0",
                "rh_pct": "> 55.0",
                "temp_c": "4.0 < T < 28.0",
                "precip_mm": "< 0.1",
                "precip_prob_pct": "< 25.0",
                "delta_t_c": "<= 8.0"
            },
            "amarela_cautela": {
                "wind_kmh": "10.0 - 14.9",
                "wind_gusts_kmh": "15.0 - 21.9",
                "rh_pct": "45.0 - 55.0",
                "temp_c": "28.0 - 29.9 ou 2.1 - 4.0",
                "precip_mm": "0.1 - 0.49",
                "precip_prob_pct": "25.0 - 59.9",
                "delta_t_c": "8.1 - 10.0"
            },
            "vermelha_proibida": {
                "wind_kmh": ">= 15.0",
                "wind_gusts_kmh": ">= 22.0",
                "rh_pct": "< 45.0",
                "temp_c": ">= 30.0 ou <= 2.0",
                "precip_mm": ">= 0.5",
                "precip_prob_pct": ">= 60.0",
                "delta_t_c": "> 10.0"
            }
        }),
        summary: SprayWindowsSummary {
            total_hours,
            green_hours,
            yellow_hours,
            red_hours,
            green_pct: round1((green_hours as f64 / denom) * 100.0),
            yellow_pct: round1((yellow_hours as f64 / denom) * 100.0),
            red_pct: round1((red_hours as f64 / denom) * 100.0),
            current_status,
            current_label,
            next_green_window,
            best_green_window,
            best_caution_window,
        },
        best_windows,
        caution_windows,
        hourly,
    })
}

// ============================================================================
// Agronomic Tank Mix & VRA Spray Planner
// ============================================================================

fn mixing_order_for_formulation(formulation: &str) -> (u8, &'static str) {
    match formulation.trim().to_uppercase().as_str() {
        "PH" | "COND" | "CONDICIONADOR" => (1, "1. Condicionador de agua / corretor de pH"),
        "WP" | "PM" => (2, "2. Po molhavel (WP/PM — pre-diluir em balde)"),
        "WG" | "WDG" | "SG" | "DF" => (3, "3. Granulos dispersiveis em agua (WG/WDG)"),
        "SC" | "CS" | "SE" | "FS" => (4, "4. Suspensao concentrada (SC/CS — agitar frasco)"),
        "EC" | "EW" | "ME" | "OD" => (5, "5. Concentrado emulsionavel (EC/EW)"),
        "SL" | "SP" => (6, "6. Concentrado soluvel (SL/SP)"),
        "AD" | "ADJ" | "ADJUVANTE" | "ESPA" => (7, "7. Adjuvante espalhante / antideriva (por ultimo, menor espuma)"),
        _ => (5, "5. Formulacao geral (adicionar sob agitacao constante)"),
    }
}

fn default_products_for_crop(crop_type: &str) -> Vec<SprayProductInput> {
    if crop_type.eq_ignore_ascii_case("maca") {
        vec![
            SprayProductInput {
                name: "Mancozebe 800 WG (protetor sarna)".into(),
                formulation: "WG".into(),
                dose_value: 200.0,
                dose_basis: "per_100l".into(),
                unit: "g".into(),
                unit_price_brl: 0.055, // R$ 55/kg -> R$ 0.055/g
                phi_days: 21,
            },
            SprayProductInput {
                name: "Captana 480 SC (controle sarna)".into(),
                formulation: "SC".into(),
                dose_value: 250.0,
                dose_basis: "per_100l".into(),
                unit: "mL".into(),
                unit_price_brl: 0.068,
                phi_days: 14,
            },
            SprayProductInput {
                name: "Adjuvante Antideriva / Espalhante".into(),
                formulation: "AD".into(),
                dose_value: 0.10,
                dose_basis: "pct_vv".into(),
                unit: "L".into(),
                unit_price_brl: 48.0,
                phi_days: 0,
            },
        ]
    } else {
        vec![
            SprayProductInput {
                name: "Oxicloreto de Cobre 500 WG (mildio)".into(),
                formulation: "WG".into(),
                dose_value: 2.0,
                dose_basis: "per_ha".into(),
                unit: "kg".into(),
                unit_price_brl: 52.0,
                phi_days: 7,
            },
            SprayProductInput {
                name: "Enxofre 800 SC (oidio preventivo)".into(),
                formulation: "SC".into(),
                dose_value: 250.0,
                dose_basis: "per_100l".into(),
                unit: "mL".into(),
                unit_price_brl: 0.032,
                phi_days: 7,
            },
            SprayProductInput {
                name: "Adjuvante Antideriva Siliconado".into(),
                formulation: "AD".into(),
                dose_value: 0.10,
                dose_basis: "pct_vv".into(),
                unit: "L".into(),
                unit_price_brl: 58.0,
                phi_days: 0,
            },
        ]
    }
}

pub fn validate_spray_plan_request(req: &SprayPlanRequest) -> Result<(), String> {
    if !matches!(req.volume_mode.as_str(), "vra_subzones" | "uniform" | "trv") {
        return Err("volume_mode invalido. Use 'vra_subzones', 'uniform' ou 'trv'.".into());
    }
    if !req.tank_capacity_l.is_finite() || !(20.0..=10000.0).contains(&req.tank_capacity_l) {
        return Err("tank_capacity_l deve estar entre 20 e 10000 litros.".into());
    }
    if !req.dead_volume_l.is_finite() || req.dead_volume_l < 0.0 || req.dead_volume_l >= req.tank_capacity_l * 0.25 {
        return Err("dead_volume_l deve ser >= 0 e menor que 25% da capacidade do tanque.".into());
    }
    if !req.safety_margin_pct.is_finite() || !(0.0..=25.0).contains(&req.safety_margin_pct) {
        return Err("safety_margin_pct deve estar entre 0% e 25%.".into());
    }
    if !req.work_rate_ha_h.is_finite() || !(0.2..=20.0).contains(&req.work_rate_ha_h) {
        return Err("work_rate_ha_h deve estar entre 0.2 e 20.0 ha/h.".into());
    }
    if !req.refill_time_min.is_finite() || !(2.0..=120.0).contains(&req.refill_time_min) {
        return Err("refill_time_min deve estar entre 2 e 120 minutos.".into());
    }
    if let Some(area) = req.custom_area_ha {
        if !area.is_finite() || !(0.05..=5000.0).contains(&area) {
            return Err("custom_area_ha deve estar entre 0.05 e 5000 hectares.".into());
        }
    }
    if let Some(bv) = req.base_volume_l_ha {
        if !bv.is_finite() || !(40.0..=2000.0).contains(&bv) {
            return Err("base_volume_l_ha deve estar entre 40 e 2000 L/ha.".into());
        }
    }
    if req.volume_mode == "trv" {
        if let Some(h) = req.canopy_height_m {
            if !h.is_finite() || !(0.4..=8.0).contains(&h) {
                return Err("canopy_height_m deve estar entre 0.4 e 8.0 m.".into());
            }
        }
        if let Some(w) = req.canopy_width_m {
            if !w.is_finite() || !(0.2..=6.0).contains(&w) {
                return Err("canopy_width_m deve estar entre 0.2 e 6.0 m.".into());
            }
        }
        if let Some(rs) = req.row_spacing_m {
            if !rs.is_finite() || !(1.0..=10.0).contains(&rs) {
                return Err("row_spacing_m deve estar entre 1.0 e 10.0 m.".into());
            }
        }
    }
    if req.products.len() > 12 {
        return Err("Maximo de 12 produtos por calda por seguranca de compatibilidade fisico-quimica.".into());
    }
    for (i, p) in req.products.iter().enumerate() {
        if p.name.trim().is_empty() {
            return Err(format!("Produto #{} sem nome.", i + 1));
        }
        if !p.dose_value.is_finite() || p.dose_value <= 0.0 {
            return Err(format!("Dose do produto '{}' deve ser maior que zero.", p.name));
        }
        if !matches!(p.dose_basis.as_str(), "per_ha" | "per_100l" | "pct_vv") {
            return Err(format!(
                "dose_basis invalido para '{}'. Use 'per_ha', 'per_100l' ou 'pct_vv'.",
                p.name
            ));
        }
        if p.dose_basis == "pct_vv" && p.dose_value > 10.0 {
            return Err(format!(
                "Concentracao pct_vv de '{}' acima de 10% v/v excede limite agronomico seguro.",
                p.name
            ));
        }
        if !matches!(p.unit.as_str(), "g" | "kg" | "mL" | "ml" | "L" | "l") {
            return Err(format!(
                "Unidade '{}' invalida para '{}'. Use g, kg, mL ou L.",
                p.unit, p.name
            ));
        }
        if !p.unit_price_brl.is_finite() || p.unit_price_brl < 0.0 {
            return Err(format!("Preco unitario invalido para '{}'.", p.name));
        }
        if p.phi_days < 0 || p.phi_days > 365 {
            return Err(format!("Periodo de carencia (PHI) de '{}' deve estar entre 0 e 365 dias.", p.name));
        }
    }
    Ok(())
}

pub async fn compute_spray_plan(
    http: &reqwest::Client,
    cfg: &AppConfig,
    parcel: Option<&Parcel>,
    req: &SprayPlanRequest,
) -> Result<SprayPlanResult, String> {
    validate_spray_plan_request(req)?;

    let crop_type = parcel
        .map(|p| p.crop_type.clone())
        .or_else(|| req.crop_type.clone())
        .unwrap_or_else(|| "uva".into());

    let total_area_ha = req
        .custom_area_ha
        .or_else(|| parcel.map(|p| p.area_ha))
        .ok_or_else(|| "Informe parcel_id valido ou custom_area_ha > 0.".to_string())?;

    let default_uniform_l_ha = if crop_type.eq_ignore_ascii_case("maca") {
        450.0
    } else {
        350.0
    };

    // 1. Determinar zonas e volume de calda (VRA subzones, TRV ou Uniforme)
    let mut trv_m3_ha: Option<f64> = None;
    let mut zones: Vec<SprayZoneBreakdown> = Vec::new();

    if req.volume_mode == "vra_subzones" {
        if let Some(p) = parcel {
            let rows = req.vra_rows.clamp(1, 6);
            let cols = req.vra_cols.clamp(1, 6);
            let fc = build_management_subzones(p, rows, cols);
            let feats = fc
                .get("features")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            let raw_area_sum: f64 = feats
                .iter()
                .filter_map(|f| f["properties"]["area_ha"].as_f64())
                .sum();
            let area_scale = if raw_area_sum > 0.001 {
                total_area_ha / raw_area_sum
            } else {
                1.0
            };

            // Escala opcional se base_volume_l_ha foi informado para calibrar teto da calda
            let raw_rates: Vec<f64> = feats
                .iter()
                .filter_map(|f| f["properties"]["spray_l_ha"].as_f64())
                .collect();
            let mean_raw_rate = if !raw_rates.is_empty() {
                raw_rates.iter().sum::<f64>() / raw_rates.len() as f64
            } else {
                default_uniform_l_ha
            };
            let rate_scale = req
                .base_volume_l_ha
                .map(|bv| (bv / mean_raw_rate.max(1.0)).clamp(0.4, 2.5))
                .unwrap_or(1.0);

            for f in &feats {
                let props = &f["properties"];
                let z_id = props["zone_id"].as_str().unwrap_or("Z1").to_string();
                let z_area = round3(props["area_ha"].as_f64().unwrap_or(0.0) * area_scale);
                let z_ndvi = round2(props["ndvi_zone"].as_f64().unwrap_or(p.ndvi_current));
                let z_rate = round1((props["spray_l_ha"].as_f64().unwrap_or(default_uniform_l_ha) * rate_scale).clamp(80.0, 1500.0));
                let z_vol = round1(z_area * z_rate);
                let prio = props["priority_label"]
                    .as_str()
                    .unwrap_or("Media (dose calibrada)")
                    .to_string();
                zones.push(SprayZoneBreakdown {
                    zone_id: z_id,
                    area_ha: z_area,
                    ndvi_zone: z_ndvi,
                    spray_l_ha: z_rate,
                    mix_volume_l: z_vol,
                    priority_label: prio,
                });
            }
        }
    } else if req.volume_mode == "trv" {
        let h = req
            .canopy_height_m
            .unwrap_or(if crop_type.eq_ignore_ascii_case("maca") { 3.2 } else { 1.85 });
        let w = req
            .canopy_width_m
            .unwrap_or(if crop_type.eq_ignore_ascii_case("maca") { 1.5 } else { 0.85 });
        let rs = req
            .row_spacing_m
            .unwrap_or(if crop_type.eq_ignore_ascii_case("maca") { 3.8 } else { 2.6 });
        let trv = round1((h * w * 10000.0) / rs);
        trv_m3_ha = Some(trv);
        // Formula agronomica TRV (Sutton & Unrath adaptada para viticultura/pomicultura de clima temperado)
        let trv_rate = round1((trv * 0.02 + 75.0).clamp(150.0, 1000.0));
        zones.push(SprayZoneBreakdown {
            zone_id: format!("{}-TRV", parcel.map(|p| p.code.as_str()).unwrap_or("TALHAO")),
            area_ha: round3(total_area_ha),
            ndvi_zone: parcel.map(|p| p.ndvi_current).unwrap_or(0.70),
            spray_l_ha: trv_rate,
            mix_volume_l: round1(total_area_ha * trv_rate),
            priority_label: format!("TRV calibrado ({trv} m3/ha)"),
        });
    }

    if zones.is_empty() {
        let rate = round1(req.base_volume_l_ha.unwrap_or(default_uniform_l_ha));
        zones.push(SprayZoneBreakdown {
            zone_id: format!("{}-UNIF", parcel.map(|p| p.code.as_str()).unwrap_or("TALHAO")),
            area_ha: round3(total_area_ha),
            ndvi_zone: parcel.map(|p| p.ndvi_current).unwrap_or(0.70),
            spray_l_ha: rate,
            mix_volume_l: round1(total_area_ha * rate),
            priority_label: "Aplicacao uniforme".into(),
        });
    }

    let net_mix_volume_l = round1(zones.iter().map(|z| z.mix_volume_l).sum::<f64>());
    let weighted_volume_l_ha = round1(net_mix_volume_l / total_area_ha.max(0.001));

    // Referencia convencional uniforme para calcular economia real da taxa variavel (VRA/TRV)
    let max_zone_rate = zones
        .iter()
        .map(|z| z.spray_l_ha)
        .fold(default_uniform_l_ha, f64::max);
    let uniform_reference_l_ha = if req.volume_mode == "uniform" {
        weighted_volume_l_ha
    } else {
        round1(req.base_volume_l_ha.unwrap_or(max_zone_rate.max(default_uniform_l_ha)))
    };
    let uniform_total_l = round1(total_area_ha * uniform_reference_l_ha);
    let vra_water_saved_l = round1((uniform_total_l - net_mix_volume_l).max(0.0));
    let vra_savings_pct = if uniform_total_l > 0.0 {
        round1((vra_water_saved_l / uniform_total_l) * 100.0)
    } else {
        0.0
    };

    // 2. Dimensionamento de tanques (capacidade util = capacidade - volume morto)
    let gross_mix_volume_l = round1(net_mix_volume_l * (1.0 + req.safety_margin_pct / 100.0));
    let effective_tank_l = round1(req.tank_capacity_l - req.dead_volume_l);
    let raw_full = (gross_mix_volume_l / effective_tank_l).floor() as usize;
    let raw_rem = round1(gross_mix_volume_l - (raw_full as f64) * effective_tank_l);
    let (full_tanks_count, partial_tank_l) = if raw_rem < 1.0 && raw_full > 0 {
        (raw_full, 0.0)
    } else {
        (raw_full, raw_rem)
    };
    let total_tanks_count = full_tanks_count + if partial_tank_l > 0.0 { 1 } else { 0 };

    // 3. Calculo de produtos + ordem fisico-quimica de mistura (WALES / ABNT)
    let (used_default_recipe, raw_products) = if req.products.is_empty() {
        (true, default_products_for_crop(&crop_type))
    } else {
        (false, req.products.clone())
    };

    let mut calculated_products: Vec<SprayProductCalculated> = raw_products
        .iter()
        .map(|p| {
            let (rank, stage) = mixing_order_for_formulation(&p.formulation);
            let normalized_unit = match p.unit.as_str() {
                "ml" => "mL".to_string(),
                "l" => "L".to_string(),
                other => other.to_string(),
            };
            let total_amount = match p.dose_basis.as_str() {
                "per_ha" => p.dose_value * total_area_ha * (1.0 + req.safety_margin_pct / 100.0),
                "per_100l" => p.dose_value * (gross_mix_volume_l / 100.0),
                "pct_vv" => {
                    // % v/v: litros se unidade L, mililitros se unidade mL
                    let liters = gross_mix_volume_l * (p.dose_value / 100.0);
                    if normalized_unit == "mL" {
                        liters * 1000.0
                    } else {
                        liters
                    }
                }
                _ => p.dose_value * total_area_ha,
            };

            let full_ratio = if gross_mix_volume_l > 0.0 && full_tanks_count > 0 {
                (effective_tank_l / gross_mix_volume_l).min(1.0)
            } else {
                0.0
            };
            let partial_ratio = if gross_mix_volume_l > 0.0 && partial_tank_l > 0.0 {
                (partial_tank_l / gross_mix_volume_l).min(1.0)
            } else {
                0.0
            };

            let total_amt = round3(total_amount);
            let per_full = round3(total_amount * full_ratio);
            let per_partial = round3(total_amount * partial_ratio);
            let total_cost = round2(total_amt * p.unit_price_brl);
            let cost_ha = round2(total_cost / total_area_ha.max(0.001));

            SprayProductCalculated {
                name: p.name.trim().to_string(),
                formulation: p.formulation.trim().to_uppercase(),
                mixing_order_rank: rank,
                mixing_stage: stage.to_string(),
                dose_value: p.dose_value,
                dose_basis: p.dose_basis.clone(),
                unit: normalized_unit,
                total_amount: total_amt,
                per_full_tank_amount: per_full,
                per_partial_tank_amount: per_partial,
                total_cost_brl: total_cost,
                cost_per_ha_brl: cost_ha,
                phi_days: p.phi_days,
            }
        })
        .collect();

    calculated_products.sort_by_key(|p| (p.mixing_order_rank, p.name.clone()));

    let total_products_cost_brl = round2(calculated_products.iter().map(|p| p.total_cost_brl).sum());
    let cost_per_ha_brl = round2(total_products_cost_brl / total_area_ha.max(0.001));
    let max_phi_days = calculated_products.iter().map(|p| p.phi_days).max().unwrap_or(0);
    let harvest_safe_after_estimate = (Utc::now() + Duration::days(max_phi_days))
        .format("%Y-%m-%d")
        .to_string();

    // Sequencia passo-a-passo de preparo da calda (padrao seguranca agricola)
    let mut mixing_sequence = vec![MixingStep {
        step: 1,
        stage: "Agua inicial (50% do tanque)".into(),
        instruction: format!(
            "Abastecer {:.0} L de agua limpa ({:.0}% da capacidade util de {:.0} L) e ligar agitacao hidraulica/mecanica.",
            effective_tank_l * 0.5,
            50.0,
            effective_tank_l
        ),
    }];
    for p in &calculated_products {
        let step_num = mixing_sequence.len() + 1;
        let tank_qty = if full_tanks_count > 0 {
            format!("{} {} por tanque cheio", p.per_full_tank_amount, p.unit)
        } else {
            format!("{} {} no tanque parcial", p.per_partial_tank_amount, p.unit)
        };
        mixing_sequence.push(MixingStep {
            step: step_num,
            stage: p.mixing_stage.clone(),
            instruction: format!(
                "Adicionar {} [{}] — {} (total operacao: {} {}). Aguardar homogeneizacao completa.",
                p.name, p.formulation, tank_qty, p.total_amount, p.unit
            ),
        });
    }
    mixing_sequence.push(MixingStep {
        step: mixing_sequence.len() + 1,
        stage: "Completar volume & triplice lavagem".into(),
        instruction: format!(
            "Realizar triplice lavagem das embalagens vazias no tanque, completar ate {:.1} L (mantendo {:.1} L de volume morto de seguranca) e manter agitacao ate o fim da aplicacao.",
            effective_tank_l, req.dead_volume_l
        ),
    });

    // Lista detalhada de cargas de tanque (ate 20 cargas detalhadas para evitar payloads gigantes)
    let mut tank_loads = Vec::new();
    let max_listed_full = full_tanks_count.min(20);
    for idx in 1..=max_listed_full {
        let area_cov = round2((effective_tank_l / gross_mix_volume_l.max(1.0)) * total_area_ha);
        let prod_items: Vec<Value> = calculated_products
            .iter()
            .map(|p| {
                json!({
                    "name": p.name,
                    "formulation": p.formulation,
                    "amount": p.per_full_tank_amount,
                    "unit": p.unit
                })
            })
            .collect();
        tank_loads.push(TankLoadSummary {
            load_number: idx,
            kind: "completo".into(),
            mix_volume_l: effective_tank_l,
            load_pct_of_effective: 100.0,
            area_covered_ha: area_cov,
            products: prod_items,
        });
    }
    if partial_tank_l > 0.0 {
        let area_cov = round2((partial_tank_l / gross_mix_volume_l.max(1.0)) * total_area_ha);
        let pct = round1((partial_tank_l / effective_tank_l.max(1.0)) * 100.0);
        let prod_items: Vec<Value> = calculated_products
            .iter()
            .map(|p| {
                json!({
                    "name": p.name,
                    "formulation": p.formulation,
                    "amount": p.per_partial_tank_amount,
                    "unit": p.unit
                })
            })
            .collect();
        tank_loads.push(TankLoadSummary {
            load_number: full_tanks_count + 1,
            kind: "parcial_final".into(),
            mix_volume_l: partial_tank_l,
            load_pct_of_effective: pct,
            area_covered_ha: area_cov,
            products: prod_items,
        });
    }

    // 4. Tempo operacional (aplicacao + reabastecimentos)
    let spray_time_hours = round2(total_area_ha / req.work_rate_ha_h);
    let refill_time_hours = round2((total_tanks_count as f64) * (req.refill_time_min / 60.0));
    let total_operation_hours = round2(spray_time_hours + refill_time_hours);

    // 5. Cruzamento com janelas climaticas de 72h sem deriva
    let weather_windows = if req.include_weather_windows {
        let wq = SprayWindowQuery {
            parcel_id: req.parcel_id.clone(),
            lat: req.lat,
            lon: req.lon,
            altitude_m: req.altitude_m,
            hours: req.hours,
            offline: req.offline,
        };
        Some(fetch_spray_windows(http, cfg, parcel, &wq).await?)
    } else {
        None
    };

    let required_hours_ceil = total_operation_hours.ceil().max(1.0) as usize;
    let (operational_verdict, operational_recommendation, fits_single_green_window, recommended_window) =
        if let Some(ref w) = weather_windows {
            if let Some(fit_win) = w
                .best_windows
                .iter()
                .find(|b| b.duration_hours >= required_hours_ceil)
                .cloned()
            {
                (
                    "LIBERADO_JANELA_VERDE".to_string(),
                    format!(
                        "Janela verde continua encontrada ({} a {}, {}h uteis, vento medio {} km/h, UR {}%) suficiente para concluir os {} tanques ({:.2}h) sem risco de deriva.",
                        fit_win.start_time,
                        fit_win.end_time,
                        fit_win.duration_hours,
                        fit_win.avg_wind_kmh,
                        fit_win.avg_rh_pct,
                        total_tanks_count,
                        total_operation_hours
                    ),
                    Some(true),
                    Some(fit_win),
                )
            } else if let Some(best_g) = w.summary.best_green_window.clone() {
                (
                    "FRACIONAR_JANELAS_VERDES".to_string(),
                    format!(
                        "A operacao demanda {:.2}h ({} tanques), acima da maior janela verde continua ({}h em {} a {}). Fracione os tanques entre as {} janelas verdes disponiveis nas proximas {}h.",
                        total_operation_hours,
                        total_tanks_count,
                        best_g.duration_hours,
                        best_g.start_time,
                        best_g.end_time,
                        w.best_windows.len(),
                        w.summary.total_hours
                    ),
                    Some(false),
                    Some(best_g),
                )
            } else if let Some(best_y) = w.summary.best_caution_window.clone() {
                (
                    "CAUTELA_JANELA_AMARELA".to_string(),
                    format!(
                        "Nenhuma janela verde plena nas proximas {}h. Melhor alternativa em cautela: {} a {} ({}h, vento medio {} km/h) — obrigatorio bico de inducao de ar (gota grossa) e adjuvante antideriva.",
                        w.summary.total_hours,
                        best_y.start_time,
                        best_y.end_time,
                        best_y.duration_hours,
                        best_y.avg_wind_kmh
                    ),
                    Some(false),
                    Some(best_y),
                )
            } else {
                (
                    "ADIAR_RISCO_DERIVA".to_string(),
                    format!(
                        "Condicoes meteorologicas proibitivas nas proximas {}h (vento forte, baixa umidade ou chuva). Adiar a pulverizacao para evitar deriva e lavagem de calda.",
                        w.summary.total_hours
                    ),
                    Some(false),
                    None,
                )
            }
        } else {
            (
                "CALCULO_CALDA_SEM_METEO".to_string(),
                format!(
                    "Calda dimensionada: {:.1} L em {} tanques ({:.2}h estimadas). Ative include_weather_windows=true para validar risco de deriva.",
                    gross_mix_volume_l, total_tanks_count, total_operation_hours
                ),
                None,
                None,
            )
        };

    Ok(SprayPlanResult {
        generated_at: Utc::now().to_rfc3339(),
        parcel_id: parcel.map(|p| p.id.clone()),
        parcel_code: parcel.map(|p| p.code.clone()),
        parcel_name: parcel.map(|p| p.name.clone()),
        crop_type,
        cultivar: parcel.map(|p| p.cultivar.clone()),
        volume_mode: req.volume_mode.clone(),
        total_area_ha: round3(total_area_ha),
        trv_m3_ha,
        weighted_volume_l_ha,
        uniform_reference_l_ha,
        net_mix_volume_l,
        safety_margin_pct: req.safety_margin_pct,
        gross_mix_volume_l,
        vra_water_saved_l,
        vra_savings_pct,
        tank_capacity_l: req.tank_capacity_l,
        dead_volume_l: req.dead_volume_l,
        effective_tank_l,
        full_tanks_count,
        partial_tank_l,
        total_tanks_count,
        work_rate_ha_h: req.work_rate_ha_h,
        refill_time_min: req.refill_time_min,
        spray_time_hours,
        refill_time_hours,
        total_operation_hours,
        total_products_cost_brl,
        cost_per_ha_brl,
        max_phi_days,
        harvest_safe_after_estimate,
        used_default_recipe,
        zones,
        products: calculated_products,
        mixing_sequence,
        tank_loads,
        operational_verdict,
        operational_recommendation,
        fits_single_green_window,
        recommended_window,
        weather_windows,
        saved_plan_id: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_psychrometric_delta_t_and_dew_point() {
        // 20 C, 70% RH -> Delta-T should be around 3.6 C (ideal 2..8 C), dew point ~14.4 C
        let dt = compute_delta_t_c(20.0, 70.0);
        assert!((2.5..=4.8).contains(&dt), "Delta-T inesperado: {dt}");
        let dp = compute_dew_point_c(20.0, 70.0);
        assert!((13.5..=15.5).contains(&dp), "Ponto de orvalho inesperado: {dp}");
        let vpd = compute_vpd_kpa(20.0, 70.0);
        assert!((0.60..=0.80).contains(&vpd), "VPD inesperado: {vpd}");

        // Hot & dry: 34 C, 30% RH -> Delta-T > 10 C (prohibitive evaporation)
        let dt_hot = compute_delta_t_c(34.0, 30.0);
        assert!(dt_hot > 10.0, "Esperado Delta-T > 10 C em 34 C / 30% UR, obtido {dt_hot}");
    }

    #[test]
    fn test_classify_spray_hour_green_yellow_red() {
        let green = classify_spray_hour(0, "2026-12-05T07:00".into(), 19.0, 72.0, 6.2, 9.0, 0.0, 5.0);
        assert_eq!(green.status, "verde");
        assert!(green.limiting_factors.is_empty());

        // Wind 12 km/h (between 10 and 15) -> amarela
        let yellow = classify_spray_hour(1, "2026-12-05T13:00".into(), 25.0, 62.0, 12.0, 14.5, 0.0, 10.0);
        assert_eq!(yellow.status, "amarela");
        assert!(!yellow.limiting_factors.is_empty());

        // High wind >= 15 -> vermelha
        let red_wind = classify_spray_hour(2, "2026-12-05T15:00".into(), 23.0, 68.0, 16.5, 23.0, 0.0, 10.0);
        assert_eq!(red_wind.status, "vermelha");

        // Rain >= 0.5 mm -> vermelha
        let red_rain = classify_spray_hour(3, "2026-12-05T19:00".into(), 18.0, 88.0, 5.0, 7.0, 1.2, 75.0);
        assert_eq!(red_rain.status, "vermelha");

        // Frost <= 2 C -> vermelha
        let red_frost = classify_spray_hour(4, "2026-07-15T05:00".into(), 1.5, 92.0, 3.0, 4.0, 0.0, 5.0);
        assert_eq!(red_frost.status, "vermelha");

        // Inversion advisory when wind < 2 and delta_t < 2
        let inv = classify_spray_hour(5, "2026-12-05T05:00".into(), 12.0, 96.0, 1.2, 1.8, 0.0, 0.0);
        assert!(inv.inversion_risk);
        assert!(!inv.advisories.is_empty());
    }

    #[test]
    fn test_mixing_order_wales() {
        let (r_ph, _) = mixing_order_for_formulation("PH");
        let (r_wp, _) = mixing_order_for_formulation("WP");
        let (r_wg, _) = mixing_order_for_formulation("WG");
        let (r_sc, _) = mixing_order_for_formulation("SC");
        let (r_ec, _) = mixing_order_for_formulation("EC");
        let (r_sl, _) = mixing_order_for_formulation("SL");
        let (r_ad, _) = mixing_order_for_formulation("AD");
        assert!(r_ph < r_wp && r_wp < r_wg && r_wg < r_sc && r_sc < r_ec && r_ec < r_sl && r_sl < r_ad);
    }
}
