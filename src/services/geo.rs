use std::f64::consts::PI;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::models::{Parcel, ParcelCreateIn};

const EARTH_RADIUS_M: f64 = 6_371_008.8;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct SpatialAnalyzeRequest {
    pub content: String,
    #[serde(default = "def_auto")]
    pub format: String, // "auto" | "geojson" | "kml" | "wkt"
    #[serde(default = "def_crop")]
    pub default_crop_type: String,
    #[serde(default = "def_cultivar")]
    pub default_cultivar: String,
    #[serde(default = "def_alt")]
    pub default_altitude_m: i32,
    pub property_id: Option<String>,
}

fn def_auto() -> String { "auto".into() }
fn def_crop() -> String { "uva".into() }
fn def_cultivar() -> String { "Pinot Noir".into() }
fn def_alt() -> i32 { 975 }

#[derive(Clone, Debug, Serialize)]
pub struct ParsedSpatialFeature {
    pub code: String,
    pub name: String,
    pub crop_type: String,
    pub cultivar: String,
    pub altitude_m: i32,
    pub chilling_hours_req: i32,
    pub area_ha: f64,
    pub perimeter_m: f64,
    pub vertex_count: usize,
    pub centroid: [f64; 2], // [lon, lat]
    pub bbox: Vec<f64>,     // [min_lon, min_lat, max_lon, max_lat]
    pub geometry: Value,    // Normalized GeoJSON Polygon
    pub overlaps_with: Vec<String>,
}

/// Distancia geodesica Haversine entre dois pontos (lon, lat) em metros.
pub fn haversine_distance_m(lon1: f64, lat1: f64, lon2: f64, lat2: f64) -> f64 {
    let dlat = (lat2 - lat1).to_radians();
    let dlon = (lon2 - lon1).to_radians();
    let rlat1 = lat1.to_radians();
    let rlat2 = lat2.to_radians();
    let a = (dlat / 2.0).sin().powi(2) + rlat1.cos() * rlat2.cos() * (dlon / 2.0).sin().powi(2);
    let c = 2.0 * a.sqrt().atan2((1.0 - a).max(0.0).sqrt());
    EARTH_RADIUS_M * c
}

/// Area geodesica esferica (algoritmo Chamberlain & Duquette, JPL/NASA) de um anel fechado [lon, lat] em m^2.
pub fn ring_area_m2(ring: &[[f64; 2]]) -> f64 {
    if ring.len() < 4 {
        return 0.0;
    }
    let n = ring.len() - 1; // ultimo ponto repete o primeiro
    if n < 3 {
        return 0.0;
    }
    let mut sum = 0.0;
    for i in 0..n {
        let p_prev = ring[(i + n - 1) % n];
        let p_curr = ring[i];
        let p_next = ring[(i + 1) % n];
        let lon_prev = p_prev[0].to_radians();
        let lon_next = p_next[0].to_radians();
        let lat_curr = p_curr[1].to_radians();
        let mut dlon = lon_next - lon_prev;
        if dlon > PI {
            dlon -= 2.0 * PI;
        } else if dlon < -PI {
            dlon += 2.0 * PI;
        }
        sum += dlon * lat_curr.sin();
    }
    (sum.abs() * EARTH_RADIUS_M * EARTH_RADIUS_M) / 2.0
}

/// Area total em hectares de um poligono com anel externo e eventuais furos internos.
pub fn polygon_area_ha(rings: &[Vec<[f64; 2]>]) -> f64 {
    if rings.is_empty() {
        return 0.0;
    }
    let outer = ring_area_m2(&rings[0]);
    let holes: f64 = rings.iter().skip(1).map(|h| ring_area_m2(h)).sum();
    ((outer - holes).max(0.0) / 10_000.0 * 1000.0).round() / 1000.0
}

/// Perimetro do anel externo em metros via Haversine.
pub fn ring_perimeter_m(ring: &[[f64; 2]]) -> f64 {
    if ring.len() < 2 {
        return 0.0;
    }
    let mut total = 0.0;
    for w in ring.windows(2) {
        total += haversine_distance_m(w[0][0], w[0][1], w[1][0], w[1][1]);
    }
    (total * 10.0).round() / 10.0
}

