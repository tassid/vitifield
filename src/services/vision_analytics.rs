use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::{Parcel, VisionLogOut};

/// Perfil agronomico calibrado por cultivar para conversao de deteccoes de visao computacional
/// em estimativa de produtividade (cachos ou frutos/planta, kg/planta e t/ha).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CultivarCalibrationProfile {
    pub cultivar_key: String,
    pub display_name: String,
    pub crop_type: String,          // "uva" | "maca"
    pub unit_label: String,         // "cachos" | "frutos"
    pub avg_unit_weight_g: f64,     // peso medio de 1 cacho (uva) ou 1 fruto (maca) em gramas
    pub plants_per_ha_default: f64, // densidade tipica de plantas/ha no sistema padrao
    pub occlusion_factor_default: f64,
    pub typical_yield_min_t_ha: f64,
    pub typical_yield_max_t_ha: f64,
    pub notes: String,
}

/// Parametros opcionais de calibracao enviados na requisicao para substituir os padroes da cultivar.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct VisionCalibrationOverrides {
    pub plants_in_frame: Option<f64>,
    pub occlusion_factor: Option<f64>,
    pub plants_per_ha: Option<f64>,
    pub unit_weight_g: Option<f64>,
}

/// Faixa de incerteza estatistica da estimativa de produtividade baseada em visao computacional.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct YieldConfidenceInterval {
    pub low_t_ha: f64,
    pub high_t_ha: f64,
    pub uncertainty_pct: f64,
    pub basis: String,
}

/// Estimativa agronomica completa de produtividade obtida a partir das deteccoes de uma imagem.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VisionYieldEstimate {
    pub parcel_id: String,
    pub cultivar: String,
    pub calibration_profile: String,
    pub crop_type: String,
    pub training_system: String,
    pub unit_label: String,
    pub detected_units: usize,
    pub plants_in_frame: f64,
    pub visible_units_per_plant: f64,
    pub base_occlusion_factor: f64,
    pub canopy_occlusion_multiplier: f64,
    pub effective_occlusion_factor: f64,
    pub clusters_per_plant: f64,
    pub avg_unit_weight_g: f64,
    pub kg_per_plant: f64,
    pub plants_per_ha: f64,
    pub estimated_yield_t_ha: f64,
    pub estimated_total_tons: f64,
    pub parcel_baseline_t_ha: f64,
    pub delta_vs_baseline_t_ha: f64,
    pub delta_vs_baseline_pct: f64,
    pub typical_range_t_ha: [f64; 2],
    pub crop_load_status: String, // "baixa" | "equilibrada" | "alta" | "sobrecarga"
    pub load_recommendation: String,
    pub confidence_interval: YieldConfidenceInterval,
}

/// Definicao de um grau da escala fitopatologica logaritmica de Horsfall-Barratt (1945).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HorsfallBarrattScaleEntry {
    pub grade: u8,
    pub min_pct: f64,
    pub max_pct: f64,
    pub midpoint_pct: f64,
    pub range_label: String,
    pub severity_class: String, // "sadio" | "baixo" | "moderado" | "alto" | "critico"
}

/// Avaliacao fitopatologica foliar na escala Horsfall-Barratt (graus 1 a 12).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HorsfallBarrattAssessment {
    pub grade: u8,
    pub range_label: String,
    pub midpoint_pct: f64,
    pub severity_class: String,
    pub action_threshold_reached: bool,
    pub image_lesion_coverage_pct: f64,
    pub green_canopy_coverage_pct: f64,
    pub canopy_severity_pct: f64,
    pub lesion_spots_detected: usize,
    pub dominant_pathogen_focus: String,
    pub recommendation: String,
}

/// Pacote agronomico completo anexado a cada analise de visao computacional.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VisionAgronomicAnalytics {
    pub yield_estimate: VisionYieldEstimate,
    pub foliar_severity: HorsfallBarrattAssessment,
    pub mean_detection_confidence: f64,
    pub onnx_neural_used: bool,
}

/// Ponto da serie temporal para sparklines e graficos comparativos no WebGIS.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VisionSparklinePoint {
    pub log_id: i64,
    pub analyzed_at: String,
    pub clusters_detected: i64,
    pub clusters_per_plant: f64,
    pub kg_per_plant: f64,
    pub estimated_yield_t_ha: f64,
    pub canopy_severity_pct: f64,
    pub horsfall_barratt_grade: u8,
    pub engine: String,
}

/// Resumo temporal consolidado de uma parcela no historico de visao computacional.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ParcelVisionTrend {
    pub parcel_id: String,
    pub parcel_code: String,
    pub parcel_name: String,
    pub crop_type: String,
    pub cultivar: String,
    pub area_ha: f64,
    pub inspections_count: usize,
    pub latest_analyzed_at: String,
    pub latest_clusters_detected: i64,
    pub latest_clusters_per_plant: f64,
    pub latest_kg_per_plant: f64,
    pub latest_yield_t_ha: f64,
    pub baseline_yield_t_ha: f64,
    pub yield_delta_vs_baseline_pct: f64,
    pub yield_trend_t_ha: f64,
    pub yield_trend_direction: String, // "alta" | "estavel" | "queda" | "amostra_unica"
    pub latest_hb_grade: u8,
    pub latest_hb_label: String,
    pub latest_severity_class: String,
    pub latest_canopy_severity_pct: f64,
    pub max_hb_grade: u8,
    pub severity_trend_pct: f64,
    pub severity_trend_direction: String, // "agravamento" | "estavel" | "melhora" | "amostra_unica"
    pub avg_elapsed_ms: f64,
    pub sparkline_points: Vec<VisionSparklinePoint>,
}

/// Comparativo sintetico entre todas as parcelas inspecionadas.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VisionComparativeSummary {
    pub parcels_inspected: usize,
    pub total_inspections: usize,
    pub mean_yield_t_ha: f64,
    pub mean_canopy_severity_pct: f64,
    pub parcels_above_action_threshold: usize,
    pub highest_severity_parcel_id: Option<String>,
    pub highest_severity_hb_grade: Option<u8>,
    pub highest_yield_parcel_id: Option<String>,
    pub highest_yield_t_ha: Option<f64>,
    pub lowest_baseline_ratio_parcel_id: Option<String>,
    pub ranking_by_severity: Vec<String>,
    pub ranking_by_yield_t_ha: Vec<String>,
}

