use serde_json::{json, Value};

use crate::config::AppConfig;
use crate::models::Parcel;

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

pub fn utah_chill_units(temp_c: f64) -> f64 {
    if temp_c <= 1.4 {
        0.0
    } else if temp_c <= 2.4 {
        0.5
    } else if temp_c <= 9.1 {
        1.0
    } else if temp_c <= 12.4 {
        0.5
    } else if temp_c <= 15.9 {
        0.0
    } else if temp_c <= 18.0 {
        -0.5
    } else {
        -1.0
    }
}

pub fn classify_night_cool(if_c: f64) -> &'static str {
    if if_c <= 12.0 {
        "Noites muito frias (IF <= 12 C) — excelente preservacao de acidez e aromas"
    } else if if_c <= 14.0 {
        "Noites frias (12-14 C) — tipico de vinhos finos de altitude"
    } else if if_c <= 18.0 {
        "Noites temperadas (14-18 C) — maturacao equilibrada"
    } else {
        "Noites quentes (> 18 C) — maior perda de acidez"
    }
}

pub fn compute_indices(
    temps: &[f64],
    rhs: &[f64],
    rains: &[f64],
    et0s: Option<&[f64]>,
    soils: Option<&[f64]>,
    timestamps: Option<&[String]>,
) -> Value {
    let n = temps.len();
    if n == 0 {
        return json!({"error": "Serie meteorologica vazia."});
    }

    let hf_72 = temps.iter().filter(|&&t| t <= 7.2).count();
    let utah_cu = round1(temps.iter().map(|&t| utah_chill_units(t)).sum());
    let frost_alert_h = temps.iter().filter(|&&t| t <= 2.0).count();
    let frost_crit_h = temps.iter().filter(|&&t| t <= 0.0).count();

    let days = (n / 24).max(1);
    let mut daily_mins = Vec::with_capacity(days);
    let mut gdd_grape = 0.0_f64;
    let mut gdd_apple = 0.0_f64;

    for d in 0..days {
        let start = d * 24;
        let end = ((d + 1) * 24).min(n);
        if start >= end {
            break;
        }
        let slice = &temps[start..end];
        let tmin = slice.iter().cloned().fold(f64::INFINITY, f64::min);
        let tmax = slice.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        daily_mins.push(tmin);
        let tmean = (tmin + tmax) / 2.0;
        gdd_grape += (tmean - 10.0).max(0.0);
        gdd_apple += (tmean - 4.5).max(0.0);
    }

    let tmin_all = temps.iter().cloned().fold(f64::INFINITY, f64::min);
    let tmax_all = temps.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let tmean_all = temps.iter().sum::<f64>() / (n as f64);
    let if_night = if !daily_mins.is_empty() {
        round2(daily_mins.iter().sum::<f64>() / (daily_mins.len() as f64))
    } else {
        round2(tmin_all)
    };

    let total_rain = round2(rains.iter().sum());
    let total_et0 = match et0s {
        Some(v) if !v.is_empty() => round2(v.iter().sum()),
        _ => round2((days as f64) * 3.1),
    };
    let water_balance = round2(total_rain - total_et0);
    let avg_soil = soils.and_then(|s| {
        if s.is_empty() {
            None
        } else {
            Some(round1((s.iter().sum::<f64>() / s.len() as f64) * 100.0))
        }
    });

    let mut wet_streak = 0usize;
    let mut max_wet_streak = 0usize;
    let mut warm_wet_hours = 0usize;
    let mut wet_temp_sum = 0.0_f64;
    let mut wet_temp_cnt = 0usize;

    for (i, &temp) in temps.iter().enumerate().take(n) {
        let rh = rhs.get(i).copied().unwrap_or(70.0);
        let rn = rains.get(i).copied().unwrap_or(0.0);
        if rn > 0.1 || rh >= 88.0 {
            wet_streak += 1;
            wet_temp_sum += temp;
            wet_temp_cnt += 1;
            if temp >= 10.0 {
                warm_wet_hours += 1;
            }
            if wet_streak > max_wet_streak {
                max_wet_streak = wet_streak;
            }
        } else {
            wet_streak = 0;
        }
    }

    let mean_wet_temp = if wet_temp_cnt > 0 {
        round1(wet_temp_sum / wet_temp_cnt as f64)
    } else {
        round1(tmean_all)
    };

    let (mildew_level, mildew_score, mildew_note) = if total_rain >= 10.0 && warm_wet_hours >= 6 {
        (
            "Alto",
            82,
            format!(
                "Condicoes favoraveis (chuva {} mm e {}h umidas com T >=10 C): avaliar pulverizacao localizada nas parcelas de uva.",
                total_rain, warm_wet_hours
            ),
        )
    } else if (total_rain >= 4.0 || warm_wet_hours >= 5) && warm_wet_hours >= 3 {
        (
            "Moderado",
            52,
            format!(
                "Molhamento foliar moderado ({}h umidas >=10 C); manter monitoramento preventivo em areas de menor ventilacao.",
                warm_wet_hours
            ),
        )
    } else {
        ("Baixo", 18, "Baixa pressao de mildio no periodo analisado.".to_string())
    };

    let mills_threshold: usize = if (16.0..=24.0).contains(&mean_wet_temp) {
        9
    } else if (10.0..16.0).contains(&mean_wet_temp) {
        13
    } else {
        18
    };
    let (scab_level, scab_score, scab_note) = if max_wet_streak >= mills_threshold + 4 {
        (
            "Alto",
            85,
            format!(
                "Infeccao severa pela Tabela de Mills ({}h continuas de molhamento a {} C).",
                max_wet_streak, mean_wet_temp
            ),
        )
    } else if max_wet_streak >= mills_threshold {
        (
            "Moderado",
            58,
            format!(
                "Limiar de Mills atingido ({}h de molhamento a {} C): avaliar protecao em macieiras Gala e Fuji.",
                max_wet_streak, mean_wet_temp
            ),
        )
    } else {
        (
            "Baixo",
            20,
            format!(
                "Abaixo do limiar de Mills ({}h/{}h necessarias a {} C).",
                max_wet_streak, mills_threshold, mean_wet_temp
            ),
        )
    };

    let frost_level = if frost_crit_h > 0 {
        "Critico"
    } else if frost_alert_h > 0 {
        "Alerta"
    } else {
        "Sem risco imediato"
    };

    let mut preview = Vec::new();
    let max_prev = n.min(72);
    let mut i = 0;
    while i < max_prev {
        preview.push(json!({
            "time": timestamps.and_then(|ts| ts.get(i)).cloned().unwrap_or_else(|| format!("H+{i}")),
            "temp_c": round1(temps[i]),
            "rh_pct": rhs.get(i).copied().map(round1),
            "rain_mm": round2(rains.get(i).copied().unwrap_or(0.0)),
        }));
        i += 6;
    }

    let rh_mean = if !rhs.is_empty() {
        Some(round1(rhs.iter().sum::<f64>() / rhs.len() as f64))
    } else {
        None
    };

    json!({
        "hours_analyzed": n,
        "days_analyzed": days,
        "temp_min_c": round1(tmin_all),
        "temp_max_c": round1(tmax_all),
        "temp_mean_c": round1(tmean_all),
        "rh_mean_pct": rh_mean,
        "precipitation_total_mm": total_rain,
        "et0_total_mm": total_et0,
        "water_balance_mm": water_balance,
        "soil_moisture_mean_pct": avg_soil,
        "chilling_hours_le_7_2": hf_72,
        "utah_chill_units": utah_cu,
        "night_cool_index_c": if_night,
        "night_cool_classification": classify_night_cool(if_night),
        "gdd_grape_base10": round1(gdd_grape),
        "gdd_apple_base4_5": round1(gdd_apple),
        "max_leaf_wetness_streak_h": max_wet_streak,
        "frost_risk": {
            "level": frost_level,
            "hours_le_2c": frost_alert_h,
            "hours_le_0c": frost_crit_h,
        },
        "disease_models": {
            "grape_downy_mildew": {"level": mildew_level, "score": mildew_score, "note": mildew_note},
            "apple_scab_mills": {"level": scab_level, "score": scab_score, "note": scab_note},
        },
        "series_preview": preview,
    })
}

