use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

use crate::db::Database;
use crate::models::{AuditLogOut, IoTApiKeyCreateIn, PropertyCreateIn, PropertyUpdateIn};

type HmacSha256 = Hmac<Sha256>;

static KEY_SEQ: AtomicU64 = AtomicU64::new(1);

pub const GENESIS_AUDIT_HASH: &str =
    "0000000000000000000000000000000000000000000000000000000000000000";

const VALID_UF_CODES: &[&str] = &[
    "AC", "AL", "AP", "AM", "BA", "CE", "DF", "ES", "GO", "MA", "MT", "MS", "MG", "PA", "PB",
    "PR", "PE", "PI", "RJ", "RN", "RS", "RO", "RR", "SC", "SP", "SE", "TO",
];

#[derive(Clone, Debug)]
pub struct NormalizedPropertyCreate {
    pub id: String,
    pub code: String,
    pub name: String,
    pub region: String,
    pub municipality: String,
    pub state_code: String,
    pub altitude_avg_m: i32,
    pub center_lat: f64,
    pub center_lon: f64,
    pub total_area_ha: f64,
    pub owner_name: String,
    pub car_code: String,
}

#[derive(Clone, Debug)]
pub struct NormalizedPropertyUpdate {
    pub code: Option<String>,
    pub name: Option<String>,
    pub region: Option<String>,
    pub municipality: Option<String>,
    pub state_code: Option<String>,
    pub altitude_avg_m: Option<i32>,
    pub center_lat: Option<f64>,
    pub center_lon: Option<f64>,
    pub total_area_ha: Option<f64>,
    pub owner_name: Option<String>,
    pub car_code: Option<String>,
}

#[derive(Clone, Debug)]
pub struct IotAuthIdentity {
    pub kind: String, // "master_env_key" | "station_key"
    pub key_id: Option<i64>,
    pub station_id: String,
    pub key_prefix: String,
}

pub fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    bytes_to_hex(&digest)
}

pub fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

pub fn constant_time_str_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Gera uma chave de API IoT de alta entropia (OS CSPRNG via RandomState + HMAC-SHA256)
/// no formato `vf_iot_<40 hex chars>`, retornando `(chave_plana, prefixo_visivel, sha256_hex)`.
/// A chave plana nunca e persistida no banco — apenas o hash SHA-256 e o prefixo.
pub fn generate_station_api_key(station_id: &str, secret_pepper: &str) -> (String, String, String) {
    let seq = KEY_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();

    // Cada RandomState::new() consome entropia do CSPRNG do SO (BCryptGenRandom / getrandom)
    let mut entropy = Vec::with_capacity(128);
    for round in 0u64..4 {
        let rs = RandomState::new();
        let mut h = rs.build_hasher();
        h.write_u64(seq);
        h.write_u64(round);
        h.write_u128(nanos);
        h.write_u32(pid);
        h.write(station_id.as_bytes());
        entropy.extend_from_slice(&h.finish().to_le_bytes());
    }

    let mut mac = HmacSha256::new_from_slice(secret_pepper.as_bytes())
        .unwrap_or_else(|_| HmacSha256::new_from_slice(b"vitifield_fallback_pepper").unwrap());
    mac.update(&entropy);
    mac.update(station_id.as_bytes());
    let tag_a = mac.finalize().into_bytes();

    let mut hasher = Sha256::new();
    hasher.update(tag_a);
    hasher.update(&entropy);
    let tag_b = hasher.finalize();

    // 20 bytes = 160 bits de entropia => 40 caracteres hex
    let secret_hex = bytes_to_hex(&tag_b[..20]);
    let raw_key = format!("vf_iot_{secret_hex}");
    let key_prefix = raw_key.chars().take(15).collect::<String>();
    let key_hash = sha256_hex(raw_key.as_bytes());
    (raw_key, key_prefix, key_hash)
}

