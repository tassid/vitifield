use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::Instant;

use image::{ImageFormat, Rgb, RgbImage};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::config::AppConfig;
use crate::services::vision::{
    self, LetterboxMeta, YoloDetection,
};

#[cfg(feature = "onnx")]
use std::sync::{Mutex, OnceLock};
#[cfg(feature = "onnx")]
use std::time::SystemTime;

/// Configuracao de decodificacao da saida bruta do YOLOv8 (`[1, 5, 8400]` ou `[1, 4+C, N]`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OnnxDecodeConfig {
    pub conf_threshold: f32,
    pub iou_threshold: f32,
    pub max_detections: usize,
    pub input_size: u32,
    pub class_labels: Vec<String>,
}

impl Default for OnnxDecodeConfig {
    fn default() -> Self {
        Self {
            conf_threshold: 0.25,
            iou_threshold: 0.45,
            max_detections: 300,
            input_size: 640,
            class_labels: vec![
                "cacho_ou_fruto".to_string(),
                "sintoma_foliar_ou_lesao".to_string(),
            ],
        }
    }
}

impl OnnxDecodeConfig {
    pub fn from_app_config(
        cfg: &AppConfig,
        conf_override: Option<f32>,
        iou_override: Option<f32>,
    ) -> Result<Self, String> {
        let conf = conf_override.unwrap_or(cfg.onnx_conf_threshold);
        let iou = iou_override.unwrap_or(cfg.onnx_iou_threshold);
        if !conf.is_finite() || !(0.01..=0.99).contains(&conf) {
            return Err("Parametro 'conf' invalido: use um valor entre 0.01 e 0.99.".to_string());
        }
        if !iou.is_finite() || !(0.05..=0.95).contains(&iou) {
            return Err("Parametro 'iou' invalido: use um valor entre 0.05 e 0.95.".to_string());
        }
        Ok(Self {
            conf_threshold: conf,
            iou_threshold: iou,
            ..Self::default()
        })
    }

    pub fn label_for_class(&self, class_id: usize) -> String {
        self.class_labels
            .get(class_id)
            .cloned()
            .unwrap_or_else(|| format!("classe_{class_id}"))
    }
}

/// Resumo serializavel da transformacao *letterbox* usada no pre-processamento 640x640.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LetterboxSummary {
    pub input_size: u32,
    pub scale: f32,
    pub pad_x: u32,
    pub pad_y: u32,
    pub orig_w: u32,
    pub orig_h: u32,
}

impl From<&LetterboxMeta> for LetterboxSummary {
    fn from(m: &LetterboxMeta) -> Self {
        Self {
            input_size: 640,
            scale: (m.scale * 10000.0).round() / 10000.0,
            pad_x: m.pad_x,
            pad_y: m.pad_y,
            orig_w: m.orig_w,
            orig_h: m.orig_h,
        }
    }
}

/// Deteccao individual decodificada do tensor YOLOv8 apos reversao de *letterbox* e `nms_iou`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OnnxDecodedDetection {
    pub track_3d_id: String,
    pub class_id: usize,
    pub label: String,
    pub confidence: f64,
    pub bbox_px: [u32; 4],
    pub bbox_norm: [f64; 4],
    pub area_px: u32,
    pub raw_box_640: [f32; 4],
}

/// Resultado detalhado do decodificador YOLOv8 `[1, 4+C, N]`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OnnxDecodeOutput {
    pub detections: Vec<OnnxDecodedDetection>,
    pub candidates_before_nms: usize,
    pub suppressed_by_nms: usize,
    pub tensor_shape: [usize; 3],
    pub num_classes: usize,
    pub num_anchors: usize,
    pub layout: String,
    pub conf_threshold: f32,
    pub iou_threshold: f32,
    pub letterbox: LetterboxSummary,
    pub decode_ms: f64,
}

/// Metadados extraidos do arquivo `.onnx` via parser protobuf `onnx.ModelProto` em Rust puro.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OnnxFileInspection {
    pub exists: bool,
    pub size_bytes: Option<u64>,
    pub sha256_prefix: Option<String>,
    pub header_valid: bool,
    pub ir_version: Option<u64>,
    pub producer_name: Option<String>,
    pub producer_version: Option<String>,
    pub domain: Option<String>,
    pub model_version: Option<u64>,
    pub has_graph: bool,
    pub validation_note: String,
}

/// Diagnostico completo do motor neural ONNX Runtime / CoreML (Apple Silicon).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OnnxRuntimeStatus {
    pub compiled_with_onnx_feature: bool,
    pub compiled_with_coreml_feature: bool,
    pub apple_silicon_host: bool,
    pub target_arch: String,
    pub target_os: String,
    pub execution_provider_active: String,
    pub execution_providers_supported: Vec<String>,
    pub model_path: String,
    pub model_exists: bool,
    pub model_size_bytes: Option<u64>,
    pub model_sha256_prefix: Option<String>,
    pub model_onnx_header_valid: bool,
    pub onnx_ir_version: Option<u64>,
    pub onnx_producer: Option<String>,
    pub dylib_path_resolved: Option<String>,
    pub session_ready: bool,
    pub session_error: Option<String>,
    pub fallback_active: bool,
    pub fallback_engine: String,
    pub default_conf_threshold: f32,
    pub default_iou_threshold: f32,
    pub decoder_supported_shapes: Vec<String>,
    pub recommended_build_command: String,
}

/// Entrada estruturada para o endpoint `POST /api/v1/vision/onnx/decode-test`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct YoloSyntheticBoxSpec {
    pub cx: f32,
    pub cy: f32,
    pub w: f32,
    pub h: f32,
    pub confidence: f32,
    #[serde(default)]
    pub class_id: usize,
    #[serde(default)]
    pub anchor_index: Option<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OnnxDecodeTestRequest {
    #[serde(default = "def_parcel_id")]
    pub parcel_id: String,
    #[serde(default = "def_orig_w")]
    pub orig_w: u32,
    #[serde(default = "def_orig_h")]
    pub orig_h: u32,
    #[serde(default = "def_num_classes")]
    pub num_classes: usize,
    #[serde(default = "def_num_anchors")]
    pub num_anchors: usize,
    #[serde(default)]
    pub transposed: bool,
    #[serde(default)]
    pub conf_threshold: Option<f32>,
    #[serde(default)]
    pub iou_threshold: Option<f32>,
    #[serde(default)]
    pub boxes: Vec<YoloSyntheticBoxSpec>,
}

fn def_parcel_id() -> String {
    "p2".to_string()
}
fn def_orig_w() -> u32 {
    640
}
fn def_orig_h() -> u32 {
    360
}
fn def_num_classes() -> usize {
    1
}
fn def_num_anchors() -> usize {
    8400
}

/// Resultado unificado da execucao de visao computacional (ONNX neural real ou fallback transparente).
#[derive(Clone, Debug)]
pub struct VisionExecutionOutcome {
    pub payload: Value,
    pub onnx_used: bool,
    pub fallback_used: bool,
    pub execution_provider: String,
}

// ============================================================================
// 1. Geometria Letterbox e Decodificador Completo YOLOv8 [1, 5, 8400] / [1, 4+C, N]
// ============================================================================