pub async fn fetch_live_meteo(
    http: &reqwest::Client,
    cfg: &AppConfig,
    parcels: &[Parcel],
    lat: Option<f64>,
    lon: Option<f64>,
    past_days: u32,
    forecast_days: u32,
) -> Value {
    let lat = lat.unwrap_or(cfg.default_lat);
    let lon = lon.unwrap_or(cfg.default_lon);

    let url = format!(
        "{}?latitude={}&longitude={}&hourly=temperature_2m,relative_humidity_2m,precipitation,et0_fao_evapotranspiration,soil_moisture_3_to_9cm&past_days={}&forecast_days={}&timezone=America%2FSao_Paulo",
        cfg.open_meteo_url, lat, lon, past_days, forecast_days
    );

    let (source, live, indices) = match http.get(&url).send().await {
        Ok(resp) if resp.status().is_success() => match resp.json::<Value>().await {
            Ok(data) => {
                let h = data.get("hourly").cloned().unwrap_or_else(|| json!({}));
                let extract_f64 = |key: &str| -> Vec<f64> {
                    h.get(key)
                        .and_then(|v| v.as_array())
                        .map(|arr| arr.iter().filter_map(|x| x.as_f64()).collect())
                        .unwrap_or_default()
                };
                let temps = extract_f64("temperature_2m");
                let rhs = extract_f64("relative_humidity_2m");
                let rains = extract_f64("precipitation");
                let et0s = extract_f64("et0_fao_evapotranspiration");
                let soils = extract_f64("soil_moisture_3_to_9cm");
                let times: Vec<String> = h
                    .get("time")
                    .and_then(|v| v.as_array())
                    .map(|arr| arr.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                    .unwrap_or_default();
                let idx = compute_indices(&temps, &rhs, &rains, Some(&et0s), Some(&soils), Some(&times));
                ("Open-Meteo API (ao vivo)".to_string(), true, idx)
            }
            Err(e) => offline_fallback(&format!("erro parse JSON: {e}")),
        },
        Ok(resp) => offline_fallback(&format!("HTTP {}", resp.status())),
        Err(e) => offline_fallback(&format!("erro rede: {e}")),
    };

    let hf = indices.get("chilling_hours_le_7_2").and_then(|v| v.as_u64()).unwrap_or(0);
    let comp: Vec<Value> = parcels
        .iter()
        .map(|p| {
            json!({
                "parcel_id": p.id,
                "cultivar": p.cultivar,
                "crop_type": p.crop_type,
                "required_hf_season": p.chilling_hours_req,
                "observed_window_hf": hf,
                "note": "Acumulado parcial da janela consultada; na dormencia importar serie completa via CSV da estacao.",
            })
        })
        .collect();

    json!({
        "source": source,
        "region_reference": "Campos de Cima da Serra — Vacaria, RS (modelo independente)",
        "coordinates": {"lat": lat, "lon": lon, "altitude_m": cfg.default_altitude_m},
        "window": format!("{past_days} dias passados + {forecast_days} dias previsao"),
        "live": live,
        "indices": indices,
        "cultivar_chilling_comparison": comp,
    })
}

fn offline_fallback(reason: &str) -> (String, bool, Value) {
    let base_t = [8.2, 7.1, 6.4, 6.0, 6.8, 9.5, 13.4, 16.8, 19.2, 20.5, 19.8, 17.1,
                  14.5, 12.2, 10.8, 9.5, 8.9, 7.6, 6.9, 6.5, 7.0, 9.8, 14.0, 17.5];
    let base_rh = [92.0, 94.0, 95.0, 93.0, 90.0, 82.0, 72.0, 64.0, 58.0, 56.0, 60.0, 68.0,
                   76.0, 84.0, 89.0, 91.0, 93.0, 94.0, 95.0, 92.0, 88.0, 78.0, 70.0, 65.0];
    let base_r = [0.0, 0.0, 0.4, 1.2, 0.8, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
                  0.0, 0.6, 1.8, 2.2, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let temps: Vec<f64> = base_t.iter().copied().cycle().take(24 * 7).collect();
    let rhs: Vec<f64> = base_rh.iter().copied().cycle().take(24 * 7).collect();
    let rains: Vec<f64> = base_r.iter().copied().cycle().take(24 * 7).collect();
    let soils = vec![0.31; temps.len()];
    let idx = compute_indices(&temps, &rhs, &rains, None, Some(&soils), None);
    (format!("Fallback offline simulado ({reason})"), false, idx)
}

pub fn parse_station_csv(content: &str) -> Result<Value, String> {
    let trimmed = content.trim().trim_start_matches('\u{feff}');
    let mut lines = trimmed.lines().filter(|l| !l.trim().is_empty());
    let header_line = lines.next().ok_or_else(|| "Arquivo CSV vazio.".to_string())?;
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
        .ok_or_else(|| "Coluna de temperatura nao encontrada (ex.: temperatura, temp, t_ar).".to_string())?;
    let rh_idx = find_col(&["ur", "umid", "hum", "rh"]);
    let rain_idx = find_col(&["chuva", "precip", "rain", "pluv"]);
    let date_idx = find_col(&["data", "date", "time"]);
    let hour_idx = find_col(&["hora", "hour"]);

    let mut temps = Vec::new();
    let mut rhs = Vec::new();
    let mut rains = Vec::new();
    let mut times = Vec::new();

    for line in lines {
        let cols: Vec<&str> = line.split(delim).collect();
        let parse_num = |idx: usize| -> Option<f64> {
            cols.get(idx)?.trim().replace(',', ".").parse::<f64>().ok()
        };
        if let Some(t) = parse_num(temp_idx) {
            temps.push(t);
            rhs.push(rh_idx.and_then(parse_num).unwrap_or(75.0));
            rains.push(rain_idx.and_then(parse_num).unwrap_or(0.0));
            let dt = match (date_idx.and_then(|i| cols.get(i)), hour_idx.and_then(|i| cols.get(i))) {
                (Some(d), Some(h)) => format!("{} {}", d.trim(), h.trim()),
                (Some(d), None) => d.trim().to_string(),
                _ => format!("Reg-{}", temps.len()),
            };
            times.push(dt);
        }
    }

    if temps.is_empty() {
        return Err("Nenhuma linha numerica valida encontrada no CSV.".to_string());
    }

    let indices = compute_indices(&temps, &rhs, &rains, None, None, Some(&times));
    Ok(json!({
        "source": "CSV de estacao meteorologica importado (motor Rust)",
        "rows_parsed": temps.len(),
        "indices": indices,
    }))
}