pub fn sanitize_slug(raw: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in raw.trim().to_lowercase().chars() {
        let mapped = match ch {
            'a'..='z' | '0'..='9' => Some(ch),
            'á' | 'à' | 'â' | 'ã' => Some('a'),
            'é' | 'ê' => Some('e'),
            'í' => Some('i'),
            'ó' | 'ô' | 'õ' => Some('o'),
            'ú' => Some('u'),
            'ç' => Some('c'),
            _ => None,
        };
        if let Some(c) = mapped {
            slug.push(c);
            prev_dash = false;
        } else if !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
    }
    slug.trim_matches('-').chars().take(48).collect()
}

pub fn validate_property_create(input: &PropertyCreateIn) -> Result<NormalizedPropertyCreate, String> {
    let code = input.code.trim().to_uppercase();
    if code.len() < 2 || code.len() > 32 {
        return Err("Informe um codigo de propriedade valido (2 a 32 caracteres).".into());
    }
    let name = input.name.trim().to_string();
    if name.len() < 3 || name.len() > 140 {
        return Err("Informe um nome de propriedade valido (3 a 140 caracteres).".into());
    }
    let municipality = input.municipality.trim().to_string();
    if municipality.len() < 2 || municipality.len() > 80 {
        return Err("Informe o municipio da propriedade (minimo 2 caracteres).".into());
    }
    let state_code = input.state_code.trim().to_uppercase();
    if state_code.len() != 2 || !VALID_UF_CODES.contains(&state_code.as_str()) {
        return Err(format!(
            "UF '{state_code}' invalida. Informe uma sigla brasileira valida (ex.: RS, SC, PR, SP, MG)."
        ));
    }
    if !input.center_lat.is_finite() || !(-90.0..=90.0).contains(&input.center_lat) {
        return Err("Latitude central deve estar entre -90 e 90 graus.".into());
    }
    if !input.center_lon.is_finite() || !(-180.0..=180.0).contains(&input.center_lon) {
        return Err("Longitude central deve estar entre -180 e 180 graus.".into());
    }
    if !(-100..=5500).contains(&input.altitude_avg_m) {
        return Err("Altitude media deve estar entre -100 m e 5500 m.".into());
    }
    if !input.total_area_ha.is_finite() || input.total_area_ha <= 0.0 || input.total_area_ha > 500_000.0 {
        return Err("Area total (total_area_ha) deve ser maior que zero e menor que 500.000 ha.".into());
    }

    let id = match &input.id {
        Some(custom) if !custom.trim().is_empty() => {
            let s = sanitize_slug(custom);
            if s.len() < 2 {
                return Err("ID de propriedade invalido apos normalizacao.".into());
            }
            s
        }
        _ => {
            let base = sanitize_slug(&code);
            if base.is_empty() {
                format!("prop-{}", Utc::now().timestamp())
            } else if base.starts_with("prop-") {
                base
            } else {
                format!("prop-{base}")
            }
        }
    };

    let region = if input.region.trim().is_empty() {
        "Campos de Cima da Serra".into()
    } else {
        input.region.trim().to_string()
    };
    let owner_name = if input.owner_name.trim().is_empty() {
        "Produtor Independente".into()
    } else {
        input.owner_name.trim().to_string()
    };

    Ok(NormalizedPropertyCreate {
        id,
        code,
        name,
        region,
        municipality,
        state_code,
        altitude_avg_m: input.altitude_avg_m,
        center_lat: (input.center_lat * 100_000.0).round() / 100_000.0,
        center_lon: (input.center_lon * 100_000.0).round() / 100_000.0,
        total_area_ha: (input.total_area_ha * 100.0).round() / 100.0,
        owner_name,
        car_code: input.car_code.trim().to_string(),
    })
}

