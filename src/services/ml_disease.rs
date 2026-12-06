use std::collections::HashMap;
use std::time::Instant;

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::models::{IoTReadingOut, Parcel};

pub const DISEASE_FEATURE_COUNT: usize = 12;

pub const DISEASE_FEATURE_KEYS: [&str; DISEASE_FEATURE_COUNT] = [
    "temperature_c",
    "relative_humidity_pct",
    "leaf_wetness_hours_72h",
    "precipitation_mm_72h",
    "soil_moisture_pct",
    "vpd_kpa",
    "ndvi_mean",
    "ndre_mean",
    "prior_disease_pct",
    "is_apple",
    "mills_wetness_index",
    "aridity_index",
];

pub const DISEASE_FEATURE_LABELS_PT: [&str; DISEASE_FEATURE_COUNT] = [
    "Temperatura Média 72h (°C)",
    "Umidade Relativa 72h (%)",
    "Molhamento Foliar 72h (h)",
    "Precipitação Acumulada 72h (mm)",
    "Umidade Volumétrica do Solo (%)",
    "Déficit de Pressão de Vapor — VPD (kPa)",
    "Vigor Vegetativo (NDVI)",
    "Clorofila / Estresse Pré-Visual (NDRE)",
    "Severidade Foliar Prévia (%)",
    "Cultura (Maçã vs Uva)",
    "Índice Térmico-Hídrico Mills / 3-10",
    "Índice de Aridez 72h (VPD × Solo Seco)",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiseaseTarget {
    Mildio,
    Sarna,
    DeficitHidrico,
}

impl DiseaseTarget {
    pub const ALL: [DiseaseTarget; 3] = [
        DiseaseTarget::Mildio,
        DiseaseTarget::Sarna,
        DiseaseTarget::DeficitHidrico,
    ];

    pub fn key(self) -> &'static str {
        match self {
            DiseaseTarget::Mildio => "mildio",
            DiseaseTarget::Sarna => "sarna",
            DiseaseTarget::DeficitHidrico => "deficit_hidrico",
        }
    }

    pub fn label_pt(self) -> &'static str {
        match self {
            DiseaseTarget::Mildio => "Míldio da Videira (Plasmopara viticola · 72h)",
            DiseaseTarget::Sarna => "Sarna da Macieira (Venturia inaequalis · Mills 72h)",
            DiseaseTarget::DeficitHidrico => "Déficit Hídrico & Estresse Fisiológico (72h)",
        }
    }

    pub fn short_label_pt(self) -> &'static str {
        match self {
            DiseaseTarget::Mildio => "Míldio (72h)",
            DiseaseTarget::Sarna => "Sarna (72h)",
            DiseaseTarget::DeficitHidrico => "Déficit Hídrico (72h)",
        }
    }

    pub fn parse_opt(raw: &str) -> Option<Self> {
        let norm = raw.trim().to_lowercase();
        match norm.as_str() {
            "mildio" | "míldio" | "downy_mildew" | "plasmopara" => Some(DiseaseTarget::Mildio),
            "sarna" | "apple_scab" | "venturia" | "mills" => Some(DiseaseTarget::Sarna),
            "deficit_hidrico" | "deficit" | "estresse_hidrico" | "water_stress" | "seca" => {
                Some(DiseaseTarget::DeficitHidrico)
            }
            _ => None,
        }
    }
}

pub fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

pub fn round4(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}

pub fn sigmoid(x: f64) -> f64 {
    if x >= 0.0 {
        let z = (-x).exp();
        1.0 / (1.0 + z)
    } else {
        let z = x.exp();
        z / (1.0 + z)
    }
}

/// Calcula o Deficit de Pressao de Vapor (VPD em kPa) pela equacao de Tetens.
pub fn compute_vpd_kpa(temp_c: f64, rh_pct: f64) -> f64 {
    let rh = rh_pct.clamp(5.0, 100.0);
    let es = 0.6108 * ((17.27 * temp_c) / (temp_c + 237.3)).exp();
    (es * (1.0 - rh / 100.0)).max(0.01)
}

/// Indice nao-linear Mills / 3-10 combinando molhamento foliar 72h e janela termica otima (10-25 C).
pub fn compute_mills_wetness_index(temp_c: f64, leaf_wetness_h: f64, precip_mm: f64) -> f64 {
    // Curva gaussiana centrada em 18 C (faixa otima de infeccao fungica em clima temperado)
    let thermal = (-((temp_c - 18.0) / 7.5).powi(2)).exp();
    let rain_boost = 1.0 + (precip_mm.max(0.0) / 25.0).min(1.5);
    (leaf_wetness_h.max(0.0) * thermal * rain_boost) / 10.0
}

/// Indice nao-linear de aridez 72h combinando VPD alto, solo seco e ausencia de chuva.
pub fn compute_aridity_index(vpd_kpa: f64, soil_moisture_pct: f64, precip_mm: f64) -> f64 {
    let soil_frac = (soil_moisture_pct.clamp(2.0, 85.0)) / 100.0;
    let rain_damp = 1.0 / (1.0 + precip_mm.max(0.0) / 12.0);
    (vpd_kpa.max(0.01) / (soil_frac + 0.06)) * rain_damp
}

