use std::collections::{HashMap, HashSet};
use std::time::Instant;

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::models::Parcel;

pub const FEATURE_COUNT: usize = 11;

pub const FEATURE_KEYS: [&str; FEATURE_COUNT] = [
    "is_apple",
    "ndvi_mean",
    "ndre_mean",
    "chill_ratio",
    "gdd_accumulated",
    "rainfall_mm",
    "rainfall_dev_sq",
    "disease_severity_pct",
    "clusters_per_plant",
    "soil_moisture_pct",
    "altitude_m",
];

pub const FEATURE_LABELS_PT: [&str; FEATURE_COUNT] = [
    "Cultura (Maçã vs Uva)",
    "Vigor Vegetativo (NDVI)",
    "Índice de Clorofila (NDRE)",
    "Atendimento de Frio (HF / Exigido)",
    "Anomalia de Soma Térmica (GDD vs média da cultura)",
    "Precipitação na Safra (mm)",
    "Desvio Hídrico Quadrático",
    "Severidade de Doença Foliar (%)",
    "Carga de Cachos/Frutos por Planta",
    "Umidade Média do Solo (%)",
    "Altitude do Talhão (m)",
];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HarvestRecordIn {
    pub parcel_id: String,
    pub season_year: i32,
    pub crop_type: String, // "uva" | "maca"
    pub cultivar: String,
    pub ndvi_mean: f64,
    pub ndre_mean: f64,
    pub chilling_hours: f64,
    pub gdd_accumulated: f64,
    pub rainfall_mm: f64,
    pub disease_severity_pct: f64,
    pub clusters_per_plant: f64,
    pub soil_moisture_pct: f64,
    pub altitude_m: i32,
    pub actual_yield_t_ha: f64,
    #[serde(default = "default_harvest_source")]
    pub source: String,
    #[serde(default)]
    pub notes: String,
}

