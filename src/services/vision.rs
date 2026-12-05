use std::io::Cursor;
use std::time::Instant;

use image::{ImageFormat, Rgb, RgbImage};
use serde_json::{json, Value};

fn draw_ellipse(img: &mut RgbImage, cx: i32, cy: i32, rx: i32, ry: i32, color: Rgb<u8>) {
    let (w, h) = (img.width() as i32, img.height() as i32);
    let rx_f = rx.max(1) as f32;
    let ry_f = ry.max(1) as f32;
    for y in (cy - ry).max(0)..=(cy + ry).min(h - 1) {
        for x in (cx - rx).max(0)..=(cx + rx).min(w - 1) {
            let dx = (x - cx) as f32 / rx_f;
            let dy = (y - cy) as f32 / ry_f;
            if dx * dx + dy * dy <= 1.0 {
                img.put_pixel(x as u32, y as u32, color);
            }
        }
    }
}

pub fn generate_sample_vineyard_png() -> Vec<u8> {
    let mut img = RgbImage::from_pixel(640, 360, Rgb([28, 56, 38]));
    for &(cx, cy, rx, ry) in &[(110, 70, 55, 35), (250, 60, 65, 38), (420, 68, 70, 36), (540, 120, 50, 42)] {
        draw_ellipse(&mut img, cx, cy, rx, ry, Rgb([42, 108, 68]));
    }
    // Foco foliar amarelado/marrom
    draw_ellipse(&mut img, 458, 68, 28, 18, Rgb([158, 112, 24]));
    // 3 cachos roxos
    for &(bx, by) in &[(150, 145), (315, 155), (475, 165)] {
        for &(dx, dy) in &[(-18, 0), (0, 0), (18, 0), (-10, 18), (10, 18), (0, 36)] {
            draw_ellipse(&mut img, bx + dx, by + dy, 14, 14, Rgb([92, 32, 126]));
        }
    }
    let mut buf = Cursor::new(Vec::new());
    let _ = img.write_to(&mut buf, ImageFormat::Png);
    buf.into_inner()
}

struct DetBox {
    bbox_px: [u32; 4],
    bbox_norm: [f64; 4],
    area_px: u32,
}

fn extract_boxes(mask: &[bool], w: usize, h: usize, min_pixels: u32) -> Vec<DetBox> {
    let step = 4usize;
    let sw = w.div_ceil(step);
    let sh = h.div_ceil(step);
    let mut visited = vec![false; sw * sh];
    let mut boxes = Vec::new();

    let is_set = |sx: usize, sy: usize| -> bool {
        let x = (sx * step).min(w - 1);
        let y = (sy * step).min(h - 1);
        mask[y * w + x]
    };

    for sy in 0..sh {
        for sx in 0..sw {
            if is_set(sx, sy) && !visited[sy * sw + sx] {
                let mut stack = vec![(sx, sy)];
                visited[sy * sw + sx] = true;
                let (mut xmin, mut xmax, mut ymin, mut ymax) = (sx, sx, sy, sy);
                let mut count = 0u32;

                while let Some((cx, cy)) = stack.pop() {
                    count += 1;
                    if cx < xmin { xmin = cx; }
                    if cx > xmax { xmax = cx; }
                    if cy < ymin { ymin = cy; }
                    if cy > ymax { ymax = cy; }
                    let neighbors = [
                        (cx.wrapping_sub(1), cy),
                        (cx + 1, cy),
                        (cx, cy.wrapping_sub(1)),
                        (cx, cy + 1),
                    ];
                    for (nx, ny) in neighbors {
                        if nx < sw && ny < sh && !visited[ny * sw + nx] && is_set(nx, ny) {
                            visited[ny * sw + nx] = true;
                            stack.push((nx, ny));
                        }
                    }
                }

                let area_px = count * (step as u32) * (step as u32);
                if area_px >= min_pixels {
                    let x0 = (xmin * step) as u32;
                    let y0 = (ymin * step) as u32;
                    let x1 = (((xmax + 1) * step).min(w)) as u32;
                    let y1 = (((ymax + 1) * step).min(h)) as u32;
                    let r4 = |v: f64| (v * 10000.0).round() / 10000.0;
                    boxes.push(DetBox {
                        bbox_px: [x0, y0, x1, y1],
                        bbox_norm: [
                            r4(x0 as f64 / w as f64),
                            r4(y0 as f64 / h as f64),
                            r4(x1 as f64 / w as f64),
                            r4(y1 as f64 / h as f64),
                        ],
                        area_px,
                    });
                }
            }
        }
    }

    boxes.sort_by_key(|a| std::cmp::Reverse(a.area_px));
    boxes.truncate(12);
    boxes
}