pub fn validate_property_update(input: &PropertyUpdateIn) -> Result<NormalizedPropertyUpdate, String> {
    let code = match &input.code {
        Some(c) => {
            let u = c.trim().to_uppercase();
            if u.len() < 2 || u.len() > 32 {
                return Err("Codigo da propriedade deve ter entre 2 e 32 caracteres.".into());
            }
            Some(u)
        }
        None => None,
    };
    let name = match &input.name {
        Some(n) => {
            let t = n.trim().to_string();
            if t.len() < 3 || t.len() > 140 {
                return Err("Nome da propriedade deve ter entre 3 e 140 caracteres.".into());
            }
            Some(t)
        }
        None => None,
    };
    let municipality = match &input.municipality {
        Some(m) => {
            let t = m.trim().to_string();
            if t.len() < 2 || t.len() > 80 {
                return Err("Municipio deve ter entre 2 e 80 caracteres.".into());
            }
            Some(t)
        }
        None => None,
    };
    let state_code = match &input.state_code {
        Some(s) => {
            let u = s.trim().to_uppercase();
            if u.len() != 2 || !VALID_UF_CODES.contains(&u.as_str()) {
                return Err(format!("UF '{u}' invalida."));
            }
            Some(u)
        }
        None => None,
    };
    if let Some(lat) = input.center_lat {
        if !lat.is_finite() || !(-90.0..=90.0).contains(&lat) {
            return Err("Latitude central fora da faixa [-90, 90].".into());
        }
    }
    if let Some(lon) = input.center_lon {
        if !lon.is_finite() || !(-180.0..=180.0).contains(&lon) {
            return Err("Longitude central fora da faixa [-180, 180].".into());
        }
    }
    if let Some(alt) = input.altitude_avg_m {
        if !(-100..=5500).contains(&alt) {
            return Err("Altitude media fora da faixa [-100, 5500].".into());
        }
    }
    if let Some(area) = input.total_area_ha {
        if !area.is_finite() || area <= 0.0 || area > 500_000.0 {
            return Err("Area total deve ser positiva e menor que 500.000 ha.".into());
        }
    }

    Ok(NormalizedPropertyUpdate {
        code,
        name,
        region: input.region.as_ref().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
        municipality,
        state_code,
        altitude_avg_m: input.altitude_avg_m,
        center_lat: input.center_lat.map(|v| (v * 100_000.0).round() / 100_000.0),
        center_lon: input.center_lon.map(|v| (v * 100_000.0).round() / 100_000.0),
        total_area_ha: input.total_area_ha.map(|v| (v * 100.0).round() / 100.0),
        owner_name: input.owner_name.as_ref().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
        car_code: input.car_code.as_ref().map(|s| s.trim().to_string()),
    })
}

pub fn validate_api_key_create(input: &IoTApiKeyCreateIn) -> Result<(), String> {
    if input.name.trim().len() < 3 || input.name.trim().len() > 100 {
        return Err("Informe um nome descritivo para a chave IoT (3 a 100 caracteres).".into());
    }
    let st = input.station_id.trim();
    if st.len() < 2 || st.len() > 64 {
        return Err("Informe um station_id valido (2 a 64 caracteres, ex.: esp32-vacaria-p3).".into());
    }
    if !st
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
    {
        return Err("station_id aceita apenas letras ASCII, numeros, '-', '_' e '.'.".into());
    }
    if let Some(days) = input.expires_in_days {
        if !(1..=3650).contains(&days) {
            return Err("expires_in_days deve estar entre 1 e 3650 dias.".into());
        }
    }
    Ok(())
}