/// Calcula metadados de *letterbox* 640x640 identicos a `vision::prepare_yolo_tensor_640`
/// sem precisar decodificar pixels da imagem (util para testes e validacao remota).
pub fn compute_letterbox_meta(orig_w: u32, orig_h: u32, target: u32) -> Result<LetterboxMeta, String> {
    if orig_w == 0 || orig_h == 0 {
        return Err("Dimensoes originais da imagem devem ser maiores que zero.".to_string());
    }
    if !(32..=4096).contains(&target) {
        return Err("Tamanho de entrada alvo (target) deve estar entre 32 e 4096 pixels.".to_string());
    }
    let scale = (target as f32 / orig_w as f32).min(target as f32 / orig_h as f32);
    let new_w = ((orig_w as f32 * scale).round() as u32).clamp(1, target);
    let new_h = ((orig_h as f32 * scale).round() as u32).clamp(1, target);
    let pad_x = (target - new_w) / 2;
    let pad_y = (target - new_h) / 2;
    Ok(LetterboxMeta {
        scale,
        pad_x,
        pad_y,
        orig_w,
        orig_h,
    })
}

/// Reverte uma caixa `(cx, cy, w, h)` no espaco do tensor de entrada (ex.: 640x640)
/// de volta para `[x1, y1, x2, y2]` em pixels da imagem original, removendo `pad_x`, `pad_y`
/// e dividindo por `scale`, com clamp seguro aos limites `[0, orig_w]` e `[0, orig_h]`.
pub fn unletterbox_box(
    cx: f32,
    cy: f32,
    w: f32,
    h: f32,
    meta: &LetterboxMeta,
    input_size: u32,
) -> Option<[f32; 4]> {
    if !cx.is_finite() || !cy.is_finite() || !w.is_finite() || !h.is_finite() {
        return None;
    }
    if w <= 0.0 || h <= 0.0 || meta.scale <= 0.0 || meta.orig_w == 0 || meta.orig_h == 0 {
        return None;
    }

    // Alguns modelos exportados emitem coordenadas normalizadas [0, 1] em vez de pixels [0, input_size].
    // Detectamos somente quando todos os 4 valores estao em [0, 1.001] e a largura/altura nao representa 1px.
    let (cx_px, cy_px, w_px, h_px) = if cx <= 1.001 && cy <= 1.001 && w <= 1.001 && h <= 1.001 {
        let s = input_size as f32;
        (cx * s, cy * s, w * s, h * s)
    } else {
        (cx, cy, w, h)
    };

    let half_w = w_px * 0.5;
    let half_h = h_px * 0.5;

    let x1_in = cx_px - half_w;
    let y1_in = cy_px - half_h;
    let x2_in = cx_px + half_w;
    let y2_in = cy_px + half_h;

    let orig_wf = meta.orig_w as f32;
    let orig_hf = meta.orig_h as f32;
    let px = meta.pad_x as f32;
    let py = meta.pad_y as f32;

    let x1 = ((x1_in - px) / meta.scale).clamp(0.0, orig_wf);
    let y1 = ((y1_in - py) / meta.scale).clamp(0.0, orig_hf);
    let x2 = ((x2_in - px) / meta.scale).clamp(0.0, orig_wf);
    let y2 = ((y2_in - py) / meta.scale).clamp(0.0, orig_hf);

    if (x2 - x1) < 1.0 || (y2 - y1) < 1.0 {
        return None;
    }
    Some([x1, y1, x2, y2])
}

/// Decodifica completamente o tensor bruto de saida do YOLOv8.
///
/// Formatos aceitos:
/// - Padrao Ultralytics ONNX: `[1, 4 + C, N]` (ex.: `[1, 5, 8400]` para WGISD 1 classe ou `[1, 6, 8400]` para 2 classes)
/// - Transposto: `[1, N, 4 + C]` (ex.: `[1, 8400, 5]`)
/// - 2D sem dimensao de batch: `[4 + C, N]`
///
/// Fluxo matematico:
/// 1. Valida dimensoes e comprimento exato do slice.
/// 2. Para cada ancora `a` em `0..N`, encontra `(best_class, best_score)` entre as `C` classes.
/// 3. Filtra `best_score >= conf_threshold` e descarta valores nao-finitos (`NaN`/`Inf`).
/// 4. Reverte o *letterbox* para a resolucao original `orig_w x orig_h`.
/// 5. Aplica `vision::nms_iou` por classe com `iou_threshold` e trunca em `max_detections`.
pub fn decode_yolov8_tensor(
    output: &[f32],
    shape: &[usize],
    meta: &LetterboxMeta,
    cfg: &OnnxDecodeConfig,
    parcel_id: &str,
) -> Result<OnnxDecodeOutput, String> {
    let t0 = Instant::now();

    let (batch, d1, d2) = match shape {
        [b, a, c] => (*b, *a, *c),
        [a, c] => (1usize, *a, *c),
        _ => {
            return Err(format!(
                "Formato de tensor YOLOv8 invalido: esperado [1, 4+C, N] ou [1, N, 4+C], recebido {:?}.",
                shape
            ));
        }
    };

    if batch != 1 {
        return Err(format!(
            "Batch size {batch} nao suportado no decodificador em tempo real (esperado batch=1)."
        ));
    }
    let expected_len = batch
        .checked_mul(d1)
        .and_then(|v| v.checked_mul(d2))
        .ok_or_else(|| "Overflow nas dimensoes do tensor YOLOv8.".to_string())?;
    if output.len() != expected_len {
        return Err(format!(
            "Tamanho do tensor ({}) diverge do shape {:?} (esperado {expected_len} floats).",
            output.len(),
            shape
        ));
    }

    // Heuristica deterministica de layout:
    // Em YOLOv8 padrao, d1 = 4 + C (tipicamente 5..=120) e d2 = N ancoras (tipicamente >= d1, ex. 8400).
    // No layout transposto, d1 = N ancoras e d2 = 4 + C.
    let (channels, num_anchors, transposed) = if d1 >= 5 && d2 >= d1 {
        (d1, d2, false)
    } else if d2 >= 5 && d1 > d2 {
        (d2, d1, true)
    } else {
        return Err(format!(
            "Dimensoes insuficientes para tensor YOLOv8 {:?}: necessario ao menos 5 canais (cx,cy,w,h,conf) e >=1 ancora.",
            shape
        ));
    };

    let num_classes = channels - 4;
    let read_val = |ch: usize, anchor: usize| -> f32 {
        if transposed {
            output[anchor * channels + ch]
        } else {
            output[ch * num_anchors + anchor]
        }
    };

    let mut raw_candidates: Vec<(YoloDetection, [f32; 4])> = Vec::new();

    for anchor in 0..num_anchors {
        let mut best_class = 0usize;
        let mut best_score = f32::NEG_INFINITY;
        for c in 0..num_classes {
            let s = read_val(4 + c, anchor);
            if s.is_finite() && s > best_score {
                best_score = s;
                best_class = c;
            }
        }
        if !best_score.is_finite() || best_score < cfg.conf_threshold {
            continue;
        }
        // Limita confianca caso algum modelo de teste emita valor levemente > 1.0
        let confidence = best_score.clamp(0.0, 1.0);

        let cx = read_val(0, anchor);
        let cy = read_val(1, anchor);
        let bw = read_val(2, anchor);
        let bh = read_val(3, anchor);

        if let Some([x1, y1, x2, y2]) = unletterbox_box(cx, cy, bw, bh, meta, cfg.input_size) {
            raw_candidates.push((
                YoloDetection {
                    x1,
                    y1,
                    x2,
                    y2,
                    confidence,
                    class_id: best_class,
                },
                [cx, cy, bw, bh],
            ));
        }
    }

    let candidates_before_nms = raw_candidates.len();
    let dets_for_nms: Vec<YoloDetection> = raw_candidates.iter().map(|(d, _)| d.clone()).collect();
    let mut kept = vision::nms_iou(dets_for_nms, cfg.iou_threshold);
    kept.truncate(cfg.max_detections);
    let suppressed_by_nms = candidates_before_nms.saturating_sub(kept.len());

    let r4 = |v: f64| (v * 10000.0).round() / 10000.0;
    let r2 = |v: f64| (v * 100.0).round() / 100.0;
    let parcel_tag = parcel_id.to_uppercase();
    let orig_wf = meta.orig_w.max(1) as f64;
    let orig_hf = meta.orig_h.max(1) as f64;

    let mut cluster_idx = 0usize;
    let mut lesion_idx = 0usize;
    let mut decoded: Vec<OnnxDecodedDetection> = Vec::with_capacity(kept.len());

    for det in kept {
        let raw_box = raw_candidates
            .iter()
            .find(|(c, _)| c == &det)
            .map(|(_, raw)| *raw)
            .unwrap_or([0.0, 0.0, 0.0, 0.0]);

        let x0 = (det.x1.floor() as u32).min(meta.orig_w);
        let y0 = (det.y1.floor() as u32).min(meta.orig_h);
        let x1 = (det.x2.ceil() as u32).min(meta.orig_w).max(x0.saturating_add(1).min(meta.orig_w));
        let y1 = (det.y2.ceil() as u32).min(meta.orig_h).max(y0.saturating_add(1).min(meta.orig_h));
        let area_px = x1.saturating_sub(x0).saturating_mul(y1.saturating_sub(y0));
        let label = cfg.label_for_class(det.class_id);

        let track_3d_id = if label.contains("lesao") || det.class_id == 1 {
            lesion_idx += 1;
            format!("LES-{parcel_tag}-{lesion_idx}")
        } else {
            cluster_idx += 1;
            format!("YOLO-{parcel_tag}-{}", 100 + cluster_idx)
        };

        decoded.push(OnnxDecodedDetection {
            track_3d_id,
            class_id: det.class_id,
            label,
            confidence: r2(det.confidence as f64),
            bbox_px: [x0, y0, x1, y1],
            bbox_norm: [
                r4(x0 as f64 / orig_wf),
                r4(y0 as f64 / orig_hf),
                r4(x1 as f64 / orig_wf),
                r4(y1 as f64 / orig_hf),
            ],
            area_px,
            raw_box_640: [
                (raw_box[0] * 100.0).round() / 100.0,
                (raw_box[1] * 100.0).round() / 100.0,
                (raw_box[2] * 100.0).round() / 100.0,
                (raw_box[3] * 100.0).round() / 100.0,
            ],
        });
    }

    let decode_ms = ((t0.elapsed().as_secs_f64() * 1000.0) * 1000.0).round() / 1000.0;

    Ok(OnnxDecodeOutput {
        detections: decoded,
        candidates_before_nms,
        suppressed_by_nms,
        tensor_shape: [batch, d1, d2],
        num_classes,
        num_anchors,
        layout: if transposed {
            "hwc_transposed".to_string()
        } else {
            "chw_yolov8".to_string()
        },
        conf_threshold: cfg.conf_threshold,
        iou_threshold: cfg.iou_threshold,
        letterbox: LetterboxSummary::from(meta),
        decode_ms,
    })
}

