use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::Utc;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

type HmacSha256 = Hmac<Sha256>;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JwtClaims {
    pub sub: String,   // user email
    pub name: String,
    pub role: String,  // "admin" | "agronomo" | "produtor"
    pub iat: i64,
    pub exp: i64,
}

pub fn hash_password(password: &str, salt: &str) -> String {
    // Iterated salted SHA-256 stretching (zero external C/native crypto build deps)
    let mut buf = format!("{salt}:{password}").into_bytes();
    for _ in 0..10_000 {
        let mut hasher = Sha256::new();
        hasher.update(&buf);
        buf = hasher.finalize().to_vec();
    }
    URL_SAFE_NO_PAD.encode(buf)
}

pub fn verify_password(password: &str, salt: &str, expected_hash: &str) -> bool {
    let computed = hash_password(password, salt);
    constant_time_eq(computed.as_bytes(), expected_hash.as_bytes())
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn create_jwt(email: &str, name: &str, role: &str, secret: &str, ttl_hours: i64) -> Result<String, String> {
    let now = Utc::now().timestamp();
    let claims = JwtClaims {
        sub: email.to_string(),
        name: name.to_string(),
        role: role.to_string(),
        iat: now,
        exp: now + ttl_hours * 3600,
    };
    let header_b64 = URL_SAFE_NO_PAD.encode(r#"{"alg":"HS256","typ":"JWT"}"#);
    let claims_json = serde_json::to_string(&claims).map_err(|e| e.to_string())?;
    let claims_b64 = URL_SAFE_NO_PAD.encode(claims_json);
    let signing_input = format!("{header_b64}.{claims_b64}");

    let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).map_err(|e| e.to_string())?;
    mac.update(signing_input.as_bytes());
    let sig_b64 = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());
    Ok(format!("{signing_input}.{sig_b64}"))
}

pub fn verify_jwt(token: &str, secret: &str) -> Result<JwtClaims, String> {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 {
        return Err("Token JWT malformado.".to_string());
    }
    let header_bytes = URL_SAFE_NO_PAD
        .decode(parts[0])
        .map_err(|_| "Cabecalho JWT invalido.".to_string())?;
    let header_val: serde_json::Value =
        serde_json::from_slice(&header_bytes).map_err(|_| "JSON de cabecalho JWT invalido.".to_string())?;
    if header_val.get("alg").and_then(|v| v.as_str()) != Some("HS256") {
        return Err("Algoritmo JWT nao suportado (esperado HS256).".to_string());
    }
    if let Some(typ) = header_val.get("typ").and_then(|v| v.as_str()) {
        if !typ.eq_ignore_ascii_case("JWT") {
            return Err("Tipo de cabecalho JWT invalido.".to_string());
        }
    }

    let signing_input = format!("{}.{}", parts[0], parts[1]);
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).map_err(|e| e.to_string())?;
    mac.update(signing_input.as_bytes());
    let expected_sig = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());
    if !constant_time_eq(expected_sig.as_bytes(), parts[2].as_bytes()) {
        return Err("Assinatura JWT invalida.".to_string());
    }

    let claims_bytes = URL_SAFE_NO_PAD
        .decode(parts[1])
        .map_err(|_| "Payload JWT invalido.".to_string())?;
    let claims: JwtClaims =
        serde_json::from_slice(&claims_bytes).map_err(|_| "JSON de claims JWT invalido.".to_string())?;
    if claims.sub.trim().is_empty() || claims.exp < claims.iat {
        return Err("Claims JWT inconsistentes.".to_string());
    }
    if Utc::now().timestamp() > claims.exp {
        return Err("Token JWT expirado.".to_string());
    }
    Ok(claims)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jwt_rejects_alg_none_tampering_and_expiration() {
        let secret = "unit_test_secret_32_bytes_minimum_value";
        let tok = create_jwt("agro@vitifield.local", "Agro", "agronomo", secret, 2).unwrap();
        let ok = verify_jwt(&tok, secret).unwrap();
        assert_eq!(ok.sub, "agro@vitifield.local");
        assert_eq!(ok.role, "agronomo");

        // alg: none attack
        let parts: Vec<&str> = tok.split('.').collect();
        let fake_hdr = URL_SAFE_NO_PAD.encode(r#"{"alg":"none","typ":"JWT"}"#);
        let alg_none = format!("{fake_hdr}.{}.{}", parts[1], parts[2]);
        assert!(verify_jwt(&alg_none, secret).is_err());

        // Wrong secret
        assert!(verify_jwt(&tok, "wrong_secret_value").is_err());

        // Expired token
        let expired = create_jwt("old@vitifield.local", "Old", "produtor", secret, -1).unwrap();
        assert!(verify_jwt(&expired, secret).is_err());
    }
}