/// Valida um cabecalho `X-API-Key` contra a chave mestre do ambiente ou a tabela `api_keys` (SHA-256),
/// checando revogacao, expiracao, escopo e restricao opcional de parcela.
pub fn verify_iot_api_key(
    db: &Database,
    master_env_key: &str,
    provided_key: &str,
    target_parcel_id: &str,
    required_scope: &str,
) -> Result<IotAuthIdentity, (StatusCode, String)> {
    let trimmed = provided_key.trim();
    if trimmed.is_empty() {
        return Err((StatusCode::UNAUTHORIZED, "Cabecalho X-API-Key vazio.".into()));
    }

    if constant_time_str_eq(trimmed, master_env_key) {
        return Ok(IotAuthIdentity {
            kind: "master_env_key".into(),
            key_id: None,
            station_id: "master-env-iot".into(),
            key_prefix: trimmed.chars().take(12).collect(),
        });
    }

    let hash = sha256_hex(trimmed.as_bytes());
    let key_rec = db
        .find_api_key_by_hash(&hash)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?
        .ok_or_else(|| (StatusCode::UNAUTHORIZED, "X-API-Key IoT invalida.".into()))?;

    if key_rec.revoked {
        return Err((
            StatusCode::UNAUTHORIZED,
            format!("Chave IoT '{}' ({}) foi revogada.", key_rec.station_id, key_rec.key_prefix),
        ));
    }

    if let Some(exp_str) = &key_rec.expires_at {
        if let Ok(exp_dt) = DateTime::parse_from_rfc3339(exp_str) {
            if Utc::now() > exp_dt.with_timezone(&Utc) {
                return Err((
                    StatusCode::UNAUTHORIZED,
                    format!("Chave IoT '{}' expirada em {exp_str}.", key_rec.station_id),
                ));
            }
        }
    }

    let scopes: Vec<&str> = key_rec
        .scopes
        .split(',')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    if !scopes.is_empty() && !scopes.contains(&required_scope) && !scopes.contains(&"*") {
        return Err((
            StatusCode::FORBIDDEN,
            format!(
                "Chave IoT '{}' nao possui escopo '{}'.",
                key_rec.station_id, required_scope
            ),
        ));
    }

    if let Some(bound_parcel) = &key_rec.parcel_id {
        if !bound_parcel.trim().is_empty() && bound_parcel != target_parcel_id {
            return Err((
                StatusCode::FORBIDDEN,
                format!(
                    "Chave IoT '{}' e restrita a parcela '{}' e nao pode gravar em '{}'.",
                    key_rec.station_id, bound_parcel, target_parcel_id
                ),
            ));
        }
    }

    let _ = db.touch_api_key_usage(key_rec.id);

    Ok(IotAuthIdentity {
        kind: "station_key".into(),
        key_id: Some(key_rec.id),
        station_id: key_rec.station_id,
        key_prefix: key_rec.key_prefix,
    })
}

/// Calcula o hash encadeado SHA-256 de uma entrada da trilha de auditoria (tamper-evident).
#[allow(clippy::too_many_arguments)]
pub fn compute_audit_entry_hash(
    prev_hash: &str,
    occurred_at: &str,
    actor_email: &str,
    actor_role: &str,
    method: &str,
    path: &str,
    action: &str,
    resource_type: &str,
    resource_id: &str,
    status_code: i32,
    summary: &str,
) -> String {
    let payload = format!(
        "{prev_hash}|{occurred_at}|{actor_email}|{actor_role}|{method}|{path}|{action}|{resource_type}|{resource_id}|{status_code}|{summary}"
    );
    sha256_hex(payload.as_bytes())
}

