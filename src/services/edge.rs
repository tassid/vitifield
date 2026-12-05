use base64::{engine::general_purpose::STANDARD, Engine};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::models::{IoTReadingIn, Parcel};
use crate::services::lorawan::{
    bytes_to_hex, decode_compact_10b_bytes, decode_hex_bytes, decode_lorawan_uplink,
    encode_compact_10b_bytes, LoRaWanUplink,
};

pub const AU915_SB2_FREQUENCIES_MHZ: [f64; 8] = [
    916.8, 917.0, 917.2, 917.4, 917.6, 917.8, 918.0, 918.2,
];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EdgeNodeRecord {
    pub device_id: String,
    pub parcel_id: String,
    pub gateway_id: String,
    pub protocol: String,
    pub dev_eui: String,
    pub sub_band: String,
    pub spreading_factor: Option<u8>,
    pub frequency_mhz: Option<f64>,
    pub last_rssi_dbm: Option<i32>,
    pub last_snr_db: Option<f64>,
    pub link_quality: String,
    pub battery_v: Option<f64>,
    pub packets_total: i64,
    pub buffered_replays_total: i64,
    pub last_payload_b64: String,
    pub last_seen_at: String,
    pub created_at: String,
}

#[derive(Clone, Debug)]
pub struct EdgeNodeUpsert {
    pub device_id: String,
    pub parcel_id: String,
    pub gateway_id: String,
    pub protocol: String,
    pub dev_eui: String,
    pub sub_band: String,
    pub spreading_factor: Option<u8>,
    pub frequency_mhz: Option<f64>,
    pub last_rssi_dbm: Option<i32>,
    pub last_snr_db: Option<f64>,
    pub battery_v: Option<f64>,
    pub buffered_offline: bool,
    pub last_payload_b64: String,
    pub seen_at: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct EdgeNodeView {
    #[serde(flatten)]
    pub node: EdgeNodeRecord,
    pub status: String,
    pub minutes_since_last_seen: Option<i64>,
    pub battery_pct_est: Option<u8>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EdgeCodecRequest {
    /// "encode" ou "decode"
    #[serde(default = "default_encode_mode")]
    pub mode: String,
    // Campos para mode = "encode"
    pub temperature_c: Option<f64>,
    pub relative_humidity_pct: Option<f64>,
    pub soil_moisture_pct: Option<f64>,
    pub leaf_wetness_hours: Option<f64>,
    pub precipitation_mm: Option<f64>,
    // Campos para mode = "decode"
    pub frm_payload: Option<String>,
    pub hex_payload: Option<String>,
    // Parametros opcionais de radio AU915 e autonomia 18650
    #[serde(default = "default_sf")]
    pub spreading_factor: u8,
    #[serde(default = "default_bw_khz")]
    pub bandwidth_khz: u16,
    #[serde(default = "default_cr")]
    pub coding_rate_denom: u8,
    #[serde(default = "default_interval_sec")]
    pub tx_interval_sec: u32,
    #[serde(default = "default_battery_mah")]
    pub battery_mah: f64,
    pub rssi_dbm: Option<i32>,
    pub snr_db: Option<f64>,
}

fn default_encode_mode() -> String {
    "encode".to_string()
}
fn default_sf() -> u8 {
    9
}
fn default_bw_khz() -> u16 {
    125
}
fn default_cr() -> u8 {
    5
}
fn default_interval_sec() -> u32 {
    900
}
fn default_battery_mah() -> f64 {
    3000.0
}

#[derive(Clone, Debug, Serialize)]
pub struct ByteFieldBreakdown {
    pub field: &'static str,
    pub byte_range: &'static str,
    pub data_type: &'static str,
    pub scale: &'static str,
    pub raw_int: i32,
    pub hex: String,
    pub engineering_value: f64,
    pub unit: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct LoRaRfProfile {
    pub region: &'static str,
    pub sub_band: &'static str,
    pub anatel_channels_mhz: Vec<f64>,
    pub payload_bytes: usize,
    pub lorawan_mac_overhead_bytes: usize,
    pub spreading_factor: u8,
    pub bandwidth_khz: u16,
    pub coding_rate: String,
    pub low_data_rate_optimize: bool,
    pub symbol_duration_ms: f64,
    pub time_on_air_ms: f64,
    pub max_tx_per_hour_1pct_ref: u32,
    pub link_quality: String,
    pub link_margin_note: String,
    pub estimated_battery_days_no_solar: f64,
    pub avg_current_ua: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct EdgeCodecResponse {
    pub mode: String,
    pub payload_bytes: usize,
    pub hex_payload: String,
    pub frm_payload_base64: String,
    pub temperature_c: f64,
    pub relative_humidity_pct: f64,
    pub soil_moisture_pct: f64,
    pub leaf_wetness_hours: f64,
    pub precipitation_mm: f64,
    pub quantization_error: Value,
    pub breakdown: Vec<ByteFieldBreakdown>,
    pub rf_au915: LoRaRfProfile,
    pub firmware_compatibility: &'static str,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EdgeBatchRequest {
    pub gateway_id: Option<String>,
    #[serde(default = "default_bridge_source")]
    pub bridge_version: String,
    pub items: Vec<EdgeBatchItem>,
}

fn default_bridge_source() -> String {
    "vitifield-mqtt-bridge/5.6".to_string()
}

#[derive(Clone, Debug, Deserialize)]
pub struct EdgeBatchItem {
    pub event_id: Option<String>,
    pub device_id: Option<String>,
    pub dev_eui: Option<String>,
    pub parcel_id: Option<String>,
    pub gateway_id: Option<String>,
    pub protocol: Option<String>,
    pub recorded_at: Option<String>,
    #[serde(default)]
    pub buffered_offline: bool,
    pub rssi_dbm: Option<i32>,
    pub snr_db: Option<f64>,
    pub spreading_factor: Option<u8>,
    pub frequency_mhz: Option<f64>,
    pub battery_v: Option<f64>,
    // Payload binario LoRaWAN ou envelope TTN/ChirpStack
    pub frm_payload: Option<String>,
    pub hex_payload: Option<String>,
    pub decoded_payload: Option<Value>,
    pub end_device_ids: Option<Value>,
    pub uplink_message: Option<Value>,
    #[serde(rename = "deviceInfo")]
    pub device_info: Option<Value>,
    pub data: Option<String>,
    pub object: Option<Value>,
    #[serde(rename = "rxInfo")]
    pub rx_info: Option<Value>,
    #[serde(rename = "txInfo")]
    pub tx_info: Option<Value>,
    // Ou leitura estruturada direta de estacao MQTT/ESP32
    pub temperature_c: Option<f64>,
    pub relative_humidity_pct: Option<f64>,
    pub soil_moisture_pct: Option<f64>,
    pub leaf_wetness_hours: Option<f64>,
    pub precipitation_mm: Option<f64>,
    pub source: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ResolvedBatchReading {
    pub event_id: Option<String>,
    pub reading: IoTReadingIn,
    pub recorded_at: Option<String>,
    pub node_upsert: EdgeNodeUpsert,
    pub format: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct EdgeBatchItemOutcome {
    pub index: usize,
    pub event_id: Option<String>,
    pub status: &'static str,
    pub device_id: Option<String>,
    pub parcel_id: Option<String>,
    pub format: Option<String>,
    pub reading_id: Option<i64>,
    pub alerts_triggered: usize,
    pub buffered_offline: bool,
    pub error: Option<String>,
}

/// Classifica qualidade de enlace RF LoRaWAN (AU915) por RSSI (dBm) e SNR (dB).
pub fn classify_rf_link_quality(rssi_dbm: Option<i32>, snr_db: Option<f64>) -> (&'static str, &'static str) {
    match (rssi_dbm, snr_db) {
        (Some(rssi), Some(snr)) => {
            if rssi >= -95 && snr >= 5.0 {
                ("excelente", "Margem RF ampla (>15 dB); apto para ADR em SF7/SF8 com menor consumo.")
            } else if rssi >= -112 && snr >= -2.5 {
                ("bom", "Enlace estavel em vinhedo/pomar; operar em SF8–SF10 conforme copa.")
            } else if rssi >= -122 && snr >= -10.0 {
                ("marginal", "Sinal proximo ao limite; elevar antena 915 MHz ou usar SF10/SF11.")
            } else {
                ("critico", "Risco elevado de perda de pacotes; reposicionar gateway ou antena direcional.")
            }
        }
        (Some(rssi), None) => {
            if rssi >= -95 {
                ("excelente", "RSSI forte (SNR nao informado).")
            } else if rssi >= -112 {
                ("bom", "RSSI operacional adequado (SNR nao informado).")
            } else if rssi >= -122 {
                ("marginal", "RSSI fraco; recomenda-se verificar visada e antena.")
            } else {
                ("critico", "RSSI critico (<-122 dBm); alto risco de queda de uplink.")
            }
        }
        (None, Some(snr)) => {
            if snr >= 5.0 {
                ("excelente", "SNR positivo elevado (RSSI nao informado).")
            } else if snr >= -2.5 {
                ("bom", "SNR estavel para demodulacao LoRa.")
            } else if snr >= -10.0 {
                ("marginal", "SNR negativo; requer SF9–SF11 para recepcao confiavel.")
            } else {
                ("critico", "SNR muito baixo (<-10 dB); verificar interferencia na banda 915 MHz.")
            }
        }
        (None, None) => ("desconhecido", "Sem telemetria RF RSSI/SNR reportada pelo gateway."),
    }
}

/// Estima percentual aproximado de carga de celula Li-Ion 18650 (3,20 V = 0% .. 4,20 V = 100%).
pub fn estimate_battery_pct(battery_v: Option<f64>) -> Option<u8> {
    battery_v.map(|v| {
        let pct = ((v - 3.20) / (4.20 - 3.20) * 100.0).clamp(0.0, 100.0).round();
        pct as u8
    })
}

/// Calcula Time-on-Air (Semtech AN1200.13 / SX1276-SX1262) e autonomia estimada 18650 sem painel solar.
#[allow(clippy::too_many_arguments)]
pub fn compute_au915_rf_profile(
    payload_bytes: usize,
    sf: u8,
    bw_khz: u16,
    cr_denom: u8,
    tx_interval_sec: u32,
    battery_mah: f64,
    rssi_dbm: Option<i32>,
    snr_db: Option<f64>,
) -> Result<LoRaRfProfile, String> {
    if !(7..=12).contains(&sf) {
        return Err("spreading_factor deve estar entre 7 e 12 (SF7..SF12).".to_string());
    }
    if bw_khz != 125 && bw_khz != 250 && bw_khz != 500 {
        return Err("bandwidth_khz deve ser 125, 250 ou 500 kHz.".to_string());
    }
    if !(5..=8).contains(&cr_denom) {
        return Err("coding_rate_denom deve estar entre 5 (4/5) e 8 (4/8).".to_string());
    }
    if !(30..=86_400).contains(&tx_interval_sec) {
        return Err("tx_interval_sec deve estar entre 30 s e 86400 s.".to_string());
    }
    if !battery_mah.is_finite() || !(200.0..=50_000.0).contains(&battery_mah) {
        return Err("battery_mah deve estar entre 200 e 50000 mAh.".to_string());
    }

    // Overhead padrao LoRaWAN MAC (MHDR 1 + FHDR 7 + FPort 1 + MIC 4 = 13 bytes)
    let mac_overhead = 13usize;
    let pl = (payload_bytes + mac_overhead) as f64;
    let bw_hz = (bw_khz as f64) * 1000.0;
    let t_sym_ms = (2.0_f64.powi(sf as i32) / bw_hz) * 1000.0;

    // Low Data Rate Optimize obrigatorio quando t_sym >= 16 ms (ex.: SF11/SF12 em 125 kHz)
    let de = if t_sym_ms >= 16.0 { 1.0 } else { 0.0 };
    let crc = 1.0; // Uplink CRC habilitado
    let ih = 0.0; // Explicit header
    let cr_factor = (cr_denom - 4) as f64; // 1 para 4/5 .. 4 para 4/8

    let n_preamble = 8.0;
    let t_preamble_ms = (n_preamble + 4.25) * t_sym_ms;

    let inner = (8.0 * pl - 4.0 * (sf as f64) + 28.0 + 16.0 * crc - 20.0 * ih)
        / (4.0 * ((sf as f64) - 2.0 * de));
    let payload_symb_nb = 8.0 + inner.ceil().max(0.0) * (cr_factor + 4.0);
    let t_payload_ms = payload_symb_nb * t_sym_ms;
    let toa_ms = t_preamble_ms + t_payload_ms;

    // Referencia conservadora de 1% de duty-cycle (AU915 nao impoe 1%, mas ANATEL limita dwell time; bom indicador de espectro)
    let max_tx_1pct = if toa_ms > 0.0 {
        ((36_000.0 / toa_ms).floor() as u32).max(1)
    } else {
        1
    };

    // Modelo energetico realista de no ESP32 + SX1276 em Deep Sleep:
    // - Deep sleep (ESP32 + regulador + DS18B20/BME280 desligados): 38 uA
    // - Leitura de sensores (2.2 s @ 42 mA)
    // - TX LoRa +20 dBm (toa_ms @ 125 mA) + janelas RX1/RX2 (0.18 s @ 18 mA)
    let interval_s = tx_interval_sec as f64;
    let tx_s = toa_ms / 1000.0;
    let sense_s = 2.2_f64.min(interval_s * 0.5);
    let rx_s = 0.18;
    let sleep_s = (interval_s - sense_s - tx_s - rx_s).max(0.0);

    let charge_mas = sleep_s * 0.038 + sense_s * 42.0 + tx_s * 125.0 + rx_s * 18.0;
    let avg_current_ma = charge_mas / interval_s;
    let avg_current_ua = avg_current_ma * 1000.0;
    // Fator 0.85 de eficiencia util da celula 18650 em frio de altitude
    let est_days = ((battery_mah * 0.85) / avg_current_ma) / 24.0;

    let (link_quality, link_margin_note) = classify_rf_link_quality(rssi_dbm, snr_db);

    Ok(LoRaRfProfile {
        region: "AU915 (Brasil / ANATEL)",
        sub_band: "Sub-Band 2 (Canais 8–15)",
        anatel_channels_mhz: AU915_SB2_FREQUENCIES_MHZ.to_vec(),
        payload_bytes,
        lorawan_mac_overhead_bytes: mac_overhead,
        spreading_factor: sf,
        bandwidth_khz: bw_khz,
        coding_rate: format!("4/{cr_denom}"),
        low_data_rate_optimize: de > 0.5,
        symbol_duration_ms: round2(t_sym_ms),
        time_on_air_ms: round2(toa_ms),
        max_tx_per_hour_1pct_ref: max_tx_1pct,
        link_quality: link_quality.to_string(),
        link_margin_note: link_margin_note.to_string(),
        estimated_battery_days_no_solar: round1(est_days),
        avg_current_ua: round1(avg_current_ua),
    })
}

/// Valida e executa codificacao ou decodificacao bit-a-bit do payload binario AU915 de 10 bytes.
pub fn run_edge_codec(req: &EdgeCodecRequest) -> Result<EdgeCodecResponse, String> {
    let mode = req.mode.trim().to_lowercase();
    match mode.as_str() {
        "encode" => {
            let temp = req
                .temperature_c
                .ok_or("Informe 'temperature_c' para mode='encode'.")?;
            let rh = req.relative_humidity_pct.unwrap_or(82.0);
            let soil = req.soil_moisture_pct.unwrap_or(45.0);
            let lw = req.leaf_wetness_hours.unwrap_or(0.0);
            let rain = req.precipitation_mm.unwrap_or(0.0);

            validate_reading_ranges(temp, rh, soil, lw, rain)?;

            let bytes = encode_compact_10b_bytes(temp, rh, soil, lw, rain);
            let hex = bytes_to_hex(&bytes);
            let b64 = STANDARD.encode(bytes);
            let decoded = decode_compact_10b_bytes(&bytes)?;
            let rf = compute_au915_rf_profile(
                bytes.len(),
                req.spreading_factor,
                req.bandwidth_khz,
                req.coding_rate_denom,
                req.tx_interval_sec,
                req.battery_mah,
                req.rssi_dbm,
                req.snr_db,
            )?;

            Ok(EdgeCodecResponse {
                mode: "encode".to_string(),
                payload_bytes: bytes.len(),
                hex_payload: hex,
                frm_payload_base64: b64,
                temperature_c: decoded.temperature_c,
                relative_humidity_pct: decoded.relative_humidity_pct,
                soil_moisture_pct: decoded.soil_moisture_pct,
                leaf_wetness_hours: decoded.leaf_wetness_hours,
                precipitation_mm: decoded.precipitation_mm,
                quantization_error: json!({
                    "temperature_c": round4((decoded.temperature_c - temp).abs()),
                    "relative_humidity_pct": round4((decoded.relative_humidity_pct - rh).abs()),
                    "soil_moisture_pct": round4((decoded.soil_moisture_pct - soil).abs()),
                    "leaf_wetness_hours": round4((decoded.leaf_wetness_hours - lw).abs()),
                    "precipitation_mm": round4((decoded.precipitation_mm - rain).abs()),
                }),
                breakdown: build_breakdown(&bytes, &decoded),
                rf_au915: rf,
                firmware_compatibility: "bit-exact: esp32_lorawan_node.ino <-> tools/mqtt_bridge.py <-> src/services/lorawan.rs",
            })
        }
        "decode" => {
            let raw = if let Some(b64) = req.frm_payload.as_deref().filter(|s| !s.trim().is_empty()) {
                STANDARD
                    .decode(b64.trim())
                    .map_err(|e| format!("frm_payload Base64 invalido: {e}"))?
            } else if let Some(hex) = req.hex_payload.as_deref().filter(|s| !s.trim().is_empty()) {
                decode_hex_bytes(hex)?
            } else {
                return Err("Informe 'frm_payload' (Base64) ou 'hex_payload' (20 hex chars) para mode='decode'.".to_string());
            };

            let decoded = decode_compact_10b_bytes(&raw)?;
            let bytes10: [u8; 10] = raw[0..10]
                .try_into()
                .map_err(|_| "Falha convertendo 10 bytes.".to_string())?;
            let hex = bytes_to_hex(&raw);
            let b64 = STANDARD.encode(&raw);
            let rf = compute_au915_rf_profile(
                raw.len(),
                req.spreading_factor,
                req.bandwidth_khz,
                req.coding_rate_denom,
                req.tx_interval_sec,
                req.battery_mah,
                req.rssi_dbm,
                req.snr_db,
            )?;

            Ok(EdgeCodecResponse {
                mode: "decode".to_string(),
                payload_bytes: raw.len(),
                hex_payload: hex,
                frm_payload_base64: b64,
                temperature_c: decoded.temperature_c,
                relative_humidity_pct: decoded.relative_humidity_pct,
                soil_moisture_pct: decoded.soil_moisture_pct,
                leaf_wetness_hours: decoded.leaf_wetness_hours,
                precipitation_mm: decoded.precipitation_mm,
                quantization_error: json!({
                    "temperature_c": 0.0,
                    "relative_humidity_pct": 0.0,
                    "soil_moisture_pct": 0.0,
                    "leaf_wetness_hours": 0.0,
                    "precipitation_mm": 0.0
                }),
                breakdown: build_breakdown(&bytes10, &decoded),
                rf_au915: rf,
                firmware_compatibility: "bit-exact: esp32_lorawan_node.ino <-> tools/mqtt_bridge.py <-> src/services/lorawan.rs",
            })
        }
        other => Err(format!("Modo '{other}' invalido para codec Edge. Use 'encode' ou 'decode'.")),
    }
}

pub fn validate_reading_ranges(
    temp_c: f64,
    rh_pct: f64,
    soil_pct: f64,
    leaf_wet_hours: f64,
    rain_mm: f64,
) -> Result<(), String> {
    if !temp_c.is_finite() || !(-40.0..=80.0).contains(&temp_c) {
        return Err("temperature_c fora da faixa fisica (-40 a 80 C).".to_string());
    }
    if !rh_pct.is_finite() || !(0.0..=100.0).contains(&rh_pct) {
        return Err("relative_humidity_pct deve estar entre 0 e 100%.".to_string());
    }
    if !soil_pct.is_finite() || !(0.0..=100.0).contains(&soil_pct) {
        return Err("soil_moisture_pct deve estar entre 0 e 100%.".to_string());
    }
    if !leaf_wet_hours.is_finite() || !(0.0..=1092.0).contains(&leaf_wet_hours) {
        return Err("leaf_wetness_hours deve estar entre 0 e 1092 h (u16 minutos).".to_string());
    }
    if !rain_mm.is_finite() || !(0.0..=655.35).contains(&rain_mm) {
        return Err("precipitation_mm deve estar entre 0 e 655.35 mm (u16 * 100).".to_string());
    }
    Ok(())
}

fn build_breakdown(bytes: &[u8; 10], d: &crate::services::lorawan::Compact10BDecoded) -> Vec<ByteFieldBreakdown> {
    vec![
        ByteFieldBreakdown {
            field: "temperature_c",
            byte_range: "0..2",
            data_type: "i16 big-endian",
            scale: "valor * 100",
            raw_int: d.raw_temp_i16 as i32,
            hex: bytes_to_hex(&bytes[0..2]),
            engineering_value: d.temperature_c,
            unit: "°C",
        },
        ByteFieldBreakdown {
            field: "relative_humidity_pct",
            byte_range: "2..4",
            data_type: "u16 big-endian",
            scale: "valor * 100",
            raw_int: d.raw_rh_u16 as i32,
            hex: bytes_to_hex(&bytes[2..4]),
            engineering_value: d.relative_humidity_pct,
            unit: "%",
        },
        ByteFieldBreakdown {
            field: "soil_moisture_pct",
            byte_range: "4..6",
            data_type: "u16 big-endian",
            scale: "valor * 100",
            raw_int: d.raw_soil_u16 as i32,
            hex: bytes_to_hex(&bytes[4..6]),
            engineering_value: d.soil_moisture_pct,
            unit: "%",
        },
        ByteFieldBreakdown {
            field: "leaf_wetness_hours",
            byte_range: "6..8",
            data_type: "u16 big-endian",
            scale: "horas * 60 (minutos)",
            raw_int: d.raw_leaf_wet_min_u16 as i32,
            hex: bytes_to_hex(&bytes[6..8]),
            engineering_value: d.leaf_wetness_hours,
            unit: "h",
        },
        ByteFieldBreakdown {
            field: "precipitation_mm",
            byte_range: "8..10",
            data_type: "u16 big-endian",
            scale: "valor * 100",
            raw_int: d.raw_rain_u16 as i32,
            hex: bytes_to_hex(&bytes[8..10]),
            engineering_value: d.precipitation_mm,
            unit: "mm",
        },
    ]
}

/// Converte um item de lote enviado pela ponte `tools/mqtt_bridge.py` em leitura validada + metadados de no.
pub fn resolve_batch_item(
    item: &EdgeBatchItem,
    default_gateway_id: &str,
) -> Result<ResolvedBatchReading, String> {
    let seen_at = if let Some(ref ts) = item.recorded_at {
        let trimmed = ts.trim();
        if trimmed.is_empty() {
            Utc::now().to_rfc3339()
        } else {
            DateTime::parse_from_rfc3339(trimmed)
                .map_err(|_| format!("recorded_at invalido (esperado RFC3339): '{trimmed}'"))?
                .with_timezone(&Utc)
                .to_rfc3339()
        }
    } else {
        Utc::now().to_rfc3339()
    };

    let has_lora_payload = item.frm_payload.is_some()
        || item.hex_payload.is_some()
        || item.data.is_some()
        || item.uplink_message.is_some()
        || item.decoded_payload.is_some()
        || item.object.is_some();

    if has_lora_payload {
        let uplink = LoRaWanUplink {
            parcel_id: item.parcel_id.clone(),
            device_id: item.device_id.clone(),
            gateway_id: item
                .gateway_id
                .clone()
                .or_else(|| Some(default_gateway_id.to_string())),
            dev_eui: item.dev_eui.clone(),
            end_device_ids: item.end_device_ids.clone(),
            uplink_message: item.uplink_message.clone(),
            device_info: item.device_info.clone(),
            data: item.data.clone(),
            object: item.object.clone(),
            rx_info: item.rx_info.clone(),
            tx_info: item.tx_info.clone(),
            frm_payload: item.frm_payload.clone(),
            hex_payload: item.hex_payload.clone(),
            decoded_payload: item.decoded_payload.clone(),
            rssi_dbm: item.rssi_dbm,
            snr_db: item.snr_db,
            spreading_factor: item.spreading_factor,
            frequency_mhz: item.frequency_mhz,
            battery_v: item.battery_v,
        };
        let pkt = decode_lorawan_uplink(&uplink)?;
        validate_reading_ranges(
            pkt.reading.temperature_c,
            pkt.reading.relative_humidity_pct,
            pkt.reading.soil_moisture_pct,
            pkt.reading.leaf_wetness_hours,
            pkt.reading.precipitation_mm,
        )?;
        let gw = pkt
            .gateway_id
            .clone()
            .unwrap_or_else(|| default_gateway_id.to_string());
        let proto = item
            .protocol
            .clone()
            .unwrap_or_else(|| "lorawan_au915".to_string());
        let mut reading = pkt.reading.clone();
        if let Some(ref src) = item.source {
            if !src.trim().is_empty() {
                reading.source = src.trim().to_string();
            }
        } else if item.buffered_offline {
            reading.source = format!("mqtt-bridge-replay:{}", pkt.device_id);
        }

        return Ok(ResolvedBatchReading {
            event_id: item.event_id.clone(),
            reading: reading.clone(),
            recorded_at: Some(seen_at.clone()),
            format: pkt.format,
            node_upsert: EdgeNodeUpsert {
                device_id: pkt.device_id,
                parcel_id: reading.parcel_id,
                gateway_id: gw,
                protocol: proto,
                dev_eui: pkt.dev_eui.unwrap_or_default(),
                sub_band: "AU915-SB2".to_string(),
                spreading_factor: pkt.spreading_factor,
                frequency_mhz: pkt.frequency_mhz,
                last_rssi_dbm: pkt.rssi_dbm,
                last_snr_db: pkt.snr_db,
                battery_v: pkt.battery_v,
                buffered_offline: item.buffered_offline,
                last_payload_b64: pkt.raw_payload_b64.unwrap_or_default(),
                seen_at,
            },
        });
    }

    // Modo leitura estruturada MQTT/ESP32 direta
    let temp = item
        .temperature_c
        .ok_or("Item de lote requer payload LoRaWAN (frm_payload/data/hex_payload) ou 'temperature_c'.")?;
    let rh = item.relative_humidity_pct.unwrap_or(78.0);
    let soil = item.soil_moisture_pct.unwrap_or(40.0);
    let lw = item.leaf_wetness_hours.unwrap_or(0.0);
    let rain = item.precipitation_mm.unwrap_or(0.0);
    validate_reading_ranges(temp, rh, soil, lw, rain)?;

    let device_id = item
        .device_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("mqtt-edge-node-01")
        .to_string();
    let parcel_id = item
        .parcel_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("p1")
        .to_string();
    let gw = item
        .gateway_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(default_gateway_id)
        .to_string();
    let proto = item
        .protocol
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("mqtt_bridge")
        .to_string();
    let source = item
        .source
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| {
            if item.buffered_offline {
                format!("mqtt-bridge-replay:{device_id}")
            } else {
                format!("mqtt-bridge:{device_id}")
            }
        });

    let b64 = STANDARD.encode(encode_compact_10b_bytes(temp, rh, soil, lw, rain));

    Ok(ResolvedBatchReading {
        event_id: item.event_id.clone(),
        reading: IoTReadingIn {
            parcel_id: parcel_id.clone(),
            temperature_c: temp,
            relative_humidity_pct: rh,
            soil_moisture_pct: soil,
            leaf_wetness_hours: lw,
            precipitation_mm: rain,
            source,
        },
        recorded_at: Some(seen_at.clone()),
        format: "mqtt_structured_json".to_string(),
        node_upsert: EdgeNodeUpsert {
            device_id,
            parcel_id,
            gateway_id: gw,
            protocol: proto,
            dev_eui: item.dev_eui.clone().unwrap_or_default(),
            sub_band: "AU915-SB2".to_string(),
            spreading_factor: item.spreading_factor,
            frequency_mhz: item.frequency_mhz,
            last_rssi_dbm: item.rssi_dbm,
            last_snr_db: item.snr_db,
            battery_v: item.battery_v,
            buffered_offline: item.buffered_offline,
            last_payload_b64: b64,
            seen_at,
        },
    })
}

/// Enriquece um registro de no Edge com status de conectividade (`online`, `atrasado`, `offline`).
pub fn decorate_edge_node(node: EdgeNodeRecord, stale_after_minutes: i64) -> EdgeNodeView {
    let now = Utc::now();
    let minutes = DateTime::parse_from_rfc3339(&node.last_seen_at)
        .ok()
        .map(|dt| (now - dt.with_timezone(&Utc)).num_minutes().max(0));

    let status = match minutes {
        Some(m) if m <= stale_after_minutes => "online",
        Some(m) if m <= stale_after_minutes * 4 => "atrasado",
        Some(_) => "offline",
        None => "desconhecido",
    };

    let battery_pct_est = estimate_battery_pct(node.battery_v);
    EdgeNodeView {
        node,
        status: status.to_string(),
        minutes_since_last_seen: minutes,
        battery_pct_est,
    }
}

/// Gera pacote de provisionamento pronto para firmware `esp32_lorawan_node.ino`, `tools/mqtt_bridge.py` e ChirpStack v4.
pub fn build_provision_bundle(
    parcel: &Parcel,
    device_id: &str,
    gateway_id: &str,
    server_url: &str,
) -> Value {
    let clean_dev = if device_id.trim().is_empty() {
        format!("lora-au915-{}", parcel.id)
    } else {
        device_id.trim().to_string()
    };
    let clean_gw = if gateway_id.trim().is_empty() {
        "gw-fazenda-vacaria-01".to_string()
    } else {
        gateway_id.trim().to_string()
    };
    let base_url = server_url.trim_end_matches('/');
    let sample_bytes = encode_compact_10b_bytes(-0.65, 95.5, 20.5, 8.5, 11.25);
    let sample_b64 = STANDARD.encode(sample_bytes);
    let sample_hex = bytes_to_hex(&sample_bytes);

    let firmware_snippet = format!(
        "// VitiField Pro v6.0 — Configuracao do No LoRaWAN AU915 ({code} · {name})\n\
         #define VITIFIELD_PARCEL_ID      \"{pid}\"\n\
         #define VITIFIELD_DEVICE_ID      \"{dev}\"\n\
         #define LORAWAN_AU915_SUBBAND    2   // Canais 8..15 (916.8–918.2 MHz ANATEL)\n\
         #define LORAWAN_TX_FPORT         1\n\
         #define TELEMETRY_INTERVAL_SEC   900 // 15 min (reduz para 300s se T <= 2.0 C)",
        code = parcel.code,
        name = parcel.name,
        pid = parcel.id,
        dev = clean_dev
    );

    let bridge_env_snippet = format!(
        "# VitiField Pro v6.0 — Ponte MQTT-para-HTTP (tools/docker-compose.edge.yml)\n\
         MQTT_BROKER_HOST=mosquitto\n\
         MQTT_BROKER_PORT=1883\n\
         MQTT_TOPICS=application/+/device/+/event/up,v3/+/devices/+/up,vitifield/+/telemetry\n\
         VITIFIELD_BASE_URL={base_url}\n\
         VITIFIELD_API_KEY=<COLE_AQUI_SUA_CHAVE_IOT_SHA256>\n\
         VITIFIELD_GATEWAY_ID={clean_gw}\n\
         VITIFIELD_DEFAULT_PARCEL={pid}\n\
         BRIDGE_SPOOL_DB=/data/bridge_spool.db\n\
         BRIDGE_FLUSH_INTERVAL_SEC=10\n\
         BRIDGE_BATCH_MAX=50",
        base_url = base_url,
        clean_gw = clean_gw,
        pid = parcel.id
    );

    let chirpstack_js_codec = r#"// ChirpStack v4 / TTN v3 Payload Formatter (10B Big-Endian — VitiField Pro AU915)
function decodeUplink(input) {
  var b = input.bytes;
  if (!b || b.length < 10) return { errors: ["Esperado payload binario >= 10 bytes"] };
  var tRaw = (b[0] << 8) | b[1];
  if (tRaw & 0x8000) tRaw -= 0x10000;
  var rhRaw = (b[2] << 8) | b[3];
  var soilRaw = (b[4] << 8) | b[5];
  var lwMin = (b[6] << 8) | b[7];
  var rainRaw = (b[8] << 8) | b[9];
  var data = {
    temperature_c: Number((tRaw / 100.0).toFixed(2)),
    relative_humidity_pct: Number((rhRaw / 100.0).toFixed(2)),
    soil_moisture_pct: Number((soilRaw / 100.0).toFixed(2)),
    leaf_wetness_hours: Number((lwMin / 60.0).toFixed(2)),
    precipitation_mm: Number((rainRaw / 100.0).toFixed(2))
  };
  if (b.length >= 12) {
    data.battery_v = Number((((b[10] << 8) | b[11]) / 1000.0).toFixed(2));
  }
  return { data: data };
}"#;

    let mosquitto_pub_cmd = format!(
        "mosquitto_pub -h 127.0.0.1 -p 1883 -t \"vitifield/{pid}/telemetry\" -m '{{\"device_id\":\"{dev}\",\"parcel_id\":\"{pid}\",\"frm_payload\":\"{b64}\",\"rssi_dbm\":-94,\"snr_db\":7.5,\"battery_v\":3.94}}'",
        pid = parcel.id,
        dev = clean_dev,
        b64 = sample_b64
    );

    json!({
        "parcel_id": parcel.id,
        "parcel_code": parcel.code,
        "parcel_name": parcel.name,
        "device_id": clean_dev,
        "gateway_id": clean_gw,
        "region_plan": {
            "standard": "LoRaWAN AU915 (Brasil / ANATEL)",
            "sub_band": 2,
            "channels_8_to_15_mhz": AU915_SB2_FREQUENCIES_MHZ,
            "max_eirp_dbm": 30,
            "recommended_tx_power_dbm": 20,
            "recommended_sf": "SF9 (equilibrio alcance 4–8 km vs autonomia solar)",
            "binary_frame_bytes": 10,
            "byte_layout": "i16 temp*100 | u16 rh*100 | u16 soil*100 | u16 leaf_wet_min | u16 rain_mm*100 (BE)"
        },
        "canonical_test_vector": {
            "input": {"temperature_c": -0.65, "relative_humidity_pct": 95.5, "soil_moisture_pct": 20.5, "leaf_wetness_hours": 8.5, "precipitation_mm": 11.25},
            "hex_payload": sample_hex,
            "frm_payload_base64": sample_b64
        },
        "endpoints": {
            "lorawan_single": format!("{base_url}/api/v1/iot/lorawan"),
            "edge_batch_sync": format!("{base_url}/api/v1/iot/edge/batch"),
            "edge_codec": format!("{base_url}/api/v1/iot/edge/codec"),
            "edge_nodes": format!("{base_url}/api/v1/iot/edge/nodes")
        },
        "snippets": {
            "esp32_lorawan_defines_h": firmware_snippet,
            "mqtt_bridge_env": bridge_env_snippet,
            "chirpstack_v4_js_codec": chirpstack_js_codec,
            "mosquitto_pub_test": mosquitto_pub_cmd
        }
    })
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn round4(v: f64) -> f64 {
    (v * 10000.0).round() / 10000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_codec_roundtrip_negative_frost_and_bit_exact_vector() {
        let req = EdgeCodecRequest {
            mode: "encode".into(),
            temperature_c: Some(-0.65),
            relative_humidity_pct: Some(95.5),
            soil_moisture_pct: Some(20.5),
            leaf_wetness_hours: Some(8.5),
            precipitation_mm: Some(11.25),
            frm_payload: None,
            hex_payload: None,
            spreading_factor: 9,
            bandwidth_khz: 125,
            coding_rate_denom: 5,
            tx_interval_sec: 900,
            battery_mah: 3000.0,
            rssi_dbm: Some(-92),
            snr_db: Some(7.5),
        };
        let enc = run_edge_codec(&req).unwrap();
        assert_eq!(enc.payload_bytes, 10);
        // -65 i16 BE = 0xFFBF; 9550 = 0x254E; 2050 = 0x0802; 510 = 0x01FE; 1125 = 0x0465
        assert_eq!(enc.hex_payload, "FFBF254E080201FE0465");
        assert_eq!(enc.rf_au915.link_quality, "excelente");
        assert!(enc.rf_au915.time_on_air_ms > 150.0 && enc.rf_au915.time_on_air_ms < 300.0);
        assert!(enc.rf_au915.estimated_battery_days_no_solar > 200.0);

        // Decode from Hex and Base64 must match bit-for-bit
        let dec_hex = run_edge_codec(&EdgeCodecRequest {
            mode: "decode".into(),
            temperature_c: None,
            relative_humidity_pct: None,
            soil_moisture_pct: None,
            leaf_wetness_hours: None,
            precipitation_mm: None,
            frm_payload: None,
            hex_payload: Some("ff:bf:25:4e:08:02:01:fe:04:65".into()),
            spreading_factor: 9,
            bandwidth_khz: 125,
            coding_rate_denom: 5,
            tx_interval_sec: 900,
            battery_mah: 3000.0,
            rssi_dbm: Some(-118),
            snr_db: Some(-6.0),
        })
        .unwrap();
        assert_eq!(dec_hex.temperature_c, -0.65);
        assert_eq!(dec_hex.relative_humidity_pct, 95.5);
        assert_eq!(dec_hex.soil_moisture_pct, 20.5);
        assert_eq!(dec_hex.leaf_wetness_hours, 8.5);
        assert_eq!(dec_hex.precipitation_mm, 11.25);
        assert_eq!(dec_hex.rf_au915.link_quality, "marginal");
        assert_eq!(dec_hex.frm_payload_base64, enc.frm_payload_base64);
    }

    #[test]
    fn test_au915_sf12_low_data_rate_and_invalid_bounds() {
        let sf7 = compute_au915_rf_profile(10, 7, 125, 5, 900, 3000.0, None, None).unwrap();
        let sf12 = compute_au915_rf_profile(10, 12, 125, 5, 900, 3000.0, None, None).unwrap();
        assert!(!sf7.low_data_rate_optimize);
        assert!(sf12.low_data_rate_optimize);
        assert!(sf12.time_on_air_ms > sf7.time_on_air_ms * 15.0);
        assert!(sf12.estimated_battery_days_no_solar < sf7.estimated_battery_days_no_solar);

        // Out-of-range temperature / SF must fail cleanly
        assert!(compute_au915_rf_profile(10, 13, 125, 5, 900, 3000.0, None, None).is_err());
        assert!(validate_reading_ranges(95.0, 50.0, 30.0, 1.0, 0.0).is_err());
        assert!(validate_reading_ranges(f64::NAN, 50.0, 30.0, 1.0, 0.0).is_err());
    }

    #[test]
    fn test_chirpstack_v4_uplink_decoding_and_12b_battery_extension() {
        let mut bytes12 = [0u8; 12];
        bytes12[0..10].copy_from_slice(&encode_compact_10b_bytes(1.25, 91.0, 48.2, 6.0, 2.5));
        bytes12[10..12].copy_from_slice(&3890u16.to_be_bytes());
        let b64 = STANDARD.encode(bytes12);

        let uplink: LoRaWanUplink = serde_json::from_value(json!({
            "deviceInfo": {
                "deviceName": "lora-au915-p4-gala",
                "devEui": "70B3D57ED0061234",
                "tags": { "parcel_id": "p4" }
            },
            "data": b64,
            "rxInfo": [{"gatewayId": "gw-vacaria-01", "rssi": -101, "snr": 4.2}],
            "txInfo": {"frequency": 917200000, "modulation": {"lora": {"spreadingFactor": 10}}}
        }))
        .unwrap();

        let pkt = decode_lorawan_uplink(&uplink).unwrap();
        assert_eq!(pkt.format, "chirpstack_v4_10b_binary");
        assert_eq!(pkt.device_id, "lora-au915-p4-gala");
        assert_eq!(pkt.dev_eui.as_deref(), Some("70B3D57ED0061234"));
        assert_eq!(pkt.gateway_id.as_deref(), Some("gw-vacaria-01"));
        assert_eq!(pkt.reading.parcel_id, "p4");
        assert_eq!(pkt.reading.temperature_c, 1.25);
        assert_eq!(pkt.spreading_factor, Some(10));
        assert_eq!(pkt.frequency_mhz, Some(917.2));
        assert_eq!(pkt.battery_v, Some(3.89));
    }
}
