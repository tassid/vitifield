use serde_json::json;

use crate::config::AppConfig;
use crate::db::Database;
use crate::models::{AlertOut, IoTReadingIn, Parcel};

pub async fn evaluate_iot_and_create_alerts(
    db: &Database,
    http: &reqwest::Client,
    cfg: &AppConfig,
    parcel: &Parcel,
    reading: &IoTReadingIn,
) -> Vec<AlertOut> {
    let mut created = Vec::new();

    // 1. Alerta de Geada (critico <= 0 C, alto <= 2 C)
    if reading.temperature_c <= 0.0 {
        if let Ok(a) = db.insert_alert(
            &parcel.id,
            "geada",
            "critico",
            &format!("GEADA CRÍTICA em {} ({:.1} C)", parcel.name, reading.temperature_c),
            &format!(
                "Sensor {} registrou {:.1} C na cota {} m. Acionar proteção antigeada imediatamente.",
                reading.source, reading.temperature_c, parcel.altitude_m
            ),
        ) {
            created.push(a);
        }
    } else if reading.temperature_c <= 2.0 {
        if let Ok(a) = db.insert_alert(
            &parcel.id,
            "geada",
            "alto",
            &format!("Alerta de Geada em {} ({:.1} C)", parcel.name, reading.temperature_c),
            &format!(
                "Temperatura próxima ao congelamento ({:.1} C, UR {:.0}%). Monitorar gemas e floração.",
                reading.temperature_c, reading.relative_humidity_pct
            ),
        ) {
            created.push(a);
        }
    }

    // 2. Mildio da videira (uva) ou Sarna da macieira (maca)
    if parcel.crop_type == "uva"
        && reading.temperature_c >= 10.0
        && (reading.precipitation_mm >= 10.0 || (reading.leaf_wetness_hours >= 6.0 && reading.relative_humidity_pct >= 85.0))
    {
        if let Ok(a) = db.insert_alert(
            &parcel.id,
            "mildio",
            "alto",
            &format!("Risco de Míldio (Regra 3-10) em {}", parcel.name),
            &format!(
                "Chuva {:.1} mm, {:.1}h molhamento foliar a {:.1} C e UR {:.0}%. Avaliar pulverização localizada.",
                reading.precipitation_mm, reading.leaf_wetness_hours, reading.temperature_c, reading.relative_humidity_pct
            ),
        ) {
            created.push(a);
        }
    } else if parcel.crop_type == "maca"
        && reading.temperature_c >= 10.0
        && reading.leaf_wetness_hours >= 9.0
    {
        if let Ok(a) = db.insert_alert(
            &parcel.id,
            "sarna",
            "alto",
            &format!("Limiar de Sarna (Mills) em {}", parcel.name),
            &format!(
                "{:.1}h de molhamento foliar a {:.1} C em {}. Avaliar proteção fungicida preventiva.",
                reading.leaf_wetness_hours, reading.temperature_c, parcel.cultivar
            ),
        ) {
            created.push(a);
        }
    }

    // 3. Estresse hidrico (umidade do solo <= 22%)
    if reading.soil_moisture_pct <= 22.0 {
        if let Ok(a) = db.insert_alert(
            &parcel.id,
            "hidrico",
            "moderado",
            &format!("Déficit Hídrico no Solo em {}", parcel.name),
            &format!(
                "Umidade do solo caiu para {:.1}% (limiar 22%). Recomenda-se pulso de irrigação localizado.",
                reading.soil_moisture_pct
            ),
        ) {
            created.push(a);
        }
    }

    // Disparo opcional assincrono para webhook (Telegram / WhatsApp / n8n na OCI)
    if let Some(webhook) = &cfg.alert_webhook_url {
        for alert in &created {
            let payload = json!({
                "text": format!("[VitiField {}] {}: {}", alert.severity.to_uppercase(), alert.title, alert.message),
                "alert": alert,
            });
            let _ = http.post(webhook).json(&payload).send().await;
        }
    }

    created
}
