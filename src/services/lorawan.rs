use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::models::IoTReadingIn;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct LoRaWanUplink {
    pub parcel_id: Option<String>,
    pub device_id: Option<String>,
    pub gateway_id: Option<String>,
    pub dev_eui: Option<String>,
    /// TTN v3 envelope (`end_device_ids.device_id`, `end_device_ids.dev_eui`)
    pub end_device_ids: Option<Value>,
    /// TTN v3 uplink (`uplink_message.frm_payload`, `decoded_payload`, `rx_metadata`, `settings`)
    pub uplink_message: Option<Value>,
    /// ChirpStack v4 envelope (`deviceInfo.deviceName`, `deviceInfo.devEui`, `deviceInfo.tags.parcel_id`)
    #[serde(rename = "deviceInfo")]
    pub device_info: Option<Value>,
    /// ChirpStack v4 base64 payload field
    pub data: Option<String>,
    /// ChirpStack v4 decoded object field
    pub object: Option<Value>,
    /// ChirpStack v4 reception metadata array (`rxInfo[0].rssi`, `snr`, `gatewayId`)
    #[serde(rename = "rxInfo")]
    pub rx_info: Option<Value>,
    /// ChirpStack v4 TX metadata (`txInfo.frequency`, `txInfo.modulation.lora.spreadingFactor`)
    #[serde(rename = "txInfo")]
    pub tx_info: Option<Value>,
    /// Payload binario compactado de 10 bytes em Base64 (compatibilidade TTN / ChirpStack):
    /// [0..2] i16 temp_c * 100 (big-endian)
    /// [2..4] u16 rh_pct * 100 (big-endian)
    /// [4..6] u16 soil_moisture_pct * 100 (big-endian)
    /// [6..8] u16 leaf_wetness_minutes (big-endian)
    /// [8..10] u16 precipitation_mm * 100 (big-endian)
    pub frm_payload: Option<String>,
    /// Alternativa em hexadecimal (20 caracteres hex = 10 bytes) para depuracao / bridge local
    pub hex_payload: Option<String>,
    pub decoded_payload: Option<Value>,
    pub rssi_dbm: Option<i32>,
    pub snr_db: Option<f64>,
    pub spreading_factor: Option<u8>,
    pub frequency_mhz: Option<f64>,
    pub battery_v: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct DecodedLoRaPacket {
    pub device_id: String,
    pub dev_eui: Option<String>,
    pub gateway_id: Option<String>,
    pub format: String,
    pub rssi_dbm: Option<i32>,
    pub snr_db: Option<f64>,
    pub spreading_factor: Option<u8>,
    pub frequency_mhz: Option<f64>,
    pub battery_v: Option<f64>,
    pub raw_payload_b64: Option<String>,
    pub reading: IoTReadingIn,
}

#[derive(Clone, Debug, Serialize)]
pub struct Compact10BDecoded {
    pub temperature_c: f64,
    pub relative_humidity_pct: f64,
    pub soil_moisture_pct: f64,
    pub leaf_wetness_hours: f64,
    pub precipitation_mm: f64,
    pub raw_temp_i16: i16,
    pub raw_rh_u16: u16,
    pub raw_soil_u16: u16,
    pub raw_leaf_wet_min_u16: u16,
    pub raw_rain_u16: u16,
}

/// Codifica leitura meteorologica em vetor bruto de 10 bytes big-endian (AU915 LoRaWAN).
/// Layout bit-a-bit identico ao firmware `esp32_lorawan_node.ino` e `tools/mqtt_bridge.py`.
pub fn encode_compact_10b_bytes(
    temp_c: f64,
    rh_pct: f64,
    soil_pct: f64,
    leaf_wet_hours: f64,
    rain_mm: f64,
) -> [u8; 10] {
    let t = (temp_c * 100.0).round().clamp(-32768.0, 32767.0) as i16;
    let rh = (rh_pct * 100.0).round().clamp(0.0, 65535.0) as u16;
    let soil = (soil_pct * 100.0).round().clamp(0.0, 65535.0) as u16;
    let lw_min = (leaf_wet_hours * 60.0).round().clamp(0.0, 65535.0) as u16;
    let rain = (rain_mm * 100.0).round().clamp(0.0, 65535.0) as u16;

    let mut buf = [0u8; 10];
    buf[0..2].copy_from_slice(&t.to_be_bytes());
    buf[2..4].copy_from_slice(&rh.to_be_bytes());
    buf[4..6].copy_from_slice(&soil.to_be_bytes());
    buf[6..8].copy_from_slice(&lw_min.to_be_bytes());
    buf[8..10].copy_from_slice(&rain.to_be_bytes());
    buf
}

/// Codifica leitura meteorologica em 10 bytes compactos (AU915 LoRaWAN) + Base64.
pub fn encode_compact_10b(
    temp_c: f64,
    rh_pct: f64,
    soil_pct: f64,
    leaf_wet_hours: f64,
    rain_mm: f64,
) -> String {
    let buf = encode_compact_10b_bytes(temp_c, rh_pct, soil_pct, leaf_wet_hours, rain_mm);
    STANDARD.encode(buf)
}

/// Decodifica fatia de >= 10 bytes big-endian para grandezas agrometeorologicas.
pub fn decode_compact_10b_bytes(raw: &[u8]) -> Result<Compact10BDecoded, String> {
    if raw.len() < 10 {
        return Err(format!(
            "Payload binario deve ter pelo menos 10 bytes (recebido {} bytes).",
            raw.len()
        ));
    }
    let raw_temp_i16 = i16::from_be_bytes([raw[0], raw[1]]);
    let raw_rh_u16 = u16::from_be_bytes([raw[2], raw[3]]);
    let raw_soil_u16 = u16::from_be_bytes([raw[4], raw[5]]);
    let raw_leaf_wet_min_u16 = u16::from_be_bytes([raw[6], raw[7]]);
    let raw_rain_u16 = u16::from_be_bytes([raw[8], raw[9]]);

    Ok(Compact10BDecoded {
        temperature_c: (raw_temp_i16 as f64) / 100.0,
        relative_humidity_pct: ((raw_rh_u16 as f64) / 100.0).clamp(0.0, 100.0),
        soil_moisture_pct: ((raw_soil_u16 as f64) / 100.0).clamp(0.0, 100.0),
        leaf_wetness_hours: ((raw_leaf_wet_min_u16 as f64) / 60.0 * 100.0).round() / 100.0,
        precipitation_mm: (raw_rain_u16 as f64) / 100.0,
        raw_temp_i16,
        raw_rh_u16,
        raw_soil_u16,
        raw_leaf_wet_min_u16,
        raw_rain_u16,
    })
}

pub fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut s, "{b:02X}");
    }
    s
}