/// Resposta completa do endpoint `GET /api/v1/vision/history`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VisionHistoryReport {
    pub parcel_filter: Option<String>,
    pub property_filter: Option<String>,
    pub limit: usize,
    pub total_inspections: usize,
    pub items: Vec<VisionLogOut>,
    pub parcel_trends: Vec<ParcelVisionTrend>,
    pub comparative_summary: VisionComparativeSummary,
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn normalize_key(raw: &str) -> String {
    raw.trim()
        .to_lowercase()
        .replace(['á', 'à', 'â', 'ã'], "a")
        .replace(['é', 'ê'], "e")
        .replace('í', "i")
        .replace(['ó', 'ô', 'õ'], "o")
        .replace('ú', "u")
        .replace('ç', "c")
}

/// Tabela completa de perfis agronomicos calibrados por cultivar (uva e maca de clima temperado).
pub fn cultivar_calibration_catalog() -> Vec<CultivarCalibrationProfile> {
    vec![
        CultivarCalibrationProfile {
            cultivar_key: "chardonnay".into(),
            display_name: "Chardonnay".into(),
            crop_type: "uva".into(),
            unit_label: "cachos".into(),
            avg_unit_weight_g: 148.0,
            plants_per_ha_default: 3333.0,
            occlusion_factor_default: 1.38,
            typical_yield_min_t_ha: 7.5,
            typical_yield_max_t_ha: 13.5,
            notes: "Cachos cilindricos compactos em espaldeira VSP (2,5 x 1,2 m) em altitude.".into(),
        },
        CultivarCalibrationProfile {
            cultivar_key: "cabernet sauvignon".into(),
            display_name: "Cabernet Sauvignon".into(),
            crop_type: "uva".into(),
            unit_label: "cachos".into(),
            avg_unit_weight_g: 135.0,
            plants_per_ha_default: 3333.0,
            occlusion_factor_default: 1.42,
            typical_yield_min_t_ha: 7.0,
            typical_yield_max_t_ha: 12.5,
            notes: "Cachos menores de bagas pequenas e dossel vigoroso (maior oclusao lateral).".into(),
        },
        CultivarCalibrationProfile {
            cultivar_key: "syrah".into(),
            display_name: "Syrah".into(),
            crop_type: "uva".into(),
            unit_label: "cachos".into(),
            avg_unit_weight_g: 165.0,
            plants_per_ha_default: 3030.0,
            occlusion_factor_default: 1.35,
            typical_yield_min_t_ha: 6.5,
            typical_yield_max_t_ha: 13.0,
            notes: "Cachos alongados de peso medio-alto; sensivel a estresse hídrico e míldio.".into(),
        },
        CultivarCalibrationProfile {
            cultivar_key: "merlot".into(),
            display_name: "Merlot".into(),
            crop_type: "uva".into(),
            unit_label: "cachos".into(),
            avg_unit_weight_g: 158.0,
            plants_per_ha_default: 3333.0,
            occlusion_factor_default: 1.40,
            typical_yield_min_t_ha: 8.0,
            typical_yield_max_t_ha: 14.0,
            notes: "Cachos medios cilindrico-conicos, alta fertilidade de gemas basais.".into(),
        },
        CultivarCalibrationProfile {
            cultivar_key: "pinot noir".into(),
            display_name: "Pinot Noir".into(),
            crop_type: "uva".into(),
            unit_label: "cachos".into(),
            avg_unit_weight_g: 122.0,
            plants_per_ha_default: 3700.0,
            occlusion_factor_default: 1.36,
            typical_yield_min_t_ha: 6.0,
            typical_yield_max_t_ha: 10.5,
            notes: "Cachos pequenos e compactos em alta densidade para vinhos finos/espumantes.".into(),
        },
        CultivarCalibrationProfile {
            cultivar_key: "sauvignon blanc".into(),
            display_name: "Sauvignon Blanc".into(),
            crop_type: "uva".into(),
            unit_label: "cachos".into(),
            avg_unit_weight_g: 142.0,
            plants_per_ha_default: 3333.0,
            occlusion_factor_default: 1.40,
            typical_yield_min_t_ha: 8.0,
            typical_yield_max_t_ha: 13.5,
            notes: "Cachos compactos, exige manejo de dossel para exposicao controlada.".into(),
        },
        CultivarCalibrationProfile {
            cultivar_key: "malbec".into(),
            display_name: "Malbec".into(),
            crop_type: "uva".into(),
            unit_label: "cachos".into(),
            avg_unit_weight_g: 175.0,
            plants_per_ha_default: 3125.0,
            occlusion_factor_default: 1.36,
            typical_yield_min_t_ha: 8.0,
            typical_yield_max_t_ha: 14.5,
            notes: "Cachos medios a grandes com bagas esfericas e boa visibilidade.".into(),
        },
        CultivarCalibrationProfile {
            cultivar_key: "tannat".into(),
            display_name: "Tannat".into(),
            crop_type: "uva".into(),
            unit_label: "cachos".into(),
            avg_unit_weight_g: 195.0,
            plants_per_ha_default: 3030.0,
            occlusion_factor_default: 1.34,
            typical_yield_min_t_ha: 9.0,
            typical_yield_max_t_ha: 15.5,
            notes: "Cachos densos e pesados com elevado potencial produtivo.".into(),
        },
        CultivarCalibrationProfile {
            cultivar_key: "niagara".into(),
            display_name: "Niagara Rosada / Branca".into(),
            crop_type: "uva".into(),
            unit_label: "cachos".into(),
            avg_unit_weight_g: 260.0,
            plants_per_ha_default: 2222.0,
            occlusion_factor_default: 1.28,
            typical_yield_min_t_ha: 14.0,
            typical_yield_max_t_ha: 24.0,
            notes: "Uva americana de mesa com cachos pesados e menor oclusao em latada/Y.".into(),
        },
        CultivarCalibrationProfile {
            cultivar_key: "gala".into(),
            display_name: "Maca Gala".into(),
            crop_type: "maca".into(),
            unit_label: "frutos".into(),
            avg_unit_weight_g: 145.0,
            plants_per_ha_default: 2500.0,
            occlusion_factor_default: 2.15,
            typical_yield_min_t_ha: 35.0,
            typical_yield_max_t_ha: 55.0,
            notes: "Pomar adensado em lider central (4,0 x 1,0 m); copa 3D eleva fator de oclusao unilateral.".into(),
        },
        CultivarCalibrationProfile {
            cultivar_key: "fuji".into(),
            display_name: "Maca Fuji".into(),
            crop_type: "maca".into(),
            unit_label: "frutos".into(),
            avg_unit_weight_g: 162.0,
            plants_per_ha_default: 2222.0,
            occlusion_factor_default: 2.10,
            typical_yield_min_t_ha: 32.0,
            typical_yield_max_t_ha: 52.0,
            notes: "Frutos maiores de ciclo tardio e alta exigencia de horas de frio (700-800 HF).".into(),
        },
    ]
}