pub fn normalize_crop_type(raw: &str) -> Result<String, String> {
    let s = raw.trim().to_lowercase();
    match s.as_str() {
        "uva" | "videira" | "grape" | "vinha" => Ok("uva".to_string()),
        "maca" | "maçã" | "macieira" | "apple" => Ok("maca".to_string()),
        other => Err(format!(
            "Tipo de cultura inválido '{other}'. Use 'uva' ou 'maçã'."
        )),
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiseaseObservationIn {
    pub parcel_id: String,
    #[serde(default)]
    pub observed_at: String,
    pub crop_type: String,
    #[serde(default)]
    pub cultivar: String,
    pub temperature_c: f64,
    pub relative_humidity_pct: f64,
    pub leaf_wetness_hours_72h: f64,
    pub precipitation_mm_72h: f64,
    pub soil_moisture_pct: f64,
    #[serde(default)]
    pub vpd_kpa: Option<f64>,
    pub ndvi_mean: f64,
    pub ndre_mean: f64,
    #[serde(default)]
    pub prior_disease_pct: f64,
    pub mildio_occurred: bool,
    pub sarna_occurred: bool,
    pub deficit_hidrico_occurred: bool,
    #[serde(default = "default_obs_source")]
    pub source: String,
    #[serde(default)]
    pub notes: String,
}

fn default_obs_source() -> String {
    "campo_manual".to_string()
}

impl DiseaseObservationIn {
    pub fn validate(&self) -> Result<(), String> {
        if self.parcel_id.trim().is_empty() {
            return Err("Campo parcel_id e obrigatório.".to_string());
        }
        normalize_crop_type(&self.crop_type)?;
        validate_feature_ranges(
            self.temperature_c,
            self.relative_humidity_pct,
            self.leaf_wetness_hours_72h,
            self.precipitation_mm_72h,
            self.soil_moisture_pct,
            self.vpd_kpa,
            self.ndvi_mean,
            self.ndre_mean,
            self.prior_disease_pct,
        )
    }

    pub fn resolved_vpd(&self) -> f64 {
        self.vpd_kpa
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or_else(|| compute_vpd_kpa(self.temperature_c, self.relative_humidity_pct))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiseaseObservationOut {
    pub id: i64,
    pub parcel_id: String,
    pub observed_at: String,
    pub crop_type: String,
    pub cultivar: String,
    pub temperature_c: f64,
    pub relative_humidity_pct: f64,
    pub leaf_wetness_hours_72h: f64,
    pub precipitation_mm_72h: f64,
    pub soil_moisture_pct: f64,
    pub vpd_kpa: f64,
    pub ndvi_mean: f64,
    pub ndre_mean: f64,
    pub prior_disease_pct: f64,
    pub mildio_occurred: bool,
    pub sarna_occurred: bool,
    pub deficit_hidrico_occurred: bool,
    pub source: String,
    pub notes: String,
    pub created_at: String,
}

#[allow(clippy::too_many_arguments)]
pub fn validate_feature_ranges(
    temperature_c: f64,
    relative_humidity_pct: f64,
    leaf_wetness_hours_72h: f64,
    precipitation_mm_72h: f64,
    soil_moisture_pct: f64,
    vpd_kpa: Option<f64>,
    ndvi_mean: f64,
    ndre_mean: f64,
    prior_disease_pct: f64,
) -> Result<(), String> {
    if !temperature_c.is_finite() || !(-15.0..=50.0).contains(&temperature_c) {
        return Err("temperature_c deve estar entre -15 e 50 C.".to_string());
    }
    if !relative_humidity_pct.is_finite() || !(5.0..=100.0).contains(&relative_humidity_pct) {
        return Err("relative_humidity_pct deve estar entre 5 e 100%.".to_string());
    }
    if !leaf_wetness_hours_72h.is_finite() || !(0.0..=72.0).contains(&leaf_wetness_hours_72h) {
        return Err("leaf_wetness_hours_72h deve estar entre 0 e 72 horas.".to_string());
    }
    if !precipitation_mm_72h.is_finite() || !(0.0..=600.0).contains(&precipitation_mm_72h) {
        return Err("precipitation_mm_72h deve estar entre 0 e 600 mm.".to_string());
    }
    if !soil_moisture_pct.is_finite() || !(2.0..=85.0).contains(&soil_moisture_pct) {
        return Err("soil_moisture_pct deve estar entre 2 e 85%.".to_string());
    }
    if let Some(vpd) = vpd_kpa {
        if !vpd.is_finite() || !(0.01..=8.0).contains(&vpd) {
            return Err("vpd_kpa deve estar entre 0.01 e 8.0 kPa.".to_string());
        }
    }
    if !ndvi_mean.is_finite() || !(0.05..=0.99).contains(&ndvi_mean) {
        return Err("ndvi_mean deve estar entre 0.05 e 0.99.".to_string());
    }
    if !ndre_mean.is_finite() || !(0.02..=0.95).contains(&ndre_mean) {
        return Err("ndre_mean deve estar entre 0.02 e 0.95.".to_string());
    }
    if !prior_disease_pct.is_finite() || !(0.0..=100.0).contains(&prior_disease_pct) {
        return Err("prior_disease_pct deve estar entre 0 e 100%.".to_string());
    }
    Ok(())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiseaseFeatureInput {
    pub crop_type: String,
    pub cultivar: String,
    pub temperature_c: f64,
    pub relative_humidity_pct: f64,
    pub leaf_wetness_hours_72h: f64,
    pub precipitation_mm_72h: f64,
    pub soil_moisture_pct: f64,
    pub vpd_kpa: f64,
    pub ndvi_mean: f64,
    pub ndre_mean: f64,
    pub prior_disease_pct: f64,
}

impl DiseaseFeatureInput {
    pub fn to_feature_vec(&self) -> Result<[f64; DISEASE_FEATURE_COUNT], String> {
        let crop = normalize_crop_type(&self.crop_type)?;
        validate_feature_ranges(
            self.temperature_c,
            self.relative_humidity_pct,
            self.leaf_wetness_hours_72h,
            self.precipitation_mm_72h,
            self.soil_moisture_pct,
            Some(self.vpd_kpa),
            self.ndvi_mean,
            self.ndre_mean,
            self.prior_disease_pct,
        )?;
        let is_apple = if crop == "maca" { 1.0 } else { 0.0 };
        let mills = compute_mills_wetness_index(
            self.temperature_c,
            self.leaf_wetness_hours_72h,
            self.precipitation_mm_72h,
        );
        let aridity = compute_aridity_index(
            self.vpd_kpa,
            self.soil_moisture_pct,
            self.precipitation_mm_72h,
        );
        Ok([
            self.temperature_c,
            self.relative_humidity_pct,
            self.leaf_wetness_hours_72h,
            self.precipitation_mm_72h,
            self.soil_moisture_pct,
            self.vpd_kpa,
            self.ndvi_mean,
            self.ndre_mean,
            self.prior_disease_pct,
            is_apple,
            mills,
            aridity,
        ])
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DiseasePredictRequest {
    #[serde(default)]
    pub parcel_id: Option<String>,
    #[serde(default)]
    pub crop_type: Option<String>,
    #[serde(default)]
    pub cultivar: Option<String>,
    #[serde(default)]
    pub temperature_c: Option<f64>,
    #[serde(default)]
    pub relative_humidity_pct: Option<f64>,
    #[serde(default)]
    pub leaf_wetness_hours_72h: Option<f64>,
    #[serde(default)]
    pub precipitation_mm_72h: Option<f64>,
    #[serde(default)]
    pub soil_moisture_pct: Option<f64>,
    #[serde(default)]
    pub vpd_kpa: Option<f64>,
    #[serde(default)]
    pub ndvi_mean: Option<f64>,
    #[serde(default)]
    pub ndre_mean: Option<f64>,
    #[serde(default)]
    pub prior_disease_pct: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiseaseTrainingConfig {
    #[serde(default = "default_l2_lambda")]
    pub l2_lambda: f64,
    #[serde(default = "default_cv_folds")]
    pub cv_folds: usize,
    #[serde(default = "default_max_iter")]
    pub max_iter: usize,
    #[serde(default = "default_calibrate_platt")]
    pub calibrate_platt: bool,
}

fn default_l2_lambda() -> f64 {
    1.5
}
fn default_cv_folds() -> usize {
    5
}
fn default_max_iter() -> usize {
    40
}
fn default_calibrate_platt() -> bool {
    true
}

impl Default for DiseaseTrainingConfig {
    fn default() -> Self {
        Self {
            l2_lambda: default_l2_lambda(),
            cv_folds: default_cv_folds(),
            max_iter: default_max_iter(),
            calibrate_platt: default_calibrate_platt(),
        }
    }
}

impl DiseaseTrainingConfig {
    pub fn validate(&self) -> Result<(), String> {
        if !self.l2_lambda.is_finite() || self.l2_lambda < 0.01 || self.l2_lambda > 500.0 {
            return Err("Parametro l2_lambda deve estar entre 0.01 e 500.0.".to_string());
        }
        if self.cv_folds < 2 || self.cv_folds > 10 {
            return Err("Parametro cv_folds deve estar entre 2 e 10.".to_string());
        }
        if self.max_iter < 5 || self.max_iter > 200 {
            return Err("Parametro max_iter deve estar entre 5 e 200.".to_string());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiseaseScaler {
    pub means: [f64; DISEASE_FEATURE_COUNT],
    pub stds: [f64; DISEASE_FEATURE_COUNT],
}

impl DiseaseScaler {
    pub fn fit(rows: &[[f64; DISEASE_FEATURE_COUNT]]) -> Self {
        let n = rows.len().max(1) as f64;
        let mut means = [0.0; DISEASE_FEATURE_COUNT];
        for row in rows {
            for (j, &v) in row.iter().enumerate() {
                means[j] += v;
            }
        }
        for m in &mut means {
            *m /= n;
        }
        let mut stds = [0.0; DISEASE_FEATURE_COUNT];
        for row in rows {
            for (j, &v) in row.iter().enumerate() {
                let d = v - means[j];
                stds[j] += d * d;
            }
        }
        for s in &mut stds {
            let sd = (*s / n).sqrt();
            *s = if sd < 1e-9 { 1.0 } else { sd };
        }
        Self { means, stds }
    }

    pub fn transform_one(&self, raw: &[f64; DISEASE_FEATURE_COUNT]) -> [f64; DISEASE_FEATURE_COUNT] {
        let mut out = [0.0; DISEASE_FEATURE_COUNT];
        for j in 0..DISEASE_FEATURE_COUNT {
            out[j] = (raw[j] - self.means[j]) / self.stds[j];
        }
        out
    }

    pub fn transform_all(
        &self,
        rows: &[[f64; DISEASE_FEATURE_COUNT]],
    ) -> Vec<[f64; DISEASE_FEATURE_COUNT]> {
        rows.iter().map(|r| self.transform_one(r)).collect()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlattCalibrator {
    pub slope_a: f64,
    pub intercept_b: f64,
    pub enabled: bool,
}

impl PlattCalibrator {
    pub fn identity() -> Self {
        Self {
            slope_a: 1.0,
            intercept_b: 0.0,
            enabled: false,
        }
    }

    /// Ajusta calibracao de Platt (Platt 1999) sobre logits out-of-fold (OOF) com suavizacao bayesiana.
    pub fn fit(oof_logits: &[f64], labels: &[f64]) -> Self {
        let n = oof_logits.len();
        if n < 6 || n != labels.len() {
            return Self::identity();
        }
        let n_pos = labels.iter().filter(|&&y| y >= 0.5).count() as f64;
        let n_neg = (n as f64) - n_pos;
        if n_pos < 1.0 || n_neg < 1.0 {
            return Self::identity();
        }

        // Alvos suavizados de Platt evitam divergencia de A, B quando classes sao perfeitamente separaveis
        let t_pos = (n_pos + 1.0) / (n_pos + 2.0);
        let t_neg = 1.0 / (n_neg + 2.0);
        let targets: Vec<f64> = labels
            .iter()
            .map(|&y| if y >= 0.5 { t_pos } else { t_neg })
            .collect();

        let mut a = 1.0_f64;
        let mut b = ((n_pos + 1.0) / (n_neg + 1.0)).ln();
        let reg = 1e-4_f64;

        let loss_fn = |a_v: f64, b_v: f64| -> f64 {
            let mut loss = 0.5 * reg * ((a_v - 1.0).powi(2) + b_v.powi(2));
            for (&f, &t) in oof_logits.iter().zip(targets.iter()) {
                let z = (a_v * f + b_v).clamp(-30.0, 30.0);
                // log(1 + exp(z)) - t * z numericamente estavel
                let l1p = if z > 0.0 {
                    z + (-z).exp().ln_1p()
                } else {
                    z.exp().ln_1p()
                };
                loss += l1p - t * z;
            }
            loss
        };

        for _ in 0..35 {
            let mut g_a = reg * (a - 1.0);
            let mut g_b = reg * b;
            let mut h_aa = reg;
            let mut h_ab = 0.0;
            let mut h_bb = reg;

            for (&f, &t) in oof_logits.iter().zip(targets.iter()) {
                let p = sigmoid((a * f + b).clamp(-30.0, 30.0));
                let diff = p - t;
                let w = (p * (1.0 - p)).max(1e-7);
                g_a += diff * f;
                g_b += diff;
                h_aa += w * f * f;
                h_ab += w * f;
                h_bb += w;
            }

            let det = h_aa * h_bb - h_ab * h_ab;
            if det.abs() < 1e-12 {
                break;
            }
            let da = (h_bb * g_a - h_ab * g_b) / det;
            let db = (-h_ab * g_a + h_aa * g_b) / det;

            let cur_loss = loss_fn(a, b);
            let mut step = 1.0;
            let mut accepted = false;
            while step >= 1e-4 {
                let na = (a - step * da).clamp(0.15, 6.0);
                let nb = (b - step * db).clamp(-8.0, 8.0);
                if loss_fn(na, nb) <= cur_loss + 1e-12 {
                    a = na;
                    b = nb;
                    accepted = true;
                    break;
                }
                step *= 0.5;
            }
            if !accepted || (da.abs() + db.abs()) < 1e-7 {
                break;
            }
        }

        Self {
            slope_a: a,
            intercept_b: b,
            enabled: true,
        }
    }

    pub fn calibrate_logit(&self, raw_logit: f64) -> f64 {
        if self.enabled {
            self.slope_a * raw_logit + self.intercept_b
        } else {
            raw_logit
        }
    }

    pub fn predict_proba(&self, raw_logit: f64) -> f64 {
        sigmoid(self.calibrate_logit(raw_logit))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LogisticL2Weights {
    pub intercept: f64,
    pub weights: [f64; DISEASE_FEATURE_COUNT],
    pub lambda: f64,
    pub iterations: usize,
    pub converged: bool,
}

impl LogisticL2Weights {
    pub fn raw_logit_std(&self, z: &[f64; DISEASE_FEATURE_COUNT]) -> f64 {
        let mut s = self.intercept;
        for (&w, &zv) in self.weights.iter().zip(z.iter()) {
            s += w * zv;
        }
        s
    }
}

/// Resolve sistema linear denso Ax = b (tamanho d x d) por Eliminacao de Gauss com pivoteamento parcial.
fn solve_linear_system<const D: usize>(mut a: [[f64; D]; D], mut b: [f64; D]) -> Option<[f64; D]> {
    for col in 0..D {
        let mut pivot_row = col;
        let mut max_val = a[col][col].abs();
        for (r, row) in a.iter().enumerate().skip(col + 1) {
            let v = row[col].abs();
            if v > max_val {
                max_val = v;
                pivot_row = r;
            }
        }
        if max_val < 1e-12 {
            return None;
        }
        if pivot_row != col {
            a.swap(col, pivot_row);
            b.swap(col, pivot_row);
        }
        let diag = a[col][col];
        let pivot_row_vals = a[col];
        for r in (col + 1)..D {
            let factor = a[r][col] / diag;
            a[r][col] = 0.0;
            for (dst, &src) in a[r][(col + 1)..]
                .iter_mut()
                .zip(&pivot_row_vals[(col + 1)..])
            {
                *dst -= factor * src;
            }
            b[r] -= factor * b[col];
        }
    }

    let mut x = [0.0; D];
    for r in (0..D).rev() {
        let mut sum = b[r];
        for c in (r + 1)..D {
            sum -= a[r][c] * x[c];
        }
        x[r] = sum / a[r][r];
    }
    Some(x)
}

/// Ajusta Regressao Logistica L2 via Newton-Raphson / IRLS com backtracking line search.
/// O intercepto nao recebe penalidade L2 (pratica padrao estatistica).
pub fn fit_logistic_l2_irls(
    z_rows: &[[f64; DISEASE_FEATURE_COUNT]],
    y: &[f64],
    lambda: f64,
    max_iter: usize,
) -> LogisticL2Weights {
    const P: usize = DISEASE_FEATURE_COUNT + 1;
    let n = z_rows.len().max(1);
    let pos = y.iter().copied().sum::<f64>();
    let base_rate = ((pos + 0.5) / (n as f64 + 1.0)).clamp(0.02, 0.98);

    let mut beta = [0.0_f64; P];
    beta[0] = (base_rate / (1.0 - base_rate)).ln();

    let objective = |b: &[f64; P]| -> f64 {
        let mut loss = 0.0;
        for (row, &yi) in z_rows.iter().zip(y.iter()) {
            let mut eta = b[0];
            for j in 0..DISEASE_FEATURE_COUNT {
                eta += b[j + 1] * row[j];
            }
            let eta_c = eta.clamp(-35.0, 35.0);
            let l1p = if eta_c > 0.0 {
                eta_c + (-eta_c).exp().ln_1p()
            } else {
                eta_c.exp().ln_1p()
            };
            loss += l1p - yi * eta_c;
        }
        let l2_sq: f64 = b[1..].iter().map(|w| w * w).sum();
        loss + 0.5 * lambda * l2_sq
    };

    let mut iterations = 0usize;
    let mut converged = false;

    for iter in 0..max_iter {
        iterations = iter + 1;
        let mut grad = [0.0_f64; P];
        let mut hess = [[0.0_f64; P]; P];

        for (row, &yi) in z_rows.iter().zip(y.iter()) {
            let mut eta = beta[0];
            for j in 0..DISEASE_FEATURE_COUNT {
                eta += beta[j + 1] * row[j];
            }
            let p = sigmoid(eta.clamp(-35.0, 35.0));
            let diff = p - yi;
            let w = (p * (1.0 - p)).max(1e-6);

            let mut x_ext = [0.0_f64; P];
            x_ext[0] = 1.0;
            x_ext[1..].copy_from_slice(row);

            for r in 0..P {
                grad[r] += diff * x_ext[r];
                let wxr = w * x_ext[r];
                for c in r..P {
                    hess[r][c] += wxr * x_ext[c];
                }
            }
        }

        // Espelhar Hessiana simetrica e adicionar regularizacao L2 (exceto no intercepto, que recebe apenas ridge numerico 1e-6)
        hess[0][0] += 1e-6;
        for r in 1..P {
            grad[r] += lambda * beta[r];
            hess[r][r] += lambda;
        }
        for r in 0..P {
            let (upper, lower) = hess.split_at_mut(r);
            let target_row = &mut lower[0];
            for (c, upper_row) in upper.iter().enumerate() {
                target_row[c] = upper_row[r];
            }
        }

        let Some(delta) = solve_linear_system::<P>(hess, grad) else {
            break;
        };

        let cur_obj = objective(&beta);
        let mut step = 1.0_f64;
        let mut updated = false;
        while step >= 1e-4 {
            let mut cand = beta;
            for k in 0..P {
                cand[k] -= step * delta[k];
            }
            if objective(&cand) <= cur_obj + 1e-10 {
                beta = cand;
                updated = true;
                break;
            }
            step *= 0.5;
        }

        let norm_delta: f64 = delta.iter().map(|d| d * d).sum::<f64>().sqrt();
        if !updated || norm_delta < 1e-6 {
            converged = true;
            break;
        }
    }

    let mut weights = [0.0_f64; DISEASE_FEATURE_COUNT];
    weights.copy_from_slice(&beta[1..]);

    LogisticL2Weights {
        intercept: beta[0],
        weights,
        lambda,
        iterations,
        converged,
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConfusionMatrix {
    pub tp: usize,
    pub fp: usize,
    pub tn: usize,
    pub fn_count: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RocPoint {
    pub fpr: f64,
    pub tpr: f64,
    pub threshold: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BinaryClassificationMetrics {
    pub sample_count: usize,
    pub positives_count: usize,
    pub negatives_count: usize,
    pub prevalence_pct: f64,
    pub optimal_threshold: f64,
    pub precision: f64,
    pub recall: f64,
    pub specificity: f64,
    pub f1_score: f64,
    pub accuracy: f64,
    pub f1_at_050: f64,
    pub roc_auc: f64,
    pub pr_auc: f64,
    pub brier_score_raw: f64,
    pub brier_score_calibrated: f64,
    pub log_loss_raw: f64,
    pub log_loss_calibrated: f64,
    pub ece_calibrated: f64,
    pub confusion_matrix: ConfusionMatrix,
    pub roc_curve: Vec<RocPoint>,
}

fn eval_at_threshold(probs: &[f64], labels: &[f64], thr: f64) -> (ConfusionMatrix, f64, f64, f64, f64, f64) {
    let mut tp = 0usize;
    let mut fp = 0usize;
    let mut tn = 0usize;
    let mut fn_c = 0usize;
    for (&p, &y) in probs.iter().zip(labels.iter()) {
        let pred_pos = p >= thr;
        let actual_pos = y >= 0.5;
        match (pred_pos, actual_pos) {
            (true, true) => tp += 1,
            (true, false) => fp += 1,
            (false, false) => tn += 1,
            (false, true) => fn_c += 1,
        }
    }
    let precision = if tp + fp > 0 {
        tp as f64 / (tp + fp) as f64
    } else {
        0.0
    };
    let recall = if tp + fn_c > 0 {
        tp as f64 / (tp + fn_c) as f64
    } else {
        0.0
    };
    let specificity = if tn + fp > 0 {
        tn as f64 / (tn + fp) as f64
    } else {
        0.0
    };
    let f1 = if precision + recall > 1e-12 {
        2.0 * precision * recall / (precision + recall)
    } else {
        0.0
    };
    let acc = (tp + tn) as f64 / probs.len().max(1) as f64;
    (
        ConfusionMatrix {
            tp,
            fp,
            tn,
            fn_count: fn_c,
        },
        precision,
        recall,
        specificity,
        f1,
        acc,
    )
}

/// Calcula ROC-AUC exata (tratando empates via posto medio — equivalente a estatistica U de Mann-Whitney)
/// e retorna pontos amostrados da curva ROC para visualizacao.
pub fn compute_roc_auc_and_curve(probs: &[f64], labels: &[f64]) -> (f64, Vec<RocPoint>) {
    let n = probs.len();
    let total_pos = labels.iter().filter(|&&y| y >= 0.5).count();
    let total_neg = n.saturating_sub(total_pos);
    if total_pos == 0 || total_neg == 0 {
        return (
            0.5,
            vec![
                RocPoint { fpr: 0.0, tpr: 0.0, threshold: 1.0 },
                RocPoint { fpr: 1.0, tpr: 1.0, threshold: 0.0 },
            ],
        );
    }

    let mut pairs: Vec<(f64, bool)> = probs
        .iter()
        .zip(labels.iter())
        .map(|(&p, &y)| (p, y >= 0.5))
        .collect();
    pairs.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

    let mut tp = 0.0_f64;
    let mut fp = 0.0_f64;
    let mut prev_fpr = 0.0_f64;
    let mut prev_tpr = 0.0_f64;
    let mut auc = 0.0_f64;
    let mut full_curve = vec![RocPoint {
        fpr: 0.0,
        tpr: 0.0,
        threshold: 1.0,
    }];

    let mut idx = 0usize;
    while idx < pairs.len() {
        let score = pairs[idx].0;
        let mut group_pos = 0.0;
        let mut group_neg = 0.0;
        while idx < pairs.len() && (pairs[idx].0 - score).abs() < 1e-12 {
            if pairs[idx].1 {
                group_pos += 1.0;
            } else {
                group_neg += 1.0;
            }
            idx += 1;
        }
        tp += group_pos;
        fp += group_neg;
        let tpr = tp / total_pos as f64;
        let fpr = fp / total_neg as f64;
        // Regra do trapezio exata (empates formam segmento diagonal — equivale ao posto medio!)
        auc += (fpr - prev_fpr) * (tpr + prev_tpr) * 0.5;
        full_curve.push(RocPoint {
            fpr: round4(fpr),
            tpr: round4(tpr),
            threshold: round4(score),
        });
        prev_fpr = fpr;
        prev_tpr = tpr;
    }

    if (prev_fpr - 1.0).abs() > 1e-9 || (prev_tpr - 1.0).abs() > 1e-9 {
        auc += (1.0 - prev_fpr) * (1.0 + prev_tpr) * 0.5;
        full_curve.push(RocPoint {
            fpr: 1.0,
            tpr: 1.0,
            threshold: 0.0,
        });
    }

    // Subamostra para no maximo 18 pontos preservando inicio e fim
    let sampled = if full_curve.len() <= 18 {
        full_curve
    } else {
        let mut out = Vec::with_capacity(18);
        let last = full_curve.len() - 1;
        for k in 0..18 {
            let pos = (k * last) / 17;
            out.push(full_curve[pos].clone());
        }
        out
    };

    (auc.clamp(0.0, 1.0), sampled)
}

/// Calcula PR-AUC (Average Precision) exata por soma de incrementos de recall.
pub fn compute_pr_auc(probs: &[f64], labels: &[f64]) -> f64 {
    let total_pos = labels.iter().filter(|&&y| y >= 0.5).count();
    if total_pos == 0 {
        return 0.0;
    }
    let mut pairs: Vec<(f64, bool)> = probs
        .iter()
        .zip(labels.iter())
        .map(|(&p, &y)| (p, y >= 0.5))
        .collect();
    pairs.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

    let mut tp = 0.0_f64;
    let mut fp = 0.0_f64;
    let mut prev_rec = 0.0_f64;
    let mut ap = 0.0_f64;
    for (_, is_pos) in pairs {
        if is_pos {
            tp += 1.0;
        } else {
            fp += 1.0;
        }
        let rec = tp / total_pos as f64;
        let prec = tp / (tp + fp);
        ap += (rec - prev_rec) * prec;
        prev_rec = rec;
    }
    ap.clamp(0.0, 1.0)
}

pub fn compute_brier_score(probs: &[f64], labels: &[f64]) -> f64 {
    let n = probs.len().max(1) as f64;
    probs
        .iter()
        .zip(labels.iter())
        .map(|(&p, &y)| (p - y).powi(2))
        .sum::<f64>()
        / n
}

pub fn compute_log_loss(probs: &[f64], labels: &[f64]) -> f64 {
    let n = probs.len().max(1) as f64;
    probs
        .iter()
        .zip(labels.iter())
        .map(|(&p, &y)| {
            let pc = p.clamp(1e-7, 1.0 - 1e-7);
            -(y * pc.ln() + (1.0 - y) * (1.0 - pc).ln())
        })
        .sum::<f64>()
        / n
}

pub fn compute_ece(probs: &[f64], labels: &[f64], bins: usize) -> f64 {
    let n = probs.len();
    if n == 0 || bins == 0 {
        return 0.0;
    }
    let mut bin_counts = vec![0usize; bins];
    let mut bin_conf = vec![0.0_f64; bins];
    let mut bin_acc = vec![0.0_f64; bins];
    for (&p, &y) in probs.iter().zip(labels.iter()) {
        let b = ((p.clamp(0.0, 0.999999) * bins as f64).floor() as usize).min(bins - 1);
        bin_counts[b] += 1;
        bin_conf[b] += p;
        bin_acc[b] += y;
    }
    let mut ece = 0.0;
    for b in 0..bins {
        if bin_counts[b] > 0 {
            let c = bin_counts[b] as f64;
            let avg_conf = bin_conf[b] / c;
            let avg_acc = bin_acc[b] / c;
            ece += (c / n as f64) * (avg_conf - avg_acc).abs();
        }
    }
    ece
}

fn compute_binary_metrics(
    raw_probs: &[f64],
    cal_probs: &[f64],
    labels: &[f64],
) -> BinaryClassificationMetrics {
    let n = labels.len();
    let pos = labels.iter().filter(|&&y| y >= 0.5).count();
    let neg = n.saturating_sub(pos);

    let mut best_thr = 0.50_f64;
    let mut best_f1 = -1.0_f64;
    let mut best_eval = eval_at_threshold(cal_probs, labels, 0.50);
    let f1_at_050 = best_eval.4;

    // Busca em grade fina do limiar otimo de F1 (desempate preferindo mais proximo de 0.50)
    for step in 20..=80 {
        let thr = step as f64 / 100.0;
        let eval = eval_at_threshold(cal_probs, labels, thr);
        let f1 = eval.4;
        if f1 > best_f1 + 1e-9
            || ((f1 - best_f1).abs() <= 1e-9 && (thr - 0.50).abs() < (best_thr - 0.50).abs())
        {
            best_f1 = f1;
            best_thr = thr;
            best_eval = eval;
        }
    }

    let (cm, precision, recall, specificity, f1_score, accuracy) = best_eval;
    let (roc_auc, roc_curve) = compute_roc_auc_and_curve(cal_probs, labels);
    let pr_auc = compute_pr_auc(cal_probs, labels);
    let brier_raw = compute_brier_score(raw_probs, labels);
    let brier_cal = compute_brier_score(cal_probs, labels);
    let ll_raw = compute_log_loss(raw_probs, labels);
    let ll_cal = compute_log_loss(cal_probs, labels);
    let ece_cal = compute_ece(cal_probs, labels, 5);

    BinaryClassificationMetrics {
        sample_count: n,
        positives_count: pos,
        negatives_count: neg,
        prevalence_pct: round2((pos as f64 / n.max(1) as f64) * 100.0),
        optimal_threshold: round2(best_thr),
        precision: round4(precision),
        recall: round4(recall),
        specificity: round4(specificity),
        f1_score: round4(f1_score),
        accuracy: round4(accuracy),
        f1_at_050: round4(f1_at_050),
        roc_auc: round4(roc_auc),
        pr_auc: round4(pr_auc),
        brier_score_raw: round4(brier_raw),
        brier_score_calibrated: round4(brier_cal),
        log_loss_raw: round4(ll_raw),
        log_loss_calibrated: round4(ll_cal),
        ece_calibrated: round4(ece_cal),
        confusion_matrix: cm,
        roc_curve,
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiseaseFeatureImportance {
    pub feature: String,
    pub label: String,
    pub importance_pct: f64,
    pub calibrated_weight: f64,
    pub direction: String, // "aumenta_risco" | "reduz_risco" | "neutro"
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AdditiveFeatureContribution {
    pub feature: String,
    pub label: String,
    pub raw_value: f64,
    pub z_score: f64,
    pub logit_contribution: f64,
    pub probability_impact_pct: f64,
    pub direction: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TrainedTargetClassifier {
    pub target: DiseaseTarget,
    pub target_key: String,
    pub label_pt: String,
    pub scaler: DiseaseScaler,
    pub weights: LogisticL2Weights,
    pub platt: PlattCalibrator,
    pub cv_metrics: BinaryClassificationMetrics,
    pub feature_importance: Vec<DiseaseFeatureImportance>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TargetClassifierReport {
    pub target: String,
    pub label_pt: String,
    pub short_label_pt: String,
    pub irls_iterations: usize,
    pub converged: bool,
    pub platt_slope_a: f64,
    pub platt_intercept_b: f64,
    pub platt_enabled: bool,
    pub cv_metrics: BinaryClassificationMetrics,
    pub feature_importance: Vec<DiseaseFeatureImportance>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TrainedDiseaseSuite {
    pub model_id: String,
    pub trained_at: String,
    pub engine: String,
    pub sample_count: usize,
    pub train_elapsed_ms: f64,
    pub config: DiseaseTrainingConfig,
    pub macro_precision: f64,
    pub macro_recall: f64,
    pub macro_f1: f64,
    pub macro_roc_auc: f64,
    pub macro_brier_calibrated: f64,
    pub classifiers: Vec<TrainedTargetClassifier>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiseaseTrainingReport {
    pub model_id: String,
    pub trained_at: String,
    pub engine: String,
    pub sample_count: usize,
    pub train_elapsed_ms: f64,
    pub config: DiseaseTrainingConfig,
    pub macro_precision: f64,
    pub macro_recall: f64,
    pub macro_f1: f64,
    pub macro_roc_auc: f64,
    pub macro_brier_calibrated: f64,
    pub targets: Vec<TargetClassifierReport>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TargetPredictionOut {
    pub target: String,
    pub label_pt: String,
    pub short_label_pt: String,
    pub raw_logit: f64,
    pub calibrated_logit: f64,
    pub baseline_logit: f64,
    pub baseline_probability_pct: f64,
    pub raw_probability_pct: f64,
    pub probability_pct: f64,
    pub decision_threshold_pct: f64,
    pub alert_positive: bool,
    pub risk_level: String, // "baixo" | "moderado" | "alto" | "critico"
    pub dominant_driver: String,
    pub recommendation: String,
    pub contributions: Vec<AdditiveFeatureContribution>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ParcelDiseasePredictionOut {
    pub parcel_id: Option<String>,
    pub parcel_name: Option<String>,
    pub crop_type: String,
    pub cultivar: String,
    pub horizon_hours: u32,
    pub features_used: DiseaseFeatureInput,
    pub highest_risk_target: String,
    pub highest_probability_pct: f64,
    pub overall_risk_level: String,
    pub targets: Vec<TargetPredictionOut>,
}

fn risk_level_from_prob(prob_pct: f64, threshold_pct: f64) -> &'static str {
    if prob_pct >= 75.0 {
        "critico"
    } else if prob_pct >= threshold_pct.max(50.0) {
        "alto"
    } else if prob_pct >= 28.0 {
        "moderado"
    } else {
        "baixo"
    }
}

fn recommendation_for(target: DiseaseTarget, risk_level: &str, crop_type: &str) -> String {
    match (target, risk_level) {
        (DiseaseTarget::Mildio, "critico" | "alto") => {
            if crop_type == "uva" {
                "Risco elevado de infecção por Plasmopara viticola em 72h: priorizar pulverização preventiva/curativa na próxima janela antideriva verde e inspecionar folhas novas."
            } else {
                "Ambiente umido favorável a fungos foliares (sinal cruzado de míldio): manter monitoramento fitossanitário reforçado no pomar."
            }
        }
        (DiseaseTarget::Mildio, "moderado") => {
            "Risco moderado de míldio em 72h: acompanhar sensor de molhamento foliar e preparar calda preventiva caso ocorra chuva > 8 mm."
        }
        (DiseaseTarget::Mildio, _) => {
            "Risco baixo de míldio nas próximas 72h; manter monitoramento rotineiro."
        }
        (DiseaseTarget::Sarna, "critico" | "alto") => {
            if crop_type == "maca" {
                "Alta probabilidade de infecção por Venturia inaequalis (Mills 72h): aplicar fungicida protetor/curativo em janela antideriva e revisar cobertura foliar."
            } else {
                "Condicao térmico-hidrica compativel com infecção de sarna em pomares vizinhos; em videira, focar manejo especifico de míldio."
            }
        }
        (DiseaseTarget::Sarna, "moderado") => {
            "Risco moderado de sarna da macieira em 72h: validar horas contínuas de molhamento e acumulo de chuva antes da pulverização."
        }
        (DiseaseTarget::Sarna, _) => {
            "Risco baixo de sarna nas próximas 72h; manter acompanhamento preventivo."
        }
        (DiseaseTarget::DeficitHidrico, "critico" | "alto") => {
            "Alta probabilidade de déficit hídrico em 72h: programar lamina de irrigação suplementar, conferir sensores de solo e evitar estresse na fase reprodutiva."
        }
        (DiseaseTarget::DeficitHidrico, "moderado") => {
            "Estresse hídrico moderado previsto em 72h: monitorar tensao/umidade do solo e evapotranspiração (VPD) antes do próximo turno de rega."
        }
        (DiseaseTarget::DeficitHidrico, _) => {
            "Balanco hídrico confortavel para as próximas 72h; sem necessidade de irrigação emergencial."
        }
    }
    .to_string()
}

/// Constroi indices estratificados de K-fold garantindo equilibrio de positivos e negativos.
fn stratified_kfold_indices(labels: &[f64], k: usize) -> Vec<usize> {
    let n = labels.len();
    let k_eff = k.clamp(2, n.max(2));
    let mut folds = vec![0usize; n];
    let mut pos_idx = Vec::new();
    let mut neg_idx = Vec::new();
    for (i, &y) in labels.iter().enumerate() {
        if y >= 0.5 {
            pos_idx.push(i);
        } else {
            neg_idx.push(i);
        }
    }
    for (rank, idx) in pos_idx.into_iter().enumerate() {
        folds[idx] = rank % k_eff;
    }
    for (rank, idx) in neg_idx.into_iter().enumerate() {
        folds[idx] = rank % k_eff;
    }
    folds
}

fn train_single_target(
    target: DiseaseTarget,
    x_raw: &[[f64; DISEASE_FEATURE_COUNT]],
    y: &[f64],
    cfg: &DiseaseTrainingConfig,
) -> Result<TrainedTargetClassifier, String> {
    let n = x_raw.len();
    if n < 12 {
        return Err(format!(
            "Sao necessarias pelo menos 12 observacoes rotuladas para treinar {} (recebido {n}).",
            target.key()
        ));
    }
    let pos_count = y.iter().filter(|&&v| v >= 0.5).count();
    let neg_count = n - pos_count;
    if pos_count < 2 || neg_count < 2 {
        return Err(format!(
            "Alvo '{}' precisa de pelo menos 2 exemplos positivos e 2 negativos (positivos={pos_count}, negativos={neg_count}).",
            target.key()
        ));
    }

    let k_eff = cfg.cv_folds.min(pos_count).min(neg_count).max(2);
    let fold_of = stratified_kfold_indices(y, k_eff);
    let mut oof_logits = vec![0.0_f64; n];
    let mut oof_raw_probs = vec![0.0_f64; n];

    for fold in 0..k_eff {
        let mut x_tr = Vec::with_capacity(n);
        let mut y_tr = Vec::with_capacity(n);
        let mut val_indices = Vec::new();

        for i in 0..n {
            if fold_of[i] == fold {
                val_indices.push(i);
            } else {
                x_tr.push(x_raw[i]);
                y_tr.push(y[i]);
            }
        }

        let scaler = DiseaseScaler::fit(&x_tr);
        let z_tr = scaler.transform_all(&x_tr);
        let w = fit_logistic_l2_irls(&z_tr, &y_tr, cfg.l2_lambda, cfg.max_iter);

        for idx in val_indices {
            let z_val = scaler.transform_one(&x_raw[idx]);
            let logit = w.raw_logit_std(&z_val);
            oof_logits[idx] = logit;
            oof_raw_probs[idx] = sigmoid(logit);
        }
    }

    let platt = if cfg.calibrate_platt {
        PlattCalibrator::fit(&oof_logits, y)
    } else {
        PlattCalibrator::identity()
    };

    let oof_cal_probs: Vec<f64> = oof_logits.iter().map(|&l| platt.predict_proba(l)).collect();
    let cv_metrics = compute_binary_metrics(&oof_raw_probs, &oof_cal_probs, y);

    // Ajuste final no conjunto completo de observacoes
    let full_scaler = DiseaseScaler::fit(x_raw);
    let full_z = full_scaler.transform_all(x_raw);
    let full_weights = fit_logistic_l2_irls(&full_z, y, cfg.l2_lambda, cfg.max_iter);

    // Importancia normalizada pelos pesos calibrados em z-score (escala padronizada)
    let slope = if platt.enabled { platt.slope_a } else { 1.0 };
    let abs_sum: f64 = full_weights
        .weights
        .iter()
        .map(|w| (w * slope).abs())
        .sum::<f64>()
        .max(1e-12);

    let mut feature_importance: Vec<DiseaseFeatureImportance> = (0..DISEASE_FEATURE_COUNT)
        .map(|j| {
            let cw = full_weights.weights[j] * slope;
            let direction = if cw > 0.05 {
                "aumenta_risco"
            } else if cw < -0.05 {
                "reduz_risco"
            } else {
                "neutro"
            };
            DiseaseFeatureImportance {
                feature: DISEASE_FEATURE_KEYS[j].to_string(),
                label: DISEASE_FEATURE_LABELS_PT[j].to_string(),
                importance_pct: round2((cw.abs() / abs_sum) * 100.0),
                calibrated_weight: round4(cw),
                direction: direction.to_string(),
            }
        })
        .collect();

    feature_importance.sort_by(|a, b| {
        b.importance_pct
            .partial_cmp(&a.importance_pct)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    Ok(TrainedTargetClassifier {
        target,
        target_key: target.key().to_string(),
        label_pt: target.label_pt().to_string(),
        scaler: full_scaler,
        weights: full_weights,
        platt,
        cv_metrics,
        feature_importance,
    })
}

impl TrainedTargetClassifier {
    pub fn to_report(&self) -> TargetClassifierReport {
        TargetClassifierReport {
            target: self.target_key.clone(),
            label_pt: self.label_pt.clone(),
            short_label_pt: self.target.short_label_pt().to_string(),
            irls_iterations: self.weights.iterations,
            converged: self.weights.converged,
            platt_slope_a: round4(self.platt.slope_a),
            platt_intercept_b: round4(self.platt.intercept_b),
            platt_enabled: self.platt.enabled,
            cv_metrics: self.cv_metrics.clone(),
            feature_importance: self.feature_importance.clone(),
        }
    }

    pub fn predict_one(
        &self,
        raw_vec: &[f64; DISEASE_FEATURE_COUNT],
        crop_type: &str,
    ) -> TargetPredictionOut {
        let z = self.scaler.transform_one(raw_vec);
        let raw_logit = self.weights.raw_logit_std(&z);
        let cal_logit = self.platt.calibrate_logit(raw_logit);
        let slope = if self.platt.enabled {
            self.platt.slope_a
        } else {
            1.0
        };
        let intercept_b = if self.platt.enabled {
            self.platt.intercept_b
        } else {
            0.0
        };

        // Decomposicao aditiva exata no espaco de log-odds calibrado:
        // cal_logit = baseline_logit + sum_j (slope * w_j * z_j)
        let baseline_logit = slope * self.weights.intercept + intercept_b;
        let baseline_prob = sigmoid(baseline_logit);
        let raw_prob = sigmoid(raw_logit);
        let cal_prob = sigmoid(cal_logit);
        let total_prob_delta = (cal_prob - baseline_prob) * 100.0;

        let logit_contribs: [f64; DISEASE_FEATURE_COUNT] =
            std::array::from_fn(|j| slope * self.weights.weights[j] * z[j]);
        let sum_logit_contribs: f64 = logit_contribs.iter().sum();

        // Converte contribuicoes em log-odds para impacto proporcional em pontos percentuais (soma exata = prob - baseline)
        let prob_impacts: [f64; DISEASE_FEATURE_COUNT] = if sum_logit_contribs.abs() > 1e-9 {
            std::array::from_fn(|j| (logit_contribs[j] / sum_logit_contribs) * total_prob_delta)
        } else {
            [0.0; DISEASE_FEATURE_COUNT]
        };

        let mut contributions: Vec<AdditiveFeatureContribution> = (0..DISEASE_FEATURE_COUNT)
            .map(|j| {
                let lc = logit_contribs[j];
                let dir = if lc > 0.05 {
                    "aumenta_risco"
                } else if lc < -0.05 {
                    "reduz_risco"
                } else {
                    "neutro"
                };
                AdditiveFeatureContribution {
                    feature: DISEASE_FEATURE_KEYS[j].to_string(),
                    label: DISEASE_FEATURE_LABELS_PT[j].to_string(),
                    raw_value: round4(raw_vec[j]),
                    z_score: round4(z[j]),
                    logit_contribution: round4(lc),
                    probability_impact_pct: round2(prob_impacts[j]),
                    direction: dir.to_string(),
                }
            })
            .collect();

        contributions.sort_by(|a, b| {
            b.logit_contribution
                .abs()
                .partial_cmp(&a.logit_contribution.abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        let dominant_driver = contributions
            .first()
            .map(|c| {
                let sign = if c.logit_contribution >= 0.0 { "+" } else { "" };
                format!(
                    "{} ({sign}{:.2} log-odds · {sign}{:.1} pp)",
                    c.label, c.logit_contribution, c.probability_impact_pct
                )
            })
            .unwrap_or_else(|| "Equilibrio climatico".to_string());

        let prob_pct = round2(cal_prob * 100.0);
        let thr_pct = round2(self.cv_metrics.optimal_threshold * 100.0);
        let risk_level = risk_level_from_prob(prob_pct, thr_pct);
        let recommendation = recommendation_for(self.target, risk_level, crop_type);

        TargetPredictionOut {
            target: self.target_key.clone(),
            label_pt: self.label_pt.clone(),
            short_label_pt: self.target.short_label_pt().to_string(),
            raw_logit: round4(raw_logit),
            calibrated_logit: round4(cal_logit),
            baseline_logit: round4(baseline_logit),
            baseline_probability_pct: round2(baseline_prob * 100.0),
            raw_probability_pct: round2(raw_prob * 100.0),
            probability_pct: prob_pct,
            decision_threshold_pct: thr_pct,
            alert_positive: prob_pct >= thr_pct,
            risk_level: risk_level.to_string(),
            dominant_driver,
            recommendation,
            contributions,
        }
    }
}

pub fn train_disease_suite(
    observations: &[DiseaseObservationOut],
    cfg: &DiseaseTrainingConfig,
) -> Result<TrainedDiseaseSuite, String> {
    cfg.validate()?;
    if observations.len() < 12 {
        return Err(format!(
            "Sao necessarias pelo menos 12 observacoes em disease_observations para treinar os classificadores (encontradas {}).",
            observations.len()
        ));
    }

    let t0 = Instant::now();
    let mut x_raw = Vec::with_capacity(observations.len());
    let mut y_mildio = Vec::with_capacity(observations.len());
    let mut y_sarna = Vec::with_capacity(observations.len());
    let mut y_deficit = Vec::with_capacity(observations.len());

    for obs in observations {
        let inp = DiseaseFeatureInput {
            crop_type: obs.crop_type.clone(),
            cultivar: obs.cultivar.clone(),
            temperature_c: obs.temperature_c,
            relative_humidity_pct: obs.relative_humidity_pct,
            leaf_wetness_hours_72h: obs.leaf_wetness_hours_72h,
            precipitation_mm_72h: obs.precipitation_mm_72h,
            soil_moisture_pct: obs.soil_moisture_pct,
            vpd_kpa: obs.vpd_kpa,
            ndvi_mean: obs.ndvi_mean,
            ndre_mean: obs.ndre_mean,
            prior_disease_pct: obs.prior_disease_pct,
        };
        x_raw.push(inp.to_feature_vec()?);
        y_mildio.push(if obs.mildio_occurred { 1.0 } else { 0.0 });
        y_sarna.push(if obs.sarna_occurred { 1.0 } else { 0.0 });
        y_deficit.push(if obs.deficit_hidrico_occurred { 1.0 } else { 0.0 });
    }

    let c_mildio = train_single_target(DiseaseTarget::Mildio, &x_raw, &y_mildio, cfg)?;
    let c_sarna = train_single_target(DiseaseTarget::Sarna, &x_raw, &y_sarna, cfg)?;
    let c_deficit = train_single_target(DiseaseTarget::DeficitHidrico, &x_raw, &y_deficit, cfg)?;

    let classifiers = vec![c_mildio, c_sarna, c_deficit];
    let k = classifiers.len() as f64;
    let macro_precision = round4(classifiers.iter().map(|c| c.cv_metrics.precision).sum::<f64>() / k);
    let macro_recall = round4(classifiers.iter().map(|c| c.cv_metrics.recall).sum::<f64>() / k);
    let macro_f1 = round4(classifiers.iter().map(|c| c.cv_metrics.f1_score).sum::<f64>() / k);
    let macro_roc_auc = round4(classifiers.iter().map(|c| c.cv_metrics.roc_auc).sum::<f64>() / k);
    let macro_brier = round4(
        classifiers
            .iter()
            .map(|c| c.cv_metrics.brier_score_calibrated)
            .sum::<f64>()
            / k,
    );

    let elapsed_ms = round2(t0.elapsed().as_secs_f64() * 1000.0);
    let now = Utc::now();
    let model_id = format!("vf-disease-l2-platt-{}", now.format("%Y%m%d%H%M%S"));

    Ok(TrainedDiseaseSuite {
        model_id,
        trained_at: now.to_rfc3339(),
        engine: "Pure Rust L2 Logistic Regression (Newton-Raphson IRLS) + Platt Calibration (Out-of-Fold Stratified CV)".to_string(),
        sample_count: observations.len(),
        train_elapsed_ms: elapsed_ms,
        config: cfg.clone(),
        macro_precision,
        macro_recall,
        macro_f1,
        macro_roc_auc,
        macro_brier_calibrated: macro_brier,
        classifiers,
    })
}

impl TrainedDiseaseSuite {
    pub fn to_report(&self) -> DiseaseTrainingReport {
        DiseaseTrainingReport {
            model_id: self.model_id.clone(),
            trained_at: self.trained_at.clone(),
            engine: self.engine.clone(),
            sample_count: self.sample_count,
            train_elapsed_ms: self.train_elapsed_ms,
            config: self.config.clone(),
            macro_precision: self.macro_precision,
            macro_recall: self.macro_recall,
            macro_f1: self.macro_f1,
            macro_roc_auc: self.macro_roc_auc,
            macro_brier_calibrated: self.macro_brier_calibrated,
            targets: self.classifiers.iter().map(|c| c.to_report()).collect(),
        }
    }

    pub fn predict(
        &self,
        input: &DiseaseFeatureInput,
        parcel: Option<&Parcel>,
    ) -> Result<ParcelDiseasePredictionOut, String> {
        let raw_vec = input.to_feature_vec()?;
        let crop = normalize_crop_type(&input.crop_type)?;
        let targets: Vec<TargetPredictionOut> = self
            .classifiers
            .iter()
            .map(|c| c.predict_one(&raw_vec, &crop))
            .collect();

        // Ordena internamente apenas para identificar maior risco (mantem ordem canonica na lista targets)
        let (highest_target, highest_prob, overall_level) = targets
            .iter()
            .max_by(|a, b| {
                a.probability_pct
                    .partial_cmp(&b.probability_pct)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|t| (t.target.clone(), t.probability_pct, t.risk_level.clone()))
            .unwrap_or_else(|| ("mildio".to_string(), 0.0, "baixo".to_string()));

        Ok(ParcelDiseasePredictionOut {
            parcel_id: parcel.map(|p| p.id.clone()),
            parcel_name: parcel.map(|p| p.name.clone()),
            crop_type: crop,
            cultivar: input.cultivar.clone(),
            horizon_hours: 72,
            features_used: input.clone(),
            highest_risk_target: highest_target,
            highest_probability_pct: highest_prob,
            overall_risk_level: overall_level,
            targets,
        })
    }
}

/// Constroi o vetor climatico/IoT/espectral ao vivo para uma parcela fundindo leituras IoT recentes,
/// severidade de visao computacional, atributos do talhao e sobrescritas opcionais de simulacao.
pub fn build_live_disease_input_for_parcel(
    parcel: &Parcel,
    recent_iot: &[IoTReadingOut],
    latest_vision_severity_pct: Option<f64>,
    overrides: Option<&DiseasePredictRequest>,
) -> Result<DiseaseFeatureInput, String> {
    let parcel_iot: Vec<&IoTReadingOut> = recent_iot
        .iter()
        .filter(|r| r.parcel_id == parcel.id)
        .take(6)
        .collect();

    // Se a parcela tem leituras IoT proprias, agrega; senao usa baseline microclimatico realista da Serra Gaucha/Vacaria
    let (def_temp, def_rh, def_wet72, def_rain72, def_soil) = if !parcel_iot.is_empty() {
        let m = parcel_iot.len() as f64;
        let avg_t = parcel_iot.iter().map(|r| r.temperature_c).sum::<f64>() / m;
        let avg_rh = parcel_iot.iter().map(|r| r.relative_humidity_pct).sum::<f64>() / m;
        let avg_soil = parcel_iot.iter().map(|r| r.soil_moisture_pct).sum::<f64>() / m;
        let latest = parcel_iot[0];
        // Escala molhamento e precipitacao recentes para horizonte de 72h com limite fisico
        let wet72 = (latest.leaf_wetness_hours * 2.2).clamp(0.0, 72.0);
        let rain72 = (latest.precipitation_mm * 2.0).clamp(0.0, 400.0);
        (avg_t, avg_rh, wet72, rain72, avg_soil)
    } else {
        // Perfil realista diferenciado por parcela baseado em altitude, vigor e historico sanitario
        match parcel.id.as_str() {
            "p1" => (20.4, 71.0, 7.5, 6.2, 29.5),
            "p2" => (21.2, 81.5, 16.0, 18.4, 27.0),
            "p3" => (18.8, 88.0, 26.5, 31.0, 21.5),
            "p4" => (16.2, 84.5, 22.0, 24.5, 30.2),
            "p5" => (15.1, 74.0, 10.5, 9.5, 31.8),
            _ => {
                let alt_corr = (parcel.altitude_m as f64 - 970.0) * 0.006;
                let base_t = (19.5 - alt_corr).clamp(8.0, 32.0);
                let base_rh = if parcel.disease_pct >= 6.0 { 84.0 } else { 74.0 };
                let base_wet = (parcel.disease_pct * 1.9 + 5.0).clamp(2.0, 42.0);
                let base_rain = (parcel.disease_pct * 2.1 + 4.0).clamp(0.0, 90.0);
                let base_soil = if parcel.ndvi_current < 0.52 { 19.5 } else { 29.0 };
                (base_t, base_rh, base_wet, base_rain, base_soil)
            }
        }
    };

    let ov = overrides;
    let crop_type = normalize_crop_type(
        ov.and_then(|o| o.crop_type.as_deref())
            .unwrap_or(&parcel.crop_type),
    )?;
    let cultivar = ov
        .and_then(|o| o.cultivar.clone())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| parcel.cultivar.clone());
    let temp = ov.and_then(|o| o.temperature_c).unwrap_or(def_temp);
    let rh = ov.and_then(|o| o.relative_humidity_pct).unwrap_or(def_rh);
    let wet = ov
        .and_then(|o| o.leaf_wetness_hours_72h)
        .unwrap_or(def_wet72);
    let rain = ov
        .and_then(|o| o.precipitation_mm_72h)
        .unwrap_or(def_rain72);
    let soil = ov.and_then(|o| o.soil_moisture_pct).unwrap_or(def_soil);
    let vpd = ov
        .and_then(|o| o.vpd_kpa)
        .unwrap_or_else(|| round4(compute_vpd_kpa(temp, rh)));
    let ndvi = ov
        .and_then(|o| o.ndvi_mean)
        .unwrap_or(parcel.ndvi_current);
    let ndre = ov
        .and_then(|o| o.ndre_mean)
        .unwrap_or(parcel.ndre_current);
    let prior_dis = ov
        .and_then(|o| o.prior_disease_pct)
        .or(latest_vision_severity_pct)
        .unwrap_or(parcel.disease_pct);

    let inp = DiseaseFeatureInput {
        crop_type,
        cultivar,
        temperature_c: round2(temp),
        relative_humidity_pct: round2(rh),
        leaf_wetness_hours_72h: round2(wet),
        precipitation_mm_72h: round2(rain),
        soil_moisture_pct: round2(soil),
        vpd_kpa: round4(vpd),
        ndvi_mean: round4(ndvi),
        ndre_mean: round4(ndre),
        prior_disease_pct: round2(prior_dis),
    };
    // Valida faixas imediatamente
    let _ = inp.to_feature_vec()?;
    Ok(inp)
}

/// Gera 90 observacoes epidemiologicas historicas deterministicas (multi-safra / multi-estacao)
/// com fisica agronomica real (Regra 3-10 Mildio, Tabela de Mills Sarna, Balanco Hidrico VPD/Solo)
/// e variabilidade estocastica controlada para validacao cientifica real (sem separacao artificial trivial).
pub fn default_seed_disease_observations() -> Vec<DiseaseObservationIn> {
    struct ParcelMeta {
        id: &'static str,
        crop: &'static str,
        cultivar: &'static str,
    }
    let meta = [
        ParcelMeta { id: "p1", crop: "uva", cultivar: "Chardonnay" },
        ParcelMeta { id: "p2", crop: "uva", cultivar: "Cabernet Sauvignon" },
        ParcelMeta { id: "p3", crop: "uva", cultivar: "Syrah" },
        ParcelMeta { id: "p4", crop: "maca", cultivar: "Gala" },
        ParcelMeta { id: "p5", crop: "maca", cultivar: "Fuji" },
    ];

    // PRNG deterministico LCG (zero dependencias externas)
    let mut seed: u64 = 0x5EED_6600_ABCD_1234;
    let mut next_u01 = || -> f64 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let bits = (seed >> 11) as f64;
        bits / ((1u64 << 53) as f64)
    };
    let mut next_gauss = |std_dev: f64| -> f64 {
        // Aproximacao de Box-Muller estavel
        let u1 = next_u01().clamp(1e-6, 0.999999);
        let u2 = next_u01();
        let z = (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos();
        z * std_dev
    };

    // 6 regimes microclimaticos x 15 episodios = 90 observacoes balanceadas
    let mut out = Vec::with_capacity(90);
    for idx in 0..90usize {
        let pm = &meta[idx % meta.len()];
        let regime = idx % 6;

        let (base_t, base_rh, base_wet, base_rain, base_soil, base_ndvi, base_ndre, base_prior, tag) =
            match regime {
                // 0: Frente fria chuvosa amena (alto risco mildio em uva e sarna em maca)
                0 => (18.5, 89.0, 29.0, 34.0, 34.0, 0.72, 0.45, 7.5, "frente_umida_primavera"),
                // 1: Neblina serrana fria com molhamento prolongado (Tabela de Mills critica para sarna)
                1 => (14.2, 91.0, 32.0, 22.0, 33.5, 0.71, 0.46, 5.2, "neblina_serrana_mills"),
                // 2: Veranico quente e seco (alto risco de deficit hidrico 72h)
                2 => (29.2, 46.0, 1.8, 0.8, 14.5, 0.54, 0.33, 2.2, "veranico_seco_vpd_alto"),
                // 3: Estresse hidrico moderado em encosta (solo em queda + VPD elevado)
                3 => (26.4, 54.0, 3.5, 3.2, 18.0, 0.60, 0.37, 3.1, "estiagem_encosta"),
                // 4: Tempo equilibrado / brisa seca (baixo risco fitossanitario e hidrico)
                4 => (21.5, 67.0, 5.5, 6.5, 29.5, 0.78, 0.53, 1.6, "equilibrio_primavera"),
                // 5: Chuva de verao quente com alta pressao de inoculo (mildio em videira / pressao mista)
                _ => (22.6, 84.5, 21.0, 27.5, 30.0, 0.68, 0.42, 9.8, "chuva_verao_inoculo"),
            };

        let temp = (base_t + next_gauss(2.1)).clamp(5.0, 38.0);
        let rh = (base_rh + next_gauss(5.8)).clamp(25.0, 99.0);
        let wet = (base_wet + next_gauss(4.8)).clamp(0.0, 68.0);
        let rain = (base_rain + next_gauss(6.5)).clamp(0.0, 140.0);
        let soil = (base_soil + next_gauss(3.2)).clamp(8.0, 48.0);
        let ndvi = (base_ndvi + next_gauss(0.05)).clamp(0.28, 0.92);
        let ndre = (base_ndre + next_gauss(0.04)).clamp(0.16, 0.74);
        let prior = (base_prior + next_gauss(2.4)).clamp(0.2, 32.0);
        let vpd = compute_vpd_kpa(temp, rh);
        let mills = compute_mills_wetness_index(temp, wet, rain);
        let aridity = compute_aridity_index(vpd, soil, rain);
        let is_apple = if pm.crop == "maca" { 1.0 } else { 0.0 };

        // Probabilidades latentes governadas por equacoes agronomicas + ruido biologico (realismo cientifico)
        let logit_mildio = -2.35
            - 2.10 * is_apple
            + 0.88 * mills
            + 0.065 * (rh - 76.0)
            + 0.045 * (wet - 14.0)
            + 0.032 * (rain - 12.0)
            + 0.14 * (prior - 4.0)
            - 0.18 * ((temp - 20.5).abs())
            + next_gauss(0.65);

        let logit_sarna = -2.60
            + 2.45 * is_apple
            + 0.95 * mills
            + 0.058 * (rh - 78.0)
            + 0.055 * (wet - 15.0)
            + 0.025 * (rain - 10.0)
            + 0.12 * (prior - 3.5)
            - 0.22 * ((temp - 16.0).abs())
            + next_gauss(0.65);

        let logit_deficit = -2.25
            + 0.58 * aridity
            + 1.35 * (vpd - 1.15)
            - 0.28 * (soil - 21.5)
            - 0.09 * rain
            + 0.11 * (temp - 23.0)
            - 2.60 * (ndre - 0.42)
            + next_gauss(0.65);

        let mildio_occ = sigmoid(logit_mildio) >= 0.50;
        let sarna_occ = sigmoid(logit_sarna) >= 0.50;
        let deficit_occ = sigmoid(logit_deficit) >= 0.50;

        let year = 2022 + (idx / 30) as i32;
        let month = 1 + ((idx / 7) % 12) as u32;
        let day = 1 + ((idx * 3) % 27) as u32;
        let observed_at = format!("{year:04}-{month:02}-{day:02}T10:00:00Z");

        out.push(DiseaseObservationIn {
            parcel_id: pm.id.to_string(),
            observed_at,
            crop_type: pm.crop.to_string(),
            cultivar: pm.cultivar.to_string(),
            temperature_c: round2(temp),
            relative_humidity_pct: round2(rh),
            leaf_wetness_hours_72h: round2(wet),
            precipitation_mm_72h: round2(rain),
            soil_moisture_pct: round2(soil),
            vpd_kpa: Some(round4(vpd)),
            ndvi_mean: round4(ndvi),
            ndre_mean: round4(ndre),
            prior_disease_pct: round2(prior),
            mildio_occurred: mildio_occ,
            sarna_occurred: sarna_occ,
            deficit_hidrico_occurred: deficit_occ,
            source: "seed_epidemiologico".to_string(),
            notes: format!("Episodio histórico ({tag}) — {} {}", pm.crop, pm.cultivar),
        });
    }

    out
}

pub fn summarize_observations(observations: &[DiseaseObservationOut]) -> HashMap<String, serde_json::Value> {
    let n = observations.len();
    let m_pos = observations.iter().filter(|o| o.mildio_occurred).count();
    let s_pos = observations.iter().filter(|o| o.sarna_occurred).count();
    let d_pos = observations
        .iter()
        .filter(|o| o.deficit_hidrico_occurred)
        .count();
    let denom = n.max(1) as f64;
    let mut map = HashMap::new();
    map.insert(
        "mildio".into(),
        serde_json::json!({
            "positives": m_pos,
            "negatives": n.saturating_sub(m_pos),
            "prevalence_pct": round2((m_pos as f64 / denom) * 100.0)
        }),
    );
    map.insert(
        "sarna".into(),
        serde_json::json!({
            "positives": s_pos,
            "negatives": n.saturating_sub(s_pos),
            "prevalence_pct": round2((s_pos as f64 / denom) * 100.0)
        }),
    );
    map.insert(
        "deficit_hidrico".into(),
        serde_json::json!({
            "positives": d_pos,
            "negatives": n.saturating_sub(d_pos),
            "prevalence_pct": round2((d_pos as f64 / denom) * 100.0)
        }),
    );
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seed_as_out() -> Vec<DiseaseObservationOut> {
        default_seed_disease_observations()
            .into_iter()
            .enumerate()
            .map(|(i, o)| {
                let vpd = o.resolved_vpd();
                DiseaseObservationOut {
                    id: (i + 1) as i64,
                    parcel_id: o.parcel_id,
                    observed_at: o.observed_at,
                    crop_type: o.crop_type,
                    cultivar: o.cultivar,
                    temperature_c: o.temperature_c,
                    relative_humidity_pct: o.relative_humidity_pct,
                    leaf_wetness_hours_72h: o.leaf_wetness_hours_72h,
                    precipitation_mm_72h: o.precipitation_mm_72h,
                    soil_moisture_pct: o.soil_moisture_pct,
                    vpd_kpa: vpd,
                    ndvi_mean: o.ndvi_mean,
                    ndre_mean: o.ndre_mean,
                    prior_disease_pct: o.prior_disease_pct,
                    mildio_occurred: o.mildio_occurred,
                    sarna_occurred: o.sarna_occurred,
                    deficit_hidrico_occurred: o.deficit_hidrico_occurred,
                    source: o.source,
                    notes: o.notes,
                    created_at: "2026-01-01T00:00:00Z".into(),
                }
            })
            .collect()
    }

    #[test]
    fn test_disease_suite_5fold_cv_scientific_metrics() {
        let obs = seed_as_out();
        assert_eq!(obs.len(), 90);
        let suite = train_disease_suite(&obs, &DiseaseTrainingConfig::default())
            .expect("Treino L2 + Platt deve concluir");
        assert_eq!(suite.classifiers.len(), 3);
        for clf in &suite.classifiers {
            assert!(clf.weights.converged, "IRLS deve convergir para {}", clf.target_key);
            assert!(
                clf.cv_metrics.roc_auc >= 0.85,
                "ROC-AUC de {} muito baixo: {}",
                clf.target_key,
                clf.cv_metrics.roc_auc
            );
            assert!(
                clf.cv_metrics.f1_score >= 0.75,
                "F1 de {} muito baixo: {}",
                clf.target_key,
                clf.cv_metrics.f1_score
            );
            assert!(
                clf.cv_metrics.brier_score_calibrated <= 0.16,
                "Brier calibrado de {} alto: {}",
                clf.target_key,
                clf.cv_metrics.brier_score_calibrated
            );
            assert!(clf.cv_metrics.precision > 0.0 && clf.cv_metrics.recall > 0.0);
            assert!(clf.cv_metrics.roc_curve.len() >= 3);
        }
        assert!(suite.macro_roc_auc >= 0.88);
        assert!(suite.macro_f1 >= 0.80);
    }

    #[test]
    fn test_additive_logit_identity_and_physical_monotonicity() {
        let obs = seed_as_out();
        let suite = train_disease_suite(&obs, &DiseaseTrainingConfig::default()).unwrap();

        // Cenario 1: Videira muito umida e amena -> alto risco de mildio, baixo deficit hidrico
        let wet_grape = DiseaseFeatureInput {
            crop_type: "uva".into(),
            cultivar: "Syrah".into(),
            temperature_c: 19.5,
            relative_humidity_pct: 93.0,
            leaf_wetness_hours_72h: 36.0,
            precipitation_mm_72h: 42.0,
            soil_moisture_pct: 36.0,
            vpd_kpa: compute_vpd_kpa(19.5, 93.0),
            ndvi_mean: 0.72,
            ndre_mean: 0.45,
            prior_disease_pct: 12.0,
        };
        let pred_wet = suite.predict(&wet_grape, None).unwrap();

        // Cenario 2: Veranico quente e seco -> alto deficit hidrico, baixo mildio/sarna
        let dry_grape = DiseaseFeatureInput {
            crop_type: "uva".into(),
            cultivar: "Syrah".into(),
            temperature_c: 32.0,
            relative_humidity_pct: 38.0,
            leaf_wetness_hours_72h: 0.5,
            precipitation_mm_72h: 0.0,
            soil_moisture_pct: 11.5,
            vpd_kpa: compute_vpd_kpa(32.0, 38.0),
            ndvi_mean: 0.48,
            ndre_mean: 0.28,
            prior_disease_pct: 1.0,
        };
        let pred_dry = suite.predict(&dry_grape, None).unwrap();

        // Cenario 3: Macieira sob neblina fria de Mills -> alto risco de sarna
        let wet_apple = DiseaseFeatureInput {
            crop_type: "maca".into(),
            cultivar: "Gala".into(),
            temperature_c: 15.0,
            relative_humidity_pct: 94.0,
            leaf_wetness_hours_72h: 38.0,
            precipitation_mm_72h: 30.0,
            soil_moisture_pct: 35.0,
            vpd_kpa: compute_vpd_kpa(15.0, 94.0),
            ndvi_mean: 0.74,
            ndre_mean: 0.47,
            prior_disease_pct: 8.5,
        };
        let pred_apple = suite.predict(&wet_apple, None).unwrap();

        let p_mildio_wet = pred_wet.targets.iter().find(|t| t.target == "mildio").unwrap();
        let p_mildio_dry = pred_dry.targets.iter().find(|t| t.target == "mildio").unwrap();
        let p_deficit_wet = pred_wet.targets.iter().find(|t| t.target == "deficit_hidrico").unwrap();
        let p_deficit_dry = pred_dry.targets.iter().find(|t| t.target == "deficit_hidrico").unwrap();
        let p_sarna_apple = pred_apple.targets.iter().find(|t| t.target == "sarna").unwrap();
        let p_sarna_dry = pred_dry.targets.iter().find(|t| t.target == "sarna").unwrap();

        assert!(
            p_mildio_wet.probability_pct > 70.0 && p_mildio_wet.probability_pct > p_mildio_dry.probability_pct + 50.0,
            "Míldio deve responder fortemente a umidade/molhamento: wet={} vs dry={}",
            p_mildio_wet.probability_pct,
            p_mildio_dry.probability_pct
        );
        assert!(
            p_deficit_dry.probability_pct > 75.0 && p_deficit_dry.probability_pct > p_deficit_wet.probability_pct + 55.0,
            "Déficit hídrico deve responder a VPD/solo seco: dry={} vs wet={}",
            p_deficit_dry.probability_pct,
            p_deficit_wet.probability_pct
        );
        assert!(
            p_sarna_apple.probability_pct > 70.0 && p_sarna_apple.probability_pct > p_sarna_dry.probability_pct + 55.0,
            "Sarna deve responder a Mills + maçã: apple={} vs dry={}",
            p_sarna_apple.probability_pct,
            p_sarna_dry.probability_pct
        );

        // Identidade matematica da explicabilidade aditiva em log-odds e pontos percentuais
        for t in &pred_wet.targets {
            let sum_logit: f64 = t.contributions.iter().map(|c| c.logit_contribution).sum();
            let reconstructed_logit = t.baseline_logit + sum_logit;
            assert!(
                (reconstructed_logit - t.calibrated_logit).abs() < 0.02,
                "Decomposicao aditiva log-odds deve fechar para {}: {} vs {}",
                t.target,
                reconstructed_logit,
                t.calibrated_logit
            );
            let sum_pp: f64 = t.contributions.iter().map(|c| c.probability_impact_pct).sum();
            let expected_delta = t.probability_pct - t.baseline_probability_pct;
            assert!(
                (sum_pp - expected_delta).abs() < 0.25,
                "Soma de impactos pp deve fechar para {}: sum={} vs delta={}",
                t.target,
                sum_pp,
                expected_delta
            );
        }
    }

    #[test]
    fn test_roc_auc_exact_with_ties_and_perfect_separation() {
        let perfect_probs = vec![0.95, 0.88, 0.72, 0.30, 0.15, 0.05];
        let perfect_labels = vec![1.0, 1.0, 1.0, 0.0, 0.0, 0.0];
        let (auc_perf, _) = compute_roc_auc_and_curve(&perfect_probs, &perfect_labels);
        assert!((auc_perf - 1.0).abs() < 1e-9);

        let tied_probs = vec![0.5, 0.5, 0.5, 0.5];
        let tied_labels = vec![1.0, 0.0, 1.0, 0.0];
        let (auc_tie, _) = compute_roc_auc_and_curve(&tied_probs, &tied_labels);
        assert!((auc_tie - 0.5).abs() < 1e-9);
    }

    #[test]
    fn test_validation_rejects_out_of_range_inputs() {
        let bad_cfg = DiseaseTrainingConfig {
            l2_lambda: 0.0,
            ..Default::default()
        };
        assert!(bad_cfg.validate().is_err());

        let bad_feat = DiseaseFeatureInput {
            crop_type: "soja".into(),
            cultivar: "X".into(),
            temperature_c: 20.0,
            relative_humidity_pct: 80.0,
            leaf_wetness_hours_72h: 10.0,
            precipitation_mm_72h: 10.0,
            soil_moisture_pct: 25.0,
            vpd_kpa: 0.8,
            ndvi_mean: 0.7,
            ndre_mean: 0.4,
            prior_disease_pct: 2.0,
        };
        assert!(bad_feat.to_feature_vec().is_err());

        assert!(validate_feature_ranges(20.0, 120.0, 10.0, 5.0, 25.0, None, 0.7, 0.4, 2.0).is_err());
        assert!(validate_feature_ranges(20.0, 80.0, 90.0, 5.0, 25.0, None, 0.7, 0.4, 2.0).is_err());
    }
}