pub fn decode_hex_bytes(hex_str: &str) -> Result<Vec<u8>, String> {
    let cleaned: String = hex_str
        .trim()
        .trim_start_matches("0x")
        .trim_start_matches("0X")
        .chars()
        .filter(|c| !c.is_ascii_whitespace() && *c != ':' && *c != '-')
        .collect();
    if cleaned.is_empty() || !cleaned.len().is_multiple_of(2) {
        return Err("hex_payload deve conter numero par de digitos hexadecimais (20 chars para 10 bytes).".to_string());
    }
    let mut out = Vec::with_capacity(cleaned.len() / 2);
    let bytes = cleaned.as_bytes();
    for i in (0..bytes.len()).step_by(2) {
        let pair = std::str::from_utf8(&bytes[i..i + 2]).map_err(|_| "Caracteres hex invalidos.".to_string())?;
        let val = u8::from_str_radix(pair, 16)
            .map_err(|_| format!("Par hexadecimal inválido '{pair}' em hex_payload."))?;
        out.push(val);
    }
    Ok(out)
}

/// Decodifica webhook The Things Network (TTN v3), ChirpStack v4 ou payload binario Base64/Hex de 10 bytes.
pub fn decode_lorawan_uplink(uplink: &LoRaWanUplink) -> Result<DecodedLoRaPacket, String> {
    let device_id = uplink
        .device_id
        .clone()
        .or_else(|| {
            uplink
                .end_device_ids
                .as_ref()
                .and_then(|e| e.get("device_id"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        })
        .or_else(|| {
            uplink
                .device_info
                .as_ref()
                .and_then(|d| d.get("deviceName").or_else(|| d.get("devEui")))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        })
        .unwrap_or_else(|| "lora-node-vacaria-01".to_string());

    let dev_eui = uplink
        .dev_eui
        .clone()
        .or_else(|| {
            uplink
                .end_device_ids
                .as_ref()
                .and_then(|e| e.get("dev_eui"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        })
        .or_else(|| {
            uplink
                .device_info
                .as_ref()
                .and_then(|d| d.get("devEui"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        });

    let gateway_id = uplink
        .gateway_id
        .clone()
        .or_else(|| {
            uplink
                .uplink_message
                .as_ref()
                .and_then(|u| u.get("rx_metadata"))
                .and_then(|m| m.as_array())
                .and_then(|a| a.first())
                .and_then(|r| r.get("gateway_ids"))
                .and_then(|g| g.get("gateway_id"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        })
        .or_else(|| {
            uplink
                .rx_info
                .as_ref()
                .and_then(|m| m.as_array())
                .and_then(|a| a.first())
                .and_then(|r| r.get("gatewayId").or_else(|| r.get("gatewayID")))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        });

    let parcel_id = uplink
        .parcel_id
        .clone()
        .or_else(|| {
            uplink
                .device_info
                .as_ref()
                .and_then(|d| d.get("tags"))
                .and_then(|t| t.get("parcel_id"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        })
        .or_else(|| {
            uplink
                .decoded_payload
                .as_ref()
                .or(uplink.object.as_ref())
                .and_then(|d| d.get("parcel_id"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        })
        .or_else(|| {
            uplink
                .uplink_message
                .as_ref()
                .and_then(|u| u.get("decoded_payload"))
                .and_then(|d| d.get("parcel_id"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        })
        .unwrap_or_else(|| infer_parcel_from_device(&device_id));

    let rssi_dbm = uplink
        .rssi_dbm
        .or_else(|| {
            uplink
                .uplink_message
                .as_ref()
                .and_then(|u| u.get("rx_metadata"))
                .and_then(|m| m.as_array())
                .and_then(|a| a.first())
                .and_then(|r| r.get("rssi"))
                .and_then(|v| v.as_i64())
                .map(|v| v as i32)
        })
        .or_else(|| {
            uplink
                .rx_info
                .as_ref()
                .and_then(|m| m.as_array())
                .and_then(|a| a.first())
                .and_then(|r| r.get("rssi"))
                .and_then(|v| v.as_i64())
                .map(|v| v as i32)
        });

    let snr_db = uplink
        .snr_db
        .or_else(|| {
            uplink
                .uplink_message
                .as_ref()
                .and_then(|u| u.get("rx_metadata"))
                .and_then(|m| m.as_array())
                .and_then(|a| a.first())
                .and_then(|r| r.get("snr"))
                .and_then(|v| v.as_f64())
        })
        .or_else(|| {
            uplink
                .rx_info
                .as_ref()
                .and_then(|m| m.as_array())
                .and_then(|a| a.first())
                .and_then(|r| r.get("snr").or_else(|| r.get("loRaSNR")))
                .and_then(|v| v.as_f64())
        });

    let spreading_factor = uplink
        .spreading_factor
        .or_else(|| {
            uplink
                .uplink_message
                .as_ref()
                .and_then(|u| u.get("settings"))
                .and_then(|s| s.get("data_rate"))
                .and_then(|dr| dr.get("lora"))
                .and_then(|l| l.get("spreading_factor"))
                .and_then(|v| v.as_u64())
                .map(|v| v as u8)
        })
        .or_else(|| {
            uplink
                .tx_info
                .as_ref()
                .and_then(|t| t.get("modulation"))
                .and_then(|m| m.get("lora"))
                .and_then(|l| l.get("spreadingFactor"))
                .and_then(|v| v.as_u64())
                .map(|v| v as u8)
        });

    let frequency_mhz = uplink
        .frequency_mhz
        .or_else(|| {
            uplink
                .uplink_message
                .as_ref()
                .and_then(|u| u.get("settings"))
                .and_then(|s| s.get("frequency"))
                .and_then(|v| {
                    v.as_f64()
                        .or_else(|| v.as_str().and_then(|s| s.parse::<f64>().ok()))
                })
                .map(|hz| if hz > 10_000.0 { hz / 1_000_000.0 } else { hz })
        })
        .or_else(|| {
            uplink
                .tx_info
                .as_ref()
                .and_then(|t| t.get("frequency"))
                .and_then(|v| v.as_f64())
                .map(|hz| if hz > 10_000.0 { hz / 1_000_000.0 } else { hz })
        });

    // 1. Tenta decoded_payload (TTN v3, ChirpStack `object` ou direto)
    let is_chirpstack = uplink.device_info.is_some() || uplink.data.is_some() || uplink.object.is_some();
    let decoded = uplink
        .decoded_payload
        .as_ref()
        .or(uplink.object.as_ref())
        .or_else(|| {
            uplink
                .uplink_message
                .as_ref()
                .and_then(|u| u.get("decoded_payload"))
        });

    if let Some(dp) = decoded {
        if let Some(temp) = dp
            .get("temperature_c")
            .or_else(|| dp.get("temp"))
            .and_then(|v| v.as_f64())
        {
            let rh = dp
                .get("relative_humidity_pct")
                .or_else(|| dp.get("humidity"))
                .and_then(|v| v.as_f64())
                .unwrap_or(75.0);
            let soil = dp
                .get("soil_moisture_pct")
                .or_else(|| dp.get("soil"))
                .and_then(|v| v.as_f64())
                .unwrap_or(35.0);
            let lw = dp
                .get("leaf_wetness_hours")
                .or_else(|| dp.get("leaf_wet"))
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let rain = dp
                .get("precipitation_mm")
                .or_else(|| dp.get("rain_mm"))
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let batt = uplink
                .battery_v
                .or_else(|| dp.get("battery_v").and_then(|v| v.as_f64()));

            return Ok(DecodedLoRaPacket {
                device_id: device_id.clone(),
                dev_eui,
                gateway_id,
                format: if is_chirpstack {
                    "chirpstack_v4_object".into()
                } else {
                    "ttn_decoded_json".into()
                },
                rssi_dbm,
                snr_db,
                spreading_factor,
                frequency_mhz,
                battery_v: batt,
                raw_payload_b64: uplink.frm_payload.clone().or_else(|| uplink.data.clone()),
                reading: IoTReadingIn {
                    parcel_id,
                    temperature_c: temp,
                    relative_humidity_pct: rh.clamp(0.0, 100.0),
                    soil_moisture_pct: soil.clamp(0.0, 100.0),
                    leaf_wetness_hours: lw.max(0.0),
                    precipitation_mm: rain.max(0.0),
                    source: format!("lorawan:{device_id}"),
                },
            });
        }
    }

    // 2. Tenta payload binario de 10 bytes (Base64 via frm_payload / TTN / ChirpStack `data` ou Hex)
    let (raw, raw_b64, fmt) = if let Some(b64) = uplink
        .frm_payload
        .as_deref()
        .or(uplink.data.as_deref())
        .or_else(|| {
            uplink
                .uplink_message
                .as_ref()
                .and_then(|u| u.get("frm_payload"))
                .and_then(|v| v.as_str())
        })
    {
        let decoded_bytes = STANDARD
            .decode(b64.trim())
            .map_err(|e| format!("frm_payload Base64 inválido: {e}"))?;
        let fmt_name = if is_chirpstack && uplink.data.is_some() {
            "chirpstack_v4_10b_binary"
        } else {
            "lorawan_compact_10b_binary"
        };
        (decoded_bytes, Some(b64.trim().to_string()), fmt_name)
    } else if let Some(hex) = uplink.hex_payload.as_deref() {
        let decoded_bytes = decode_hex_bytes(hex)?;
        let b64 = STANDARD.encode(&decoded_bytes);
        (decoded_bytes, Some(b64), "lorawan_compact_10b_hex")
    } else {
        return Err(
            "Informe 'decoded_payload', 'object', 'frm_payload' (Base64 de 10 bytes), 'data' (ChirpStack) ou 'hex_payload'."
                .to_string(),
        );
    };

    let c10 = decode_compact_10b_bytes(&raw)?;
    // Se vierem 12 bytes (frame estendido opcional com bateria mV em [10..12]), extrai battery_v
    let batt = uplink.battery_v.or_else(|| {
        if raw.len() >= 12 {
            let mv = u16::from_be_bytes([raw[10], raw[11]]);
            if (2500..=5500).contains(&mv) {
                return Some(((mv as f64) / 1000.0 * 100.0).round() / 100.0);
            }
        }
        None
    });

    Ok(DecodedLoRaPacket {
        device_id: device_id.clone(),
        dev_eui,
        gateway_id,
        format: fmt.into(),
        rssi_dbm,
        snr_db,
        spreading_factor,
        frequency_mhz,
        battery_v: batt,
        raw_payload_b64: raw_b64,
        reading: IoTReadingIn {
            parcel_id,
            temperature_c: c10.temperature_c,
            relative_humidity_pct: c10.relative_humidity_pct,
            soil_moisture_pct: c10.soil_moisture_pct,
            leaf_wetness_hours: c10.leaf_wetness_hours,
            precipitation_mm: c10.precipitation_mm,
            source: format!("lorawan:{device_id}"),
        },
    })
}

fn infer_parcel_from_device(device_id: &str) -> String {
    let lower = device_id.to_lowercase();
    for p in ["p1", "p2", "p3", "p4", "p5"] {
        if lower.contains(p) {
            return p.to_string();
        }
    }
    "p1".to_string()
}

pub fn sample_ttn_payload_info() -> Value {
    let bytes = encode_compact_10b_bytes(-0.65, 95.5, 20.5, 8.5, 11.25);
    let sample_b64 = STANDARD.encode(bytes);
    let sample_hex = bytes_to_hex(&bytes);
    json!({
        "example_frm_payload_base64": sample_b64,
        "example_hex_payload": sample_hex,
        "byte_layout": "i16 temp*100 | u16 rh*100 | u16 soil*100 | u16 leaf_wet_min | u16 rain_mm*100 (big-endian, 10 bytes)"
    })
}