/// Resolve o perfil de calibracao para a cultivar e cultura da parcela.
pub fn resolve_cultivar_profile(crop_type: &str, cultivar: &str) -> CultivarCalibrationProfile {
    let norm_cult = normalize_key(cultivar);
    let norm_crop = normalize_key(crop_type);

    let catalog = cultivar_calibration_catalog();
    if let Some(exact) = catalog.iter().find(|c| c.cultivar_key == norm_cult) {
        return exact.clone();
    }
    if let Some(partial) = catalog
        .iter()
        .find(|c| norm_cult.contains(&c.cultivar_key) || c.cultivar_key.contains(&norm_cult))
    {
        if !norm_cult.is_empty() {
            return partial.clone();
        }
    }

    if norm_crop == "maca" {
        CultivarCalibrationProfile {
            cultivar_key: "maca_generica".into(),
            display_name: format!("Maca ({})", cultivar.trim()),
            crop_type: "maca".into(),
            unit_label: "frutos".into(),
            avg_unit_weight_g: 152.0,
            plants_per_ha_default: 2350.0,
            occlusion_factor_default: 2.12,
            typical_yield_min_t_ha: 30.0,
            typical_yield_max_t_ha: 50.0,
            notes: "Perfil generico calibrado para macieira em clima temperado.".into(),
        }
    } else {
        CultivarCalibrationProfile {
            cultivar_key: "uva_generica".into(),
            display_name: format!("Uva ({})", cultivar.trim()),
            crop_type: "uva".into(),
            unit_label: "cachos".into(),
            avg_unit_weight_g: 150.0,
            plants_per_ha_default: 3200.0,
            occlusion_factor_default: 1.38,
            typical_yield_min_t_ha: 7.5,
            typical_yield_max_t_ha: 14.0,
            notes: "Perfil generico calibrado para videira em espaldeira de altitude.".into(),
        }
    }
}

/// Fatores de ajuste por sistema de conducao: (multiplicador de plantas/ha, multiplicador de oclusao).
pub fn training_system_adjustments(training_system: &str) -> (f64, f64) {
    let norm = normalize_key(training_system);
    if norm.contains("latada") || norm.contains("pergola") {
        (0.70, 0.92)
    } else if norm.contains("lira") || norm.contains("manjedoura") || norm.contains("sistema y") {
        (0.90, 1.08)
    } else if norm.contains("lider central") || norm.contains("adensado") {
        (1.0, 1.0)
    } else {
        // Espaldeira vertical (VSP) ou padrao
        (1.0, 1.0)
    }
}

/// Tabela oficial completa de 12 graus da escala logaritmica de Horsfall-Barratt (1945).
pub fn horsfall_barratt_scale_table() -> Vec<HorsfallBarrattScaleEntry> {
    vec![
        HorsfallBarrattScaleEntry {
            grade: 1,
            min_pct: 0.0,
            max_pct: 0.0,
            midpoint_pct: 0.0,
            range_label: "0% (Sadio)".into(),
            severity_class: "sadio".into(),
        },
        HorsfallBarrattScaleEntry {
            grade: 2,
            min_pct: 0.0,
            max_pct: 3.0,
            midpoint_pct: 1.5,
            range_label: ">0% - 3% (Traco)".into(),
            severity_class: "baixo".into(),
        },
        HorsfallBarrattScaleEntry {
            grade: 3,
            min_pct: 3.0,
            max_pct: 6.0,
            midpoint_pct: 4.5,
            range_label: ">3% - 6% (Muito leve)".into(),
            severity_class: "baixo".into(),
        },
        HorsfallBarrattScaleEntry {
            grade: 4,
            min_pct: 6.0,
            max_pct: 12.0,
            midpoint_pct: 9.0,
            range_label: ">6% - 12% (Leve)".into(),
            severity_class: "moderado".into(),
        },
        HorsfallBarrattScaleEntry {
            grade: 5,
            min_pct: 12.0,
            max_pct: 25.0,
            midpoint_pct: 18.5,
            range_label: ">12% - 25% (Moderado-baixo)".into(),
            severity_class: "moderado".into(),
        },
        HorsfallBarrattScaleEntry {
            grade: 6,
            min_pct: 25.0,
            max_pct: 50.0,
            midpoint_pct: 37.5,
            range_label: ">25% - 50% (Moderado-alto)".into(),
            severity_class: "alto".into(),
        },
        HorsfallBarrattScaleEntry {
            grade: 7,
            min_pct: 50.0,
            max_pct: 75.0,
            midpoint_pct: 62.5,
            range_label: ">50% - 75% (Severo)".into(),
            severity_class: "alto".into(),
        },
        HorsfallBarrattScaleEntry {
            grade: 8,
            min_pct: 75.0,
            max_pct: 88.0,
            midpoint_pct: 81.5,
            range_label: ">75% - 88% (Muito severo)".into(),
            severity_class: "critico".into(),
        },
        HorsfallBarrattScaleEntry {
            grade: 9,
            min_pct: 88.0,
            max_pct: 94.0,
            midpoint_pct: 91.0,
            range_label: ">88% - 94% (Crítico)".into(),
            severity_class: "critico".into(),
        },
        HorsfallBarrattScaleEntry {
            grade: 10,
            min_pct: 94.0,
            max_pct: 97.0,
            midpoint_pct: 95.5,
            range_label: ">94% - 97% (Extremo)".into(),
            severity_class: "critico".into(),
        },
        HorsfallBarrattScaleEntry {
            grade: 11,
            min_pct: 97.0,
            max_pct: 99.99,
            midpoint_pct: 98.5,
            range_label: ">97% - <100% (Colapso foliar)".into(),
            severity_class: "critico".into(),
        },
        HorsfallBarrattScaleEntry {
            grade: 12,
            min_pct: 100.0,
            max_pct: 100.0,
            midpoint_pct: 100.0,
            range_label: "100% (Necrose/desfolha total)".into(),
            severity_class: "critico".into(),
        },
    ]
}