/// Centroide ponderado por area (formula de Gauss/shoelace para anel externo).
pub fn ring_centroid(ring: &[[f64; 2]]) -> [f64; 2] {
    if ring.is_empty() {
        return [0.0, 0.0];
    }
    let n = ring.len().saturating_sub(1);
    if n < 3 {
        return ring[0];
    }
    let mut area2 = 0.0;
    let mut cx = 0.0;
    let mut cy = 0.0;
    for i in 0..n {
        let [x0, y0] = ring[i];
        let [x1, y1] = ring[i + 1];
        let cross = x0 * y1 - x1 * y0;
        area2 += cross;
        cx += (x0 + x1) * cross;
        cy += (y0 + y1) * cross;
    }
    if area2.abs() < 1e-12 {
        let avg_x: f64 = ring[..n].iter().map(|p| p[0]).sum::<f64>() / (n as f64);
        let avg_y: f64 = ring[..n].iter().map(|p| p[1]).sum::<f64>() / (n as f64);
        return [round6(avg_x), round6(avg_y)];
    }
    [round6(cx / (3.0 * area2)), round6(cy / (3.0 * area2))]
}

fn round6(v: f64) -> f64 {
    (v * 1_000_000.0).round() / 1_000_000.0
}

pub fn ring_bbox(ring: &[[f64; 2]]) -> Vec<f64> {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for &[x, y] in ring {
        if x < min_x { min_x = x; }
        if y < min_y { min_y = y; }
        if x > max_x { max_x = x; }
        if y > max_y { max_y = y; }
    }
    if !min_x.is_finite() {
        return vec![0.0, 0.0, 0.0, 0.0];
    }
    vec![round6(min_x), round6(min_y), round6(max_x), round6(max_y)]
}