/// Constroi um tensor YOLOv8 sintetico `[1, 4+C, N]` (ou transposto `[1, N, 4+C]`)
/// populado com caixas especificadas para validacao e testes de decodificacao.
pub fn build_synthetic_yolov8_tensor(
    num_classes: usize,
    num_anchors: usize,
    transposed: bool,
    boxes: &[YoloSyntheticBoxSpec],
) -> Result<(Vec<f32>, [usize; 3]), String> {
    if !(1..=80).contains(&num_classes) {
        return Err("num_classes deve estar entre 1 e 80.".to_string());
    }
    if !(1..=33600).contains(&num_anchors) {
        return Err("num_anchors deve estar entre 1 e 33600.".to_string());
    }
    let channels = 4 + num_classes;
    let total = channels
        .checked_mul(num_anchors)
        .ok_or_else(|| "Overflow no tamanho do tensor sintetico.".to_string())?;
    let mut data = vec![0.0f32; total];

    let mut set_val = |ch: usize, anchor: usize, val: f32| {
        if transposed {
            data[anchor * channels + ch] = val;
        } else {
            data[ch * num_anchors + anchor] = val;
        }
    };

    for (idx, b) in boxes.iter().enumerate() {
        let anchor = b.anchor_index.unwrap_or(idx * 17 + 42);
        if anchor >= num_anchors {
            return Err(format!(
                "anchor_index {anchor} excede num_anchors ({num_anchors})."
            ));
        }
        if b.class_id >= num_classes {
            return Err(format!(
                "class_id {} invalido para num_classes={num_classes}.",
                b.class_id
            ));
        }
        set_val(0, anchor, b.cx);
        set_val(1, anchor, b.cy);
        set_val(2, anchor, b.w);
        set_val(3, anchor, b.h);
        set_val(4 + b.class_id, anchor, b.confidence);
    }

    let shape = if transposed {
        [1, num_anchors, channels]
    } else {
        [1, channels, num_anchors]
    };
    Ok((data, shape))
}

/// Caixas padrao para o auto-teste do decodificador YOLOv8 `[1, 5, 8400]` em imagem 640x360
/// (3 cachos principais + 1 caixa duplicada sobreposta para exercitar NMS IoU + 1 ruido abaixo do limiar).
pub fn default_smoke_yolov8_boxes() -> Vec<YoloSyntheticBoxSpec> {
    vec![
        // Imagem 640x360 com letterbox 640x640 tem scale=1.0, pad_x=0, pad_y=140.
        // Cacho 1 em (150, 160) original -> cy_640 = 160 + 140 = 300
        YoloSyntheticBoxSpec {
            cx: 150.0,
            cy: 300.0,
            w: 66.0,
            h: 64.0,
            confidence: 0.93,
            class_id: 0,
            anchor_index: Some(120),
        },
        // Duplicata sobreposta ao Cacho 1 (IoU ~0.82 > 0.45 -> deve ser suprimida pelo NMS)
        YoloSyntheticBoxSpec {
            cx: 153.0,
            cy: 302.0,
            w: 64.0,
            h: 62.0,
            confidence: 0.78,
            class_id: 0,
            anchor_index: Some(121),
        },
        // Cacho 2 em (315, 170) original -> cy_640 = 310
        YoloSyntheticBoxSpec {
            cx: 315.0,
            cy: 310.0,
            w: 68.0,
            h: 64.0,
            confidence: 0.89,
            class_id: 0,
            anchor_index: Some(2048),
        },
        // Cacho 3 em (475, 180) original -> cy_640 = 320
        YoloSyntheticBoxSpec {
            cx: 475.0,
            cy: 320.0,
            w: 66.0,
            h: 66.0,
            confidence: 0.86,
            class_id: 0,
            anchor_index: Some(5120),
        },
        // Falso positivo com confianca baixa (0.11 < 0.25 -> descartado antes do NMS)
        YoloSyntheticBoxSpec {
            cx: 50.0,
            cy: 200.0,
            w: 30.0,
            h: 30.0,
            confidence: 0.11,
            class_id: 0,
            anchor_index: Some(7777),
        },
    ]
}

/// Executa o teste estruturado de decodificacao YOLOv8 (usado pela rota REST e ferramenta MCP).
pub fn run_decode_test(
    cfg: &AppConfig,
    req: &OnnxDecodeTestRequest,
) -> Result<OnnxDecodeOutput, String> {
    let decode_cfg =
        OnnxDecodeConfig::from_app_config(cfg, req.conf_threshold, req.iou_threshold)?;
    let meta = compute_letterbox_meta(req.orig_w, req.orig_h, decode_cfg.input_size)?;
    let boxes = if req.boxes.is_empty() {
        default_smoke_yolov8_boxes()
    } else {
        req.boxes.clone()
    };
    let (tensor, shape) =
        build_synthetic_yolov8_tensor(req.num_classes, req.num_anchors, req.transposed, &boxes)?;
    decode_yolov8_tensor(&tensor, &shape, &meta, &decode_cfg, &req.parcel_id)
}