/// Classifica severidade foliar percentual [0, 100] na escala de Horsfall-Barratt (1945) [1..=12].
pub fn classify_horsfall_barratt_grade(severity_pct: f64) -> HorsfallBarrattScaleEntry {
    let s = severity_pct.clamp(0.0, 100.0);
    let table = horsfall_barratt_scale_table();
    let idx = if s <= 0.0 {
        0
    } else if s <= 3.0 {
        1
    } else if s <= 6.0 {
        2
    } else if s <= 12.0 {
        3
    } else if s <= 25.0 {
        4
    } else if s <= 50.0 {
        5
    } else if s <= 75.0 {
        6
    } else if s <= 88.0 {
        7
    } else if s <= 94.0 {
        8
    } else if s <= 97.0 {
        9
    } else if s < 100.0 {
        10
    } else {
        11
    };
    table[idx].clone()
}

/// Valida os overrides de calibracao enviados por API/MCP.
pub fn validate_calibration_overrides(ov: &VisionCalibrationOverrides) -> Result<(), String> {
    if let Some(p) = ov.plants_in_frame {
        if !p.is_finite() || !(0.1..=50.0).contains(&p) {
            return Err("Parametro plants_in_frame deve estar entre 0.1 e 50.0 plantas por quadro.".into());
        }
    }
    if let Some(occ) = ov.occlusion_factor {
        if !occ.is_finite() || !(1.0..=5.0).contains(&occ) {
            return Err("Parametro occlusion_factor deve estar entre 1.0 e 5.0.".into());
        }
    }
    if let Some(dens) = ov.plants_per_ha {
        if !dens.is_finite() || !(200.0..=15000.0).contains(&dens) {
            return Err("Parametro plants_per_ha deve estar entre 200 e 15000 plantas/ha.".into());
        }
    }
    if let Some(w) = ov.unit_weight_g {
        if !w.is_finite() || !(20.0..=1200.0).contains(&w) {
            return Err("Parametro unit_weight_g deve estar entre 20 e 1200 gramas.".into());
        }
    }
    Ok(())
}