/// Ray-casting ponto-em-anel (lon, lat).
pub fn point_in_ring(lon: f64, lat: f64, ring: &[[f64; 2]]) -> bool {
    if ring.len() < 4 {
        return false;
    }
    let mut inside = false;
    let mut j = ring.len() - 1;
    for i in 0..ring.len() {
        let (xi, yi) = (ring[i][0], ring[i][1]);
        let (xj, yj) = (ring[j][0], ring[j][1]);
        let intersects = ((yi > lat) != (yj > lat))
            && (lon < (xj - xi) * (lat - yi) / ((yj - yi) + 1e-15) + xi);
        if intersects {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Verifica se (lon, lat) esta dentro do poligono (dentro do anel externo e fora de furos).
pub fn point_in_polygon(lon: f64, lat: f64, rings: &[Vec<[f64; 2]>]) -> bool {
    if rings.is_empty() || !point_in_ring(lon, lat, &rings[0]) {
        return false;
    }
    for hole in rings.iter().skip(1) {
        if point_in_ring(lon, lat, hole) {
            return false;
        }
    }
    true
}

pub fn extract_rings_from_geojson_geom(geom: &Value) -> Vec<Vec<[f64; 2]>> {
    let gtype = geom.get("type").and_then(|t| t.as_str()).unwrap_or("");
    let coords = match geom.get("coordinates") {
        Some(c) => c,
        None => return Vec::new(),
    };
    match gtype {
        "Polygon" => parse_polygon_rings(coords),
        "MultiPolygon" => {
            // Usa o maior poligono para operacoes unitarias mantendo compatibilidade
            coords
                .as_array()
                .and_then(|polys| {
                    polys
                        .iter()
                        .map(parse_polygon_rings)
                        .max_by(|a, b| polygon_area_ha(a).total_cmp(&polygon_area_ha(b)))
                })
                .unwrap_or_default()
        }
        _ => Vec::new(),
    }
}

fn normalize_ring(pts: Vec<[f64; 2]>) -> Result<Vec<[f64; 2]>, String> {
    let mut clean: Vec<[f64; 2]> = Vec::with_capacity(pts.len() + 1);
    for p in pts {
        if !p[0].is_finite() || !p[1].is_finite() {
            return Err("Coordenadas não finitas encontradas na geometria.".into());
        }
        if p[0] < -180.0 || p[0] > 180.0 || p[1] < -90.0 || p[1] > 90.0 {
            return Err(format!("Coordenada fora do WGS84: [{}, {}].", p[0], p[1]));
        }
        if let Some(last) = clean.last() {
            if (last[0] - p[0]).abs() < 1e-11 && (last[1] - p[1]).abs() < 1e-11 {
                continue;
            }
        }
        clean.push(p);
    }
    if clean.len() < 3 {
        return Err("Poligono precisa de pelo menos 3 vertices distintos.".into());
    }
    if clean.first() != clean.last() {
        let first = clean[0];
        clean.push(first);
    }
    if clean.len() < 4 {
        return Err("Anel fechado inválido (menos de 4 vertices).".into());
    }
    Ok(clean)
}

fn parse_polygon_rings(coords: &Value) -> Vec<Vec<[f64; 2]>> {
    let mut rings = Vec::new();
    if let Some(arr) = coords.as_array() {
        for r in arr {
            if let Some(pts_arr) = r.as_array() {
                let mut pts = Vec::new();
                for pt in pts_arr {
                    if let Some(pair) = pt.as_array() {
                        if pair.len() >= 2 {
                            if let (Some(lon), Some(lat)) = (pair[0].as_f64(), pair[1].as_f64()) {
                                pts.push([lon, lat]);
                            }
                        }
                    }
                }
                if let Ok(norm) = normalize_ring(pts) {
                    rings.push(norm);
                }
            }
        }
    }
    rings
}

fn rings_to_geojson_polygon(rings: &[Vec<[f64; 2]>]) -> Value {
    let arr: Vec<Value> = rings
        .iter()
        .map(|r| Value::Array(r.iter().map(|p| json!([p[0], p[1]])).collect()))
        .collect();
    json!({"type": "Polygon", "coordinates": arr})
}

fn bbox_overlaps(a: &[f64], b: &[f64]) -> bool {
    if a.len() < 4 || b.len() < 4 {
        return false;
    }
    a[0] <= b[2] && a[2] >= b[0] && a[1] <= b[3] && a[3] >= b[1]
}

fn polygons_overlap(rings_a: &[Vec<[f64; 2]>], bbox_a: &[f64], rings_b: &[Vec<[f64; 2]>], bbox_b: &[f64]) -> bool {
    if !bbox_overlaps(bbox_a, bbox_b) || rings_a.is_empty() || rings_b.is_empty() {
        return false;
    }
    let ca = ring_centroid(&rings_a[0]);
    let cb = ring_centroid(&rings_b[0]);
    if point_in_polygon(ca[0], ca[1], rings_b) || point_in_polygon(cb[0], cb[1], rings_a) {
        return true;
    }
    if rings_a[0].iter().any(|p| point_in_polygon(p[0], p[1], rings_b)) {
        return true;
    }
    rings_b[0].iter().any(|p| point_in_polygon(p[0], p[1], rings_a))
}

fn parse_wkt_polygon(wkt: &str) -> Result<Vec<Vec<[f64; 2]>>, String> {
    let trimmed = wkt.trim();
    let upper = trimmed.to_uppercase();
    if !upper.starts_with("POLYGON") {
        return Err("WKT deve iniciar com POLYGON((...)).".into());
    }
    let start = trimmed.find("((").ok_or_else(|| "Sintaxe WKT inválida: esperado '(('.".to_string())?;
    let end = trimmed.rfind("))").ok_or_else(|| "Sintaxe WKT inválida: esperado '))'.".to_string())?;
    let inner = &trimmed[start + 2..end];
    let mut rings = Vec::new();
    for ring_str in inner.split("),(") {
        let mut pts = Vec::new();
        for pair in ring_str.split(',') {
            let nums: Vec<f64> = pair
                .split_whitespace()
                .filter_map(|s| s.parse::<f64>().ok())
                .collect();
            if nums.len() >= 2 {
                pts.push([nums[0], nums[1]]);
            }
        }
        rings.push(normalize_ring(pts)?);
    }
    if rings.is_empty() {
        return Err("Nenhum anel válido encontrado no WKT.".into());
    }
    Ok(rings)
}

fn extract_tag_between<'a>(haystack: &'a str, open_tag: &str, close_tag: &str) -> Option<&'a str> {
    let s = haystack.find(open_tag)? + open_tag.len();
    let rest = &haystack[s..];
    let e = rest.find(close_tag)?;
    Some(rest[..e].trim())
}

type RawSpatialTuple = (String, String, String, String, i32, i32, Vec<Vec<[f64; 2]>>);

fn parse_kml_features(
    kml: &str,
    default_crop: &str,
    default_cultivar: &str,
    default_alt: i32,
) -> Result<Vec<RawSpatialTuple>, String> {
    let mut out = Vec::new();
    let mut rest = kml;
    let mut idx = 0usize;
    while let Some(pm_start) = rest.find("<Placemark") {
        let after_start = &rest[pm_start..];
        let pm_end = match after_start.find("</Placemark>") {
            Some(e) => e + "</Placemark>".len(),
            None => break,
        };
        let block = &after_start[..pm_end];
        rest = &after_start[pm_end..];

        if let Some(coords_raw) = extract_tag_between(block, "<coordinates>", "</coordinates>") {
            let mut pts = Vec::new();
            for token in coords_raw.split_whitespace() {
                let parts: Vec<&str> = token.split(',').collect();
                if parts.len() >= 2 {
                    if let (Ok(lon), Ok(lat)) = (parts[0].trim().parse::<f64>(), parts[1].trim().parse::<f64>()) {
                        pts.push([lon, lat]);
                    }
                }
            }
            if let Ok(norm) = normalize_ring(pts) {
                idx += 1;
                let raw_name = extract_tag_between(block, "<name>", "</name>")
                    .unwrap_or("Talhao KML")
                    .to_string();
                let code = format!("VF-KML-{idx:02}");
                let crop = if raw_name.to_lowercase().contains("maca") || raw_name.to_lowercase().contains("maçã") {
                    "maca".to_string()
                } else {
                    default_crop.to_string()
                };
                out.push((code, raw_name, crop, default_cultivar.to_string(), default_alt, 320, vec![norm]));
            }
        }
    }
    if out.is_empty() {
        return Err("Nenhum Placemark com <coordinates> válido encontrado no KML.".into());
    }
    Ok(out)
}

/// Analisa GeoJSON, KML ou WKT, computa area/perimetro/centroide e detecta sobreposicao com parcelas existentes.
pub fn parse_and_analyze_spatial(
    req: &SpatialAnalyzeRequest,
    existing_parcels: &[Parcel],
) -> Result<(String, Vec<ParsedSpatialFeature>), String> {
    let trimmed = req.content.trim();
    if trimmed.is_empty() {
        return Err("Conteudo espacial vazio. Envie GeoJSON, KML ou WKT.".into());
    }

    let fmt = if req.format == "auto" {
        if trimmed.starts_with('{') || trimmed.starts_with('[') {
            "geojson"
        } else if trimmed.starts_with('<') || trimmed.contains("<kml") || trimmed.contains("<Placemark") {
            "kml"
        } else if trimmed.to_uppercase().starts_with("POLYGON") {
            "wkt"
        } else {
            return Err("Formato espacial não reconhecido. Use GeoJSON, KML 2.2 ou WKT POLYGON.".into());
        }
    } else {
        req.format.as_str()
    };

    let mut raw_items: Vec<RawSpatialTuple> = Vec::new();

    match fmt {
        "geojson" => {
            let val: Value = serde_json::from_str(trimmed)
                .map_err(|e| format!("JSON/GeoJSON invalido: {e}"))?;
            let gtype = val.get("type").and_then(|v| v.as_str()).unwrap_or("");
            let features_vec: Vec<Value> = match gtype {
                "FeatureCollection" => val
                    .get("features")
                    .and_then(|f| f.as_array())
                    .cloned()
                    .unwrap_or_default(),
                "Feature" => vec![val],
                "Polygon" | "MultiPolygon" => vec![json!({"type": "Feature", "properties": {}, "geometry": val})],
                _ => return Err("GeoJSON deve ser FeatureCollection, Feature, Polygon ou MultiPolygon.".into()),
            };
            for (i, feat) in features_vec.iter().enumerate() {
                let geom = match feat.get("geometry") {
                    Some(g) => g,
                    None => continue,
                };
                let rings = extract_rings_from_geojson_geom(geom);
                if rings.is_empty() {
                    continue;
                }
                let props = feat.get("properties").cloned().unwrap_or_else(|| json!({}));
                let code = props
                    .get("code")
                    .or_else(|| props.get("codigo"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| format!("VF-IMP-{:02}", i + 1));
                let name = props
                    .get("name")
                    .or_else(|| props.get("nome"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| format!("Talhao Importado {}", i + 1));
                let crop = props
                    .get("crop_type")
                    .or_else(|| props.get("cultura"))
                    .and_then(|v| v.as_str())
                    .map(|s| if s.to_lowercase().contains("mac") { "maca".into() } else { "uva".into() })
                    .unwrap_or_else(|| req.default_crop_type.clone());
                let cultivar = props
                    .get("cultivar")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| req.default_cultivar.clone());
                let alt = props
                    .get("altitude_m")
                    .and_then(|v| v.as_i64())
                    .map(|v| v as i32)
                    .unwrap_or(req.default_altitude_m);
                let chill = props
                    .get("chilling_hours_req")
                    .and_then(|v| v.as_i64())
                    .map(|v| v as i32)
                    .unwrap_or(if crop == "maca" { 550 } else { 320 });
                raw_items.push((code, name, crop, cultivar, alt, chill, rings));
            }
            if raw_items.is_empty() {
                return Err("Nenhuma geometria Polygon/MultiPolygon válida encontrada no GeoJSON.".into());
            }
        }
        "kml" => {
            raw_items = parse_kml_features(trimmed, &req.default_crop_type, &req.default_cultivar, req.default_altitude_m)?;
        }
        "wkt" => {
            let rings = parse_wkt_polygon(trimmed)?;
            raw_items.push((
                "VF-WKT-01".into(),
                "Talhao Importado WKT".into(),
                req.default_crop_type.clone(),
                req.default_cultivar.clone(),
                req.default_altitude_m,
                320,
                rings,
            ));
        }
        other => return Err(format!("Formato espacial nao suportado: '{other}'.")),
    }

    let existing_rings: Vec<(&Parcel, Vec<Vec<[f64; 2]>>)> = existing_parcels
        .iter()
        .map(|p| (p, extract_rings_from_geojson_geom(&p.geometry)))
        .collect();

    let mut analyzed = Vec::new();
    for (code, name, crop_type, cultivar, altitude_m, chilling_hours_req, rings) in raw_items {
        let area_ha = polygon_area_ha(&rings);
        let perimeter_m = ring_perimeter_m(&rings[0]);
        let centroid = ring_centroid(&rings[0]);
        let bbox = ring_bbox(&rings[0]);
        let vertex_count = rings[0].len().saturating_sub(1);

        let mut overlaps_with = Vec::new();
        for (ep, erings) in &existing_rings {
            if polygons_overlap(&rings, &bbox, erings, &ep.bbox) {
                overlaps_with.push(ep.id.clone());
            }
        }

        analyzed.push(ParsedSpatialFeature {
            code,
            name,
            crop_type,
            cultivar,
            altitude_m,
            chilling_hours_req,
            area_ha,
            perimeter_m,
            vertex_count,
            centroid,
            bbox,
            geometry: rings_to_geojson_polygon(&rings),
            overlaps_with,
        });
    }

    Ok((fmt.to_string(), analyzed))
}

impl ParsedSpatialFeature {
    pub fn into_parcel_create(self, property_id: Option<String>) -> ParcelCreateIn {
        ParcelCreateIn {
            id: None,
            property_id,
            code: self.code,
            name: self.name,
            crop_type: self.crop_type.clone(),
            cultivar: self.cultivar,
            area_ha: self.area_ha.max(0.05),
            altitude_m: self.altitude_m,
            training_system: if self.crop_type == "maca" {
                "Lider central adensado".into()
            } else {
                "Espaldeira vertical (VSP)".into()
            },
            chilling_hours_req: self.chilling_hours_req,
            ndvi_current: 0.68,
            ndre_current: 0.50,
            disease_pct: 2.1,
            clusters_3d_est: (self.area_ha * 3200.0).round() as i64,
            estimated_yield_t_ha: if self.crop_type == "maca" { 38.0 } else { 9.2 },
            maturity_stage: 3,
            recommended_action: "Talhao importado via GIS; calibrar monitoramento Sentinel-2 e estação IoT.".into(),
            geometry: Some(self.geometry),
            bbox: Some(self.bbox),
        }
    }
}

/// Localiza em qual parcela o ponto GPS (lat, lon) esta contido, ou retorna a mais proxima e distancia em metros.
pub fn locate_gps_point(parcels: &[Parcel], lat: f64, lon: f64) -> Value {
    let mut inside: Option<&Parcel> = None;
    let mut nearest: Option<(&Parcel, f64)> = None;

    for p in parcels {
        let rings = extract_rings_from_geojson_geom(&p.geometry);
        if rings.is_empty() {
            continue;
        }
        if point_in_polygon(lon, lat, &rings) {
            inside = Some(p);
            nearest = Some((p, 0.0));
            break;
        }
        let c = ring_centroid(&rings[0]);
        let dist = haversine_distance_m(lon, lat, c[0], c[1]);
        match nearest {
            Some((_, best)) if dist >= best => {}
            _ => nearest = Some((p, (dist * 10.0).round() / 10.0)),
        }
    }

    json!({
        "lat": lat,
        "lon": lon,
        "inside_parcel": inside,
        "nearest_parcel": nearest.map(|(p, _)| p),
        "distance_m": nearest.map(|(_, d)| d).unwrap_or(-1.0)
    })
}

/// Subdivide uma parcela em grade de subzonas agronomicas VRA (rows x cols) retornando GeoJSON FeatureCollection.
pub fn build_management_subzones(parcel: &Parcel, rows: usize, cols: usize) -> Value {
    let rows = rows.clamp(1, 6);
    let cols = cols.clamp(1, 6);
    let rings = extract_rings_from_geojson_geom(&parcel.geometry);
    let bbox = if parcel.bbox.len() >= 4 {
        parcel.bbox.clone()
    } else if !rings.is_empty() {
        ring_bbox(&rings[0])
    } else {
        vec![-50.886, -28.516, -50.883, -28.511]
    };

    let (min_x, min_y, max_x, max_y) = (bbox[0], bbox[1], bbox[2], bbox[3]);
    let dx = (max_x - min_x) / (cols as f64);
    let dy = (max_y - min_y) / (rows as f64);

    let mut features = Vec::new();
    for r in 0..rows {
        for c in 0..cols {
            let x0 = min_x + (c as f64) * dx;
            let x1 = x0 + dx;
            let y0 = min_y + (r as f64) * dy;
            let y1 = y0 + dy;
            let cx = (x0 + x1) / 2.0;
            let cy = (y0 + y1) / 2.0;

            // Mantem celulas cujo centroide cai dentro do poligono (ou inclui todas se poligono muito irregular)
            if !rings.is_empty() && !point_in_polygon(cx, cy, &rings) {
                continue;
            }
            let cell_ring = vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]];
            let cell_area = polygon_area_ha(std::slice::from_ref(&cell_ring));
            // Variacao espacial realista deterministica por posicao na encosta
            let grad = ((r as f64) - (rows as f64 - 1.0) / 2.0) * 0.045
                + ((c as f64) - (cols as f64 - 1.0) / 2.0) * 0.03;
            let ndvi_z = (parcel.ndvi_current - grad).clamp(0.25, 0.92);
            let spray_l_ha = (220.0 + (1.0 - ndvi_z) * 240.0 + parcel.disease_pct * 6.0).round();
            let priority_label = if spray_l_ha >= 340.0 {
                "Alta (intervencao dirigida)"
            } else if spray_l_ha >= 270.0 {
                "Media (dose calibrada)"
            } else {
                "Baixa (economia de calda)"
            };

            features.push(json!({
                "type": "Feature",
                "properties": {
                    "zone_id": format!("{}-Z{}C{}", parcel.code, r + 1, c + 1),
                    "parcel_id": parcel.id,
                    "row": r + 1,
                    "col": c + 1,
                    "area_ha": cell_area,
                    "centroid": [round6(cx), round6(cy)],
                    "ndvi_zone": (ndvi_z * 100.0).round() / 100.0,
                    "spray_l_ha": spray_l_ha,
                    "priority_label": priority_label
                },
                "geometry": rings_to_geojson_polygon(&[cell_ring])
            }));
        }
    }

    json!({
        "type": "FeatureCollection",
        "parcel_id": parcel.id,
        "grid": {"rows": rows, "cols": cols},
        "zones_count": features.len(),
        "features": features
    })
}