// ============================================================================
// 2. Parser Protobuf Leve `onnx.ModelProto` em Rust Puro + SHA-256
// ============================================================================

fn read_varint(buf: &[u8], pos: &mut usize) -> Option<u64> {
    let mut val = 0u64;
    let mut shift = 0u32;
    while *pos < buf.len() && shift < 64 {
        let b = buf[*pos];
        *pos += 1;
        val |= ((b & 0x7F) as u64) << shift;
        if (b & 0x80) == 0 {
            return Some(val);
        }
        shift += 7;
    }
    None
}

/// Inspeciona um arquivo `.onnx` sem exigir a biblioteca C++ ONNX Runtime:
/// calcula SHA-256 e valida os campos de topo do protobuf `onnx.ModelProto`
/// (ir_version=1, producer_name=2, producer_version=3, domain=4, model_version=5, graph=7).
pub fn inspect_onnx_file(path: &Path) -> OnnxFileInspection {
    let meta = match fs::metadata(path) {
        Ok(m) if m.is_file() => m,
        _ => {
            return OnnxFileInspection {
                exists: false,
                size_bytes: None,
                sha256_prefix: None,
                header_valid: false,
                ir_version: None,
                producer_name: None,
                producer_version: None,
                domain: None,
                model_version: None,
                has_graph: false,
                validation_note: format!(
                    "Modelo ONNX nao encontrado em '{}'. Operando em fallback nativo Rust.",
                    path.display()
                ),
            };
        }
    };

    let size_bytes = meta.len();
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(e) => {
            return OnnxFileInspection {
                exists: true,
                size_bytes: Some(size_bytes),
                sha256_prefix: None,
                header_valid: false,
                ir_version: None,
                producer_name: None,
                producer_version: None,
                domain: None,
                model_version: None,
                has_graph: false,
                validation_note: format!("Falha ao ler arquivo ONNX: {e}"),
            };
        }
    };

    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let digest = hasher.finalize();
    let sha256_prefix: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();

    let mut pos = 0usize;
    let mut ir_version: Option<u64> = None;
    let mut producer_name: Option<String> = None;
    let mut producer_version: Option<String> = None;
    let mut domain: Option<String> = None;
    let mut model_version: Option<u64> = None;
    let mut has_graph = false;
    let mut parse_ok = !bytes.is_empty();

    while pos < bytes.len() {
        let Some(tag) = read_varint(&bytes, &mut pos) else {
            parse_ok = false;
            break;
        };
        let field_num = tag >> 3;
        let wire_type = (tag & 0x07) as u8;
        if field_num == 0 {
            parse_ok = false;
            break;
        }

        match wire_type {
            0 => {
                // Varint
                let Some(v) = read_varint(&bytes, &mut pos) else {
                    parse_ok = false;
                    break;
                };
                match field_num {
                    1 => ir_version = Some(v),
                    5 => model_version = Some(v),
                    _ => {}
                }
            }
            1 => {
                // 64-bit
                if pos + 8 > bytes.len() {
                    parse_ok = false;
                    break;
                }
                pos += 8;
            }
            2 => {
                // Length-delimited
                let Some(len_u64) = read_varint(&bytes, &mut pos) else {
                    parse_ok = false;
                    break;
                };
                let len = len_u64 as usize;
                if pos.saturating_add(len) > bytes.len() {
                    parse_ok = false;
                    break;
                }
                let slice = &bytes[pos..pos + len];
                pos += len;
                match field_num {
                    2 => producer_name = String::from_utf8(slice.to_vec()).ok(),
                    3 => producer_version = String::from_utf8(slice.to_vec()).ok(),
                    4 => domain = String::from_utf8(slice.to_vec()).ok(),
                    7 => has_graph = !slice.is_empty(),
                    _ => {}
                }
            }
            5 => {
                // 32-bit
                if pos + 4 > bytes.len() {
                    parse_ok = false;
                    break;
                }
                pos += 4;
            }
            _ => {
                parse_ok = false;
                break;
            }
        }
    }

    let valid_ir = ir_version.is_some_and(|v| (3..=20).contains(&v));
    let header_valid = parse_ok && valid_ir && has_graph;

    let validation_note = if header_valid {
        format!(
            "Protobuf ONNX valido (IR v{}, produtor '{}', {} bytes).",
            ir_version.unwrap_or(0),
            producer_name.as_deref().unwrap_or("desconhecido"),
            size_bytes
        )
    } else {
        format!(
            "Arquivo '{}' nao passou na validacao protobuf onnx.ModelProto (parse_ok={}, ir={:?}, has_graph={}).",
            path.display(),
            parse_ok,
            ir_version,
            has_graph
        )
    };

    OnnxFileInspection {
        exists: true,
        size_bytes: Some(size_bytes),
        sha256_prefix: Some(sha256_prefix),
        header_valid,
        ir_version,
        producer_name,
        producer_version,
        domain,
        model_version,
        has_graph,
        validation_note,
    }
}

// ============================================================================
// 3. Descoberta da Biblioteca Dinamica ONNX Runtime e Sessao `ort` (opcional)
// ============================================================================

/// Tenta localizar a biblioteca compartilhada do ONNX Runtime (DLL/dylib/so)
/// via `cfg.onnx_dylib_path`, `ORT_DYLIB_PATH` ou caminhos padrao do sistema.
pub fn resolve_ort_dylib_path(cfg: &AppConfig) -> Option<PathBuf> {
    if let Some(ref p) = cfg.onnx_dylib_path {
        if p.is_file() {
            return Some(p.clone());
        }
    }

    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        #[cfg(target_os = "windows")]
        {
            candidates.push(cwd.join("onnxruntime.dll"));
            candidates.push(cwd.join("models").join("onnxruntime.dll"));
        }
        #[cfg(target_os = "macos")]
        {
            candidates.push(cwd.join("libonnxruntime.dylib"));
            candidates.push(cwd.join("models").join("libonnxruntime.dylib"));
            candidates.push(PathBuf::from("/opt/homebrew/lib/libonnxruntime.dylib"));
            candidates.push(PathBuf::from("/usr/local/lib/libonnxruntime.dylib"));
        }
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        {
            candidates.push(cwd.join("libonnxruntime.so"));
            candidates.push(PathBuf::from("/usr/lib/libonnxruntime.so"));
            candidates.push(PathBuf::from("/usr/local/lib/libonnxruntime.so"));
            candidates.push(PathBuf::from("/usr/lib/aarch64-linux-gnu/libonnxruntime.so"));
            candidates.push(PathBuf::from("/usr/lib/x86_64-linux-gnu/libonnxruntime.so"));
        }
    }

    #[cfg(target_os = "windows")]
    {
        for py_ver in ["Python313", "Python312", "Python311", "Python310"] {
            candidates.push(PathBuf::from(format!(
                "C:\\{py_ver}\\Lib\\site-packages\\onnxruntime\\capi\\onnxruntime.dll"
            )));
        }
    }

    candidates.into_iter().find(|p| p.is_file())
}

#[cfg(feature = "onnx")]
struct CachedOrtSession {
    model_path: PathBuf,
    modified: Option<SystemTime>,
    file_len: u64,
    provider_label: String,
    session: ort::session::Session,
}

#[cfg(feature = "onnx")]
static ORT_ENV_INIT: OnceLock<Result<ort::environment::Environment, String>> = OnceLock::new();

#[cfg(feature = "onnx")]
static ORT_SESSION_CACHE: OnceLock<Mutex<Option<CachedOrtSession>>> = OnceLock::new();