pub fn analyze_image_bytes(bytes: &[u8], parcel_id: &str, mode: &str) -> Result<Value, String> {
    let t0 = Instant::now();
    let dyn_img = image::load_from_memory(bytes).map_err(|e| format!("Falha ao decodificar imagem: {e}"))?;
    let resized = if dyn_img.width() > 800 || dyn_img.height() > 800 {
        dyn_img.thumbnail(800, 800)
    } else {
        dyn_img
    };
    let rgb = resized.to_rgb8();
    let (w, h) = (rgb.width() as usize, rgb.height() as usize);
    let total = w * h;

    let mut cluster_mask = vec![false; total];
    let mut lesion_mask = vec![false; total];
    let mut cluster_px = 0usize;
    let mut lesion_px = 0usize;
    let mut canopy_px = 0usize;

    for (idx, px) in rgb.pixels().enumerate() {
        let (r, g, b) = (px[0] as f32, px[1] as f32, px[2] as f32);
        let is_cluster = (r > 55.0 && b > 65.0 && r > g * 1.15 && b > g * 1.15)
            || (r > 130.0 && r > g * 1.45 && r > b * 1.35);
        let is_lesion = r > 110.0 && g > 70.0 && b < 65.0 && r > b * 1.8 && r > g * 1.08;
        let is_canopy = g > r * 1.12 && g > b * 1.12 && g > 45.0;

        if is_cluster {
            cluster_mask[idx] = true;
            cluster_px += 1;
        }
        if is_lesion {
            lesion_mask[idx] = true;
            lesion_px += 1;
        }
        if is_canopy {
            canopy_px += 1;
        }
    }

    let c_boxes = extract_boxes(&cluster_mask, w, h, 180);
    let l_boxes = extract_boxes(&lesion_mask, w, h, 140);
    let elapsed_ms = ((t0.elapsed().as_secs_f64() * 1000.0) * 100.0).round() / 100.0;

    let pct = |c: usize| ((c as f64 / total.max(1) as f64) * 10000.0).round() / 100.0;
    let mut detections = Vec::new();
    for (i, bx) in c_boxes.iter().enumerate() {
        let conf = (0.78 + (bx.area_px as f64 / total as f64) * 4.5).min(0.97);
        detections.push(json!({
            "track_3d_id": format!("C3D-{}-{}", parcel_id.to_uppercase(), 101 + i),
            "label": "cacho_ou_fruto",
            "confidence": (conf * 100.0).round() / 100.0,
            "bbox_px": bx.bbox_px,
            "bbox_norm": bx.bbox_norm,
            "area_px": bx.area_px,
        }));
    }
    for (i, bx) in l_boxes.iter().enumerate() {
        detections.push(json!({
            "track_3d_id": format!("LES-{}-{}", parcel_id.to_uppercase(), 1 + i),
            "label": "sintoma_foliar_ou_lesao",
            "confidence": 0.81,
            "bbox_px": bx.bbox_px,
            "bbox_norm": bx.bbox_norm,
            "area_px": bx.area_px,
        }));
    }

    Ok(json!({
        "parcel_id": parcel_id,
        "mode": mode,
        "engine": "rust_native_image_cc (pronto para plugar ort ONNX Runtime YOLOv8/Mask R-CNN)",
        "elapsed_ms": elapsed_ms,
        "image_size": {"width": w, "height": h},
        "clusters_or_fruits_detected": c_boxes.len(),
        "lesion_spots_detected": l_boxes.len(),
        "coverage_pct": {
            "clusters_or_fruits": pct(cluster_px),
            "foliar_lesions": pct(lesion_px),
            "green_canopy": pct(canopy_px),
        },
        "detections": detections,
        "scientific_benchmark_note": "Com pesos ONNX treinados em GPU gratuita (Kaggle/Colab) no dataset publico WGISD: Mask R-CNN atinge F1 0,915 (IoU 0,3) [Santos et al., 2020]; YOLOv5s opera a 61 FPS [Sozzi et al., 2022]; Faster DR-IACNN atinge 81,1% mAP em doencas [Xie et al., 2020].",
    }))
}

