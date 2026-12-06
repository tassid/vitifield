use chrono::Utc;
use serde_json::{json, Value};

use crate::models::Parcel;

pub fn build_variable_rate_geojson(parcel: &Parcel) -> Value {
    let (spray_l_ha, zone_class) = if parcel.disease_pct >= 10.0 {
        (420.0, "intervencao_prioritaria")
    } else if parcel.disease_pct >= 5.0 {
        (260.0, "pulverizacao_localizada")
    } else {
        (0.0, "sem_aplicacao_corretiva")
    };

    let irrigation_mm = if parcel.ndvi_current < 0.50 {
        6.5
    } else if parcel.ndvi_current < 0.65 {
        3.5
    } else {
        0.0
    };

    let harvest_lot = if parcel.maturity_stage >= 4 {
        "Lote 1 (prioritario)"
    } else {
        "Lote 2 (aguardar maturação)"
    };

    json!({
        "type": "FeatureCollection",
        "name": format!("prescricao_taxa_variavel_{}", parcel.code),
        "metadata": {
            "generated_at": Utc::now().to_rfc3339(),
            "platform": "VitiField Pro (Rust Native Engine)",
            "compatible_standards": ["GeoJSON RFC 7946", "PostGIS SRID 4326", "Oracle SDO_GEOMETRY"],
        },
        "features": [{
            "type": "Feature",
            "id": parcel.id,
            "geometry": parcel.geometry,
            "properties": {
                "parcel_code": parcel.code,
                "parcel_name": parcel.name,
                "crop_type": parcel.crop_type,
                "cultivar": parcel.cultivar,
                "area_ha": parcel.area_ha,
                "management_zone": zone_class,
                "spray_prescription_l_ha": spray_l_ha,
                "irrigation_prescription_mm_day": irrigation_mm,
                "selective_harvest_lot": harvest_lot,
                "ndvi_current": parcel.ndvi_current,
                "disease_pct": parcel.disease_pct,
                "clusters_3d_est": parcel.clusters_3d_est,
                "recommended_action": parcel.recommended_action,
            }
        }]
    })
}