#[cfg(feature = "onnx")]
fn ensure_ort_env(cfg: &AppConfig) -> Result<ort::environment::Environment, String> {
    let res = ORT_ENV_INIT.get_or_init(|| {
        let dylib = resolve_ort_dylib_path(cfg).ok_or_else(|| {
            "Biblioteca dinamica ONNX Runtime nao encontrada. Defina ORT_DYLIB_PATH (ex.: /opt/homebrew/lib/libonnxruntime.dylib ou onnxruntime.dll).".to_string()
        })?;
        let builder = ort::init_from(&dylib)
            .map_err(|e| format!("Falha ao carregar ONNX Runtime de '{}': {e}", dylib.display()))?;
        builder
            .with_name("vitifield-pro-onnx")
            .build()
            .map_err(|e| format!("Falha ao inicializar ambiente ONNX Runtime: {e}"))
    });
    res.clone()
}

#[cfg(feature = "onnx")]
fn build_ort_session(
    cfg: &AppConfig,
    model_path: &Path,
) -> Result<(ort::session::Session, String), String> {
    use ort::session::{builder::GraphOptimizationLevel, Session};

    let env = ensure_ort_env(cfg)?;
    let threads = std::thread::available_parallelism()
        .map(|n| n.get().clamp(1, 4))
        .unwrap_or(2);

    let mut builder = Session::builder(&env)
        .map_err(|e| format!("Falha ao criar SessionBuilder ORT: {e}"))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .unwrap_or_else(|e| e.recover())
        .with_intra_threads(threads)
        .unwrap_or_else(|e| e.recover());

    #[cfg(all(feature = "onnx-coreml", target_os = "macos"))]
    {
        use ort::ep;
        let coreml_ep = ep::CoreML::default()
            .with_compute_units(ep::coreml::ComputeUnits::CPUAndNeuralEngine)
            .with_model_format(ep::coreml::ModelFormat::MLProgram)
            .with_specialization_strategy(ep::coreml::SpecializationStrategy::FastPrediction)
            .with_static_input_shapes(true)
            .build();
        let cpu_ep = ep::CPU::default().build();
        match builder
            .clone()
            .with_execution_providers([coreml_ep, cpu_ep])
            .and_then(|mut b| b.commit_from_file(model_path))
        {
            Ok(session) => return Ok((session, "CoreMLExecutionProvider+CPU".to_string())),
            Err(err) => {
                tracing::warn!(
                    "CoreML EP indisponivel para '{}', tentando CPUExecutionProvider: {}",
                    model_path.display(),
                    err
                );
            }
        }
    }

    let session = builder
        .commit_from_file(model_path)
        .map_err(|e| format!("Falha ao carregar modelo ONNX '{}': {e}", model_path.display()))?;
    Ok((session, "CPUExecutionProvider".to_string()))
}

#[cfg(feature = "onnx")]
fn run_ort_inference_on_tensor(
    cfg: &AppConfig,
    tensor_chw: Vec<f32>,
    input_size: usize,
) -> Result<(Vec<f32>, Vec<usize>, String, f64), String> {
    use ort::value::Tensor;

    let meta = fs::metadata(&cfg.onnx_model_path).map_err(|e| {
        format!(
            "Modelo ONNX inacessivel em '{}': {e}",
            cfg.onnx_model_path.display()
        )
    })?;
    let modified = meta.modified().ok();
    let file_len = meta.len();

    let cache_mutex = ORT_SESSION_CACHE.get_or_init(|| Mutex::new(None));
    let mut guard = cache_mutex
        .lock()
        .map_err(|_| "Lock da sessao ONNX Runtime envenenado.".to_string())?;

    let needs_reload = match guard.as_ref() {
        Some(cached) => {
            cached.model_path != cfg.onnx_model_path
                || cached.modified != modified
                || cached.file_len != file_len
        }
        None => true,
    };

    if needs_reload {
        let (session, provider_label) = build_ort_session(cfg, &cfg.onnx_model_path)?;
        *guard = Some(CachedOrtSession {
            model_path: cfg.onnx_model_path.clone(),
            modified,
            file_len,
            provider_label,
            session,
        });
    }

    let cached = guard
        .as_mut()
        .ok_or_else(|| "Sessao ONNX Runtime nao inicializada.".to_string())?;

    let input_tensor = Tensor::from_array(([1usize, 3, input_size, input_size], tensor_chw))
        .map_err(|e| format!("Falha ao montar tensor ORT [1,3,{input_size},{input_size}]: {e}"))?;

    let t_inf = Instant::now();
    let outputs = cached
        .session
        .run(ort::inputs![input_tensor])
        .map_err(|e| format!("Erro durante inferencia ONNX Runtime: {e}"))?;
    let inference_ms = ((t_inf.elapsed().as_secs_f64() * 1000.0) * 100.0).round() / 100.0;

    if outputs.len() == 0 {
        return Err("Modelo ONNX nao retornou nenhum tensor de saida.".to_string());
    }
    let (out_shape, out_slice) = outputs[0]
        .try_extract_tensor::<f32>()
        .map_err(|e| format!("Falha ao extrair tensor float32 de saida ONNX: {e}"))?;
    let shape_usize: Vec<usize> = out_shape.iter().map(|&d| d.max(0) as usize).collect();

    Ok((
        out_slice.to_vec(),
        shape_usize,
        cached.provider_label.clone(),
        inference_ms,
    ))
}

// ============================================================================
// 4. Diagnostico de Runtime e Pipeline Unificado (ONNX + Fallback Transparente)
// ============================================================================

/// Retorna o diagnostico completo do motor neural ONNX Runtime / CoreML.
pub fn probe_onnx_runtime_status(cfg: &AppConfig) -> OnnxRuntimeStatus {
    let compiled_onnx = cfg!(feature = "onnx");
    let compiled_coreml = cfg!(feature = "onnx-coreml");
    let target_arch = std::env::consts::ARCH.to_string();
    let target_os = std::env::consts::OS.to_string();
    let apple_silicon_host = target_os == "macos" && target_arch == "aarch64";

    let file_info = inspect_onnx_file(&cfg.onnx_model_path);
    let dylib_resolved = resolve_ort_dylib_path(cfg);

    let mut supported_eps = vec!["CPUExecutionProvider".to_string()];
    if compiled_coreml || apple_silicon_host {
        supported_eps.insert(0, "CoreMLExecutionProvider (Apple Silicon ANE/GPU)".to_string());
    }

    let (session_ready, session_error, active_ep) = if !compiled_onnx {
        (
            false,
            Some("Binario compilado no perfil padrao zero-dep (sem '--features onnx'); fallback nativo Rust ativo.".to_string()),
            "rust_native_image_cc_fallback".to_string(),
        )
    } else if !file_info.exists {
        (
            false,
            Some(format!(
                "Arquivo de pesos ONNX ausente em '{}'; fallback nativo Rust ativo.",
                cfg.onnx_model_path.display()
            )),
            "rust_native_image_cc_fallback".to_string(),
        )
    } else if !file_info.header_valid {
        (
            false,
            Some(file_info.validation_note.clone()),
            "rust_native_image_cc_fallback".to_string(),
        )
    } else if dylib_resolved.is_none() {
        (
            false,
            Some("Biblioteca dinamica ONNX Runtime nao encontrada (defina ORT_DYLIB_PATH); fallback nativo Rust ativo.".to_string()),
            "rust_native_image_cc_fallback".to_string(),
        )
    } else {
        #[cfg(feature = "onnx")]
        {
            match ensure_ort_env(cfg) {
                Ok(_) => {
                    let ep = if compiled_coreml && target_os == "macos" {
                        "CoreMLExecutionProvider+CPU".to_string()
                    } else {
                        "CPUExecutionProvider".to_string()
                    };
                    (true, None, ep)
                }
                Err(err) => (false, Some(err), "rust_native_image_cc_fallback".to_string()),
            }
        }
        #[cfg(not(feature = "onnx"))]
        {
            (
                false,
                Some("Feature onnx nao habilitada.".to_string()),
                "rust_native_image_cc_fallback".to_string(),
            )
        }
    };

    let recommended_build_command = if apple_silicon_host {
        "cargo build --release --features onnx-coreml".to_string()
    } else {
        "cargo build --release --features onnx".to_string()
    };

    OnnxRuntimeStatus {
        compiled_with_onnx_feature: compiled_onnx,
        compiled_with_coreml_feature: compiled_coreml,
        apple_silicon_host,
        target_arch,
        target_os,
        execution_provider_active: active_ep,
        execution_providers_supported: supported_eps,
        model_path: cfg.onnx_model_path.to_string_lossy().to_string(),
        model_exists: file_info.exists,
        model_size_bytes: file_info.size_bytes,
        model_sha256_prefix: file_info.sha256_prefix,
        model_onnx_header_valid: file_info.header_valid,
        onnx_ir_version: file_info.ir_version,
        onnx_producer: file_info.producer_name,
        dylib_path_resolved: dylib_resolved.map(|p| p.to_string_lossy().to_string()),
        session_ready,
        session_error,
        fallback_active: !session_ready,
        fallback_engine: "rust_native_image_cc".to_string(),
        default_conf_threshold: cfg.onnx_conf_threshold,
        default_iou_threshold: cfg.onnx_iou_threshold,
        decoder_supported_shapes: vec![
            "[1, 5, 8400] (YOLOv8 WGISD 1-classe)".to_string(),
            "[1, 4+C, N] (YOLOv8 multiclasse)".to_string(),
            "[1, N, 4+C] (YOLOv8 transposto)".to_string(),
        ],
        recommended_build_command,
    }
}