/// Converte deteccoes de visao computacional em estimativa agronomica de produtividade
/// e severidade foliar na escala Horsfall-Barratt (1945).
#[allow(clippy::too_many_arguments)]
pub fn compute_vision_agronomic_analytics(
    parcel: &Parcel,
    detected_units: usize,
    lesion_spots_detected: usize,
    image_lesion_coverage_pct: f64,
    green_canopy_coverage_pct: f64,
    mean_detection_confidence: f64,
    onnx_neural_used: bool,
    overrides: &VisionCalibrationOverrides,
) -> Result<VisionAgronomicAnalytics, String> {
    validate_calibration_overrides(overrides)?;

    let profile = resolve_cultivar_profile(&parcel.crop_type, &parcel.cultivar);
    let (ts_density_mult, ts_occ_mult) = training_system_adjustments(&parcel.training_system);

    let plants_in_frame = overrides.plants_in_frame.unwrap_or(1.0);
    let avg_unit_weight_g = overrides.unit_weight_g.unwrap_or(profile.avg_unit_weight_g);
    let plants_per_ha = overrides
        .plants_per_ha
        .unwrap_or_else(|| (profile.plants_per_ha_default * ts_density_mult).round());

    let base_occlusion_factor = overrides
        .occlusion_factor
        .unwrap_or(profile.occlusion_factor_default * ts_occ_mult);

    // Ajuste transparente de oclusao quando o dossel foliar visivel e muito fechado (> 45%),
    // aplicado somente se o operador nao definiu override explicito de oclusao.
    let canopy_occlusion_multiplier = if overrides.occlusion_factor.is_some() {
        1.0
    } else {
        1.0 + ((green_canopy_coverage_pct - 45.0).clamp(0.0, 45.0) * 0.004)
    };
    let effective_occlusion_factor = (base_occlusion_factor * canopy_occlusion_multiplier).clamp(1.0, 5.0);

    let visible_units_per_plant = detected_units as f64 / plants_in_frame;
    let clusters_per_plant = visible_units_per_plant * effective_occlusion_factor;
    let kg_per_plant = (clusters_per_plant * avg_unit_weight_g) / 1000.0;
    let estimated_yield_t_ha = (kg_per_plant * plants_per_ha) / 1000.0;
    let estimated_total_tons = estimated_yield_t_ha * parcel.area_ha.max(0.01);

    let baseline = parcel.estimated_yield_t_ha.max(0.0);
    let delta_vs_baseline_t_ha = estimated_yield_t_ha - baseline;
    let delta_vs_baseline_pct = if baseline > 0.01 {
        (delta_vs_baseline_t_ha / baseline) * 100.0
    } else {
        0.0
    };

    // Banda de incerteza estatistica calibrada por motor, confianca media e tamanho amostral de plantas
    let base_unc = if onnx_neural_used { 13.0 } else { 19.0 };
    let conf_clamped = mean_detection_confidence.clamp(0.25, 0.99);
    let conf_penalty = ((0.85 - conf_clamped).max(0.0)) * 22.0;
    let sample_bonus = ((plants_in_frame - 1.0).clamp(0.0, 9.0) * 0.85).min(6.0);
    let uncertainty_pct = (base_unc + conf_penalty - sample_bonus).clamp(8.0, 32.0);
    let low_t_ha = (estimated_yield_t_ha * (1.0 - uncertainty_pct / 100.0)).max(0.0);
    let high_t_ha = estimated_yield_t_ha * (1.0 + uncertainty_pct / 100.0);

    let (crop_load_status, load_recommendation) = if estimated_yield_t_ha <= 0.01 {
        (
            "sem_carga_visivel".to_string(),
            format!(
                "Nenhum {} segmentado neste quadro. Verifique angulo lateral na zona produtiva ou iluminacao.",
                profile.unit_label
            ),
        )
    } else if estimated_yield_t_ha < profile.typical_yield_min_t_ha * 0.75 {
        (
            "baixa".to_string(),
            format!(
                "Carga estimada ({:.2} t/ha) abaixo da faixa tipica de {} ({:.1}-{:.1} t/ha). Ampliar amostragem para >= 5 plantas representativas.",
                estimated_yield_t_ha, profile.display_name, profile.typical_yield_min_t_ha, profile.typical_yield_max_t_ha
            ),
        )
    } else if estimated_yield_t_ha <= profile.typical_yield_max_t_ha {
        (
            "equilibrada".to_string(),
            format!(
                "Carga produtiva equilibrada para {} ({:.1} {}/planta, {:.2} kg/planta). Manter manejo nutricional e hídrico.",
                profile.display_name, clusters_per_plant, profile.unit_label, kg_per_plant
            ),
        )
    } else if estimated_yield_t_ha <= profile.typical_yield_max_t_ha * 1.25 {
        (
            "alta".to_string(),
            format!(
                "Carga acima da referencia de {} ({:.2} t/ha vs teto {:.1} t/ha). Avaliar raleio seletivo de {} para preservar Brix/calibre.",
                profile.display_name, estimated_yield_t_ha, profile.typical_yield_max_t_ha, profile.unit_label
            ),
        )
    } else {
        (
            "sobrecarga".to_string(),
            format!(
                "Sobrecarga produtiva estimada ({:.2} t/ha). Priorizar raleio tecnico de {} e checar fator de oclusao/plantas no quadro.",
                estimated_yield_t_ha, profile.unit_label
            ),
        )
    };

    // Severidade foliar normalizada pelo dossel visivel (area lesionada / area foliar total visivel)
    let lesion_clamped = image_lesion_coverage_pct.clamp(0.0, 100.0);
    let canopy_clamped = green_canopy_coverage_pct.clamp(0.0, 100.0);
    let foliar_area_total = lesion_clamped + canopy_clamped;
    let canopy_severity_pct = if lesion_clamped <= 0.0 {
        0.0
    } else if foliar_area_total > 0.05 {
        ((lesion_clamped / foliar_area_total) * 100.0).clamp(0.0, 100.0)
    } else {
        lesion_clamped
    };

    let hb = classify_horsfall_barratt_grade(canopy_severity_pct);
    let action_threshold_reached = hb.grade >= 4;
    let dominant_pathogen_focus = if parcel.crop_type == "maca" {
        "Sarna da macieira (Venturia inaequalis) / Mancha foliar de Glomerella".to_string()
    } else {
        "Míldio da videira (Plasmopara viticola) / Oidio / Antracnose".to_string()
    };

    let hb_recommendation = match hb.grade {
        1 => "Folhagem assintomatica (HB Grau 1). Manter monitoramento preventivo semanal.".to_string(),
        2 | 3 => format!(
            "Severidade baixa (HB Grau {}, {:.2}% no dossel). Inspecionar bordaduras e cruzar com molhamento foliar/Tabela de Mills antes de intervir.",
            hb.grade, canopy_severity_pct
        ),
        4 | 5 => format!(
            "Limiar de ação atingido (HB Grau {}, {:.2}% no dossel). Programar pulverização dirigida (VRA) na próxima janela antideriva para {}.",
            hb.grade, canopy_severity_pct, dominant_pathogen_focus
        ),
        6 | 7 => format!(
            "Severidade alta (HB Grau {}, {:.2}% no dossel). Intervenção fitossanitária prioritaria com verificacao de carência (PHI) e reforco de cobertura foliar.",
            hb.grade, canopy_severity_pct
        ),
        _ => format!(
            "Severidade crítica (HB Grau {}, {:.2}% no dossel). Risco de desfolha severa e perda de maturação; acionar agronomo responsavel imediatamente.",
            hb.grade, canopy_severity_pct
        ),
    };

    Ok(VisionAgronomicAnalytics {
        yield_estimate: VisionYieldEstimate {
            parcel_id: parcel.id.clone(),
            cultivar: parcel.cultivar.clone(),
            calibration_profile: profile.cultivar_key,
            crop_type: parcel.crop_type.clone(),
            training_system: parcel.training_system.clone(),
            unit_label: profile.unit_label,
            detected_units,
            plants_in_frame: round2(plants_in_frame),
            visible_units_per_plant: round2(visible_units_per_plant),
            base_occlusion_factor: round3(base_occlusion_factor),
            canopy_occlusion_multiplier: round3(canopy_occlusion_multiplier),
            effective_occlusion_factor: round3(effective_occlusion_factor),
            clusters_per_plant: round2(clusters_per_plant),
            avg_unit_weight_g: round2(avg_unit_weight_g),
            kg_per_plant: round3(kg_per_plant),
            plants_per_ha: round2(plants_per_ha),
            estimated_yield_t_ha: round2(estimated_yield_t_ha),
            estimated_total_tons: round2(estimated_total_tons),
            parcel_baseline_t_ha: round2(baseline),
            delta_vs_baseline_t_ha: round2(delta_vs_baseline_t_ha),
            delta_vs_baseline_pct: round2(delta_vs_baseline_pct),
            typical_range_t_ha: [profile.typical_yield_min_t_ha, profile.typical_yield_max_t_ha],
            crop_load_status,
            load_recommendation,
            confidence_interval: YieldConfidenceInterval {
                low_t_ha: round2(low_t_ha),
                high_t_ha: round2(high_t_ha),
                uncertainty_pct: round2(uncertainty_pct),
                basis: if onnx_neural_used {
                    "ONNX Runtime YOLOv8 + calibracao por cultivar e oclusao".into()
                } else {
                    "Segmentacao nativa Rust + calibracao por cultivar e oclusao".into()
                },
            },
        },
        foliar_severity: HorsfallBarrattAssessment {
            grade: hb.grade,
            range_label: hb.range_label,
            midpoint_pct: hb.midpoint_pct,
            severity_class: hb.severity_class,
            action_threshold_reached,
            image_lesion_coverage_pct: round2(lesion_clamped),
            green_canopy_coverage_pct: round2(canopy_clamped),
            canopy_severity_pct: round2(canopy_severity_pct),
            lesion_spots_detected,
            dominant_pathogen_focus,
            recommendation: hb_recommendation,
        },
        mean_detection_confidence: round3(mean_detection_confidence.clamp(0.0, 1.0)),
        onnx_neural_used,
    })
}