fn default_harvest_source() -> String {
    "manual".to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HarvestRecordOut {
    pub id: i64,
    pub parcel_id: String,
    pub season_year: i32,
    pub crop_type: String,
    pub cultivar: String,
    pub ndvi_mean: f64,
    pub ndre_mean: f64,
    pub chilling_hours: f64,
    pub gdd_accumulated: f64,
    pub rainfall_mm: f64,
    pub disease_severity_pct: f64,
    pub clusters_per_plant: f64,
    pub soil_moisture_pct: f64,
    pub altitude_m: i32,
    pub actual_yield_t_ha: f64,
    pub source: String,
    pub notes: String,
    pub created_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct YieldTrainingConfig {
    #[serde(default = "default_ridge_lambda")]
    pub ridge_lambda: f64,
    #[serde(default = "default_n_estimators")]
    pub n_estimators: usize,
    #[serde(default = "default_learning_rate")]
    pub learning_rate: f64,
    #[serde(default = "default_l2_leaf_reg")]
    pub l2_leaf_reg: f64,
    #[serde(default = "default_cv_folds")]
    pub cv_folds: usize,
}

fn default_ridge_lambda() -> f64 {
    1.25
}
fn default_n_estimators() -> usize {
    48
}
fn default_learning_rate() -> f64 {
    0.10
}
fn default_l2_leaf_reg() -> f64 {
    1.5
}
fn default_cv_folds() -> usize {
    5
}

impl Default for YieldTrainingConfig {
    fn default() -> Self {
        Self {
            ridge_lambda: default_ridge_lambda(),
            n_estimators: default_n_estimators(),
            learning_rate: default_learning_rate(),
            l2_leaf_reg: default_l2_leaf_reg(),
            cv_folds: default_cv_folds(),
        }
    }
}

impl YieldTrainingConfig {
    pub fn validate(&self) -> Result<(), String> {
        if !self.ridge_lambda.is_finite() || self.ridge_lambda <= 0.0 || self.ridge_lambda > 1000.0
        {
            return Err("Parametro ridge_lambda deve estar entre 0.001 e 1000.0.".to_string());
        }
        if self.n_estimators == 0 || self.n_estimators > 300 {
            return Err("Parametro n_estimators deve estar entre 1 e 300.".to_string());
        }
        if !self.learning_rate.is_finite()
            || self.learning_rate <= 0.001
            || self.learning_rate > 1.0
        {
            return Err("Parametro learning_rate deve estar entre 0.001 e 1.0.".to_string());
        }
        if !self.l2_leaf_reg.is_finite() || self.l2_leaf_reg < 0.0 || self.l2_leaf_reg > 100.0 {
            return Err("Parametro l2_leaf_reg deve estar entre 0.0 e 100.0.".to_string());
        }
        if self.cv_folds < 2 || self.cv_folds > 10 {
            return Err("Parametro cv_folds deve estar entre 2 e 10.".to_string());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StandardScaler {
    pub means: [f64; FEATURE_COUNT],
    pub stds: [f64; FEATURE_COUNT],
}

impl StandardScaler {
    pub fn fit(x: &[[f64; FEATURE_COUNT]]) -> Self {
        let n = x.len().max(1) as f64;
        let mut means = [0.0; FEATURE_COUNT];
        for row in x {
            for (j, &v) in row.iter().enumerate() {
                means[j] += v;
            }
        }
        for m in &mut means {
            *m /= n;
        }
        let mut stds = [0.0; FEATURE_COUNT];
        for row in x {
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

    pub fn transform_one(&self, raw: &[f64; FEATURE_COUNT]) -> [f64; FEATURE_COUNT] {
        let mut out = [0.0; FEATURE_COUNT];
        for j in 0..FEATURE_COUNT {
            out[j] = (raw[j] - self.means[j]) / self.stds[j];
        }
        out
    }

    pub fn transform_all(&self, rows: &[[f64; FEATURE_COUNT]]) -> Vec<[f64; FEATURE_COUNT]> {
        rows.iter().map(|r| self.transform_one(r)).collect()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RidgeWeights {
    pub intercept: f64,
    pub weights: [f64; FEATURE_COUNT],
    pub xtx_inv: [[f64; FEATURE_COUNT]; FEATURE_COUNT],
    pub lambda: f64,
}

impl RidgeWeights {
    pub fn predict_std(&self, z: &[f64; FEATURE_COUNT]) -> f64 {
        let mut s = self.intercept;
        for (&w, &zv) in self.weights.iter().zip(z.iter()) {
            s += w * zv;
        }
        s
    }

    pub fn leverage_std(&self, z: &[f64; FEATURE_COUNT]) -> f64 {
        // h(z) = z^T (Z^T Z + lambda I)^-1 z
        let mut acc = 0.0;
        for (i, row) in self.xtx_inv.iter().enumerate() {
            let row_dot: f64 = row.iter().zip(z.iter()).map(|(&a, &b)| a * b).sum();
            acc += z[i] * row_dot;
        }
        acc.max(0.0)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DecisionStump {
    pub feature_idx: usize,
    pub threshold: f64,
    pub left_value: f64,
    pub right_value: f64,
    pub sse_gain: f64,
}

impl DecisionStump {
    pub fn predict_std(&self, z: &[f64; FEATURE_COUNT]) -> f64 {
        if z[self.feature_idx] <= self.threshold {
            self.left_value
        } else {
            self.right_value
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GbdsModel {
    pub base_value: f64,
    pub learning_rate: f64,
    pub stumps: Vec<DecisionStump>,
    pub feature_gains: [f64; FEATURE_COUNT],
}

impl GbdsModel {
    pub fn predict_std(&self, z: &[f64; FEATURE_COUNT]) -> f64 {
        let mut pred = self.base_value;
        for stump in &self.stumps {
            pred += self.learning_rate * stump.predict_std(z);
        }
        pred
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct YieldCvMetrics {
    pub r2: f64,
    pub mae_t_ha: f64,
    pub rmse_t_ha: f64,
    pub mape_pct: f64,
    pub sample_count: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FoldCvMetrics {
    pub fold: usize,
    pub test_samples: usize,
    pub r2: f64,
    pub mae_t_ha: f64,
    pub rmse_t_ha: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModelComparisonRow {
    pub model_name: String,
    pub label: String,
    pub r2: f64,
    pub mae_t_ha: f64,
    pub rmse_t_ha: f64,
    pub mape_pct: f64,
    pub is_selected: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FeatureImportanceItem {
    pub rank: usize,
    pub feature_key: String,
    pub agronomic_label: String,
    pub combined_importance_pct: f64,
    pub ridge_share_pct: f64,
    pub gbds_gain_pct: f64,
    pub ridge_weight_std: f64,
    pub direction: String, // "positivo" | "negativo" | "nao_linear"
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FeatureContribution {
    pub feature_key: String,
    pub agronomic_label: String,
    pub raw_value: f64,
    pub ridge_contribution_t_ha: f64,
    pub gbds_contribution_t_ha: f64,
    pub total_contribution_t_ha: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TrainedYieldModel {
    pub model_id: String,
    pub algorithm: String,
    pub trained_at: String,
    pub train_elapsed_ms: f64,
    pub sample_count: usize,
    pub seasons_covered: Vec<i32>,
    pub crops_covered: Vec<String>,
    pub config: YieldTrainingConfig,
    pub scaler: StandardScaler,
    pub ridge: RidgeWeights,
    pub residual_gbds: GbdsModel,
    pub cv_metrics: YieldCvMetrics,
    pub cv_by_crop: HashMap<String, YieldCvMetrics>,
    pub fold_metrics: Vec<FoldCvMetrics>,
    pub model_comparison: Vec<ModelComparisonRow>,
    pub feature_importance: Vec<FeatureImportanceItem>,
    pub conformal_q90_global_t_ha: f64,
    pub conformal_q90_by_crop: HashMap<String, f64>,
    pub ci90_coverage_oof_pct: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct YieldTrainReport {
    pub model_id: String,
    pub algorithm: String,
    pub trained_at: String,
    pub train_elapsed_ms: f64,
    pub sample_count: usize,
    pub seasons_covered: Vec<i32>,
    pub crops_covered: Vec<String>,
    pub config: YieldTrainingConfig,
    pub stumps_fitted: usize,
    pub cv_metrics: YieldCvMetrics,
    pub cv_by_crop: HashMap<String, YieldCvMetrics>,
    pub fold_metrics: Vec<FoldCvMetrics>,
    pub model_comparison: Vec<ModelComparisonRow>,
    pub feature_importance: Vec<FeatureImportanceItem>,
    pub conformal_q90_global_t_ha: f64,
    pub conformal_q90_by_crop: HashMap<String, f64>,
    pub ci90_coverage_oof_pct: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct YieldFeatureInput {
    pub crop_type: String,
    pub cultivar: String,
    pub ndvi_mean: f64,
    pub ndre_mean: f64,
    pub chilling_hours: f64,
    pub chilling_hours_req: f64,
    pub gdd_accumulated: f64,
    pub rainfall_mm: f64,
    pub disease_severity_pct: f64,
    pub clusters_per_plant: f64,
    pub soil_moisture_pct: f64,
    pub altitude_m: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct YieldPredictionOut {
    pub parcel_id: Option<String>,
    pub parcel_code: Option<String>,
    pub parcel_name: Option<String>,
    pub crop_type: String,
    pub cultivar: String,
    pub area_ha: Option<f64>,
    pub predicted_yield_t_ha: f64,
    pub ridge_component_t_ha: f64,
    pub gbds_residual_t_ha: f64,
    pub ci90_low_t_ha: f64,
    pub ci90_high_t_ha: f64,
    pub ci90_half_width_t_ha: f64,
    pub leverage: f64,
    pub predicted_total_tons: Option<f64>,
    pub ci90_total_tons_low: Option<f64>,
    pub ci90_total_tons_high: Option<f64>,
    pub baseline_yield_t_ha: Option<f64>,
    pub delta_vs_baseline_pct: Option<f64>,
    pub confidence_level: String, // "alta" | "moderada" | "extrapolacao"
    pub model_id: String,
    pub model_cv_r2: f64,
    pub base_value_t_ha: f64,
    pub inputs_used: YieldFeatureInput,
    pub feature_contributions: Vec<FeatureContribution>,
    pub top_positive_drivers: Vec<String>,
    pub top_negative_drivers: Vec<String>,
    pub agronomic_summary: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct YieldPredictRequest {
    pub parcel_id: Option<String>,
    pub crop_type: Option<String>,
    pub cultivar: Option<String>,
    pub ndvi_mean: Option<f64>,
    pub ndre_mean: Option<f64>,
    pub chilling_hours: Option<f64>,
    pub chilling_hours_req: Option<f64>,
    pub gdd_accumulated: Option<f64>,
    pub rainfall_mm: Option<f64>,
    pub disease_severity_pct: Option<f64>,
    pub clusters_per_plant: Option<f64>,
    pub soil_moisture_pct: Option<f64>,
    pub altitude_m: Option<i32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CsvRowRejection {
    pub line_number: usize,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CsvParseOutcome {
    pub delimiter: char,
    pub total_data_lines: usize,
    pub valid_records: Vec<HarvestRecordIn>,
    pub rejected_rows: Vec<CsvRowRejection>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CsvImportReport {
    pub imported_count: usize,
    pub rejected_count: usize,
    pub replace_existing: bool,
    pub delimiter_detected: String,
    pub total_history_records: usize,
    pub rejected_rows: Vec<CsvRowRejection>,
    pub retrained_model: YieldTrainReport,
}

pub fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

pub fn round4(v: f64) -> f64 {
    (v * 10000.0).round() / 10000.0
}

pub fn normalize_crop_type(raw: &str) -> Result<String, String> {
    let norm = raw
        .trim()
        .to_lowercase()
        .replace('ç', "c")
        .replace(['ã', 'á'], "a");
    match norm.as_str() {
        "uva" | "videira" | "vinifera" | "grape" | "vine" => Ok("uva".to_string()),
        "maca" | "macieira" | "apple" => Ok("maca".to_string()),
        other => Err(format!(
            "Cultura invalida '{other}'. Use 'uva' ou 'maca'."
        )),
    }
}

pub fn default_chill_req_for(crop_type: &str, cultivar: &str) -> f64 {
    let cv = cultivar.trim().to_lowercase();
    if cv.contains("fuji") {
        800.0
    } else if cv.contains("gala") {
        600.0
    } else if cv.contains("cabernet") {
        450.0
    } else if cv.contains("chardonnay") || cv.contains("pinot") {
        400.0
    } else if cv.contains("syrah") || cv.contains("merlot") {
        380.0
    } else if crop_type == "maca" {
        700.0
    } else {
        420.0
    }
}

/// GDD medio de referencia por cultura (base 10 C, estacao de crescimento em altitude).
/// O modelo usa a ANOMALIA de GDD em relacao a cultura: macieiras acumulam menos GDD e produzem
/// ~4x mais t/ha que videiras, entao o GDD absoluto funcionaria como proxy da cultura (confusao
/// estatistica) e distorceria simulacoes de temperatura. A anomalia isola o efeito termico real.
pub fn crop_gdd_reference(crop_type: &str) -> f64 {
    if crop_type == "maca" {
        1370.0
    } else {
        1560.0
    }
}

pub fn extract_features(input: &YieldFeatureInput) -> [f64; FEATURE_COUNT] {
    let is_apple = if input.crop_type == "maca" { 1.0 } else { 0.0 };
    let chill_req = input.chilling_hours_req.max(150.0);
    let chill_ratio = (input.chilling_hours / chill_req).clamp(0.20, 1.65);
    let rain_dev = (input.rainfall_mm - 680.0) / 300.0;
    let rainfall_dev_sq = rain_dev * rain_dev;

    [
        is_apple,
        input.ndvi_mean,
        input.ndre_mean,
        chill_ratio,
        input.gdd_accumulated - crop_gdd_reference(&input.crop_type),
        input.rainfall_mm,
        rainfall_dev_sq,
        input.disease_severity_pct,
        input.clusters_per_plant,
        input.soil_moisture_pct,
        input.altitude_m as f64,
    ]
}

fn record_to_feature_input(
    rec: &HarvestRecordOut,
    parcel_chill_map: &HashMap<String, f64>,
) -> YieldFeatureInput {
    let req = parcel_chill_map
        .get(&rec.parcel_id)
        .copied()
        .unwrap_or_else(|| default_chill_req_for(&rec.crop_type, &rec.cultivar));
    YieldFeatureInput {
        crop_type: rec.crop_type.clone(),
        cultivar: rec.cultivar.clone(),
        ndvi_mean: rec.ndvi_mean,
        ndre_mean: rec.ndre_mean,
        chilling_hours: rec.chilling_hours,
        chilling_hours_req: req,
        gdd_accumulated: rec.gdd_accumulated,
        rainfall_mm: rec.rainfall_mm,
        disease_severity_pct: rec.disease_severity_pct,
        clusters_per_plant: rec.clusters_per_plant,
        soil_moisture_pct: rec.soil_moisture_pct,
        altitude_m: rec.altitude_m,
    }
}

/// Resolve sistema linear A x = b e calcula A^-1 via eliminacao de Gauss-Jordan com pivoteamento parcial.
pub fn invert_and_solve_square(
    a_in: &[[f64; FEATURE_COUNT]; FEATURE_COUNT],
    b_in: &[f64; FEATURE_COUNT],
) -> Result<([f64; FEATURE_COUNT], [[f64; FEATURE_COUNT]; FEATURE_COUNT]), String> {
    let n = FEATURE_COUNT;
    let mut aug = [[0.0_f64; FEATURE_COUNT * 2 + 1]; FEATURE_COUNT];
    for i in 0..n {
        for j in 0..n {
            aug[i][j] = a_in[i][j];
            aug[i][n + j] = if i == j { 1.0 } else { 0.0 };
        }
        aug[i][2 * n] = b_in[i];
    }

    for col in 0..n {
        let mut pivot_row = col;
        let mut pivot_abs = aug[col][col].abs();
        for (r, row) in aug.iter().enumerate().skip(col + 1) {
            let cand = row[col].abs();
            if cand > pivot_abs {
                pivot_abs = cand;
                pivot_row = r;
            }
        }
        if !pivot_abs.is_finite() || pivot_abs < 1e-12 {
            return Err("Matriz regularizada singular na regressao Ridge.".to_string());
        }
        if pivot_row != col {
            aug.swap(col, pivot_row);
        }

        let pivot = aug[col][col];
        for val in aug[col].iter_mut().skip(col) {
            *val /= pivot;
        }

        for r in 0..n {
            if r == col {
                continue;
            }
            let factor = aug[r][col];
            if factor.abs() < 1e-15 {
                continue;
            }
            let pivot_snapshot = aug[col];
            for (c, cell) in aug[r].iter_mut().enumerate().skip(col) {
                *cell -= factor * pivot_snapshot[c];
            }
        }
    }

    let mut x = [0.0; FEATURE_COUNT];
    let mut inv = [[0.0; FEATURE_COUNT]; FEATURE_COUNT];
    for i in 0..n {
        x[i] = aug[i][2 * n];
        for j in 0..n {
            inv[i][j] = aug[i][n + j];
        }
    }
    Ok((x, inv))
}

pub fn fit_ridge_std(
    z_rows: &[[f64; FEATURE_COUNT]],
    y: &[f64],
    lambda: f64,
) -> Result<RidgeWeights, String> {
    if z_rows.is_empty() || z_rows.len() != y.len() {
        return Err("Conjunto de treino Ridge vazio ou desalinhado.".to_string());
    }
    let n = y.len() as f64;
    let y_mean = y.iter().sum::<f64>() / n;

    let mut xtx = [[0.0_f64; FEATURE_COUNT]; FEATURE_COUNT];
    let mut xty = [0.0_f64; FEATURE_COUNT];

    for (z, &yi) in z_rows.iter().zip(y.iter()) {
        let yc = yi - y_mean;
        for i in 0..FEATURE_COUNT {
            xty[i] += z[i] * yc;
            for j in i..FEATURE_COUNT {
                xtx[i][j] += z[i] * z[j];
            }
        }
    }
    #[allow(clippy::needless_range_loop)]
    for i in 0..FEATURE_COUNT {
        for j in 0..i {
            xtx[i][j] = xtx[j][i];
        }
        xtx[i][i] += lambda;
    }

    let (weights, xtx_inv) = invert_and_solve_square(&xtx, &xty)?;
    Ok(RidgeWeights {
        intercept: y_mean,
        weights,
        xtx_inv,
        lambda,
    })
}

fn fit_single_stump(
    z_rows: &[[f64; FEATURE_COUNT]],
    residuals: &[f64],
    l2_leaf_reg: f64,
    min_leaf: usize,
) -> Option<DecisionStump> {
    let n = z_rows.len();
    if n < min_leaf * 2 {
        return None;
    }
    let total_sum: f64 = residuals.iter().sum();
    let total_sq: f64 = residuals.iter().map(|r| r * r).sum();
    let base_sse = total_sq - (total_sum * total_sum) / (n as f64);

    let mut best: Option<DecisionStump> = None;
    let mut best_gain = 1e-9_f64;

    let mut order: Vec<usize> = (0..n).collect();

    #[allow(clippy::needless_range_loop)]
    for feat in 0..FEATURE_COUNT {
        order.sort_by(|&a, &b| {
            z_rows[a][feat]
                .partial_cmp(&z_rows[b][feat])
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        let mut left_sum = 0.0_f64;
        let mut left_sq = 0.0_f64;

        for split in 0..(n - 1) {
            let idx = order[split];
            let r = residuals[idx];
            left_sum += r;
            left_sq += r * r;

            let left_n = split + 1;
            let right_n = n - left_n;
            if left_n < min_leaf || right_n < min_leaf {
                continue;
            }

            let v_curr = z_rows[idx][feat];
            let v_next = z_rows[order[split + 1]][feat];
            if (v_next - v_curr).abs() < 1e-9 {
                continue;
            }

            let right_sum = total_sum - left_sum;
            let right_sq = (total_sq - left_sq).max(0.0);

            let left_val = left_sum / (left_n as f64 + l2_leaf_reg);
            let right_val = right_sum / (right_n as f64 + l2_leaf_reg);

            // SSE resultante usando os valores regularizados das folhas
            let left_sse = left_sq - 2.0 * left_val * left_sum + (left_n as f64) * left_val * left_val;
            let right_sse =
                right_sq - 2.0 * right_val * right_sum + (right_n as f64) * right_val * right_val;
            let gain = base_sse - (left_sse + right_sse);

            if gain > best_gain {
                best_gain = gain;
                best = Some(DecisionStump {
                    feature_idx: feat,
                    threshold: 0.5 * (v_curr + v_next),
                    left_value: left_val,
                    right_value: right_val,
                    sse_gain: gain,
                });
            }
        }
    }

    best
}

pub fn fit_gbds_std(
    z_rows: &[[f64; FEATURE_COUNT]],
    targets: &[f64],
    base_value: f64,
    n_estimators: usize,
    learning_rate: f64,
    l2_leaf_reg: f64,
) -> GbdsModel {
    let n = z_rows.len();
    let min_leaf = if n >= 12 { 2 } else { 1 };
    let mut preds = vec![base_value; n];
    let mut residuals = vec![0.0; n];
    let mut stumps = Vec::with_capacity(n_estimators);
    let mut feature_gains = [0.0_f64; FEATURE_COUNT];

    for _ in 0..n_estimators {
        for i in 0..n {
            residuals[i] = targets[i] - preds[i];
        }
        let Some(stump) = fit_single_stump(z_rows, &residuals, l2_leaf_reg, min_leaf) else {
            break;
        };
        for i in 0..n {
            preds[i] += learning_rate * stump.predict_std(&z_rows[i]);
        }
        feature_gains[stump.feature_idx] += stump.sse_gain;
        stumps.push(stump);
    }

    GbdsModel {
        base_value,
        learning_rate,
        stumps,
        feature_gains,
    }
}

pub fn compute_regression_metrics(y_true: &[f64], y_pred: &[f64]) -> YieldCvMetrics {
    let n = y_true.len().min(y_pred.len());
    if n == 0 {
        return YieldCvMetrics {
            r2: 0.0,
            mae_t_ha: 0.0,
            rmse_t_ha: 0.0,
            mape_pct: 0.0,
            sample_count: 0,
        };
    }
    let mean_y = y_true.iter().take(n).sum::<f64>() / (n as f64);
    let mut ss_res = 0.0;
    let mut ss_tot = 0.0;
    let mut abs_err = 0.0;
    let mut ape_sum = 0.0;

    for i in 0..n {
        let e = y_true[i] - y_pred[i];
        ss_res += e * e;
        let d = y_true[i] - mean_y;
        ss_tot += d * d;
        abs_err += e.abs();
        if y_true[i].abs() > 1e-6 {
            ape_sum += (e.abs() / y_true[i].abs()) * 100.0;
        }
    }

    let r2 = if ss_tot < 1e-9 {
        if ss_res < 1e-9 { 1.0 } else { 0.0 }
    } else {
        1.0 - (ss_res / ss_tot)
    };
    let mae = abs_err / (n as f64);
    let rmse = (ss_res / (n as f64)).sqrt();
    let mape = ape_sum / (n as f64);

    YieldCvMetrics {
        r2: round4(r2),
        mae_t_ha: round2(mae),
        rmse_t_ha: round2(rmse),
        mape_pct: round2(mape),
        sample_count: n,
    }
}

fn conformal_quantile_90(abs_residuals: &[f64]) -> f64 {
    if abs_residuals.is_empty() {
        return 1.5;
    }
    let mut sorted = abs_residuals.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = sorted.len();
    // Quantil conformal finito: ceil(0.90 * (n + 1)) / n
    let rank = ((0.90 * (n as f64 + 1.0)).ceil() as usize).clamp(1, n);
    sorted[rank - 1]
}

fn assign_stratified_folds(records: &[HarvestRecordOut], k: usize) -> Vec<usize> {
    let n = records.len();
    let mut indices: Vec<usize> = (0..n).collect();
    // Ordenacao deterministica por (cultura, produtividade, ano, id) para balanceamento estratificado entre folds
    indices.sort_by(|&a, &b| {
        records[a]
            .crop_type
            .cmp(&records[b].crop_type)
            .then_with(|| {
                records[a]
                    .actual_yield_t_ha
                    .partial_cmp(&records[b].actual_yield_t_ha)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| records[a].season_year.cmp(&records[b].season_year))
            .then_with(|| records[a].id.cmp(&records[b].id))
    });
    let mut folds = vec![0usize; n];
    for (pos, idx) in indices.into_iter().enumerate() {
        folds[idx] = pos % k;
    }
    folds
}

pub fn train_yield_model(
    records: &[HarvestRecordOut],
    parcels: &[Parcel],
    cfg: &YieldTrainingConfig,
) -> Result<TrainedYieldModel, String> {
    cfg.validate()?;
    if records.len() < 5 {
        return Err(format!(
            "Historico insuficiente para validacao cruzada ({} registro(s)); sao necessarios pelo menos 5 registros de safra.",
            records.len()
        ));
    }

    let t0 = Instant::now();
    let parcel_chill_map: HashMap<String, f64> = parcels
        .iter()
        .map(|p| (p.id.clone(), p.chilling_hours_req as f64))
        .collect();

    let n = records.len();
    let k = cfg.cv_folds.min(n);

    let raw_features: Vec<[f64; FEATURE_COUNT]> = records
        .iter()
        .map(|r| extract_features(&record_to_feature_input(r, &parcel_chill_map)))
        .collect();
    let y_all: Vec<f64> = records.iter().map(|r| r.actual_yield_t_ha).collect();

    let folds = assign_stratified_folds(records, k);

    let mut oof_ridge = vec![0.0_f64; n];
    let mut oof_gbds = vec![0.0_f64; n];
    let mut oof_ens = vec![0.0_f64; n];
    let mut oof_leverage = vec![0.0_f64; n];
    let mut fold_metrics = Vec::with_capacity(k);

    for fold in 0..k {
        let mut train_x = Vec::with_capacity(n);
        let mut train_y = Vec::with_capacity(n);
        let mut test_idx = Vec::new();

        for i in 0..n {
            if folds[i] == fold {
                test_idx.push(i);
            } else {
                train_x.push(raw_features[i]);
                train_y.push(y_all[i]);
            }
        }
        if test_idx.is_empty() || train_x.len() < 3 {
            continue;
        }

        // Fit estritamente no conjunto de treino do fold (zero data leakage)
        let scaler_f = StandardScaler::fit(&train_x);
        let train_z = scaler_f.transform_all(&train_x);
        let ridge_f = fit_ridge_std(&train_z, &train_y, cfg.ridge_lambda)?;

        let train_y_mean = train_y.iter().sum::<f64>() / (train_y.len() as f64);
        let gbds_standalone_f = fit_gbds_std(
            &train_z,
            &train_y,
            train_y_mean,
            cfg.n_estimators,
            cfg.learning_rate,
            cfg.l2_leaf_reg,
        );

        let ridge_train_res: Vec<f64> = train_z
            .iter()
            .zip(train_y.iter())
            .map(|(z, &yi)| yi - ridge_f.predict_std(z))
            .collect();
        let residual_gbds_f = fit_gbds_std(
            &train_z,
            &ridge_train_res,
            0.0,
            cfg.n_estimators,
            cfg.learning_rate,
            cfg.l2_leaf_reg,
        );

        let mut fold_true = Vec::with_capacity(test_idx.len());
        let mut fold_pred = Vec::with_capacity(test_idx.len());

        for &ti in &test_idx {
            let zt = scaler_f.transform_one(&raw_features[ti]);
            let pr = ridge_f.predict_std(&zt).max(0.5);
            let pg = gbds_standalone_f.predict_std(&zt).max(0.5);
            let pe = (ridge_f.predict_std(&zt) + residual_gbds_f.predict_std(&zt)).max(0.5);
            oof_ridge[ti] = pr;
            oof_gbds[ti] = pg;
            oof_ens[ti] = pe;
            oof_leverage[ti] = ridge_f.leverage_std(&zt);

            fold_true.push(y_all[ti]);
            fold_pred.push(pe);
        }

        let fm = compute_regression_metrics(&fold_true, &fold_pred);
        fold_metrics.push(FoldCvMetrics {
            fold: fold + 1,
            test_samples: test_idx.len(),
            r2: fm.r2,
            mae_t_ha: fm.mae_t_ha,
            rmse_t_ha: fm.rmse_t_ha,
        });
    }

    let cv_ridge = compute_regression_metrics(&y_all, &oof_ridge);
    let cv_gbds = compute_regression_metrics(&y_all, &oof_gbds);
    let cv_ens = compute_regression_metrics(&y_all, &oof_ens);

    // Metricas OOF estratificadas por cultura (uva e maca)
    let mut cv_by_crop: HashMap<String, YieldCvMetrics> = HashMap::new();
    let mut abs_res_global: Vec<f64> = Vec::with_capacity(n);
    let mut abs_res_by_crop: HashMap<String, Vec<f64>> = HashMap::new();
    let mut crop_pairs: HashMap<String, (Vec<f64>, Vec<f64>)> = HashMap::new();

    for i in 0..n {
        let err = (y_all[i] - oof_ens[i]).abs();
        abs_res_global.push(err);
        abs_res_by_crop
            .entry(records[i].crop_type.clone())
            .or_default()
            .push(err);
        let entry = crop_pairs
            .entry(records[i].crop_type.clone())
            .or_insert_with(|| (Vec::new(), Vec::new()));
        entry.0.push(y_all[i]);
        entry.1.push(oof_ens[i]);
    }
    for (crop, (yt, yp)) in &crop_pairs {
        cv_by_crop.insert(crop.clone(), compute_regression_metrics(yt, yp));
    }

    let conformal_q90_global = conformal_quantile_90(&abs_res_global);
    let mut conformal_q90_by_crop: HashMap<String, f64> = HashMap::new();
    for (crop, errs) in &abs_res_by_crop {
        let q = if errs.len() >= 6 {
            conformal_quantile_90(errs)
        } else {
            conformal_q90_global
        };
        conformal_q90_by_crop.insert(crop.clone(), round2(q));
    }

    // Cobertura empirica do IC 90% nas previsoes out-of-fold
    let mut covered = 0usize;
    for i in 0..n {
        let crop_q = conformal_q90_by_crop
            .get(&records[i].crop_type)
            .copied()
            .unwrap_or(conformal_q90_global);
        let crop_rmse = cv_by_crop
            .get(&records[i].crop_type)
            .map(|m| m.rmse_t_ha)
            .unwrap_or(cv_ens.rmse_t_ha);
        let base_hw = crop_q.max(1.64485 * crop_rmse * 0.85);
        let hw = base_hw * (1.0 + oof_leverage[i].clamp(0.0, 1.5)).sqrt();
        if (y_all[i] - oof_ens[i]).abs() <= hw + 1e-9 {
            covered += 1;
        }
    }
    let ci90_coverage_oof_pct = round2((covered as f64 / n as f64) * 100.0);

    // Treino final em 100% dos dados para producao
    let scaler = StandardScaler::fit(&raw_features);
    let full_z = scaler.transform_all(&raw_features);
    let ridge = fit_ridge_std(&full_z, &y_all, cfg.ridge_lambda)?;
    let full_ridge_res: Vec<f64> = full_z
        .iter()
        .zip(y_all.iter())
        .map(|(z, &yi)| yi - ridge.predict_std(z))
        .collect();
    let residual_gbds = fit_gbds_std(
        &full_z,
        &full_ridge_res,
        0.0,
        cfg.n_estimators,
        cfg.learning_rate,
        cfg.l2_leaf_reg,
    );

    // Importancia de variaveis (60% Ridge padronizado + 40% ganho SSE do GBDS, somando 100%)
    let ridge_abs_sum: f64 = ridge.weights.iter().map(|w| w.abs()).sum::<f64>().max(1e-9);
    let gbds_gain_sum: f64 = residual_gbds.feature_gains.iter().sum::<f64>();
    let use_gbds_blend = gbds_gain_sum > 1e-9;

    let mut raw_combined = [0.0_f64; FEATURE_COUNT];
    let mut ridge_shares = [0.0_f64; FEATURE_COUNT];
    let mut gbds_shares = [0.0_f64; FEATURE_COUNT];
    for j in 0..FEATURE_COUNT {
        let rs = (ridge.weights[j].abs() / ridge_abs_sum) * 100.0;
        let gs = if use_gbds_blend {
            (residual_gbds.feature_gains[j] / gbds_gain_sum) * 100.0
        } else {
            0.0
        };
        ridge_shares[j] = rs;
        gbds_shares[j] = gs;
        raw_combined[j] = if use_gbds_blend {
            0.60 * rs + 0.40 * gs
        } else {
            rs
        };
    }
    let comb_sum: f64 = raw_combined.iter().sum::<f64>().max(1e-9);

    let mut feature_importance: Vec<FeatureImportanceItem> = (0..FEATURE_COUNT)
        .map(|j| {
            let w = ridge.weights[j];
            let direction = if j == 6 {
                "nao_linear"
            } else if w > 0.05 {
                "positivo"
            } else if w < -0.05 {
                "negativo"
            } else {
                "nao_linear"
            };
            FeatureImportanceItem {
                rank: 0,
                feature_key: FEATURE_KEYS[j].to_string(),
                agronomic_label: FEATURE_LABELS_PT[j].to_string(),
                combined_importance_pct: round2((raw_combined[j] / comb_sum) * 100.0),
                ridge_share_pct: round2(ridge_shares[j]),
                gbds_gain_pct: round2(gbds_shares[j]),
                ridge_weight_std: round4(w),
                direction: direction.to_string(),
            }
        })
        .collect();

    feature_importance.sort_by(|a, b| {
        b.combined_importance_pct
            .partial_cmp(&a.combined_importance_pct)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for (idx, item) in feature_importance.iter_mut().enumerate() {
        item.rank = idx + 1;
    }

    let mut seasons_set: Vec<i32> = records
        .iter()
        .map(|r| r.season_year)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    seasons_set.sort();

    let mut crops_set: Vec<String> = records
        .iter()
        .map(|r| r.crop_type.clone())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    crops_set.sort();

    let model_comparison = vec![
        ModelComparisonRow {
            model_name: "ridge_l2".to_string(),
            label: "Regressão Ridge (L2)".to_string(),
            r2: cv_ridge.r2,
            mae_t_ha: cv_ridge.mae_t_ha,
            rmse_t_ha: cv_ridge.rmse_t_ha,
            mape_pct: cv_ridge.mape_pct,
            is_selected: false,
        },
        ModelComparisonRow {
            model_name: "gbds_stumps".to_string(),
            label: "Gradient Boosted Decision Stumps".to_string(),
            r2: cv_gbds.r2,
            mae_t_ha: cv_gbds.mae_t_ha,
            rmse_t_ha: cv_gbds.rmse_t_ha,
            mape_pct: cv_gbds.mape_pct,
            is_selected: false,
        },
        ModelComparisonRow {
            model_name: "ensemble_ridge_gbds".to_string(),
            label: "Híbrido Ridge + Residual GBDS (Produção)".to_string(),
            r2: cv_ens.r2,
            mae_t_ha: cv_ens.mae_t_ha,
            rmse_t_ha: cv_ens.rmse_t_ha,
            mape_pct: cv_ens.mape_pct,
            is_selected: true,
        },
    ];

    let elapsed_ms = round2(t0.elapsed().as_secs_f64() * 1000.0);
    let trained_at = Utc::now().to_rfc3339();
    let model_id = format!("vf-yield-ridge-gbds-n{n}-{}", Utc::now().timestamp());

    Ok(TrainedYieldModel {
        model_id,
        algorithm: "Ridge L2 + Gradient Boosted Decision Stumps (Rust Puro)".to_string(),
        trained_at,
        train_elapsed_ms: elapsed_ms,
        sample_count: n,
        seasons_covered: seasons_set,
        crops_covered: crops_set,
        config: cfg.clone(),
        scaler,
        ridge,
        residual_gbds,
        cv_metrics: cv_ens,
        cv_by_crop,
        fold_metrics,
        model_comparison,
        feature_importance,
        conformal_q90_global_t_ha: round2(conformal_q90_global),
        conformal_q90_by_crop,
        ci90_coverage_oof_pct,
    })
}

impl TrainedYieldModel {
    pub fn to_report(&self) -> YieldTrainReport {
        YieldTrainReport {
            model_id: self.model_id.clone(),
            algorithm: self.algorithm.clone(),
            trained_at: self.trained_at.clone(),
            train_elapsed_ms: self.train_elapsed_ms,
            sample_count: self.sample_count,
            seasons_covered: self.seasons_covered.clone(),
            crops_covered: self.crops_covered.clone(),
            config: self.config.clone(),
            stumps_fitted: self.residual_gbds.stumps.len(),
            cv_metrics: self.cv_metrics.clone(),
            cv_by_crop: self.cv_by_crop.clone(),
            fold_metrics: self.fold_metrics.clone(),
            model_comparison: self.model_comparison.clone(),
            feature_importance: self.feature_importance.clone(),
            conformal_q90_global_t_ha: self.conformal_q90_global_t_ha,
            conformal_q90_by_crop: self.conformal_q90_by_crop.clone(),
            ci90_coverage_oof_pct: self.ci90_coverage_oof_pct,
        }
    }

    pub fn predict(
        &self,
        input: &YieldFeatureInput,
        parcel: Option<&Parcel>,
    ) -> Result<YieldPredictionOut, String> {
        validate_feature_input(input)?;
        let raw = extract_features(input);
        let z = self.scaler.transform_one(&raw);

        let ridge_raw = self.ridge.predict_std(&z);
        let mut gbds_by_feat = [0.0_f64; FEATURE_COUNT];
        let mut gbds_total = self.residual_gbds.base_value;
        for stump in &self.residual_gbds.stumps {
            let delta = self.residual_gbds.learning_rate * stump.predict_std(&z);
            gbds_by_feat[stump.feature_idx] += delta;
            gbds_total += delta;
        }

        let unclamped = ridge_raw + gbds_total;
        let predicted = unclamped.clamp(0.5, 130.0);

        let leverage = self.ridge.leverage_std(&z);
        let q90 = self
            .conformal_q90_by_crop
            .get(&input.crop_type)
            .copied()
            .unwrap_or(self.conformal_q90_global_t_ha);
        let crop_rmse = self
            .cv_by_crop
            .get(&input.crop_type)
            .map(|m| m.rmse_t_ha)
            .unwrap_or(self.cv_metrics.rmse_t_ha);

        let base_hw = q90.max(1.64485 * crop_rmse * 0.85).max(0.35);
        let half_width = base_hw * (1.0 + leverage.clamp(0.0, 2.5)).sqrt();
        let ci_low = (predicted - half_width).max(0.2);
        let ci_high = (predicted + half_width).min(145.0);

        let confidence_level = if leverage <= 0.45 {
            "alta"
        } else if leverage <= 1.15 {
            "moderada"
        } else {
            "extrapolacao"
        };

        let mut contributions: Vec<FeatureContribution> = (0..FEATURE_COUNT)
            .map(|j| {
                let rc = self.ridge.weights[j] * z[j];
                let gc = gbds_by_feat[j];
                FeatureContribution {
                    feature_key: FEATURE_KEYS[j].to_string(),
                    agronomic_label: FEATURE_LABELS_PT[j].to_string(),
                    raw_value: round4(raw[j]),
                    ridge_contribution_t_ha: round4(rc),
                    gbds_contribution_t_ha: round4(gc),
                    total_contribution_t_ha: round4(rc + gc),
                }
            })
            .collect();

        contributions.sort_by(|a, b| {
            b.total_contribution_t_ha
                .abs()
                .partial_cmp(&a.total_contribution_t_ha.abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        let top_positive_drivers: Vec<String> = contributions
            .iter()
            .filter(|c| c.total_contribution_t_ha > 0.05 && c.feature_key != "is_apple")
            .take(3)
            .map(|c| {
                format!(
                    "{} (+{:.2} t/ha)",
                    c.agronomic_label, c.total_contribution_t_ha
                )
            })
            .collect();

        let top_negative_drivers: Vec<String> = contributions
            .iter()
            .filter(|c| c.total_contribution_t_ha < -0.05 && c.feature_key != "is_apple")
            .take(3)
            .map(|c| {
                format!(
                    "{} ({:.2} t/ha)",
                    c.agronomic_label, c.total_contribution_t_ha
                )
            })
            .collect();

        let (area_ha, baseline, total_tons, total_low, total_high, delta_pct) =
            if let Some(p) = parcel {
                let tt = predicted * p.area_ha;
                let tl = ci_low * p.area_ha;
                let th = ci_high * p.area_ha;
                let dp = if p.estimated_yield_t_ha > 0.1 {
                    Some(round2(
                        ((predicted - p.estimated_yield_t_ha) / p.estimated_yield_t_ha) * 100.0,
                    ))
                } else {
                    None
                };
                (
                    Some(p.area_ha),
                    Some(p.estimated_yield_t_ha),
                    Some(round2(tt)),
                    Some(round2(tl)),
                    Some(round2(th)),
                    dp,
                )
            } else {
                (None, None, None, None, None, None)
            };

        let target_label = parcel
            .map(|p| format!("{} ({})", p.code, p.cultivar))
            .unwrap_or_else(|| format!("{} ({})", input.crop_type, input.cultivar));
        let delta_text = match delta_pct {
            Some(dp) if dp >= 0.0 => format!("+{dp:.1}% frente ao baseline cadastrado"),
            Some(dp) => format!("{dp:.1}% frente ao baseline cadastrado"),
            None => "cenário simulado sob demanda".to_string(),
        };
        let agronomic_summary = format!(
            "Previsão ML para {target_label}: {:.2} t/ha (IC 90%: {:.2} a {:.2} t/ha; {}; confiança {confidence_level}).",
            predicted, ci_low, ci_high, delta_text
        );

        Ok(YieldPredictionOut {
            parcel_id: parcel.map(|p| p.id.clone()),
            parcel_code: parcel.map(|p| p.code.clone()),
            parcel_name: parcel.map(|p| p.name.clone()),
            crop_type: input.crop_type.clone(),
            cultivar: input.cultivar.clone(),
            area_ha,
            predicted_yield_t_ha: round2(predicted),
            ridge_component_t_ha: round2(ridge_raw),
            gbds_residual_t_ha: round2(gbds_total),
            ci90_low_t_ha: round2(ci_low),
            ci90_high_t_ha: round2(ci_high),
            ci90_half_width_t_ha: round2(half_width),
            leverage: round4(leverage),
            predicted_total_tons: total_tons,
            ci90_total_tons_low: total_low,
            ci90_total_tons_high: total_high,
            baseline_yield_t_ha: baseline,
            delta_vs_baseline_pct: delta_pct,
            confidence_level: confidence_level.to_string(),
            model_id: self.model_id.clone(),
            model_cv_r2: self.cv_metrics.r2,
            base_value_t_ha: round4(self.ridge.intercept + self.residual_gbds.base_value),
            inputs_used: input.clone(),
            feature_contributions: contributions,
            top_positive_drivers,
            top_negative_drivers,
            agronomic_summary,
        })
    }
}

pub fn validate_feature_input(inp: &YieldFeatureInput) -> Result<(), String> {
    normalize_crop_type(&inp.crop_type)?;
    if !inp.ndvi_mean.is_finite() || inp.ndvi_mean < 0.05 || inp.ndvi_mean > 0.99 {
        return Err("Parametro ndvi_mean deve estar entre 0.05 e 0.99.".to_string());
    }
    if !inp.ndre_mean.is_finite() || inp.ndre_mean < 0.02 || inp.ndre_mean > 0.95 {
        return Err("Parametro ndre_mean deve estar entre 0.02 e 0.95.".to_string());
    }
    if !inp.chilling_hours.is_finite() || inp.chilling_hours < 0.0 || inp.chilling_hours > 2500.0 {
        return Err("Parametro chilling_hours deve estar entre 0 e 2500.".to_string());
    }
    if !inp.gdd_accumulated.is_finite()
        || inp.gdd_accumulated < 100.0
        || inp.gdd_accumulated > 4500.0
    {
        return Err("Parametro gdd_accumulated deve estar entre 100 e 4500.".to_string());
    }
    if !inp.rainfall_mm.is_finite() || inp.rainfall_mm < 20.0 || inp.rainfall_mm > 3500.0 {
        return Err("Parametro rainfall_mm deve estar entre 20 e 3500.".to_string());
    }
    if !inp.disease_severity_pct.is_finite()
        || inp.disease_severity_pct < 0.0
        || inp.disease_severity_pct > 100.0
    {
        return Err("Parametro disease_severity_pct deve estar entre 0 e 100.".to_string());
    }
    if !inp.clusters_per_plant.is_finite()
        || inp.clusters_per_plant <= 0.0
        || inp.clusters_per_plant > 600.0
    {
        return Err("Parametro clusters_per_plant deve estar entre 0.1 e 600.".to_string());
    }
    if !inp.soil_moisture_pct.is_finite()
        || inp.soil_moisture_pct < 2.0
        || inp.soil_moisture_pct > 85.0
    {
        return Err("Parametro soil_moisture_pct deve estar entre 2 e 85.".to_string());
    }
    if inp.altitude_m < 0 || inp.altitude_m > 3500 {
        return Err("Parametro altitude_m deve estar entre 0 e 3500.".to_string());
    }
    Ok(())
}

/// Constroi vetor de entrada de producao para uma parcela combinando cadastro, visao recente, IoT e historico.
pub fn build_live_feature_input_for_parcel(
    parcel: &Parcel,
    latest_vision_clusters_per_plant: Option<f64>,
    latest_soil_moisture_pct: Option<f64>,
    latest_history: Option<&HarvestRecordOut>,
    overrides: Option<&YieldPredictRequest>,
) -> Result<YieldFeatureInput, String> {
    let default_plants_ha = if parcel.crop_type == "maca" {
        2200.0
    } else {
        3800.0
    };
    let est_clusters_from_3d = if parcel.area_ha > 0.05 && parcel.clusters_3d_est > 0 {
        (parcel.clusters_3d_est as f64) / (parcel.area_ha * default_plants_ha)
    } else if parcel.crop_type == "maca" {
        118.0
    } else {
        18.0
    };

    let clusters_per_plant = latest_vision_clusters_per_plant
        .filter(|&v| v > 0.5)
        .or_else(|| latest_history.map(|h| h.clusters_per_plant))
        .unwrap_or_else(|| est_clusters_from_3d.clamp(6.0, 260.0));

    let chilling_hours = latest_history
        .map(|h| h.chilling_hours)
        .unwrap_or_else(|| (parcel.chilling_hours_req as f64 * 0.96).max(380.0));
    let gdd_accumulated = latest_history
        .map(|h| h.gdd_accumulated)
        .unwrap_or_else(|| if parcel.crop_type == "maca" { 1380.0 } else { 1540.0 });
    let rainfall_mm = latest_history.map(|h| h.rainfall_mm).unwrap_or(670.0);
    let soil_moisture_pct = latest_soil_moisture_pct
        .or_else(|| latest_history.map(|h| h.soil_moisture_pct))
        .unwrap_or(28.5);

    let mut inp = YieldFeatureInput {
        crop_type: parcel.crop_type.clone(),
        cultivar: parcel.cultivar.clone(),
        ndvi_mean: parcel.ndvi_current,
        ndre_mean: parcel.ndre_current,
        chilling_hours,
        chilling_hours_req: parcel.chilling_hours_req as f64,
        gdd_accumulated,
        rainfall_mm,
        disease_severity_pct: parcel.disease_pct,
        clusters_per_plant: round2(clusters_per_plant),
        soil_moisture_pct: round2(soil_moisture_pct),
        altitude_m: parcel.altitude_m,
    };

    if let Some(ov) = overrides {
        if let Some(ref ct) = ov.crop_type {
            inp.crop_type = normalize_crop_type(ct)?;
        }
        if let Some(ref cv) = ov.cultivar {
            if !cv.trim().is_empty() {
                inp.cultivar = cv.trim().to_string();
            }
        }
        if let Some(v) = ov.ndvi_mean {
            inp.ndvi_mean = v;
        }
        if let Some(v) = ov.ndre_mean {
            inp.ndre_mean = v;
        }
        if let Some(v) = ov.chilling_hours {
            inp.chilling_hours = v;
        }
        if let Some(v) = ov.chilling_hours_req {
            inp.chilling_hours_req = v;
        }
        if let Some(v) = ov.gdd_accumulated {
            inp.gdd_accumulated = v;
        }
        if let Some(v) = ov.rainfall_mm {
            inp.rainfall_mm = v;
        }
        if let Some(v) = ov.disease_severity_pct {
            inp.disease_severity_pct = v;
        }
        if let Some(v) = ov.clusters_per_plant {
            inp.clusters_per_plant = v;
        }
        if let Some(v) = ov.soil_moisture_pct {
            inp.soil_moisture_pct = v;
        }
        if let Some(v) = ov.altitude_m {
            inp.altitude_m = v;
        }
    }

    validate_feature_input(&inp)?;
    Ok(inp)
}

fn parse_f64_locale(raw: &str, delimiter: char) -> Result<f64, String> {
    let trimmed = raw.trim().trim_matches('"');
    let normalized = if delimiter == ';' {
        trimmed.replace(',', ".")
    } else {
        trimmed.to_string()
    };
    normalized
        .parse::<f64>()
        .map_err(|_| format!("Numero invalido '{trimmed}'"))
}

fn canonical_col_name(raw: &str) -> &'static str {
    let norm = raw
        .trim()
        .trim_start_matches('\u{feff}')
        .trim_matches('"')
        .to_lowercase()
        .replace([' ', '-'], "_");
    match norm.as_str() {
        "parcel_id" | "parcela" | "talhao" | "id_parcela" => "parcel_id",
        "season_year" | "safra" | "ano" | "year" => "season_year",
        "crop_type" | "cultura" | "crop" => "crop_type",
        "cultivar" | "variedade" => "cultivar",
        "ndvi_mean" | "ndvi" | "ndvi_medio" => "ndvi_mean",
        "ndre_mean" | "ndre" | "ndre_medio" => "ndre_mean",
        "chilling_hours" | "horas_frio" | "hf" | "frio_hf" => "chilling_hours",
        "gdd_accumulated" | "gdd" | "graus_dia" => "gdd_accumulated",
        "rainfall_mm" | "chuva_mm" | "chuva" | "precipitacao_mm" | "precipitacao" => "rainfall_mm",
        "disease_severity_pct" | "doenca_pct" | "severidade_pct" | "severidade" | "disease_pct" => {
            "disease_severity_pct"
        }
        "clusters_per_plant" | "cachos_planta" | "frutos_planta" | "carga_planta" => {
            "clusters_per_plant"
        }
        "soil_moisture_pct" | "umidade_solo" | "umidade_solo_pct" | "solo_pct" => {
            "soil_moisture_pct"
        }
        "altitude_m" | "altitude" => "altitude_m",
        "actual_yield_t_ha" | "produtividade_t_ha" | "produtividade" | "yield_t_ha" | "colheita_t_ha" => {
            "actual_yield_t_ha"
        }
        "notes" | "observacoes" | "obs" => "notes",
        _ => "",
    }
}

pub fn parse_harvest_history_csv(
    csv_text: &str,
    parcels: &[Parcel],
) -> Result<CsvParseOutcome, String> {
    let cleaned = csv_text.trim_start_matches('\u{feff}').trim();
    if cleaned.is_empty() {
        return Err("Arquivo CSV de safras vazio.".to_string());
    }
    let mut lines = cleaned.lines().filter(|l| !l.trim().is_empty());
    let header_line = lines
        .next()
        .ok_or_else(|| "Cabecalho CSV ausente.".to_string())?;

    let semi_count = header_line.matches(';').count();
    let comma_count = header_line.matches(',').count();
    let delimiter = if semi_count >= comma_count && semi_count > 0 {
        ';'
    } else if comma_count > 0 {
        ','
    } else {
        return Err(
            "Delimitador CSV nao identificado (use ';' ou ',' com cabecalho de colunas)."
                .to_string(),
        );
    };

    let mut col_map: HashMap<&'static str, usize> = HashMap::new();
    for (idx, col) in header_line.split(delimiter).enumerate() {
        let key = canonical_col_name(col);
        if !key.is_empty() {
            col_map.insert(key, idx);
        }
    }

    for required in ["parcel_id", "season_year", "actual_yield_t_ha"] {
        if !col_map.contains_key(required) {
            return Err(format!(
                "Coluna obrigatoria '{required}' ausente no CSV. Minimo: parcel_id, season_year, actual_yield_t_ha (e opcionais crop_type, cultivar, ndvi_mean, ndre_mean, chilling_hours, gdd_accumulated, rainfall_mm, disease_severity_pct, clusters_per_plant, soil_moisture_pct, altitude_m)."
            ));
        }
    }

    let parcel_by_id: HashMap<&str, &Parcel> = parcels.iter().map(|p| (p.id.as_str(), p)).collect();
    let parcel_by_code: HashMap<String, &Parcel> = parcels
        .iter()
        .map(|p| (p.code.to_lowercase(), p))
        .collect();

    let mut valid_records = Vec::new();
    let mut rejected_rows = Vec::new();
    let mut total_data_lines = 0usize;

    for (i, line) in lines.enumerate() {
        let line_number = i + 2;
        total_data_lines += 1;
        let cols: Vec<&str> = line.split(delimiter).collect();

        let get_col = |k: &str| -> Option<&str> {
            col_map
                .get(k)
                .and_then(|&idx| cols.get(idx))
                .map(|s| s.trim().trim_matches('"'))
                .filter(|s| !s.is_empty())
        };

        let raw_pid = match get_col("parcel_id") {
            Some(v) => v,
            None => {
                rejected_rows.push(CsvRowRejection {
                    line_number,
                    reason: "parcel_id vazio.".to_string(),
                });
                continue;
            }
        };

        let matched_parcel = parcel_by_id
            .get(raw_pid)
            .copied()
            .or_else(|| parcel_by_code.get(&raw_pid.to_lowercase()).copied());
        let parcel_id = matched_parcel
            .map(|p| p.id.clone())
            .unwrap_or_else(|| raw_pid.to_string());

        let season_year = match get_col("season_year").and_then(|s| s.parse::<i32>().ok()) {
            Some(y) if (1980..=2100).contains(&y) => y,
            _ => {
                rejected_rows.push(CsvRowRejection {
                    line_number,
                    reason: "season_year invalido (esperado ano entre 1980 e 2100).".to_string(),
                });
                continue;
            }
        };

        let actual_yield_t_ha = match get_col("actual_yield_t_ha")
            .map(|s| parse_f64_locale(s, delimiter))
        {
            Some(Ok(v)) if v.is_finite() && v > 0.2 && v <= 150.0 => v,
            _ => {
                rejected_rows.push(CsvRowRejection {
                    line_number,
                    reason: "actual_yield_t_ha invalido (esperado > 0.2 e <= 150 t/ha)."
                        .to_string(),
                });
                continue;
            }
        };

        let crop_type = match get_col("crop_type") {
            Some(raw_ct) => match normalize_crop_type(raw_ct) {
                Ok(c) => c,
                Err(e) => {
                    rejected_rows.push(CsvRowRejection {
                        line_number,
                        reason: e,
                    });
                    continue;
                }
            },
            None => matched_parcel
                .map(|p| p.crop_type.clone())
                .unwrap_or_else(|| if actual_yield_t_ha > 24.0 { "maca" } else { "uva" }.to_string()),
        };

        let cultivar = get_col("cultivar")
            .map(ToString::to_string)
            .or_else(|| matched_parcel.map(|p| p.cultivar.clone()))
            .unwrap_or_else(|| {
                if crop_type == "maca" {
                    "Gala".to_string()
                } else {
                    "Chardonnay".to_string()
                }
            });

        let parse_opt = |key: &str, default_val: f64| -> Result<f64, String> {
            match get_col(key) {
                Some(s) => parse_f64_locale(s, delimiter),
                None => Ok(default_val),
            }
        };

        let ndvi_mean = match parse_opt(
            "ndvi_mean",
            matched_parcel.map(|p| p.ndvi_current).unwrap_or(0.75),
        ) {
            Ok(v) if (0.05..=0.99).contains(&v) => v,
            _ => {
                rejected_rows.push(CsvRowRejection {
                    line_number,
                    reason: "ndvi_mean fora da faixa [0.05, 0.99].".to_string(),
                });
                continue;
            }
        };

        let ndre_mean = match parse_opt(
            "ndre_mean",
            matched_parcel.map(|p| p.ndre_current).unwrap_or(0.47),
        ) {
            Ok(v) if (0.02..=0.95).contains(&v) => v,
            _ => {
                rejected_rows.push(CsvRowRejection {
                    line_number,
                    reason: "ndre_mean fora da faixa [0.02, 0.95].".to_string(),
                });
                continue;
            }
        };

        let chilling_hours = match parse_opt(
            "chilling_hours",
            matched_parcel
                .map(|p| p.chilling_hours_req as f64)
                .unwrap_or(520.0),
        ) {
            Ok(v) if (0.0..=2500.0).contains(&v) => v,
            _ => {
                rejected_rows.push(CsvRowRejection {
                    line_number,
                    reason: "chilling_hours fora da faixa [0, 2500].".to_string(),
                });
                continue;
            }
        };

        let gdd_accumulated = match parse_opt(
            "gdd_accumulated",
            if crop_type == "maca" { 1380.0 } else { 1540.0 },
        ) {
            Ok(v) if (100.0..=4500.0).contains(&v) => v,
            _ => {
                rejected_rows.push(CsvRowRejection {
                    line_number,
                    reason: "gdd_accumulated fora da faixa [100, 4500].".to_string(),
                });
                continue;
            }
        };

        let rainfall_mm = match parse_opt("rainfall_mm", 680.0) {
            Ok(v) if (20.0..=3500.0).contains(&v) => v,
            _ => {
                rejected_rows.push(CsvRowRejection {
                    line_number,
                    reason: "rainfall_mm fora da faixa [20, 3500].".to_string(),
                });
                continue;
            }
        };

        let disease_severity_pct = match parse_opt("disease_severity_pct", 3.5) {
            Ok(v) if (0.0..=100.0).contains(&v) => v,
            _ => {
                rejected_rows.push(CsvRowRejection {
                    line_number,
                    reason: "disease_severity_pct fora da faixa [0, 100].".to_string(),
                });
                continue;
            }
        };

        let clusters_per_plant = match parse_opt(
            "clusters_per_plant",
            if crop_type == "maca" { 120.0 } else { 18.0 },
        ) {
            Ok(v) if v > 0.0 && v <= 600.0 => v,
            _ => {
                rejected_rows.push(CsvRowRejection {
                    line_number,
                    reason: "clusters_per_plant fora da faixa (0, 600].".to_string(),
                });
                continue;
            }
        };

        let soil_moisture_pct = match parse_opt("soil_moisture_pct", 28.0) {
            Ok(v) if (2.0..=85.0).contains(&v) => v,
            _ => {
                rejected_rows.push(CsvRowRejection {
                    line_number,
                    reason: "soil_moisture_pct fora da faixa [2, 85].".to_string(),
                });
                continue;
            }
        };

        let altitude_m = match get_col("altitude_m") {
            Some(s) => match parse_f64_locale(s, delimiter) {
                Ok(v) if (0.0..=3500.0).contains(&v) => v.round() as i32,
                _ => {
                    rejected_rows.push(CsvRowRejection {
                        line_number,
                        reason: "altitude_m fora da faixa [0, 3500].".to_string(),
                    });
                    continue;
                }
            },
            None => matched_parcel.map(|p| p.altitude_m).unwrap_or(975),
        };

        let notes = get_col("notes").unwrap_or("").to_string();

        valid_records.push(HarvestRecordIn {
            parcel_id,
            season_year,
            crop_type,
            cultivar,
            ndvi_mean: round4(ndvi_mean),
            ndre_mean: round4(ndre_mean),
            chilling_hours: round2(chilling_hours),
            gdd_accumulated: round2(gdd_accumulated),
            rainfall_mm: round2(rainfall_mm),
            disease_severity_pct: round2(disease_severity_pct),
            clusters_per_plant: round2(clusters_per_plant),
            soil_moisture_pct: round2(soil_moisture_pct),
            altitude_m,
            actual_yield_t_ha: round2(actual_yield_t_ha),
            source: "csv_import".to_string(),
            notes,
        });
    }

    if valid_records.is_empty() {
        let preview = rejected_rows
            .first()
            .map(|r| format!(" Linha {}: {}", r.line_number, r.reason))
            .unwrap_or_default();
        return Err(format!(
            "Nenhum registro valido encontrado no CSV ({} linha(s) rejeitada(s)).{preview}",
            rejected_rows.len()
        ));
    }

    Ok(CsvParseOutcome {
        delimiter,
        total_data_lines,
        valid_records,
        rejected_rows,
    })
}

/// Seed agronomico realista (30 registros: 6 safras 2020-2025 x 5 parcelas de Vacaria/RS)
/// para demonstracao imediata e treino local sem dependencias externas.
pub fn default_seed_harvest_history() -> Vec<HarvestRecordIn> {
    // (parcel_id, season_year, crop, cultivar, ndvi, ndre, chill_h, gdd, rain_mm, disease_pct, clusters_plant, soil_m, alt, actual_yield, note)
    type SeedRow<'a> = (
        &'a str,
        i32,
        &'a str,
        &'a str,
        f64,
        f64,
        f64,
        f64,
        f64,
        f64,
        f64,
        f64,
        i32,
        f64,
        &'a str,
    );
    let raw: &[SeedRow<'_>] = &[
        // --- p1 Chardonnay (400 HF req, baseline ~11.2 t/ha) ---
        ("p1", 2020, "uva", "Chardonnay", 0.74, 0.45, 365.0, 1590.0, 520.0, 2.2, 16.4, 24.5, 972, 10.15, "Safra 2020 seca moderada"),
        ("p1", 2021, "uva", "Chardonnay", 0.81, 0.52, 468.0, 1520.0, 665.0, 1.4, 19.6, 29.8, 972, 12.20, "Safra 2021 frio ideal e sanidade alta"),
        ("p1", 2022, "uva", "Chardonnay", 0.72, 0.42, 415.0, 1480.0, 990.0, 9.8, 15.2, 34.0, 972, 9.10, "Safra 2022 excesso de chuva e pressao de mildio"),
        ("p1", 2023, "uva", "Chardonnay", 0.76, 0.47, 340.0, 1615.0, 610.0, 3.8, 17.0, 27.2, 972, 10.55, "Safra 2023 frio ligeiramente abaixo da meta"),
        ("p1", 2024, "uva", "Chardonnay", 0.80, 0.51, 452.0, 1545.0, 695.0, 2.0, 18.9, 29.1, 972, 11.85, "Safra 2024 bom equilibrio vegetativo"),
        ("p1", 2025, "uva", "Chardonnay", 0.78, 0.49, 430.0, 1550.0, 680.0, 2.5, 18.1, 28.6, 972, 11.35, "Safra 2025 referencia equilibrada"),
        // --- p2 Cabernet Sauvignon (450 HF req, baseline ~10.4 t/ha) ---
        ("p2", 2020, "uva", "Cabernet Sauvignon", 0.69, 0.40, 390.0, 1620.0, 505.0, 3.9, 15.6, 23.8, 985, 9.45, "Safra 2020 estresse hidrico moderado"),
        ("p2", 2021, "uva", "Cabernet Sauvignon", 0.77, 0.48, 510.0, 1540.0, 650.0, 2.4, 18.8, 29.0, 985, 11.40, "Safra 2021 brotacao uniforme"),
        ("p2", 2022, "uva", "Cabernet Sauvignon", 0.66, 0.37, 455.0, 1495.0, 1040.0, 14.5, 13.8, 35.2, 985, 7.85, "Safra 2022 foco severo de mildio"),
        ("p2", 2023, "uva", "Cabernet Sauvignon", 0.71, 0.42, 375.0, 1630.0, 625.0, 6.2, 16.0, 26.8, 985, 9.60, "Safra 2023 inverno ameno"),
        ("p2", 2024, "uva", "Cabernet Sauvignon", 0.75, 0.46, 490.0, 1565.0, 710.0, 4.1, 17.9, 28.4, 985, 10.95, "Safra 2024 manejo VRA efetivo"),
        ("p2", 2025, "uva", "Cabernet Sauvignon", 0.72, 0.43, 465.0, 1570.0, 725.0, 7.8, 16.7, 27.9, 985, 10.10, "Safra 2025 foco pontual de mildio"),
        // --- p3 Syrah (380 HF req, baseline ~12.1 t/ha) ---
        ("p3", 2020, "uva", "Syrah", 0.77, 0.48, 355.0, 1610.0, 535.0, 2.0, 18.2, 25.4, 968, 11.20, "Safra 2020 boa concentracao fenolica"),
        ("p3", 2021, "uva", "Syrah", 0.84, 0.55, 445.0, 1545.0, 675.0, 1.2, 21.4, 30.2, 968, 13.45, "Safra 2021 recorde de carga equilibrada"),
        ("p3", 2022, "uva", "Syrah", 0.75, 0.45, 405.0, 1500.0, 970.0, 8.6, 16.8, 33.8, 968, 10.05, "Safra 2022 chuva excessiva na floracao"),
        ("p3", 2023, "uva", "Syrah", 0.79, 0.50, 335.0, 1635.0, 615.0, 3.2, 18.9, 27.8, 968, 11.65, "Safra 2023 alta soma termica"),
        ("p3", 2024, "uva", "Syrah", 0.82, 0.53, 435.0, 1560.0, 690.0, 1.9, 20.3, 29.6, 968, 12.75, "Safra 2024 conduzida em lira com raleio"),
        ("p3", 2025, "uva", "Syrah", 0.81, 0.52, 415.0, 1575.0, 685.0, 2.1, 19.8, 29.0, 968, 12.30, "Safra 2025 vigor pleno"),
        // --- p4 Maca Gala (600 HF req, baseline ~46.5 t/ha) ---
        ("p4", 2020, "maca", "Gala", 0.72, 0.43, 520.0, 1410.0, 515.0, 4.8, 108.0, 24.0, 978, 41.20, "Safra 2020 deficit de frio e seca"),
        ("p4", 2021, "maca", "Gala", 0.80, 0.51, 695.0, 1365.0, 670.0, 2.1, 134.0, 30.1, 978, 51.40, "Safra 2021 excelente quebra de dormencia"),
        ("p4", 2022, "maca", "Gala", 0.70, 0.40, 610.0, 1320.0, 1030.0, 15.2, 98.0, 35.5, 978, 36.80, "Safra 2022 alta pressao de sarna da macieira"),
        ("p4", 2023, "maca", "Gala", 0.74, 0.45, 540.0, 1430.0, 620.0, 6.0, 114.0, 27.1, 978, 43.50, "Safra 2023 frio moderado"),
        ("p4", 2024, "maca", "Gala", 0.79, 0.49, 675.0, 1385.0, 705.0, 3.2, 128.0, 29.4, 978, 49.10, "Safra 2024 calibre uniforme"),
        ("p4", 2025, "maca", "Gala", 0.76, 0.46, 635.0, 1390.0, 690.0, 4.9, 121.0, 28.5, 978, 46.70, "Safra 2025 estabilidade produtiva"),
        // --- p5 Maca Fuji (800 HF req, baseline ~51.0 t/ha) ---
        ("p5", 2020, "maca", "Fuji", 0.71, 0.42, 660.0, 1395.0, 520.0, 4.2, 118.0, 24.4, 992, 44.60, "Safra 2020 abaixo de 800 HF"),
        ("p5", 2021, "maca", "Fuji", 0.79, 0.50, 885.0, 1340.0, 665.0, 1.8, 148.0, 30.6, 992, 56.20, "Safra 2021 inverno rigoroso acima da meta"),
        ("p5", 2022, "maca", "Fuji", 0.69, 0.39, 770.0, 1310.0, 1020.0, 12.6, 108.0, 34.9, 992, 41.30, "Safra 2022 chuva e sarna severa"),
        ("p5", 2023, "maca", "Fuji", 0.73, 0.44, 685.0, 1410.0, 610.0, 5.1, 124.0, 27.3, 992, 47.40, "Safra 2023 inducao de brotacao"),
        ("p5", 2024, "maca", "Fuji", 0.77, 0.48, 845.0, 1360.0, 700.0, 2.6, 140.0, 29.7, 992, 53.50, "Safra 2024 tela antigranizo e frio pleno"),
        ("p5", 2025, "maca", "Fuji", 0.75, 0.46, 815.0, 1370.0, 685.0, 3.2, 134.0, 28.9, 992, 51.20, "Safra 2025 alta qualidade de polpa"),
    ];

    raw.iter()
        .map(
            |&(pid, year, crop, cv, ndvi, ndre, chill, gdd, rain, dis, clus, soil, alt, y, note)| {
                HarvestRecordIn {
                    parcel_id: pid.to_string(),
                    season_year: year,
                    crop_type: crop.to_string(),
                    cultivar: cv.to_string(),
                    ndvi_mean: ndvi,
                    ndre_mean: ndre,
                    chilling_hours: chill,
                    gdd_accumulated: gdd,
                    rainfall_mm: rain,
                    disease_severity_pct: dis,
                    clusters_per_plant: clus,
                    soil_moisture_pct: soil,
                    altitude_m: alt,
                    actual_yield_t_ha: y,
                    source: "seed_historico".to_string(),
                    notes: note.to_string(),
                }
            },
        )
        .collect()
}

pub fn sample_harvest_csv() -> &'static str {
    concat!(
        "parcel_id;season_year;crop_type;cultivar;ndvi_mean;ndre_mean;chilling_hours;gdd_accumulated;rainfall_mm;disease_severity_pct;clusters_per_plant;soil_moisture_pct;altitude_m;actual_yield_t_ha;notes\n",
        "p1;2026;uva;Chardonnay;0,79;0,50;445;1540;670;2,1;18,5;29,0;972;11,65;Colheita real talhao 01 safra 2026\n",
        "p2;2026;uva;Cabernet Sauvignon;0,74;0,45;480;1560;690;4,5;17,4;28,2;985;10,75;Colheita real talhao 02 safra 2026\n",
        "p3;2026;uva;Syrah;0,82;0,53;425;1570;675;1,8;20,1;29,4;968;12,60;Colheita real talhao 03 safra 2026\n",
        "p4;2026;maca;Gala;0,78;0,48;655;1380;685;3,5;125,0;29,0;978;48,20;Colheita real pomar Gala 2026\n",
        "p5;2026;maca;Fuji;0,76;0,47;830;1365;690;2,8;137,0;29,3;992;52,40;Colheita real pomar Fuji 2026\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mock_records_from_seed() -> Vec<HarvestRecordOut> {
        default_seed_harvest_history()
            .into_iter()
            .enumerate()
            .map(|(i, r)| HarvestRecordOut {
                id: (i + 1) as i64,
                parcel_id: r.parcel_id,
                season_year: r.season_year,
                crop_type: r.crop_type,
                cultivar: r.cultivar,
                ndvi_mean: r.ndvi_mean,
                ndre_mean: r.ndre_mean,
                chilling_hours: r.chilling_hours,
                gdd_accumulated: r.gdd_accumulated,
                rainfall_mm: r.rainfall_mm,
                disease_severity_pct: r.disease_severity_pct,
                clusters_per_plant: r.clusters_per_plant,
                soil_moisture_pct: r.soil_moisture_pct,
                altitude_m: r.altitude_m,
                actual_yield_t_ha: r.actual_yield_t_ha,
                source: r.source,
                notes: r.notes,
                created_at: "2026-01-01T00:00:00Z".to_string(),
            })
            .collect()
    }

    #[test]
    fn test_gauss_jordan_inverse_and_solve_exact() {
        let mut a = [[0.0_f64; FEATURE_COUNT]; FEATURE_COUNT];
        let mut b = [0.0_f64; FEATURE_COUNT];
        for i in 0..FEATURE_COUNT {
            a[i][i] = (i as f64) + 3.0;
            if i + 1 < FEATURE_COUNT {
                a[i][i + 1] = 0.5;
                a[i + 1][i] = 0.5;
            }
            b[i] = (i as f64) + 1.0;
        }
        let (x, inv) = invert_and_solve_square(&a, &b).expect("solucao exata");
        // Verifica A * x == b
        for i in 0..FEATURE_COUNT {
            let mut ax_i = 0.0;
            for j in 0..FEATURE_COUNT {
                ax_i += a[i][j] * x[j];
            }
            assert!((ax_i - b[i]).abs() < 1e-9, "Ax != b na linha {i}");
        }
        // Verifica A * A^-1 == I
        #[allow(clippy::needless_range_loop)]
        for (i, a_row) in a.iter().enumerate() {
            for j in 0..FEATURE_COUNT {
                let prod: f64 = a_row
                    .iter()
                    .enumerate()
                    .map(|(k, &aik)| aik * inv[k][j])
                    .sum();
                let expected = if i == j { 1.0 } else { 0.0 };
                assert!(
                    (prod - expected).abs() < 1e-9,
                    "A*inv != I em ({i},{j}): {prod}"
                );
            }
        }
    }

    #[test]
    fn test_ridge_and_gbds_5fold_cv_on_seed_history() {
        let records = mock_records_from_seed();
        let cfg = YieldTrainingConfig::default();
        let model = train_yield_model(&records, &[], &cfg).expect("treino ML produtividade");

        assert_eq!(model.sample_count, 30);
        assert_eq!(model.fold_metrics.len(), 5);
        assert!(
            model.cv_metrics.r2 > 0.96,
            "CV R2 esperado > 0.96, obtido {}",
            model.cv_metrics.r2
        );
        assert!(
            model.cv_metrics.mae_t_ha < 2.2,
            "CV MAE esperado < 2.2 t/ha, obtido {}",
            model.cv_metrics.mae_t_ha
        );
        assert!(
            model.cv_metrics.rmse_t_ha < 3.0,
            "CV RMSE esperado < 3.0 t/ha, obtido {}",
            model.cv_metrics.rmse_t_ha
        );
        assert!(
            model.ci90_coverage_oof_pct >= 80.0,
            "Cobertura OOF do IC90 esperada >= 80%, obtida {}%",
            model.ci90_coverage_oof_pct
        );

        // Importancia de variaveis deve somar ~100%
        let imp_sum: f64 = model
            .feature_importance
            .iter()
            .map(|f| f.combined_importance_pct)
            .sum();
        assert!(
            (imp_sum - 100.0).abs() <= 0.15,
            "Soma de importancia deve ser ~100%, obtida {imp_sum}"
        );
        assert_eq!(model.model_comparison.len(), 3);
        assert!(model.cv_by_crop.contains_key("uva"));
        assert!(model.cv_by_crop.contains_key("maca"));
    }

    #[test]
    fn test_gbds_improves_nonlinear_residual_fit() {
        // Dados sinteticos com degrau nao-linear forte em disease_severity_pct > 10%
        let mut z_rows = Vec::new();
        let mut y = Vec::new();
        for i in 0..40 {
            let mut z = [0.0; FEATURE_COUNT];
            let sev = (i as f64 - 20.0) / 10.0; // -2.0 .. 1.9
            z[7] = sev;
            z[1] = ((i % 7) as f64 - 3.0) * 0.25;
            let step_drop = if sev > 0.2 { -6.0 } else { 2.0 };
            y.push(12.0 + 1.5 * z[1] + step_drop);
            z_rows.push(z);
        }
        let ridge = fit_ridge_std(&z_rows, &y, 0.5).unwrap();
        let ridge_preds: Vec<f64> = z_rows.iter().map(|z| ridge.predict_std(z)).collect();
        let ridge_res: Vec<f64> = y
            .iter()
            .zip(ridge_preds.iter())
            .map(|(yi, pi)| yi - pi)
            .collect();
        let gbds = fit_gbds_std(&z_rows, &ridge_res, 0.0, 40, 0.15, 0.5);
        let ens_preds: Vec<f64> = z_rows
            .iter()
            .map(|z| ridge.predict_std(z) + gbds.predict_std(z))
            .collect();

        let m_ridge = compute_regression_metrics(&y, &ridge_preds);
        let m_ens = compute_regression_metrics(&y, &ens_preds);
        assert!(
            m_ens.rmse_t_ha < m_ridge.rmse_t_ha * 0.65,
            "Hybrid Ridge+GBDS deve reduzir fortemente RMSE em degrau nao-linear (ridge={}, ens={})",
            m_ridge.rmse_t_ha,
            m_ens.rmse_t_ha
        );
    }

    #[test]
    fn test_prediction_additive_explainability_and_extrapolation_ci90() {
        let records = mock_records_from_seed();
        let model = train_yield_model(&records, &[], &YieldTrainingConfig::default()).unwrap();

        let in_dist = YieldFeatureInput {
            crop_type: "uva".to_string(),
            cultivar: "Chardonnay".to_string(),
            ndvi_mean: 0.78,
            ndre_mean: 0.49,
            chilling_hours: 430.0,
            chilling_hours_req: 400.0,
            gdd_accumulated: 1550.0,
            rainfall_mm: 680.0,
            disease_severity_pct: 2.5,
            clusters_per_plant: 18.0,
            soil_moisture_pct: 28.5,
            altitude_m: 972,
        };
        let pred_in = model.predict(&in_dist, None).unwrap();
        assert!(pred_in.ci90_low_t_ha < pred_in.predicted_yield_t_ha);
        assert!(pred_in.predicted_yield_t_ha < pred_in.ci90_high_t_ha);
        assert!(pred_in.predicted_yield_t_ha > 8.5 && pred_in.predicted_yield_t_ha < 14.0);

        // Verifica decomposicao aditiva exata: base_value + sum(contrib) ~= predicted_yield_t_ha
        let sum_contrib: f64 = pred_in
            .feature_contributions
            .iter()
            .map(|c| c.total_contribution_t_ha)
            .sum();
        assert!(
            ((pred_in.base_value_t_ha + sum_contrib) - pred_in.predicted_yield_t_ha).abs() < 0.05,
            "Decomposicao aditiva divergente: base={} + sum={} vs pred={}",
            pred_in.base_value_t_ha,
            sum_contrib,
            pred_in.predicted_yield_t_ha
        );

        // Extrapolacao extrema deve elevar leverage e alargar IC 90%
        let mut out_dist = in_dist.clone();
        out_dist.rainfall_mm = 1950.0;
        out_dist.disease_severity_pct = 55.0;
        out_dist.altitude_m = 1650;
        let pred_out = model.predict(&out_dist, None).unwrap();
        assert!(
            pred_out.leverage > pred_in.leverage,
            "Leverage deve subir fora da distribuicao"
        );
        assert!(
            pred_out.ci90_half_width_t_ha > pred_in.ci90_half_width_t_ha,
            "Largura do IC 90% deve crescer em extrapolacao"
        );
    }

    #[test]
    fn test_csv_parser_ptbr_semicolon_and_rejections() {
        let outcome = parse_harvest_history_csv(sample_harvest_csv(), &[]).expect("parse csv");
        assert_eq!(outcome.delimiter, ';');
        assert_eq!(outcome.valid_records.len(), 5);
        assert_eq!(outcome.rejected_rows.len(), 0);
        assert!((outcome.valid_records[0].actual_yield_t_ha - 11.65).abs() < 1e-6);

        let mixed_csv = "parcel_id,season_year,actual_yield_t_ha,ndvi_mean\np1,2026,11.4,0.78\np2,1890,10.0,0.72\np3,2026,-5.0,0.80\n";
        let out2 = parse_harvest_history_csv(mixed_csv, &[]).expect("parse parcial");
        assert_eq!(out2.valid_records.len(), 1);
        assert_eq!(out2.rejected_rows.len(), 2);

        assert!(parse_harvest_history_csv("", &[]).is_err());
        assert!(parse_harvest_history_csv("col1,col2\n1,2\n", &[]).is_err());
    }
}