#[cfg(feature = "onnx")]
fn compute_green_canopy_pct(bytes: &[u8]) -> (f64, usize, usize) {
    let Ok(dyn_img) = image::load_from_memory(bytes) else {
        return (0.0, 0, 0);
    };
    let resized = if dyn_img.width() > 800 || dyn_img.height() > 800 {
        dyn_img.thumbnail(800, 800)
    } else {
        dyn_img
    };
    let rgb = resized.to_rgb8();
    let (w, h) = (rgb.width() as usize, rgb.height() as usize);
    let total = (w * h).max(1);
    let mut canopy_px = 0usize;
    for px in rgb.pixels() {
        let (r, g, b) = (px[0] as f32, px[1] as f32, px[2] as f32);
        if g > r * 1.12 && g > b * 1.12 && g > 45.0 {
            canopy_px += 1;
        }
    }
    let pct = ((canopy_px as f64 / total as f64) * 10000.0).round() / 100.0;
    (pct, w, h)
}

/// Analisa uma imagem usando o motor neural ONNX Runtime (YOLOv8 + unletterbox + NMS IoU)
/// quando compilado com `--features onnx` e com modelo `.onnx` valido presente; caso contrario
/// aciona de forma transparente o motor nativo Rust `vision::analyze_image_bytes` anexando
/// telemetria completa do status ONNX/CoreML.
pub fn analyze_with_onnx_or_fallback(
    bytes: &[u8],
    parcel_id: &str,
    mode: &str,
    cfg: &AppConfig,
    conf_override: Option<f32>,
    iou_override: Option<f32>,
) -> Result<VisionExecutionOutcome, String> {
    let decode_cfg = OnnxDecodeConfig::from_app_config(cfg, conf_override, iou_override)?;
    let status = probe_onnx_runtime_status(cfg);

    #[cfg(feature = "onnx")]
    let mut onnx_runtime_error: Option<String> = status.session_error.clone();
    #[cfg(not(feature = "onnx"))]
    let onnx_runtime_error: Option<String> = status.session_error.clone();

    #[cfg(feature = "onnx")]
    if status.session_ready {
        let t_total = Instant::now();
        let t_pre = Instant::now();
        let (tensor, lb_meta) = vision::prepare_yolo_tensor_640(bytes)?;
        let preprocess_ms = ((t_pre.elapsed().as_secs_f64() * 1000.0) * 100.0).round() / 100.0;

        match run_ort_inference_on_tensor(cfg, tensor, decode_cfg.input_size as usize) {
            Ok((out_data, out_shape, ep_label, inference_ms)) => {
                match decode_yolov8_tensor(&out_data, &out_shape, &lb_meta, &decode_cfg, parcel_id)
                {
                    Ok(decoded) => {
                        let total_ms =
                            ((t_total.elapsed().as_secs_f64() * 1000.0) * 100.0).round() / 100.0;
                        let (canopy_pct, _, _) = compute_green_canopy_pct(bytes);
                        let img_area = (lb_meta.orig_w as f64 * lb_meta.orig_h as f64).max(1.0);

                        let mut clusters_count = 0usize;
                        let mut lesions_count = 0usize;
                        let mut cluster_area_px = 0u64;
                        let mut lesion_area_px = 0u64;

                        let detections_json: Vec<Value> = decoded
                            .detections
                            .iter()
                            .map(|d| {
                                if d.label.contains("lesao") || d.class_id == 1 {
                                    lesions_count += 1;
                                    lesion_area_px += d.area_px as u64;
                                } else {
                                    clusters_count += 1;
                                    cluster_area_px += d.area_px as u64;
                                }
                                json!({
                                    "track_3d_id": d.track_3d_id,
                                    "class_id": d.class_id,
                                    "label": d.label,
                                    "confidence": d.confidence,
                                    "bbox_px": d.bbox_px,
                                    "bbox_norm": d.bbox_norm,
                                    "area_px": d.area_px,
                                })
                            })
                            .collect();

                        let pct = |a: u64| ((a as f64 / img_area) * 10000.0).round() / 100.0;
                        let engine_name = format!("ort_yolov8_onnx ({ep_label})");
                        let payload = json!({
                            "parcel_id": parcel_id,
                            "mode": mode,
                            "engine": engine_name,
                            "elapsed_ms": total_ms,
                            "image_size": {"width": lb_meta.orig_w, "height": lb_meta.orig_h},
                            "clusters_or_fruits_detected": clusters_count,
                            "lesion_spots_detected": lesions_count,
                            "coverage_pct": {
                                "clusters_or_fruits": pct(cluster_area_px),
                                "foliar_lesions": pct(lesion_area_px),
                                "green_canopy": canopy_pct,
                            },
                            "detections": detections_json,
                            "onnx_runtime": {
                                "used": true,
                                "fallback_used": false,
                                "fallback_reason": Value::Null,
                                "execution_provider": ep_label,
                                "model_path": status.model_path,
                                "model_sha256_prefix": status.model_sha256_prefix,
                                "onnx_ir_version": status.onnx_ir_version,
                                "onnx_producer": status.onnx_producer,
                                "tensor_shape": decoded.tensor_shape,
                                "layout": decoded.layout,
                                "conf_threshold": decode_cfg.conf_threshold,
                                "iou_threshold": decode_cfg.iou_threshold,
                                "candidates_before_nms": decoded.candidates_before_nms,
                                "suppressed_by_nms": decoded.suppressed_by_nms,
                                "letterbox": decoded.letterbox,
                                "timings_ms": {
                                    "preprocess_letterbox": preprocess_ms,
                                    "ort_inference": inference_ms,
                                    "postprocess_decode_nms": decoded.decode_ms,
                                    "total": total_ms
                                }
                            },
                            "scientific_benchmark_note": "Inferencia neural ativa via ONNX Runtime (crate ort) com pre-processamento letterbox 640x640, decodificacao YOLOv8 e supressao NMS IoU por classe."
                        });

                        return Ok(VisionExecutionOutcome {
                            payload,
                            onnx_used: true,
                            fallback_used: false,
                            execution_provider: ep_label,
                        });
                    }
                    Err(dec_err) => {
                        tracing::warn!("Falha ao decodificar saida ONNX, acionando fallback: {dec_err}");
                        onnx_runtime_error = Some(format!("Erro de decodificacao ONNX: {dec_err}"));
                    }
                }
            }
            Err(ort_err) => {
                tracing::warn!("Falha na inferencia ONNX Runtime, acionando fallback: {ort_err}");
                onnx_runtime_error = Some(ort_err);
            }
        }
    }

    // Fallback transparente 100% deterministico em Rust nativo
    let mut fallback = vision::analyze_image_bytes(bytes, parcel_id, mode)?;
    if let Some(obj) = fallback.as_object_mut() {
        obj.insert(
            "onnx_runtime".to_string(),
            json!({
                "used": false,
                "fallback_used": true,
                "fallback_reason": onnx_runtime_error.unwrap_or_else(|| "Modelo ONNX nao ativo; fallback deterministico Rust.".to_string()),
                "execution_provider": "rust_native_image_cc_fallback",
                "compiled_with_onnx_feature": status.compiled_with_onnx_feature,
                "compiled_with_coreml_feature": status.compiled_with_coreml_feature,
                "apple_silicon_host": status.apple_silicon_host,
                "model_path": status.model_path,
                "model_exists": status.model_exists,
                "model_onnx_header_valid": status.model_onnx_header_valid,
                "conf_threshold": decode_cfg.conf_threshold,
                "iou_threshold": decode_cfg.iou_threshold,
                "recommended_build_command": status.recommended_build_command,
            }),
        );
    }

    Ok(VisionExecutionOutcome {
        payload: fallback,
        onnx_used: false,
        fallback_used: true,
        execution_provider: "rust_native_image_cc_fallback".to_string(),
    })
}