/// Extrai metricas do payload bruto de `onnx_engine::analyze_with_onnx_or_fallback` ou `vision::analyze_image_bytes`
/// e computa `VisionAgronomicAnalytics`.
pub fn compute_analytics_from_vision_payload(
    parcel: &Parcel,
    payload: &Value,
    onnx_neural_used: bool,
    overrides: &VisionCalibrationOverrides,
) -> Result<VisionAgronomicAnalytics, String> {
    let detected_units = payload
        .get("clusters_or_fruits_detected")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as usize;
    let lesion_spots = payload
        .get("lesion_spots_detected")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as usize;
    let image_lesion_pct = payload
        .get("coverage_pct")
        .and_then(|c| c.get("foliar_lesions"))
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let green_canopy_pct = payload
        .get("coverage_pct")
        .and_then(|c| c.get("green_canopy"))
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);

    let mean_conf = payload
        .get("detections")
        .and_then(|d| d.as_array())
        .map(|arr| {
            let mut sum = 0.0;
            let mut cnt = 0usize;
            for item in arr {
                if let Some(c) = item.get("confidence").and_then(|v| v.as_f64()) {
                    sum += c;
                    cnt += 1;
                }
            }
            if cnt > 0 { sum / cnt as f64 } else { 0.80 }
        })
        .unwrap_or(0.80);

    compute_vision_agronomic_analytics(
        parcel,
        detected_units,
        lesion_spots,
        image_lesion_pct,
        green_canopy_pct,
        mean_conf,
        onnx_neural_used,
        overrides,
    )
}

