use chrono::{Duration, Utc};
use serde_json::{json, Value};

use crate::config::AppConfig;
use crate::models::Parcel;

pub fn generate_gee_script(parcel: &Parcel) -> String {
    let coords = parcel
        .geometry
        .get("coordinates")
        .and_then(|c| c.get(0))
        .map(|v| v.to_string())
        .unwrap_or_else(|| "[]".to_string());

    format!(
        r#"# Google Earth Engine (Python API) — Serie Temporal Sentinel-2 (NDVI, NDRE, NDWI)
# Parcela: {name} ({code}) | Cultura: {crop} ({cultivar})
# Uso recomendado: analise historica/academica (Contributor Tier gratuito: 1.000 EECU-h/mes)
import ee

ee.Initialize(project="seu-projeto-gee")

roi = ee.Geometry.Polygon([{coords}])

def mask_s2_clouds(image):
    scl = image.select("SCL")
    mask = scl.eq(4).Or(scl.eq(5))
    return image.updateMask(mask).divide(10000).copyProperties(image, ["system:time_start"])

def add_indices(image):
    ndvi = image.normalizedDifference(["B8", "B4"]).rename("NDVI")
    ndre = image.normalizedDifference(["B8A", "B5"]).rename("NDRE")
    ndwi = image.normalizedDifference(["B8", "B11"]).rename("NDWI")
    return image.addBands([ndvi, ndre, ndwi])

col = (
    ee.ImageCollection("COPERNICUS/S2_SR_HARMONIZED")
    .filterBounds(roi)
    .filterDate("2024-09-01", "2026-04-30")
    .filter(ee.Filter.lt("CLOUDY_PIXEL_PERCENTAGE", 20))
    .map(mask_s2_clouds)
    .map(add_indices)
)

def reduce_parcel(img):
    stats = img.select(["NDVI", "NDRE", "NDWI"]).reduceRegion(
        reducer=ee.Reducer.mean(), geometry=roi, scale=10, maxPixels=1e7
    )
    return ee.Feature(None, stats).set("date", img.date().format("YYYY-MM-dd"))

series = col.map(reduce_parcel).getInfo()
print("Datas limpas:", len(series["features"]))
"#,
        name = parcel.name,
        code = parcel.code,
        crop = parcel.crop_type,
        cultivar = parcel.cultivar,
        coords = coords
    )
}

pub async fn search_sentinel2_scenes(
    http: &reqwest::Client,
    cfg: &AppConfig,
    parcel: &Parcel,
    days_back: i64,
    max_cloud: f64,
) -> Value {
    let end_dt = Utc::now();
    let start_dt = end_dt - Duration::days(days_back);
    let dt_range = format!(
        "{}/{}",
        start_dt.format("%Y-%m-%dT00:00:00Z"),
        end_dt.format("%Y-%m-%dT23:59:59Z")
    );
    let payload = json!({
        "collections": ["sentinel-2-l2a"],
        "bbox": parcel.bbox,
        "datetime": dt_range,
        "limit": 10,
    });

    match http.post(&cfg.copernicus_stac_url).json(&payload).send().await {
        Ok(resp) if resp.status().is_success() => match resp.json::<Value>().await {
            Ok(data) => {
                let mut scenes = Vec::new();
                if let Some(feats) = data.get("features").and_then(|f| f.as_array()) {
                    for f in feats {
                        let props = f.get("properties").cloned().unwrap_or_else(|| json!({}));
                        let cc = props.get("eo:cloud_cover").and_then(|v| v.as_f64());
                        if let Some(c) = cc {
                            if c > max_cloud {
                                continue;
                            }
                        }
                        scenes.push(json!({
                            "scene_id": f.get("id").and_then(|v| v.as_str()).unwrap_or("unknown"),
                            "datetime": props.get("datetime").and_then(|v| v.as_str()),
                            "cloud_cover_pct": cc.map(|c| (c * 10.0).round() / 10.0),
                            "platform": props.get("platform").and_then(|v| v.as_str()).unwrap_or("sentinel-2"),
                            "gsd_m": 10,
                        }));
                    }
                }
                scenes.truncate(6);
                json!({
                    "source": "Copernicus Data Space Ecosystem STAC API (ao vivo via Rust/reqwest)",
                    "live": true,
                    "parcel_id": parcel.id,
                    "parcel_name": parcel.name,
                    "bbox": parcel.bbox,
                    "ndvi_current": parcel.ndvi_current,
                    "ndre_current": parcel.ndre_current,
                    "scenes_found": scenes.len(),
                    "scenes": scenes,
                    "gee_script": generate_gee_script(parcel),
                })
            }
            Err(e) => offline_scenes(parcel, &format!("erro JSON: {e}")),
        },
        Ok(resp) => offline_scenes(parcel, &format!("HTTP {}", resp.status())),
        Err(e) => offline_scenes(parcel, &format!("erro rede: {e}")),
    }
}

fn offline_scenes(parcel: &Parcel, reason: &str) -> Value {
    json!({
        "source": format!("Fallback offline Sentinel-2 ({reason})"),
        "live": false,
        "parcel_id": parcel.id,
        "parcel_name": parcel.name,
        "bbox": parcel.bbox,
        "ndvi_current": parcel.ndvi_current,
        "ndre_current": parcel.ndre_current,
        "scenes_found": 2,
        "scenes": [
            {"scene_id": "S2A_MSIL2A_DEMO_01", "datetime": "2026-11-28T13:32:11Z", "cloud_cover_pct": 4.2, "platform": "sentinel-2a", "gsd_m": 10},
            {"scene_id": "S2B_MSIL2A_DEMO_02", "datetime": "2026-11-18T13:32:09Z", "cloud_cover_pct": 9.8, "platform": "sentinel-2b", "gsd_m": 10},
        ],
        "gee_script": generate_gee_script(parcel),
    })
}