/// Verifica a integridade da cadeia SHA-256 de auditoria (ordem cronologica ascendente por id).
pub fn verify_audit_chain(entries_asc: &[AuditLogOut]) -> (bool, Option<i64>) {
    let mut prev = GENESIS_AUDIT_HASH.to_string();
    for entry in entries_asc {
        let expected = compute_audit_entry_hash(
            &prev,
            &entry.occurred_at,
            &entry.actor_email,
            &entry.actor_role,
            &entry.method,
            &entry.path,
            &entry.action,
            &entry.resource_type,
            &entry.resource_id,
            entry.status_code,
            &entry.summary,
        );
        if !constant_time_str_eq(&expected, &entry.entry_hash) {
            return (false, Some(entry.id));
        }
        prev = entry.entry_hash.clone();
    }
    (true, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_station_api_key_generation_entropy_and_sha256() {
        let (k1, p1, h1) = generate_station_api_key("esp32-node-01", "pepper-secret");
        let (k2, p2, h2) = generate_station_api_key("esp32-node-01", "pepper-secret");
        assert!(k1.starts_with("vf_iot_"));
        assert_eq!(k1.len(), 7 + 40);
        assert_eq!(p1, &k1[..15]);
        assert_eq!(h1.len(), 64);
        assert_eq!(h1, sha256_hex(k1.as_bytes()));
        assert_ne!(k1, k2);
        assert_ne!(p1, p2);
        assert_ne!(h1, h2);
    }

    #[test]
    fn test_property_validation_rules() {
        let valid = PropertyCreateIn {
            id: None,
            code: "prop-sc-02".into(),
            name: "Pomar Sao Joaquim Altitude".into(),
            region: "Serra Catarinense".into(),
            municipality: "Sao Joaquim".into(),
            state_code: "sc".into(),
            altitude_avg_m: 1360,
            center_lat: -28.2939,
            center_lon: -49.9317,
            total_area_ha: 42.5,
            owner_name: "Cooperativa Serra".into(),
            car_code: "SC-4216008-ABC".into(),
        };
        let norm = validate_property_create(&valid).unwrap();
        assert_eq!(norm.id, "prop-sc-02");
        assert_eq!(norm.code, "PROP-SC-02");
        assert_eq!(norm.state_code, "SC");

        let mut bad_uf = valid.clone();
        bad_uf.state_code = "XX".into();
        assert!(validate_property_create(&bad_uf).is_err());

        let mut bad_lat = valid.clone();
        bad_lat.center_lat = -120.0;
        assert!(validate_property_create(&bad_lat).is_err());

        let mut bad_area = valid;
        bad_area.total_area_ha = 0.0;
        assert!(validate_property_create(&bad_area).is_err());
    }

    #[test]
    fn test_audit_chain_detects_tampering() {
        let h1 = compute_audit_entry_hash(
            GENESIS_AUDIT_HASH,
            "2026-12-04T16:30:00Z",
            "admin@vitifield.local",
            "admin",
            "POST",
            "/api/v1/properties",
            "property.create",
            "property",
            "prop-sc-02",
            201,
            "Propriedade criada",
        );
        let h2 = compute_audit_entry_hash(
            &h1,
            "2026-12-04T16:31:00Z",
            "admin@vitifield.local",
            "admin",
            "POST",
            "/api/v1/admin/api-keys",
            "api_key.create",
            "api_key",
            "1",
            201,
            "Chave IoT criada",
        );
        let mut entries = vec![
            AuditLogOut {
                id: 1,
                occurred_at: "2026-12-04T16:30:00Z".into(),
                actor_email: "admin@vitifield.local".into(),
                actor_role: "admin".into(),
                method: "POST".into(),
                path: "/api/v1/properties".into(),
                action: "property.create".into(),
                resource_type: "property".into(),
                resource_id: "prop-sc-02".into(),
                status_code: 201,
                client_ip: "127.0.0.1".into(),
                summary: "Propriedade criada".into(),
                metadata: json!({}),
                entry_hash: h1,
            },
            AuditLogOut {
                id: 2,
                occurred_at: "2026-12-04T16:31:00Z".into(),
                actor_email: "admin@vitifield.local".into(),
                actor_role: "admin".into(),
                method: "POST".into(),
                path: "/api/v1/admin/api-keys".into(),
                action: "api_key.create".into(),
                resource_type: "api_key".into(),
                resource_id: "1".into(),
                status_code: 201,
                client_ip: "127.0.0.1".into(),
                summary: "Chave IoT criada".into(),
                metadata: json!({}),
                entry_hash: h2,
            },
        ];
        assert_eq!(verify_audit_chain(&entries), (true, None));
        entries[0].summary = "Alterado maliciosamente".into();
        assert_eq!(verify_audit_chain(&entries), (false, Some(1)));
    }
}