/// Constroi o relatorio temporal e comparativo multi-parcela para `GET /api/v1/vision/history`.
pub fn build_vision_history_report(
    logs_desc: Vec<VisionLogOut>,
    parcels: &[Parcel],
    parcel_filter: Option<String>,
    property_filter: Option<String>,
    limit: usize,
) -> VisionHistoryReport {
    let parcel_map: HashMap<&str, &Parcel> = parcels.iter().map(|p| (p.id.as_str(), p)).collect();

    // Agrupar logs por parcela em ordem deterministica (BTreeMap por parcel_id)
    let mut grouped: BTreeMap<String, Vec<&VisionLogOut>> = BTreeMap::new();
    for log in &logs_desc {
        grouped.entry(log.parcel_id.clone()).or_default().push(log);
    }

    let mut parcel_trends: Vec<ParcelVisionTrend> = Vec::new();
    for (pid, mut entries) in grouped {
        // Ordenar cronologicamente (do mais antigo ao mais recente) usando analyzed_at e id
        entries.sort_by(|a, b| a.analyzed_at.cmp(&b.analyzed_at).then_with(|| a.id.cmp(&b.id)));
        let Some(latest) = entries.last().copied() else {
            continue;
        };
        let first = entries.first().copied().unwrap_or(latest);
        let p_opt = parcel_map.get(pid.as_str()).copied();

        let parcel_code = p_opt.map(|p| p.code.clone()).unwrap_or_else(|| pid.to_uppercase());
        let parcel_name = p_opt.map(|p| p.name.clone()).unwrap_or_else(|| format!("Parcela {pid}"));
        let crop_type = p_opt.map(|p| p.crop_type.clone()).unwrap_or_else(|| "uva".into());
        let cultivar = p_opt
            .map(|p| p.cultivar.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| latest.cultivar.clone());
        let area_ha = p_opt.map(|p| p.area_ha).unwrap_or(1.0);
        let baseline_yield = p_opt.map(|p| p.estimated_yield_t_ha).unwrap_or(0.0);

        let yield_delta_vs_baseline_pct = if baseline_yield > 0.01 {
            round2(((latest.estimated_yield_t_ha - baseline_yield) / baseline_yield) * 100.0)
        } else {
            0.0
        };

        let yield_trend_t_ha = round2(latest.estimated_yield_t_ha - first.estimated_yield_t_ha);
        let yield_trend_direction = if entries.len() < 2 {
            "amostra_unica".to_string()
        } else if yield_trend_t_ha > 0.25 {
            "alta".to_string()
        } else if yield_trend_t_ha < -0.25 {
            "queda".to_string()
        } else {
            "estavel".to_string()
        };

        let severity_trend_pct = round2(latest.canopy_severity_pct - first.canopy_severity_pct);
        let severity_trend_direction = if entries.len() < 2 {
            "amostra_unica".to_string()
        } else if severity_trend_pct > 0.5 {
            "agravamento".to_string()
        } else if severity_trend_pct < -0.5 {
            "melhora".to_string()
        } else {
            "estavel".to_string()
        };

        let max_hb_grade = entries
            .iter()
            .map(|e| e.horsfall_barratt_grade.clamp(1, 12))
            .max()
            .unwrap_or(1);

        let avg_elapsed_ms = round2(
            entries.iter().map(|e| e.elapsed_ms).sum::<f64>() / entries.len().max(1) as f64,
        );

        let sparkline_points = entries
            .iter()
            .map(|e| VisionSparklinePoint {
                log_id: e.id,
                analyzed_at: e.analyzed_at.clone(),
                clusters_detected: e.clusters_detected,
                clusters_per_plant: round2(e.clusters_per_plant),
                kg_per_plant: round3(e.kg_per_plant),
                estimated_yield_t_ha: round2(e.estimated_yield_t_ha),
                canopy_severity_pct: round2(e.canopy_severity_pct),
                horsfall_barratt_grade: e.horsfall_barratt_grade.clamp(1, 12),
                engine: e.engine.clone(),
            })
            .collect();

        parcel_trends.push(ParcelVisionTrend {
            parcel_id: pid,
            parcel_code,
            parcel_name,
            crop_type,
            cultivar,
            area_ha: round2(area_ha),
            inspections_count: entries.len(),
            latest_analyzed_at: latest.analyzed_at.clone(),
            latest_clusters_detected: latest.clusters_detected,
            latest_clusters_per_plant: round2(latest.clusters_per_plant),
            latest_kg_per_plant: round3(latest.kg_per_plant),
            latest_yield_t_ha: round2(latest.estimated_yield_t_ha),
            baseline_yield_t_ha: round2(baseline_yield),
            yield_delta_vs_baseline_pct,
            yield_trend_t_ha,
            yield_trend_direction,
            latest_hb_grade: latest.horsfall_barratt_grade.clamp(1, 12),
            latest_hb_label: latest.horsfall_barratt_label.clone(),
            latest_severity_class: latest.severity_class.clone(),
            latest_canopy_severity_pct: round2(latest.canopy_severity_pct),
            max_hb_grade,
            severity_trend_pct,
            severity_trend_direction,
            avg_elapsed_ms,
            sparkline_points,
        });
    }

    let parcels_inspected = parcel_trends.len();
    let mean_yield_t_ha = if parcels_inspected > 0 {
        round2(
            parcel_trends.iter().map(|t| t.latest_yield_t_ha).sum::<f64>()
                / parcels_inspected as f64,
        )
    } else {
        0.0
    };
    let mean_canopy_severity_pct = if parcels_inspected > 0 {
        round2(
            parcel_trends
                .iter()
                .map(|t| t.latest_canopy_severity_pct)
                .sum::<f64>()
                / parcels_inspected as f64,
        )
    } else {
        0.0
    };
    let parcels_above_action_threshold = parcel_trends
        .iter()
        .filter(|t| t.latest_hb_grade >= 4)
        .count();

    let mut by_sev = parcel_trends.clone();
    by_sev.sort_by(|a, b| {
        b.latest_hb_grade
            .cmp(&a.latest_hb_grade)
            .then_with(|| b.latest_canopy_severity_pct.total_cmp(&a.latest_canopy_severity_pct))
            .then_with(|| a.parcel_id.cmp(&b.parcel_id))
    });
    let ranking_by_severity: Vec<String> = by_sev.iter().map(|t| t.parcel_id.clone()).collect();
    let highest_severity_parcel_id = by_sev.first().map(|t| t.parcel_id.clone());
    let highest_severity_hb_grade = by_sev.first().map(|t| t.latest_hb_grade);

    let mut by_yield = parcel_trends.clone();
    by_yield.sort_by(|a, b| {
        b.latest_yield_t_ha
            .total_cmp(&a.latest_yield_t_ha)
            .then_with(|| a.parcel_id.cmp(&b.parcel_id))
    });
    let ranking_by_yield_t_ha: Vec<String> = by_yield.iter().map(|t| t.parcel_id.clone()).collect();
    let highest_yield_parcel_id = by_yield.first().map(|t| t.parcel_id.clone());
    let highest_yield_t_ha = by_yield.first().map(|t| t.latest_yield_t_ha);

    let lowest_baseline_ratio_parcel_id = parcel_trends
        .iter()
        .filter(|t| t.baseline_yield_t_ha > 0.01)
        .min_by(|a, b| a.yield_delta_vs_baseline_pct.total_cmp(&b.yield_delta_vs_baseline_pct))
        .map(|t| t.parcel_id.clone());

    let total_inspections = logs_desc.len();
    VisionHistoryReport {
        parcel_filter,
        property_filter,
        limit,
        total_inspections,
        items: logs_desc,
        parcel_trends,
        comparative_summary: VisionComparativeSummary {
            parcels_inspected,
            total_inspections,
            mean_yield_t_ha,
            mean_canopy_severity_pct,
            parcels_above_action_threshold,
            highest_severity_parcel_id,
            highest_severity_hb_grade,
            highest_yield_parcel_id,
            highest_yield_t_ha,
            lowest_baseline_ratio_parcel_id,
            ranking_by_severity,
            ranking_by_yield_t_ha,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_parcel(id: &str, crop: &str, cultivar: &str, training: &str, baseline: f64) -> Parcel {
        Parcel {
            id: id.into(),
            property_id: "prop-vacaria-01".into(),
            code: id.to_uppercase(),
            name: format!("Parcela {id} {cultivar}"),
            crop_type: crop.into(),
            cultivar: cultivar.into(),
            area_ha: 4.5,
            altitude_m: 970,
            training_system: training.into(),
            chilling_hours_req: 350,
            ndvi_current: 0.72,
            ndre_current: 0.51,
            disease_pct: 4.0,
            clusters_3d_est: 15000,
            estimated_yield_t_ha: baseline,
            maturity_stage: 3,
            maturity_total_stages: 5,
            recommended_action: "Monitoramento".into(),
            geometry: json!({}),
            bbox: vec![],
        }
    }

    #[test]
    fn horsfall_barratt_all_12_grades_boundaries_exact() {
        let cases: &[(f64, u8, f64, &str)] = &[
            (0.0, 1, 0.0, "sadio"),
            (0.01, 2, 1.5, "baixo"),
            (3.0, 2, 1.5, "baixo"),
            (3.01, 3, 4.5, "baixo"),
            (6.0, 3, 4.5, "baixo"),
            (6.01, 4, 9.0, "moderado"),
            (12.0, 4, 9.0, "moderado"),
            (12.5, 5, 18.5, "moderado"),
            (25.0, 5, 18.5, "moderado"),
            (25.5, 6, 37.5, "alto"),
            (50.0, 6, 37.5, "alto"),
            (50.1, 7, 62.5, "alto"),
            (75.0, 7, 62.5, "alto"),
            (75.1, 8, 81.5, "critico"),
            (88.0, 8, 81.5, "critico"),
            (88.5, 9, 91.0, "critico"),
            (94.0, 9, 91.0, "critico"),
            (94.5, 10, 95.5, "critico"),
            (97.0, 10, 95.5, "critico"),
            (97.5, 11, 98.5, "critico"),
            (99.9, 11, 98.5, "critico"),
            (100.0, 12, 100.0, "critico"),
        ];

        for &(sev, exp_grade, exp_mid, exp_class) in cases {
            let entry = classify_horsfall_barratt_grade(sev);
            assert_eq!(entry.grade, exp_grade, "Falha HB para severidade {sev}%");
            assert!((entry.midpoint_pct - exp_mid).abs() < 1e-6);
            assert_eq!(entry.severity_class, exp_class);
        }
    }

    #[test]
    fn yield_conversion_calibrated_for_chardonnay_and_gala() {
        // Chardonnay: 15 cachos visiveis em 1 planta, oclusao 1.38 -> 20.7 cachos/planta
        // 20.7 * 148g = 3.0636 kg/planta * 3333 pl/ha = 10.21 t/ha (dentro da faixa tipica 7.5-13.5)
        let p1 = sample_parcel("p1", "uva", "Chardonnay", "Espaldeira vertical (VSP)", 9.8);
        let analytics = compute_vision_agronomic_analytics(
            &p1,
            15,
            1,
            2.4,
            32.0,
            0.88,
            true,
            &VisionCalibrationOverrides::default(),
        )
        .unwrap();

        assert_eq!(analytics.yield_estimate.calibration_profile, "chardonnay");
        assert!((analytics.yield_estimate.clusters_per_plant - 20.7).abs() < 0.05);
        assert!((analytics.yield_estimate.kg_per_plant - 3.064).abs() < 0.01);
        assert!((analytics.yield_estimate.estimated_yield_t_ha - 10.21).abs() < 0.05);
        assert_eq!(analytics.yield_estimate.crop_load_status, "equilibrada");
        // Severidade normalizada no dossel = 2.4 / (2.4 + 32.0) * 100 = 6.98% -> HB Grau 4
        assert!((analytics.foliar_severity.canopy_severity_pct - 6.98).abs() < 0.05);
        assert_eq!(analytics.foliar_severity.grade, 4);
        assert!(analytics.foliar_severity.action_threshold_reached);

        // Maca Gala: 55 frutos visiveis em 1 planta, oclusao 2.15 -> 118.25 frutos/planta
        // 118.25 * 145g = 17.146 kg/planta * 2500 pl/ha = 42.87 t/ha
        let p4 = sample_parcel("p4", "maca", "Gala", "Lider central adensado", 42.5);
        let gala = compute_vision_agronomic_analytics(
            &p4,
            55,
            0,
            0.0,
            40.0,
            0.90,
            false,
            &VisionCalibrationOverrides::default(),
        )
        .unwrap();
        assert_eq!(gala.yield_estimate.unit_label, "frutos");
        assert!((gala.yield_estimate.estimated_yield_t_ha - 42.87).abs() < 0.1);
        assert_eq!(gala.foliar_severity.grade, 1);
        assert!(!gala.foliar_severity.action_threshold_reached);
    }

    #[test]
    fn calibration_overrides_validate_physical_bounds() {
        let p = sample_parcel("p2", "uva", "Cabernet Sauvignon", "Espaldeira vertical (VSP)", 8.9);
        assert!(compute_vision_agronomic_analytics(
            &p,
            10,
            0,
            0.0,
            30.0,
            0.8,
            false,
            &VisionCalibrationOverrides {
                plants_in_frame: Some(0.0),
                ..Default::default()
            }
        )
        .is_err());

        assert!(compute_vision_agronomic_analytics(
            &p,
            10,
            0,
            0.0,
            30.0,
            0.8,
            false,
            &VisionCalibrationOverrides {
                occlusion_factor: Some(7.5),
                ..Default::default()
            }
        )
        .is_err());

        assert!(compute_vision_agronomic_analytics(
            &p,
            10,
            0,
            0.0,
            30.0,
            0.8,
            false,
            &VisionCalibrationOverrides {
                plants_per_ha: Some(50.0),
                ..Default::default()
            }
        )
        .is_err());
    }

    #[test]
    fn history_report_computes_temporal_trends_and_comparative_ranking() {
        let p1 = sample_parcel("p1", "uva", "Chardonnay", "Espaldeira vertical (VSP)", 9.8);
        let p3 = sample_parcel("p3", "uva", "Syrah", "Espaldeira vertical (VSP)", 6.7);

        let logs_desc = vec![
            VisionLogOut {
                id: 3,
                parcel_id: "p3".into(),
                analyzed_at: "2026-12-05T02:00:00Z".into(),
                engine: "rust_native".into(),
                clusters_detected: 10,
                lesion_pct: 4.5,
                elapsed_ms: 1.8,
                cultivar: "Syrah".into(),
                plants_in_frame: 1.0,
                clusters_per_plant: 13.5,
                kg_per_plant: 2.228,
                estimated_yield_t_ha: 6.75,
                canopy_severity_pct: 15.0,
                horsfall_barratt_grade: 5,
                horsfall_barratt_label: ">12% - 25% (Moderado-baixo)".into(),
                severity_class: "moderado".into(),
                canopy_coverage_pct: 25.5,
                lesion_spots_detected: 3,
                execution_provider: "rust_native_image_cc_fallback".into(),
            },
            VisionLogOut {
                id: 2,
                parcel_id: "p3".into(),
                analyzed_at: "2026-11-28T02:00:00Z".into(),
                engine: "rust_native".into(),
                clusters_detected: 12,
                lesion_pct: 2.0,
                elapsed_ms: 1.9,
                cultivar: "Syrah".into(),
                plants_in_frame: 1.0,
                clusters_per_plant: 16.2,
                kg_per_plant: 2.673,
                estimated_yield_t_ha: 8.10,
                canopy_severity_pct: 6.2,
                horsfall_barratt_grade: 4,
                horsfall_barratt_label: ">6% - 12% (Leve)".into(),
                severity_class: "moderado".into(),
                canopy_coverage_pct: 30.0,
                lesion_spots_detected: 1,
                execution_provider: "rust_native_image_cc_fallback".into(),
            },
            VisionLogOut {
                id: 1,
                parcel_id: "p1".into(),
                analyzed_at: "2026-12-04T02:00:00Z".into(),
                engine: "ort_yolov8".into(),
                clusters_detected: 15,
                lesion_pct: 0.4,
                elapsed_ms: 0.9,
                cultivar: "Chardonnay".into(),
                plants_in_frame: 1.0,
                clusters_per_plant: 20.7,
                kg_per_plant: 3.064,
                estimated_yield_t_ha: 10.21,
                canopy_severity_pct: 1.1,
                horsfall_barratt_grade: 2,
                horsfall_barratt_label: ">0% - 3% (Traco)".into(),
                severity_class: "baixo".into(),
                canopy_coverage_pct: 35.0,
                lesion_spots_detected: 1,
                execution_provider: "CPUExecutionProvider".into(),
            },
        ];

        let report = build_vision_history_report(logs_desc, &[p1, p3], None, None, 50);
        assert_eq!(report.total_inspections, 3);
        assert_eq!(report.comparative_summary.parcels_inspected, 2);
        assert_eq!(report.comparative_summary.highest_severity_parcel_id.as_deref(), Some("p3"));
        assert_eq!(report.comparative_summary.highest_severity_hb_grade, Some(5));
        assert_eq!(report.comparative_summary.highest_yield_parcel_id.as_deref(), Some("p1"));
        assert_eq!(report.comparative_summary.parcels_above_action_threshold, 1);

        let p3_trend = report.parcel_trends.iter().find(|t| t.parcel_id == "p3").unwrap();
        assert_eq!(p3_trend.inspections_count, 2);
        assert_eq!(p3_trend.severity_trend_direction, "agravamento");
        assert_eq!(p3_trend.yield_trend_direction, "queda");
        assert!((p3_trend.severity_trend_pct - 8.8).abs() < 0.05);
        assert_eq!(p3_trend.sparkline_points.len(), 2);
    }
}
