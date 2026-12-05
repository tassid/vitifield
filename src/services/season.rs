use std::collections::BTreeMap;

use chrono::{Datelike, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::config::AppConfig;
use crate::db::{Database, SeasonChillCacheRow};
use crate::models::Parcel;
use crate::services::meteo::utah_chill_units;

const LAPSE_RATE_C_PER_M: f64 = 0.0065;

// Constantes do Modelo Dinamico de Porcoes de Frio (Fishman et al., 1987; Erez et al., 1990)
const DYN_E0: f64 = 4153.5;
const DYN_E1: f64 = 12888.8;
const DYN_A0: f64 = 139_500.0;
const DYN_A1: f64 = 2.567e18;
const DYN_SLP: f64 = 1.6;
const DYN_TETMLT: f64 = 277.0;

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HourlyTempSeries {
    pub timestamps: Vec<String>,
    pub temperatures_c: Vec<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SeasonChillParams {
    pub year: i32,
    pub lat: f64,
    pub lon: f64,
    pub altitude_m: i32,
    pub start_date: String,
    pub end_date: String,
    pub refresh: bool,
    pub offline: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CustomSeasonEvaluateRequest {
    #[serde(default = "default_season_year")]
    pub year: i32,
    #[serde(default = "default_altitude")]
    pub altitude_m: i32,
    pub label: Option<String>,
    pub timestamps: Option<Vec<String>>,
    pub temperatures_c: Option<Vec<f64>>,
    pub csv_text: Option<String>,
}

fn default_season_year() -> i32 {
    2025
}

fn default_altitude() -> i32 {
    970
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MonthlyChillSummary {
    pub month: String,
    pub label: String,
    pub hours_count: usize,
    pub hf_le_7_2: usize,
    pub hf_0_to_7_2: usize,
    pub hf_le_10_0: usize,
    pub utah_net_cu: f64,
    pub utah_modified_cu: f64,
    pub chill_portions: f64,
    pub frost_hours_le_2c: usize,
    pub frost_hours_le_0c: usize,
    pub temp_min_c: f64,
    pub temp_mean_c: f64,
    pub temp_max_c: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CumulativePoint {
    pub date: String,
    pub hf_le_7_2_cum: usize,
    pub utah_modified_cum: f64,
    pub chill_portions_cum: f64,
    pub temp_min_day_c: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CultivarDormancyStatus {
    pub id: String,
    pub name: String,
    pub cultivar: String,
    pub crop_type: String,
    pub altitude_m: i32,
    pub altitude_temp_delta_c: f64,
    pub required_hf: i32,
    pub accumulated_hf: usize,
    pub deficit_hf: i32,
    pub progress_pct: f64,
    pub progress_capped_pct: f64,
    pub status: String,
    pub status_label: String,
    pub dormancy_break_date: Option<String>,
    pub projected_break_date: Option<String>,
    pub days_to_break_est: Option<i64>,
    pub recommendation: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChillSummaryMetrics {
    pub hours_analyzed: usize,
    pub days_analyzed: usize,
    pub hf_le_7_2: usize,
    pub hf_0_to_7_2: usize,
    pub hf_le_10_0: usize,
    pub utah_net_cu: f64,
    pub utah_modified_cu: f64,
    pub chill_portions_dynamic: f64,
    pub frost_hours_le_2c: usize,
    pub frost_hours_le_0c: usize,
    pub temp_min_c: f64,
    pub temp_mean_c: f64,
    pub temp_max_c: f64,
    pub recent_14d_hf_per_day: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SeasonChillReport {
    pub season_year: i32,
    pub window: Value,
    pub coordinates: Value,
    pub data_origin: String,
    pub source_label: String,
    pub is_synthetic: bool,
    pub cache_hit: bool,
    pub cached_at: Option<String>,
    pub fallback_reason: Option<String>,
    pub summary: ChillSummaryMetrics,
    pub monthly_breakdown: Vec<MonthlyChillSummary>,
    pub cumulative_curve: Vec<CumulativePoint>,
    pub cultivar_benchmarks: Vec<CultivarDormancyStatus>,
    pub parcel_dormancy: Vec<CultivarDormancyStatus>,
}

#[allow(clippy::too_many_arguments)]
pub fn validate_params(
    year: Option<i32>,
    lat: Option<f64>,
    lon: Option<f64>,
    altitude_m: Option<i32>,
    start_date: Option<String>,
    end_date: Option<String>,
    refresh: bool,
    offline: bool,
    cfg: &AppConfig,
) -> Result<SeasonChillParams, String> {
    let year_val = year.unwrap_or(2025);
    if !(1980..=2030).contains(&year_val) {
        return Err(format!(
            "Ano de safra invalido ({year_val}). Informe um valor entre 1980 e 2030."
        ));
    }

    let lat_val = lat.unwrap_or(cfg.default_lat);
    let lon_val = lon.unwrap_or(cfg.default_lon);
    if !lat_val.is_finite() || !(-90.0..=90.0).contains(&lat_val) {
        return Err(format!("Latitude invalida ({lat_val}). Deve estar entre -90 e 90."));
    }
    if !lon_val.is_finite() || !(-180.0..=180.0).contains(&lon_val) {
        return Err(format!("Longitude invalida ({lon_val}). Deve estar entre -180 e 180."));
    }

    let alt_val = altitude_m.unwrap_or(cfg.default_altitude_m);
    if !(-100..=5000).contains(&alt_val) {
        return Err(format!(
            "Altitude invalida ({alt_val} m). Deve estar entre -100 m e 5000 m."
        ));
    }

    let start_str = start_date
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("{year_val}-05-01"));
    let end_str = end_date
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("{year_val}-09-30"));

    let d_start = NaiveDate::parse_from_str(start_str.trim(), "%Y-%m-%d")
        .map_err(|_| format!("start_date invalido ('{start_str}'). Use o formato YYYY-MM-DD."))?;
    let d_end = NaiveDate::parse_from_str(end_str.trim(), "%Y-%m-%d")
        .map_err(|_| format!("end_date invalido ('{end_str}'). Use o formato YYYY-MM-DD."))?;

    if d_start > d_end {
        return Err(format!(
            "Intervalo de datas invalido: start_date ({start_str}) e posterior a end_date ({end_str})."
        ));
    }
    let span_days = (d_end - d_start).num_days();
    if span_days > 366 {
        return Err(format!(
            "Janela sazonal excede 366 dias ({span_days} dias). Limite maximo: 1 ano por consulta."
        ));
    }

    Ok(SeasonChillParams {
        year: year_val,
        lat: (lat_val * 10_000.0).round() / 10_000.0,
        lon: (lon_val * 10_000.0).round() / 10_000.0,
        altitude_m: alt_val,
        start_date: d_start.format("%Y-%m-%d").to_string(),
        end_date: d_end.format("%Y-%m-%d").to_string(),
        refresh,
        offline,
    })
}

/// Calcula o passo horario do Modelo Dinamico (Fishman/Erez) retornando o incremento de Chill Portions.
fn dynamic_chill_step(temp_c: f64, inter_s: &mut f64) -> f64 {
    let t_k = (temp_c + 273.15).clamp(220.0, 340.0);
    let aa = DYN_A0 / DYN_A1;
    let ee = DYN_E1 - DYN_E0;

    let ftmprt = (DYN_SLP * DYN_TETMLT * (t_k - DYN_TETMLT) / t_k).clamp(-50.0, 50.0);
    let sr = ftmprt.exp();
    let xi = sr / (1.0 + sr);
    let xs = aa * (ee / t_k).exp();
    let ak1 = DYN_A1 * (-DYN_E1 / t_k).exp();

    let inter_e = xs - (xs - *inter_s) * (-ak1).exp();
    if inter_e < 1.0 {
        *inter_s = inter_e.max(0.0);
        0.0
    } else {
        let delt = xi * inter_e;
        *inter_s = (inter_e - delt).max(0.0);
        delt
    }
}

/// Calcula Porcoes de Frio (Dynamic Model) para uma serie horaria de temperaturas em graus Celsius.
pub fn compute_dynamic_chill_portions(temps: &[f64]) -> f64 {
    let mut inter_s = 0.0_f64;
    let mut cp = 0.0_f64;
    for &t in temps {
        cp += dynamic_chill_step(t, &mut inter_s);
    }
    round2(cp)
}

/// Gera serie horaria sintetica deterministica e fisicamente calibrada para inverno nos Campos de Cima da Serra (Vacaria/RS)
/// ou outra latitude/altitude, sempre claramente rotulada como `is_synthetic: true`.
pub fn generate_synthetic_winter_series(
    year: i32,
    lat: f64,
    lon: f64,
    altitude_m: i32,
    start_date: &str,
    end_date: &str,
) -> Result<HourlyTempSeries, String> {
    let d_start = NaiveDate::parse_from_str(start_date, "%Y-%m-%d")
        .map_err(|_| format!("start_date invalido: {start_date}"))?;
    let d_end = NaiveDate::parse_from_str(end_date, "%Y-%m-%d")
        .map_err(|_| format!("end_date invalido: {end_date}"))?;
    if d_start > d_end {
        return Err("start_date posterior a end_date.".to_string());
    }

    let total_days = (d_end - d_start).num_days() as usize + 1;
    let mut timestamps = Vec::with_capacity(total_days * 24);
    let mut temperatures_c = Vec::with_capacity(total_days * 24);

    // Anomalia deterministica por ano (simula variacao natural entre invernos mais frios/amenos)
    // Ex.: 2024 (~El Nino residual, inverno mais ameno +0.75 C), 2025 (inverno classico -0.25 C), 2023 (+0.45 C)
    let year_anomaly = match year % 5 {
        0 => -0.25, // 2020, 2025: inverno tipico forte de Vacaria (~560-640 HF)
        1 => -0.60, // 2021, 2026: inverno frio (~680-760 HF)
        2 => 0.15,  // 2022: inverno medio
        3 => 0.45,  // 2023: inverno mais quente
        _ => 0.75,  // 2024: inverno ameno
    };

    // Ajuste por latitude (referencia Vacaria -28.514) e altitude (referencia 970 m)
    let lat_adj = (lat.abs() - 28.514) * -0.45;
    let alt_adj = -((altitude_m - 970) as f64) * LAPSE_RATE_C_PER_M;
    let lon_phase = ((lon * 100.0).sin()) * 0.35;

    for day_idx in 0..total_days {
        let date = d_start + Duration::days(day_idx as i64);
        let doy = date.ordinal() as f64;

        // Curva sazonal hemisferio sul: minimo climatologico perto do dia 192 (11 de julho)
        let seasonal_base = 12.6 - 4.4 * ((doy - 192.0) * std::f64::consts::TAU / 365.0).cos();
        // Passagem de frentes frias sinoticas (periodos de ~8.5 e ~15 dias)
        let phase_seed = (year as f64 * 1.37) + lon_phase;
        let front_wave = 3.6 * ((doy / 8.5) * std::f64::consts::TAU + phase_seed).sin()
            + 2.1 * ((doy / 15.2) * std::f64::consts::TAU + phase_seed * 0.7).cos();

        let daily_mean = seasonal_base + front_wave + year_anomaly + lat_adj + alt_adj;
        let diurnal_amp = 4.9 + 1.2 * ((doy / 6.3 + phase_seed).cos());

        for hour in 0..24u32 {
            // Minima termica as 06h, maxima as 15h
            let h_rad = ((hour as f64 - 6.0) / 24.0) * std::f64::consts::TAU;
            let diurnal = -diurnal_amp * h_rad.cos();
            let t = round1(daily_mean + diurnal);
            timestamps.push(format!("{}T{:02}:00", date.format("%Y-%m-%d"), hour));
            temperatures_c.push(t);
        }
    }

    Ok(HourlyTempSeries {
        timestamps,
        temperatures_c,
    })
}

fn month_label_pt(ym: &str) -> String {
    let parts: Vec<&str> = ym.split('-').collect();
    if parts.len() != 2 {
        return ym.to_string();
    }
    let m_name = match parts[1] {
        "01" => "Jan",
        "02" => "Fev",
        "03" => "Mar",
        "04" => "Abr",
        "05" => "Mai",
        "06" => "Jun",
        "07" => "Jul",
        "08" => "Ago",
        "09" => "Set",
        "10" => "Out",
        "11" => "Nov",
        "12" => "Dez",
        other => other,
    };
    format!("{m_name}/{}", parts[0])
}

fn date_part(ts: &str, fallback_idx: usize, fallback_year: i32) -> String {
    if ts.len() >= 10 && ts.as_bytes()[4] == b'-' && ts.as_bytes()[7] == b'-' {
        return ts[0..10].to_string();
    }
    let base = NaiveDate::from_ymd_opt(fallback_year, 5, 1)
        .unwrap_or_else(|| NaiveDate::from_ymd_opt(2025, 5, 1).unwrap());
    let d = base + Duration::days((fallback_idx / 24) as i64);
    d.format("%Y-%m-%d").to_string()
}

#[allow(clippy::too_many_arguments)]
fn evaluate_target_dormancy(
    id: &str,
    name: &str,
    cultivar: &str,
    crop_type: &str,
    target_altitude_m: i32,
    base_altitude_m: i32,
    required_hf: i32,
    dates: &[String],
    temps: &[f64],
    season_end_date: &str,
) -> CultivarDormancyStatus {
    let req = required_hf.max(1);
    let delta_t = -((target_altitude_m - base_altitude_m) as f64) * LAPSE_RATE_C_PER_M;

    let mut acc_hf = 0usize;
    let mut break_date: Option<String> = None;

    // Tambem calcula taxa recente dos ultimos 14 dias (336h) para projecao
    let recent_start = temps.len().saturating_sub(336);
    let mut recent_hf = 0usize;

    for (i, &t_raw) in temps.iter().enumerate() {
        let t_adj = t_raw + delta_t;
        if t_adj <= 7.2 {
            acc_hf += 1;
            if i >= recent_start {
                recent_hf += 1;
            }
            if break_date.is_none() && acc_hf as i32 >= req {
                break_date = dates.get(i).cloned();
            }
        }
    }

    let deficit = (req - acc_hf as i32).max(0);
    let raw_pct = (acc_hf as f64 / req as f64) * 100.0;
    let progress_pct = round1(raw_pct);
    let progress_capped_pct = round1(raw_pct.clamp(0.0, 100.0));

    let recent_days = ((temps.len() - recent_start) as f64 / 24.0).max(1.0);
    let recent_rate = recent_hf as f64 / recent_days;

    let last_date_str = dates.last().map(|s| s.as_str()).unwrap_or(season_end_date);
    let last_naive = NaiveDate::parse_from_str(last_date_str, "%Y-%m-%d").ok();
    let end_naive = NaiveDate::parse_from_str(season_end_date, "%Y-%m-%d").ok();
    let season_closed = match (last_naive, end_naive) {
        (Some(l), Some(e)) => l >= e,
        _ => true,
    };

    let (projected_break_date, days_to_break_est) = if break_date.is_some() {
        (None, Some(0))
    } else if !season_closed && recent_rate >= 0.25 {
        let est_days = (deficit as f64 / recent_rate).ceil() as i64;
        let proj = last_naive.map(|d| (d + Duration::days(est_days)).format("%Y-%m-%d").to_string());
        (proj, Some(est_days))
    } else {
        (None, None)
    };

    let (status, status_label, recommendation) = if acc_hf as i32 >= req {
        let bdate = break_date.as_deref().unwrap_or(last_date_str);
        let note = if req <= 300 {
            format!(
                "Meta de {req} HF satisfeita em {bdate} ({acc_hf} HF acumuladas). Atencao a geada tardia na brotacao precoce."
            )
        } else {
            format!(
                "Dormencia plenamente satisfeita em {bdate} ({acc_hf}/{req} HF). Brotacao natural uniforme esperada sem indutor."
            )
        };
        ("satisfeito".to_string(), "Satisfeito".to_string(), note)
    } else if progress_pct >= 80.0 {
        let note = if let Some(ref pdate) = projected_break_date {
            format!(
                "Faltam {deficit} HF ({progress_pct:.1}%). Projecao de quebra de dormencia em ~{pdate} mantendo o ritmo atual."
            )
        } else {
            format!(
                "Deficit leve de {deficit} HF ao fim da janela ({acc_hf}/{req} HF). Monitorar uniformidade de brotacao; avaliar oleo mineral se necessario."
            )
        };
        (
            if season_closed { "deficit_leve".to_string() } else { "em_progresso".to_string() },
            if season_closed { "Déficit Leve".to_string() } else { "Em Progresso".to_string() },
            note,
        )
    } else if progress_pct >= 55.0 {
        (
            "deficit_moderado".to_string(),
            "Déficit Moderado".to_string(),
            format!(
                "Deficit moderado de {deficit} HF ({acc_hf}/{req} HF). Risco de brotacao desuniforme; avaliar protocolo tecnico de quebra de dormencia sob receituario agronomico."
            ),
        )
    } else {
        (
            "deficit_severo".to_string(),
            "Déficit Severo".to_string(),
            format!(
                "Deficit severo de {deficit} HF ({acc_hf}/{req} HF). Inverno insuficiente para {cultivar}; planejar inducao de brotacao e manejo de copa."
            ),
        )
    };

    CultivarDormancyStatus {
        id: id.to_string(),
        name: name.to_string(),
        cultivar: cultivar.to_string(),
        crop_type: crop_type.to_string(),
        altitude_m: target_altitude_m,
        altitude_temp_delta_c: round2(delta_t),
        required_hf: req,
        accumulated_hf: acc_hf,
        deficit_hf: deficit,
        progress_pct,
        progress_capped_pct,
        status,
        status_label,
        dormancy_break_date: break_date,
        projected_break_date,
        days_to_break_est,
        recommendation,
    }
}

/// Computa o relatorio completo de horas de frio sazonal e dormencia a partir de uma serie horaria validada.
#[allow(clippy::too_many_arguments)]
pub fn compute_season_report(
    series: &HourlyTempSeries,
    year: i32,
    lat: f64,
    lon: f64,
    altitude_m: i32,
    start_date: &str,
    end_date: &str,
    data_origin: &str,
    source_label: &str,
    is_synthetic: bool,
    cache_hit: bool,
    cached_at: Option<String>,
    fallback_reason: Option<String>,
    parcels: &[Parcel],
) -> Result<SeasonChillReport, String> {
    let n = series.temperatures_c.len();
    if n == 0 {
        return Err("Serie horaria de temperaturas vazia.".to_string());
    }
    for (idx, &t) in series.temperatures_c.iter().enumerate() {
        if !t.is_finite() || !(-60.0..=65.0).contains(&t) {
            return Err(format!(
                "Temperatura fisicamente invalida no indice {idx}: {t} C (faixa aceita: -60 C a 65 C)."
            ));
        }
    }

    let dates: Vec<String> = (0..n)
        .map(|i| {
            series
                .timestamps
                .get(i)
                .map(|s| date_part(s, i, year))
                .unwrap_or_else(|| date_part("", i, year))
        })
        .collect();

    // Acumuladores globais e mensais
    struct MonthAcc {
        hours: usize,
        hf_72: usize,
        hf_0_72: usize,
        hf_10: usize,
        utah_net: f64,
        utah_mod_delta: f64,
        cp_delta: f64,
        frost_2: usize,
        frost_0: usize,
        tmin: f64,
        tmax: f64,
        tsum: f64,
    }

    let mut months: BTreeMap<String, MonthAcc> = BTreeMap::new();
    let mut daily_points: BTreeMap<String, (usize, f64, f64, f64)> = BTreeMap::new();

    let mut hf_72_total = 0usize;
    let mut hf_0_72_total = 0usize;
    let mut hf_10_total = 0usize;
    let mut utah_net_total = 0.0_f64;
    let mut utah_mod_total = 0.0_f64;
    let mut dyn_inter_s = 0.0_f64;
    let mut cp_total = 0.0_f64;
    let mut frost_2_total = 0usize;
    let mut frost_0_total = 0usize;
    let mut tmin_all = f64::INFINITY;
    let mut tmax_all = f64::NEG_INFINITY;
    let mut tsum_all = 0.0_f64;

    let recent_start = n.saturating_sub(336);
    let mut recent_hf = 0usize;

    for (i, (&t, d_str)) in series.temperatures_c.iter().zip(dates.iter()).enumerate() {
        let ym = if d_str.len() >= 7 {
            d_str[0..7].to_string()
        } else {
            format!("{year}-05")
        };

        let u = utah_chill_units(t);
        let prev_utah_mod = utah_mod_total;
        utah_mod_total = (utah_mod_total + u).max(0.0);
        let utah_mod_step = utah_mod_total - prev_utah_mod;

        let cp_step = dynamic_chill_step(t, &mut dyn_inter_s);
        cp_total += cp_step;
        utah_net_total += u;

        let is_hf72 = t <= 7.2;
        let is_hf072 = (0.0..=7.2).contains(&t);
        let is_hf10 = t <= 10.0;
        let is_f2 = t <= 2.0;
        let is_f0 = t <= 0.0;

        if is_hf72 {
            hf_72_total += 1;
            if i >= recent_start {
                recent_hf += 1;
            }
        }
        if is_hf072 {
            hf_0_72_total += 1;
        }
        if is_hf10 {
            hf_10_total += 1;
        }
        if is_f2 {
            frost_2_total += 1;
        }
        if is_f0 {
            frost_0_total += 1;
        }
        if t < tmin_all {
            tmin_all = t;
        }
        if t > tmax_all {
            tmax_all = t;
        }
        tsum_all += t;

        let entry = months.entry(ym).or_insert(MonthAcc {
            hours: 0,
            hf_72: 0,
            hf_0_72: 0,
            hf_10: 0,
            utah_net: 0.0,
            utah_mod_delta: 0.0,
            cp_delta: 0.0,
            frost_2: 0,
            frost_0: 0,
            tmin: f64::INFINITY,
            tmax: f64::NEG_INFINITY,
            tsum: 0.0,
        });
        entry.hours += 1;
        if is_hf72 { entry.hf_72 += 1; }
        if is_hf072 { entry.hf_0_72 += 1; }
        if is_hf10 { entry.hf_10 += 1; }
        entry.utah_net += u;
        entry.utah_mod_delta += utah_mod_step;
        entry.cp_delta += cp_step;
        if is_f2 { entry.frost_2 += 1; }
        if is_f0 { entry.frost_0 += 1; }
        if t < entry.tmin { entry.tmin = t; }
        if t > entry.tmax { entry.tmax = t; }
        entry.tsum += t;

        let day_entry = daily_points
            .entry(d_str.clone())
            .or_insert((hf_72_total, utah_mod_total, cp_total, t));
        day_entry.0 = hf_72_total;
        day_entry.1 = utah_mod_total;
        day_entry.2 = cp_total;
        if t < day_entry.3 {
            day_entry.3 = t;
        }
    }

    let monthly_breakdown: Vec<MonthlyChillSummary> = months
        .into_iter()
        .map(|(ym, m)| MonthlyChillSummary {
            label: month_label_pt(&ym),
            month: ym,
            hours_count: m.hours,
            hf_le_7_2: m.hf_72,
            hf_0_to_7_2: m.hf_0_72,
            hf_le_10_0: m.hf_10,
            utah_net_cu: round1(m.utah_net),
            utah_modified_cu: round1(m.utah_mod_delta),
            chill_portions: round2(m.cp_delta),
            frost_hours_le_2c: m.frost_2,
            frost_hours_le_0c: m.frost_0,
            temp_min_c: round1(m.tmin),
            temp_mean_c: round1(m.tsum / m.hours.max(1) as f64),
            temp_max_c: round1(m.tmax),
        })
        .collect();

    // Amostragem limpa da curva cumulativa (ate ~35 pontos incluindo primeiro e ultimo dia)
    let all_days: Vec<(String, (usize, f64, f64, f64))> = daily_points.into_iter().collect();
    let days_analyzed = all_days.len().max(1);
    let step = (all_days.len() / 30).max(1);
    let mut cumulative_curve = Vec::new();
    for (idx, (d, (hf_c, ut_c, cp_c, d_min))) in all_days.iter().enumerate() {
        if idx % step == 0 || idx + 1 == all_days.len() {
            cumulative_curve.push(CumulativePoint {
                date: d.clone(),
                hf_le_7_2_cum: *hf_c,
                utah_modified_cum: round1(*ut_c),
                chill_portions_cum: round2(*cp_c),
                temp_min_day_c: round1(*d_min),
            });
        }
    }

    // Cultivares-referencia canonicas de fruticultura temperada (Vacaria/RS)
    let reference_cultivars = [
        ("ref-chardonnay", "Chardonnay (Referencia 250 HF)", "Chardonnay", "uva", 250),
        ("ref-syrah", "Syrah (Referencia 300 HF)", "Syrah", "uva", 300),
        ("ref-cabernet", "Cabernet Sauvignon (Referencia 350 HF)", "Cabernet Sauvignon", "uva", 350),
        ("ref-gala", "Maca Gala (Referencia 600 HF)", "Gala", "maca", 600),
        ("ref-fuji", "Maca Fuji (Referencia 750 HF)", "Fuji", "maca", 750),
    ];

    let cultivar_benchmarks: Vec<CultivarDormancyStatus> = reference_cultivars
        .iter()
        .map(|(id, label, cult, crop, req)| {
            evaluate_target_dormancy(
                id,
                label,
                cult,
                crop,
                altitude_m,
                altitude_m,
                *req,
                &dates,
                &series.temperatures_c,
                end_date,
            )
        })
        .collect();

    // Avaliacao especifica por parcela cadastrada (com ajuste microclimatico por altitude)
    let parcel_dormancy: Vec<CultivarDormancyStatus> = parcels
        .iter()
        .map(|p| {
            evaluate_target_dormancy(
                &p.id,
                &p.name,
                &p.cultivar,
                &p.crop_type,
                p.altitude_m,
                altitude_m,
                p.chilling_hours_req,
                &dates,
                &series.temperatures_c,
                end_date,
            )
        })
        .collect();

    let recent_days = ((n - recent_start) as f64 / 24.0).max(1.0);
    let summary = ChillSummaryMetrics {
        hours_analyzed: n,
        days_analyzed,
        hf_le_7_2: hf_72_total,
        hf_0_to_7_2: hf_0_72_total,
        hf_le_10_0: hf_10_total,
        utah_net_cu: round1(utah_net_total),
        utah_modified_cu: round1(utah_mod_total),
        chill_portions_dynamic: round2(cp_total),
        frost_hours_le_2c: frost_2_total,
        frost_hours_le_0c: frost_0_total,
        temp_min_c: round1(tmin_all),
        temp_mean_c: round1(tsum_all / n as f64),
        temp_max_c: round1(tmax_all),
        recent_14d_hf_per_day: round2(recent_hf as f64 / recent_days),
    };

    Ok(SeasonChillReport {
        season_year: year,
        window: json!({
            "start_date": start_date,
            "end_date": end_date,
            "days": days_analyzed,
            "hours": n
        }),
        coordinates: json!({
            "lat": lat,
            "lon": lon,
            "altitude_m": altitude_m,
            "lapse_rate_c_per_100m": -0.65
        }),
        data_origin: data_origin.to_string(),
        source_label: source_label.to_string(),
        is_synthetic,
        cache_hit,
        cached_at,
        fallback_reason,
        summary,
        monthly_breakdown,
        cumulative_curve,
        cultivar_benchmarks,
        parcel_dormancy,
    })
}

async fn fetch_open_meteo_archive(
    http: &reqwest::Client,
    cfg: &AppConfig,
    params: &SeasonChillParams,
) -> Result<HourlyTempSeries, String> {
    let url = format!(
        "{}?latitude={:.4}&longitude={:.4}&start_date={}&end_date={}&hourly=temperature_2m&timezone=America%2FSao_Paulo",
        cfg.open_meteo_archive_url, params.lat, params.lon, params.start_date, params.end_date
    );

    let resp = http
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("erro rede Open-Meteo Archive: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Open-Meteo Archive retornou HTTP {}", resp.status()));
    }

    let data = resp
        .json::<Value>()
        .await
        .map_err(|e| format!("erro JSON Open-Meteo Archive: {e}"))?;

    let hourly = data
        .get("hourly")
        .ok_or_else(|| "Resposta Open-Meteo Archive sem campo 'hourly'.".to_string())?;
    let raw_times = hourly
        .get("time")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "Campo 'hourly.time' ausente no Archive API.".to_string())?;
    let raw_temps = hourly
        .get("temperature_2m")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "Campo 'hourly.temperature_2m' ausente no Archive API.".to_string())?;

    let mut timestamps = Vec::with_capacity(raw_temps.len());
    let mut temperatures_c = Vec::with_capacity(raw_temps.len());

    for (t_val, temp_val) in raw_times.iter().zip(raw_temps.iter()) {
        if let (Some(ts), Some(tc)) = (t_val.as_str(), temp_val.as_f64()) {
            if tc.is_finite() {
                timestamps.push(ts.to_string());
                temperatures_c.push(tc);
            }
        }
    }

    if temperatures_c.len() < 24 {
        return Err(format!(
            "Open-Meteo Archive retornou serie insuficiente ({} horas validas).",
            temperatures_c.len()
        ));
    }

    Ok(HourlyTempSeries {
        timestamps,
        temperatures_c,
    })
}

/// Consulta o rastreador sazonal de frio com cache SQLite + Open-Meteo Archive API + fallback sintetico rotulado.
pub async fn get_season_chill_report(
    db: &Database,
    http: &reqwest::Client,
    cfg: &AppConfig,
    parcels: &[Parcel],
    params: &SeasonChillParams,
) -> Result<SeasonChillReport, String> {
    let key_prefix = if params.offline { "offline" } else { "live" };
    let cache_key = format!(
        "{key_prefix}:v1:{}:{:.3}:{:.3}:{}:{}",
        params.year, params.lat, params.lon, params.start_date, params.end_date
    );

    if !params.refresh {
        if let Ok(Some(cached)) = db.get_season_chill_cache(&cache_key) {
            if let Ok(series) = serde_json::from_str::<HourlyTempSeries>(&cached.series_json) {
                if !series.temperatures_c.is_empty() {
                    return compute_season_report(
                        &series,
                        params.year,
                        params.lat,
                        params.lon,
                        params.altitude_m,
                        &params.start_date,
                        &params.end_date,
                        &cached.data_origin,
                        &format!("{} (cache SQLite)", cached.source_label),
                        cached.is_synthetic,
                        true,
                        Some(cached.cached_at),
                        None,
                        parcels,
                    );
                }
            }
        }
    }

    if params.offline {
        let series = generate_synthetic_winter_series(
            params.year,
            params.lat,
            params.lon,
            params.altitude_m,
            &params.start_date,
            &params.end_date,
        )?;
        let now = Utc::now().to_rfc3339();
        let source_label = "Fallback sintetico calibrado (Vacaria/RS · modo offline)";
        if let Ok(series_json) = serde_json::to_string(&series) {
            let _ = db.upsert_season_chill_cache(&SeasonChillCacheRow {
                cache_key,
                season_year: params.year,
                lat: params.lat,
                lon: params.lon,
                start_date: params.start_date.clone(),
                end_date: params.end_date.clone(),
                data_origin: "synthetic_offline".to_string(),
                source_label: source_label.to_string(),
                is_synthetic: true,
                hours_count: series.temperatures_c.len() as i64,
                series_json,
                cached_at: now.clone(),
            });
        }
        return compute_season_report(
            &series,
            params.year,
            params.lat,
            params.lon,
            params.altitude_m,
            &params.start_date,
            &params.end_date,
            "synthetic_offline",
            source_label,
            true,
            false,
            Some(now),
            Some("Modo offline solicitado explicitamente (?offline=true).".to_string()),
            parcels,
        );
    }

    match fetch_open_meteo_archive(http, cfg, params).await {
        Ok(series) => {
            let now = Utc::now().to_rfc3339();
            let source_label = "Open-Meteo Historical Archive API (dados reais observados)";
            if let Ok(series_json) = serde_json::to_string(&series) {
                let _ = db.upsert_season_chill_cache(&SeasonChillCacheRow {
                    cache_key,
                    season_year: params.year,
                    lat: params.lat,
                    lon: params.lon,
                    start_date: params.start_date.clone(),
                    end_date: params.end_date.clone(),
                    data_origin: "open_meteo_archive".to_string(),
                    source_label: source_label.to_string(),
                    is_synthetic: false,
                    hours_count: series.temperatures_c.len() as i64,
                    series_json,
                    cached_at: now.clone(),
                });
            }
            compute_season_report(
                &series,
                params.year,
                params.lat,
                params.lon,
                params.altitude_m,
                &params.start_date,
                &params.end_date,
                "open_meteo_archive",
                source_label,
                false,
                false,
                Some(now),
                None,
                parcels,
            )
        }
        Err(reason) => {
            // Fallback sintetico claramente rotulado (nao sobrescreve cache live)
            let series = generate_synthetic_winter_series(
                params.year,
                params.lat,
                params.lon,
                params.altitude_m,
                &params.start_date,
                &params.end_date,
            )?;
            compute_season_report(
                &series,
                params.year,
                params.lat,
                params.lon,
                params.altitude_m,
                &params.start_date,
                &params.end_date,
                "synthetic_fallback",
                "Fallback sintetico calibrado (Vacaria/RS · Archive API indisponivel)",
                true,
                false,
                None,
                Some(reason),
                parcels,
            )
        }
    }
}

/// Avalia uma serie customizada (array de temperaturas ou CSV de estacao propria) no modelo sazonal de frio.
pub fn evaluate_custom_series(
    req: &CustomSeasonEvaluateRequest,
    cfg: &AppConfig,
    parcels: &[Parcel],
) -> Result<SeasonChillReport, String> {
    if !(1980..=2030).contains(&req.year) {
        return Err(format!("Ano invalido ({}). Use entre 1980 e 2030.", req.year));
    }
    if !(-100..=5000).contains(&req.altitude_m) {
        return Err(format!("Altitude invalida ({} m).", req.altitude_m));
    }

    let series = if let Some(ref temps) = req.temperatures_c {
        if temps.is_empty() {
            return Err("Lista 'temperatures_c' nao pode estar vazia.".to_string());
        }
        let timestamps = req.timestamps.clone().unwrap_or_else(|| {
            let base = NaiveDate::from_ymd_opt(req.year, 5, 1)
                .unwrap_or_else(|| NaiveDate::from_ymd_opt(2025, 5, 1).unwrap());
            (0..temps.len())
                .map(|i| {
                    let d = base + Duration::days((i / 24) as i64);
                    format!("{}T{:02}:00", d.format("%Y-%m-%d"), i % 24)
                })
                .collect()
        });
        HourlyTempSeries {
            timestamps,
            temperatures_c: temps.clone(),
        }
    } else if let Some(ref csv) = req.csv_text {
        parse_csv_temp_series(csv, req.year)?
    } else {
        return Err("Informe 'temperatures_c' ou 'csv_text' para avaliacao sazonal.".to_string());
    };

    let start_date = series
        .timestamps
        .first()
        .map(|s| date_part(s, 0, req.year))
        .unwrap_or_else(|| format!("{}-05-01", req.year));
    let end_date = series
        .timestamps
        .last()
        .map(|s| date_part(s, series.temperatures_c.len().saturating_sub(1), req.year))
        .unwrap_or_else(|| format!("{}-09-30", req.year));
    let label = req
        .label
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Serie customizada da estacao meteorologica propria");

    compute_season_report(
        &series,
        req.year,
        cfg.default_lat,
        cfg.default_lon,
        req.altitude_m,
        &start_date,
        &end_date,
        "custom_station",
        label,
        false,
        false,
        None,
        None,
        parcels,
    )
}

fn parse_csv_temp_series(content: &str, year: i32) -> Result<HourlyTempSeries, String> {
    let trimmed = content.trim().trim_start_matches('\u{feff}');
    let mut lines = trimmed.lines().filter(|l| !l.trim().is_empty());
    let header_line = lines.next().ok_or_else(|| "CSV vazio.".to_string())?;
    let delim = if header_line.matches(';').count() >= header_line.matches(',').count() {
        ';'
    } else {
        ','
    };

    let headers: Vec<String> = header_line
        .split(delim)
        .map(|h| h.trim().to_lowercase().replace(' ', "_"))
        .collect();
    let find_col = |keys: &[&str]| -> Option<usize> {
        headers.iter().position(|h| keys.iter().any(|k| h.contains(k)))
    };

    let temp_idx = find_col(&["temp", "t_ar", "temperatura", "tmed", "t_c"])
        .ok_or_else(|| "Coluna de temperatura nao encontrada no CSV.".to_string())?;
    let date_idx = find_col(&["data", "date", "time"]);
    let hour_idx = find_col(&["hora", "hour"]);

    let mut timestamps = Vec::new();
    let mut temperatures_c = Vec::new();
    let base = NaiveDate::from_ymd_opt(year, 5, 1)
        .unwrap_or_else(|| NaiveDate::from_ymd_opt(2025, 5, 1).unwrap());

    for line in lines {
        let cols: Vec<&str> = line.split(delim).collect();
        if let Some(raw_t) = cols.get(temp_idx) {
            if let Ok(t) = raw_t.trim().replace(',', ".").parse::<f64>() {
                let idx = temperatures_c.len();
                let ts = match (date_idx.and_then(|i| cols.get(i)), hour_idx.and_then(|i| cols.get(i))) {
                    (Some(d), Some(h)) => format!("{}T{}", d.trim(), h.trim()),
                    (Some(d), None) => d.trim().to_string(),
                    _ => {
                        let d = base + Duration::days((idx / 24) as i64);
                        format!("{}T{:02}:00", d.format("%Y-%m-%d"), idx % 24)
                    }
                };
                timestamps.push(ts);
                temperatures_c.push(t);
            }
        }
    }

    if temperatures_c.is_empty() {
        return Err("Nenhuma temperatura numerica valida encontrada no CSV.".to_string());
    }

    Ok(HourlyTempSeries {
        timestamps,
        temperatures_c,
    })
}

/// Compara o acumulo de frio de inverno entre 2 a 5 safras (maio-setembro).
#[allow(clippy::too_many_arguments)]
pub async fn compare_seasons(
    db: &Database,
    http: &reqwest::Client,
    cfg: &AppConfig,
    parcels: &[Parcel],
    years: &[i32],
    lat: Option<f64>,
    lon: Option<f64>,
    altitude_m: Option<i32>,
    offline: bool,
) -> Result<Value, String> {
    if years.is_empty() || years.len() > 5 {
        return Err("Informe entre 1 e 5 safras para comparacao (ex.: years=2024,2025).".to_string());
    }

    let mut items = Vec::with_capacity(years.len());
    for &yr in years {
        let params = validate_params(Some(yr), lat, lon, altitude_m, None, None, false, offline, cfg)?;
        let rep = get_season_chill_report(db, http, cfg, parcels, &params).await?;
        let cultivars_met = rep
            .cultivar_benchmarks
            .iter()
            .filter(|c| c.status == "satisfeito")
            .count();
        let gala_pct = rep
            .cultivar_benchmarks
            .iter()
            .find(|c| c.cultivar == "Gala")
            .map(|c| c.progress_pct)
            .unwrap_or(0.0);
        let fuji_pct = rep
            .cultivar_benchmarks
            .iter()
            .find(|c| c.cultivar == "Fuji")
            .map(|c| c.progress_pct)
            .unwrap_or(0.0);

        items.push(json!({
            "season_year": rep.season_year,
            "data_origin": rep.data_origin,
            "is_synthetic": rep.is_synthetic,
            "cache_hit": rep.cache_hit,
            "hf_le_7_2": rep.summary.hf_le_7_2,
            "hf_0_to_7_2": rep.summary.hf_0_to_7_2,
            "utah_modified_cu": rep.summary.utah_modified_cu,
            "chill_portions_dynamic": rep.summary.chill_portions_dynamic,
            "frost_hours_le_2c": rep.summary.frost_hours_le_2c,
            "frost_hours_le_0c": rep.summary.frost_hours_le_0c,
            "temp_min_c": rep.summary.temp_min_c,
            "temp_mean_c": rep.summary.temp_mean_c,
            "cultivars_met_count": cultivars_met,
            "cultivars_total": rep.cultivar_benchmarks.len(),
            "gala_600_progress_pct": gala_pct,
            "fuji_750_progress_pct": fuji_pct,
        }));
    }

    let coldest = items
        .iter()
        .max_by_key(|x| x.get("hf_le_7_2").and_then(|v| v.as_u64()).unwrap_or(0))
        .and_then(|x| x.get("season_year").and_then(|v| v.as_i64()));
    let warmest = items
        .iter()
        .min_by_key(|x| x.get("hf_le_7_2").and_then(|v| v.as_u64()).unwrap_or(0))
        .and_then(|x| x.get("season_year").and_then(|v| v.as_i64()));

    let delta_latest_vs_first = if items.len() >= 2 {
        let first_hf = items.first().and_then(|x| x["hf_le_7_2"].as_i64()).unwrap_or(0);
        let last_hf = items.last().and_then(|x| x["hf_le_7_2"].as_i64()).unwrap_or(0);
        Some(last_hf - first_hf)
    } else {
        None
    };

    Ok(json!({
        "coordinates": {
            "lat": lat.unwrap_or(cfg.default_lat),
            "lon": lon.unwrap_or(cfg.default_lon),
            "altitude_m": altitude_m.unwrap_or(cfg.default_altitude_m),
        },
        "seasons_compared": items.len(),
        "coldest_season_year": coldest,
        "warmest_season_year": warmest,
        "delta_hf_last_minus_first": delta_latest_vs_first,
        "seasons": items
    }))
}