fn draw_rect_border(img: &mut RgbImage, x0: u32, y0: u32, x1: u32, y1: u32, color: Rgb<u8>, thickness: u32) {
    let (w, h) = (img.width(), img.height());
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

pub fn annotate_image_png(bytes: &[u8], parcel_id: &str) -> Result<(Vec<u8>, Value), String> {
    let analysis = analyze_image_bytes(bytes, parcel_id, "annotated_png")?;
    let dyn_img = image::load_from_memory(bytes).map_err(|e| format!("Falha ao decodificar imagem: {e}"))?;
    let resized = if dyn_img.width() > 800 || dyn_img.height() > 800 {
        dyn_img.thumbnail(800, 800)
    } else {
        dyn_img
    };
    let mut rgb = resized.to_rgb8();

    if let Some(dets) = analysis.get("detections").and_then(|d| d.as_array()) {
        for det in dets {
            let label = det.get("label").and_then(|l| l.as_str()).unwrap_or("");
            let color = if label.contains("lesao") {
                Rgb([239, 68, 68]) // vermelho alerta
            } else {
                Rgb([16, 185, 129]) // verde deteccao cacho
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
    Ok((buf.into_inner(), analysis))
}

// --- Pipeline YOLOv8 ONNX (Pre-processamento Letterbox 640x640 + Pos-processamento NMS IoU) ---

#[derive(Clone, Debug, PartialEq)]
pub struct YoloDetection {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
    pub confidence: f32,
    pub class_id: usize,
}

#[derive(Clone, Debug)]
pub struct LetterboxMeta {
    pub scale: f32,
    pub pad_x: u32,
    pub pad_y: u32,
    pub orig_w: u32,
    pub orig_h: u32,
}

/// Prepara tensor CHW float32 [1, 3, 640, 640] normalizado [0,1] com letterbox preservando proporcao,
/// pronto para alimentacao direta ao modelo `models/vitifield_wgisd.onnx` via crate `ort`.
pub fn prepare_yolo_tensor_640(bytes: &[u8]) -> Result<(Vec<f32>, LetterboxMeta), String> {
    let img = image::load_from_memory(bytes).map_err(|e| format!("Falha ao decodificar imagem para YOLO: {e}"))?;
    let (orig_w, orig_h) = (img.width(), img.height());
    let target = 640u32;
    let scale = (target as f32 / orig_w as f32).min(target as f32 / orig_h as f32);
    let new_w = ((orig_w as f32 * scale).round() as u32).clamp(1, target);
    let new_h = ((orig_h as f32 * scale).round() as u32).clamp(1, target);
    let pad_x = (target - new_w) / 2;
    let pad_y = (target - new_h) / 2;

    let resized = img
        .resize_exact(new_w, new_h, image::imageops::FilterType::Triangle)
        .to_rgb8();

    let plane = (target * target) as usize;
    let fill = 114.0f32 / 255.0f32;
    let mut tensor = vec![fill; 3 * plane];

    for y in 0..new_h {
        let dy = (y + pad_y) as usize;
        for x in 0..new_w {
            let dx = (x + pad_x) as usize;
            let p = resized.get_pixel(x, y);
            let idx = dy * (target as usize) + dx;
            tensor[idx] = p[0] as f32 / 255.0;
            tensor[plane + idx] = p[1] as f32 / 255.0;
            tensor[2 * plane + idx] = p[2] as f32 / 255.0;
        }
    }

    Ok((
        tensor,
        LetterboxMeta {
            scale,
            pad_x,
            pad_y,
            orig_w,
            orig_h,
        },
    ))
}

pub fn compute_iou(a: &YoloDetection, b: &YoloDetection) -> f32 {
    let ix1 = a.x1.max(b.x1);
    let iy1 = a.y1.max(b.y1);
    let ix2 = a.x2.min(b.x2);
    let iy2 = a.y2.min(b.y2);
    let inter = (ix2 - ix1).max(0.0) * (iy2 - iy1).max(0.0);
    if inter <= 0.0 {
        return 0.0;
    }
    let area_a = (a.x2 - a.x1).max(0.0) * (a.y2 - a.y1).max(0.0);
    let area_b = (b.x2 - b.x1).max(0.0) * (b.y2 - b.y1).max(0.0);
    let union = area_a + area_b - inter;
    if union <= 0.0 {
        0.0
    } else {
        inter / union
    }
}

/// Non-Maximum Suppression (NMS) por classe para filtrar caixas sobrepostas da saida `[1, 5, 8400]` do YOLOv8.
pub fn nms_iou(mut dets: Vec<YoloDetection>, iou_threshold: f32) -> Vec<YoloDetection> {
    dets.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));
    let mut kept: Vec<YoloDetection> = Vec::new();
    for cand in dets {
        let suppressed = kept
            .iter()
            .any(|k| k.class_id == cand.class_id && compute_iou(k, &cand) > iou_threshold);
        if !suppressed {
            kept.push(cand);
        }
    }
    kept
}