fn draw_rect_border(
    img: &mut RgbImage,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
    color: Rgb<u8>,
    thickness: u32,
) {
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return;
    }
    let x0 = x0.min(w.saturating_sub(1));
    let y0 = y0.min(h.saturating_sub(1));
    let x1 = x1.min(w.saturating_sub(1));
    let y1 = y1.min(h.saturating_sub(1));
    for t in 0..thickness {
        let yt = (y0 + t).min(y1);
        let yb = y1.saturating_sub(t).max(y0);
        for x in x0..=x1 {
            img.put_pixel(x, yt, color);
            img.put_pixel(x, yb, color);
        }
        let xl = (x0 + t).min(x1);
        let xr = x1.saturating_sub(t).max(x0);
        for y in y0..=y1 {
            img.put_pixel(xl, y, color);
            img.put_pixel(xr, y, color);
        }
    }
}

/// Gera PNG anotado usando o mesmo pipeline unificado (ONNX neural quando ativo, ou fallback nativo).
pub fn annotate_with_onnx_or_fallback(
    bytes: &[u8],
    parcel_id: &str,
    cfg: &AppConfig,
    conf_override: Option<f32>,
    iou_override: Option<f32>,
) -> Result<(Vec<u8>, VisionExecutionOutcome), String> {
    let outcome = analyze_with_onnx_or_fallback(
        bytes,
        parcel_id,
        "annotated_png",
        cfg,
        conf_override,
        iou_override,
    )?;

    let dyn_img =
        image::load_from_memory(bytes).map_err(|e| format!("Falha ao decodificar imagem: {e}"))?;
    let mut rgb = if outcome.onnx_used {
        dyn_img.to_rgb8()
    } else if dyn_img.width() > 800 || dyn_img.height() > 800 {
        dyn_img.thumbnail(800, 800).to_rgb8()
    } else {
        dyn_img.to_rgb8()
    };

    if let Some(dets) = outcome.payload.get("detections").and_then(|d| d.as_array()) {
        for det in dets {
            let label = det.get("label").and_then(|l| l.as_str()).unwrap_or("");
            let color = if label.contains("lesao") {
                Rgb([239, 68, 68])
            } else {
                Rgb([16, 185, 129])
            };
            if let Some(bx) = det.get("bbox_px").and_then(|b| b.as_array()) {
                if bx.len() == 4 {
                    let x0 = bx[0].as_u64().unwrap_or(0) as u32;
                    let y0 = bx[1].as_u64().unwrap_or(0) as u32;
                    let x1 = bx[2].as_u64().unwrap_or(0) as u32;
                    let y1 = bx[3].as_u64().unwrap_or(0) as u32;
                    draw_rect_border(&mut rgb, x0, y0, x1, y1, color, 3);
                }
            }
        }
    }

    let mut buf = Cursor::new(Vec::new());
    rgb.write_to(&mut buf, ImageFormat::Png)
        .map_err(|e| format!("Falha ao codificar PNG anotado: {e}"))?;
    Ok((buf.into_inner(), outcome))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_unletterbox_landscape_portrait_and_square() {
        // 1. Landscape 1280x720 -> scale = 0.5, new_w = 640, new_h = 360, pad_x = 0, pad_y = 140
        let meta_land = compute_letterbox_meta(1280, 720, 640).unwrap();
        assert!((meta_land.scale - 0.5).abs() < 1e-6);
        assert_eq!(meta_land.pad_x, 0);
        assert_eq!(meta_land.pad_y, 140);
        // Centro exato da imagem (320, 320 em 640x640) -> (640, 360) original
        let b = unletterbox_box(320.0, 320.0, 100.0, 80.0, &meta_land, 640).unwrap();
        assert!((b[0] - 540.0).abs() < 1e-3);
        assert!((b[1] - 280.0).abs() < 1e-3);
        assert!((b[2] - 740.0).abs() < 1e-3);
        assert!((b[3] - 440.0).abs() < 1e-3);

        // 2. Portrait 360x640 -> scale = 1.0, new_w = 360, new_h = 640, pad_x = 140, pad_y = 0
        let meta_port = compute_letterbox_meta(360, 640, 640).unwrap();
        assert!((meta_port.scale - 1.0).abs() < 1e-6);
        assert_eq!(meta_port.pad_x, 140);
        assert_eq!(meta_port.pad_y, 0);
        let bp = unletterbox_box(320.0, 320.0, 60.0, 100.0, &meta_port, 640).unwrap();
        assert!((bp[0] - 150.0).abs() < 1e-3);
        assert!((bp[1] - 270.0).abs() < 1e-3);
        assert!((bp[2] - 210.0).abs() < 1e-3);
        assert!((bp[3] - 370.0).abs() < 1e-3);

        // 3. Clamping seguro fora das bordas + descarte de NaN
        let bc = unletterbox_box(10.0, 145.0, 40.0, 40.0, &meta_land, 640).unwrap();
        assert!(bc[0] >= 0.0 && bc[1] >= 0.0 && bc[2] <= 1280.0 && bc[3] <= 720.0);
        assert!(unletterbox_box(f32::NAN, 300.0, 40.0, 40.0, &meta_land, 640).is_none());
        assert!(unletterbox_box(300.0, 300.0, 0.0, 40.0, &meta_land, 640).is_none());
    }

    #[test]
    fn test_decode_yolov8_wgisd_1_5_8400_with_nms_and_letterbox() {
        let meta = compute_letterbox_meta(640, 360, 640).unwrap();
        let boxes = default_smoke_yolov8_boxes();
        let (tensor, shape) = build_synthetic_yolov8_tensor(1, 8400, false, &boxes).unwrap();
        assert_eq!(shape, [1, 5, 8400]);
        assert_eq!(tensor.len(), 5 * 8400);

        let cfg = OnnxDecodeConfig::default();
        let out = decode_yolov8_tensor(&tensor, &shape, &meta, &cfg, "p2").unwrap();

        assert_eq!(out.layout, "chw_yolov8");
        assert_eq!(out.num_classes, 1);
        assert_eq!(out.num_anchors, 8400);
        // 5 caixas no tensor: 1 descartada por conf (0.11 < 0.25), restam 4 candidatas;
        // 1 duplicata suprimida pelo NMS -> 3 deteccoes finais.
        assert_eq!(out.candidates_before_nms, 4);
        assert_eq!(out.suppressed_by_nms, 1);
        assert_eq!(out.detections.len(), 3);
        assert_eq!(out.detections[0].track_3d_id, "YOLO-P2-101");
        assert_eq!(out.detections[0].label, "cacho_ou_fruto");
        assert!((out.detections[0].confidence - 0.93).abs() < 1e-6);
        // Verifica unletterbox do cacho 1: cy=300 - pad_y(140) = 160, h=64 -> [128, 192]
        assert_eq!(out.detections[0].bbox_px, [117, 128, 183, 192]);
    }

    #[test]
    fn test_decode_yolov8_multiclass_and_transposed_layout() {
        let meta = compute_letterbox_meta(640, 640, 640).unwrap();
        let boxes = vec![
            // Classe 0 (cacho) e Classe 1 (lesao) na mesma regiao NAO devem se suprimir no NMS por classe
            YoloSyntheticBoxSpec {
                cx: 200.0,
                cy: 200.0,
                w: 80.0,
                h: 80.0,
                confidence: 0.91,
                class_id: 0,
                anchor_index: Some(10),
            },
            YoloSyntheticBoxSpec {
                cx: 202.0,
                cy: 202.0,
                w: 78.0,
                h: 78.0,
                confidence: 0.84,
                class_id: 1,
                anchor_index: Some(11),
            },
        ];

        let (tensor, shape) = build_synthetic_yolov8_tensor(2, 8400, true, &boxes).unwrap();
        assert_eq!(shape, [1, 8400, 6]);
        let cfg = OnnxDecodeConfig::default();
        let out = decode_yolov8_tensor(&tensor, &shape, &meta, &cfg, "p3").unwrap();

        assert_eq!(out.layout, "hwc_transposed");
        assert_eq!(out.num_classes, 2);
        assert_eq!(out.detections.len(), 2);
        assert_eq!(out.suppressed_by_nms, 0);
        assert_eq!(out.detections[0].label, "cacho_ou_fruto");
        assert_eq!(out.detections[1].label, "sintoma_foliar_ou_lesao");
        assert_eq!(out.detections[1].track_3d_id, "LES-P3-1");
    }

    #[test]
    fn test_decode_yolov8_rejects_invalid_shapes_and_nan() {
        let meta = compute_letterbox_meta(640, 360, 640).unwrap();
        let cfg = OnnxDecodeConfig::default();

        // Shape mismatch
        let err = decode_yolov8_tensor(&[0.0; 10], &[1, 5, 8400], &meta, &cfg, "p1").unwrap_err();
        assert!(err.contains("diverge"));

        // Batch != 1
        let err2 = decode_yolov8_tensor(&[0.0; 10], &[2, 5, 1], &meta, &cfg, "p1").unwrap_err();
        assert!(err2.contains("Batch size"));

        // NaN no tensor nao deve causar panico nem produzir deteccao invalida
        let mut nan_tensor = vec![0.0f32; 5 * 10];
        nan_tensor[0] = f32::NAN;
        nan_tensor[40] = 0.99;
        let out = decode_yolov8_tensor(&nan_tensor, &[1, 5, 10], &meta, &cfg, "p1").unwrap();
        assert!(out.detections.is_empty());
    }

    #[test]
    fn test_onnx_protobuf_header_inspector_valid_vs_corrupt() {
        let tmp = std::env::temp_dir().join(format!(
            "vitifield_onnx_hdr_test_{}.onnx",
            std::process::id()
        ));
        // Monta um ModelProto minimo valido:
        // field 1 (ir_version=8): tag 0x08, val 0x08
        // field 2 (producer_name="VitiField"): tag 0x12, len 9, bytes
        // field 7 (graph=[0x0a, 0x01, b'g']): tag 0x3a, len 3, bytes
        let mut proto = Vec::new();
        proto.extend_from_slice(&[0x08, 0x08]);
        proto.push(0x12);
        proto.push(9);
        proto.extend_from_slice(b"VitiField");
        proto.extend_from_slice(&[0x3a, 0x03, 0x0a, 0x01, b'g']);
        fs::write(&tmp, &proto).unwrap();

        let ok = inspect_onnx_file(&tmp);
        assert!(ok.exists);
        assert!(ok.header_valid);
        assert_eq!(ok.ir_version, Some(8));
        assert_eq!(ok.producer_name.as_deref(), Some("VitiField"));
        assert!(ok.has_graph);
        assert!(ok.sha256_prefix.as_ref().is_some_and(|s| s.len() == 16));

        // Arquivo corrompido
        fs::write(&tmp, b"NOT_AN_ONNX_PROTOBUF_FILE_!!!").unwrap();
        let bad = inspect_onnx_file(&tmp);
        assert!(bad.exists);
        assert!(!bad.header_valid);

        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn test_fallback_when_onnx_missing_returns_complete_telemetry() {
        let mut cfg = AppConfig::from_env();
        cfg.onnx_model_path = PathBuf::from("models/arquivo_inexistente_teste.onnx");
        let sample_png = vision::generate_sample_vineyard_png();

        let outcome = analyze_with_onnx_or_fallback(
            &sample_png,
            "p2",
            "clusters_3d",
            &cfg,
            Some(0.30),
            Some(0.45),
        )
        .unwrap();

        assert!(!outcome.onnx_used);
        assert!(outcome.fallback_used);
        assert_eq!(outcome.payload["clusters_or_fruits_detected"], 3);
        assert_eq!(outcome.payload["onnx_runtime"]["fallback_used"], true);
        assert_eq!(outcome.payload["onnx_runtime"]["model_exists"], false);
        assert!((outcome.payload["onnx_runtime"]["conf_threshold"].as_f64().unwrap() - 0.30).abs() < 1e-4);
    }

    #[cfg(feature = "onnx")]
    #[test]
    fn test_real_ort_inference_when_smoke_model_and_dylib_available() {
        let smoke_path = std::env::var("VITIFIELD_TEST_SMOKE_ONNX").ok().map(PathBuf::from);
        let Some(model_path) = smoke_path.filter(|p| p.is_file()) else {
            return;
        };
        let mut cfg = AppConfig::from_env();
        cfg.onnx_model_path = model_path;
        if resolve_ort_dylib_path(&cfg).is_none() {
            return;
        }

        let status = probe_onnx_runtime_status(&cfg);
        assert!(status.compiled_with_onnx_feature);
        assert!(status.model_exists);
        assert!(status.model_onnx_header_valid);
        assert!(status.session_ready, "session_error: {:?}", status.session_error);

        let sample_png = vision::generate_sample_vineyard_png();
        let outcome = analyze_with_onnx_or_fallback(
            &sample_png,
            "p2",
            "clusters_3d",
            &cfg,
            Some(0.25),
            Some(0.45),
        )
        .unwrap();

        assert!(outcome.onnx_used, "esperado ONNX ativo, payload: {}", outcome.payload);
        assert!(!outcome.fallback_used);
        assert_eq!(outcome.payload["clusters_or_fruits_detected"], 3);
        assert_eq!(outcome.payload["onnx_runtime"]["used"], true);
        assert_eq!(outcome.payload["onnx_runtime"]["candidates_before_nms"], 4);
        assert_eq!(outcome.payload["onnx_runtime"]["suppressed_by_nms"], 1);
    }
}
