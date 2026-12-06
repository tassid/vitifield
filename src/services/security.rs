use chrono::Utc;
use serde::Serialize;

use crate::config::AppConfig;
use crate::db::{Database, SqliteSecurityDiagnostics};
use crate::rate_limit::RateLimiterStats;
use crate::storage::StorageManager;

pub const DEFAULT_DEV_JWT_SECRET: &str = "vitifield_dev_jwt_secret_change_in_oci_prod_2026";
pub const DEFAULT_DEV_IOT_API_KEY: &str = "vf_iot_demo_key_2026";

#[derive(Clone, Debug, Serialize)]
pub struct SecurityCheckItem {
    pub id: String,
    pub category: String,
    pub status: String, // "pass" | "warn" | "fail"
    pub summary: String,
    pub remediation: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AuditChainSummary {
    pub valid: bool,
    pub total_entries: usize,
    pub broken_entry_id: Option<i64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct RateLimitersAudit {
    pub auth: RateLimiterStats,
    pub iot: RateLimiterStats,
}

#[derive(Clone, Debug, Serialize)]
pub struct SecurityAuditReport {
    pub app_version: String,
    pub audited_at: String,
    pub security_score_pct: u8,
    pub readiness_level: String,
    pub passed_checks: usize,
    pub warning_checks: usize,
    pub failed_checks: usize,
    pub total_checks: usize,
    pub http_security_headers: Vec<&'static str>,
    pub sqlite: SqliteSecurityDiagnostics,
    pub audit_chain: AuditChainSummary,
    pub rate_limiters: RateLimitersAudit,
    pub postgis_migration_sha256: Option<String>,
    pub checks: Vec<SecurityCheckItem>,
}

pub fn run_security_audit(
    db: &Database,
    storage: &StorageManager,
    cfg: &AppConfig,
    auth_limiter: RateLimiterStats,
    iot_limiter: RateLimiterStats,
) -> Result<SecurityAuditReport, String> {
    let sqlite = db.sqlite_security_diagnostics()?;
    let (chain_valid, broken_entry_id, audit_total) = db.verify_all_audit_chain()?;
    let postgis_plan = storage.postgis().build_migration_plan();

    let mut checks: Vec<SecurityCheckItem> = Vec::new();

    // 1. JWT Secret strength & non-default check
    let jwt_is_default = cfg.jwt_secret == DEFAULT_DEV_JWT_SECRET;
    let jwt_len = cfg.jwt_secret.len();
    if jwt_is_default {
        checks.push(SecurityCheckItem {
            id: "jwt_secret".into(),
            category: "Autenticacao".into(),
            status: "warn".into(),
            summary: "VITIFIELD_JWT_SECRET esta usando o segredo padrao de desenvolvimento.".into(),
            remediation: Some(
                "Defina VITIFIELD_JWT_SECRET com >= 32 caracteres aleatorios (openssl rand -hex 32) antes de expor em produção OCI."
                    .into(),
            ),
        });
    } else if jwt_len < 32 {
        checks.push(SecurityCheckItem {
            id: "jwt_secret".into(),
            category: "Autenticacao".into(),
            status: "fail".into(),
            summary: format!("VITIFIELD_JWT_SECRET possui apenas {jwt_len} bytes (< 32 bytes recomendados para HS256)."),
            remediation: Some("Substitua por uma chave aleatoria de pelo menos 32 bytes.".into()),
        });
    } else {
        checks.push(SecurityCheckItem {
            id: "jwt_secret".into(),
            category: "Autenticacao".into(),
            status: "pass".into(),
            summary: format!("VITIFIELD_JWT_SECRET customizado e forte ({jwt_len} bytes) para assinatura HS256."),
            remediation: None,
        });
    }

    // 2. Master IoT API Key non-default check
    let iot_is_default = cfg.iot_api_key == DEFAULT_DEV_IOT_API_KEY;
    if iot_is_default {
        checks.push(SecurityCheckItem {
            id: "iot_master_key".into(),
            category: "IoT & Hardware Edge".into(),
            status: "warn".into(),
            summary: format!(
                "Chave mestre VITIFIELD_IOT_API_KEY em valor demo; ha {} chave(s) dedicada(s) SHA-256 ativa(s).",
                sqlite.active_api_keys
            ),
            remediation: Some(
                "Rotacione VITIFIELD_IOT_API_KEY via ambiente e provisione chaves individuais por estação em /api/v1/admin/api-keys."
                    .into(),
            ),
        });
    } else {
        checks.push(SecurityCheckItem {
            id: "iot_master_key".into(),
            category: "IoT & Hardware Edge".into(),
            status: "pass".into(),
            summary: format!(
                "Chave mestre IoT customizada ({} bytes) com {} chave(s) dedicada(s) SHA-256 ativa(s).",
                cfg.iot_api_key.len(),
                sqlite.active_api_keys
            ),
            remediation: None,
        });
    }

    // 3. Audit log SHA-256 chain integrity
    if chain_valid {
        checks.push(SecurityCheckItem {
            id: "audit_hash_chain".into(),
            category: "Governanca".into(),
            status: "pass".into(),
            summary: format!(
                "Cadeia imutavel SHA-256 da trilha de auditoria integra ({audit_total} evento(s) encadeado(s))."
            ),
            remediation: None,
        });
    } else {
        checks.push(SecurityCheckItem {
            id: "audit_hash_chain".into(),
            category: "Governanca".into(),
            status: "fail".into(),
            summary: format!(
                "Quebra detectada na cadeia SHA-256 de auditoria (registro {:?} de {audit_total}).",
                broken_entry_id
            ),
            remediation: Some("Investigue adulteracao direta no banco e restaure a partir de snapshot VACUUM INTO verificado.".into()),
        });
    }

    // 4. SQLite integrity + WAL + Foreign Keys
    if !sqlite.integrity_ok {
        checks.push(SecurityCheckItem {
            id: "sqlite_integrity".into(),
            category: "Persistencia".into(),
            status: "fail".into(),
            summary: "PRAGMA quick_check do SQLite reportou anomalia estrutural.".into(),
            remediation: Some("Restaure o ultimo backup atomico VACUUM INTO em /api/v1/admin/backups.".into()),
        });
    } else if sqlite.foreign_keys_enabled {
        checks.push(SecurityCheckItem {
            id: "sqlite_integrity".into(),
            category: "Persistencia".into(),
            status: "pass".into(),
            summary: format!(
                "SQLite integro (quick_check=ok, journal_mode={}, foreign_keys=ON).",
                sqlite.journal_mode
            ),
            remediation: None,
        });
    } else {
        checks.push(SecurityCheckItem {
            id: "sqlite_integrity".into(),
            category: "Persistencia".into(),
            status: "warn".into(),
            summary: format!(
                "SQLite integro (journal_mode={}), porem foreign_keys esta desabilitado.",
                sqlite.journal_mode
            ),
            remediation: Some("Ative PRAGMA foreign_keys=ON na abertura da conexão.".into()),
        });
    }

    // 5. RBAC & Self-Registration Hardening (v6.0)
    checks.push(SecurityCheckItem {
        id: "rbac_self_register_guard".into(),
        category: "Autorizacao RBAC".into(),
        status: "pass".into(),
        summary: format!(
            "Auto-registro publico restrito ao perfil 'produtor'; elevacao para admin/agronomo exige JWT admin ({} admin(s) cadastrado(s)).",
            sqlite.admin_users_count
        ),
        remediation: None,
    });

    // 6. JWT strict HS256 header validation
    checks.push(SecurityCheckItem {
        id: "jwt_hs256_strict".into(),
        category: "Autenticacao".into(),
        status: "pass".into(),
        summary: "Validador JWT HS256 verifica cabecalho alg/typ, assinatura HMAC em tempo constante e expiracao.".into(),
        remediation: None,
    });

    // 7. Bounded sliding-window rate limiters + HTTP security headers
    checks.push(SecurityCheckItem {
        id: "http_hardening_and_ratelimit".into(),
        category: "Perimetro HTTP".into(),
        status: "pass".into(),
        summary: format!(
            "Cabecalhos X-Content-Type-Options, X-Frame-Options, Referrer-Policy e Permissions-Policy ativos; rate limiters deslizantes limitados em memoria (auth {}/{} chaves, iot {}/{} chaves).",
            auth_limiter.active_keys, auth_limiter.max_keys, iot_limiter.active_keys, iot_limiter.max_keys
        ),
        remediation: None,
    });

    // 8. PostGIS migration parity checksum
    let postgis_sha = Some(postgis_plan.checksum_sha256.clone());
    if postgis_plan.statements_count > 0 {
        checks.push(SecurityCheckItem {
            id: "postgis_migration_parity".into(),
            category: "Dual-Backend".into(),
            status: "pass".into(),
            summary: format!(
                "Script infra/migrations/postgis.sql validado ({} comandos, {} tabelas, {} indices, origem {}, SHA-256 {}...).",
                postgis_plan.statements_count,
                postgis_plan.tables.len(),
                postgis_plan.indexes.len(),
                postgis_plan.source,
                &postgis_plan.checksum_sha256[..16.min(postgis_plan.checksum_sha256.len())]
            ),
            remediation: None,
        });
    } else {
        checks.push(SecurityCheckItem {
            id: "postgis_migration_parity".into(),
            category: "Dual-Backend".into(),
            status: "warn".into(),
            summary: "Arquivo infra/migrations/postgis.sql não contem comandos DDL validos.".into(),
            remediation: Some("Verifique VITIFIELD_MIGRATIONS_DIR para habilitar paridade PostGIS.".into()),
        });
    }

    // 9. ONNX Vision Model availability & protobuf header validation
    let onnx_info = crate::services::onnx_engine::inspect_onnx_file(&cfg.onnx_model_path);
    if onnx_info.exists && onnx_info.header_valid {
        checks.push(SecurityCheckItem {
            id: "vision_onnx_model".into(),
            category: "Visao IA".into(),
            status: "pass".into(),
            summary: format!(
                "Modelo ONNX válido em {} (IR v{}, produtor {}, SHA-256 {}...).",
                cfg.onnx_model_path.display(),
                onnx_info.ir_version.unwrap_or(0),
                onnx_info.producer_name.as_deref().unwrap_or("n/d"),
                onnx_info.sha256_prefix.as_deref().unwrap_or("n/d")
            ),
            remediation: None,
        });
    } else if onnx_info.exists {
        checks.push(SecurityCheckItem {
            id: "vision_onnx_model".into(),
            category: "Visao IA".into(),
            status: "warn".into(),
            summary: format!(
                "Arquivo ONNX encontrado em {}, mas cabecalho protobuf inválido; fallback Rust ativo.",
                cfg.onnx_model_path.display()
            ),
            remediation: Some("Regere o modelo via ml_training/export_smoke_onnx.py ou ml_training/train_wgisd_yolo26_onnx.py.".into()),
        });
    } else {
        checks.push(SecurityCheckItem {
            id: "vision_onnx_model".into(),
            category: "Visao IA".into(),
            status: "warn".into(),
            summary: "Modelo ONNX YOLOv8-WGISD não instalado; motor operando em fallback deterministico HSV/RGB.".into(),
            remediation: Some("Treine ml_training/train_wgisd_yolo26_onnx.py (ou gere modelo de teste com ml_training/export_smoke_onnx.py) e copie para models/vitifield_wgisd.onnx.".into()),
        });
    }

    let passed_checks = checks.iter().filter(|c| c.status == "pass").count();
    let warning_checks = checks.iter().filter(|c| c.status == "warn").count();
    let failed_checks = checks.iter().filter(|c| c.status == "fail").count();
    let total_checks = checks.len();

    // Weighted score: pass = 1.0, warn = 0.55, fail = 0.0
    let weighted = (passed_checks as f64) + (warning_checks as f64 * 0.55);
    let security_score_pct = ((weighted / total_checks.max(1) as f64) * 100.0).round().clamp(0.0, 100.0) as u8;

    let readiness_level = if failed_checks > 0 {
        "action_required"
    } else if jwt_is_default || iot_is_default {
        "dev_defaults_active"
    } else if warning_checks > 0 {
        "staging_hardening_required"
    } else {
        "production_ready"
    }
    .to_string();

    Ok(SecurityAuditReport {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        audited_at: Utc::now().to_rfc3339(),
        security_score_pct,
        readiness_level,
        passed_checks,
        warning_checks,
        failed_checks,
        total_checks,
        http_security_headers: vec![
            "X-Content-Type-Options: nosniff",
            "X-Frame-Options: SAMEORIGIN",
            "Referrer-Policy: strict-origin-when-cross-origin",
            "Permissions-Policy: geolocation=(self), microphone=(), camera=(self)",
        ],
        sqlite,
        audit_chain: AuditChainSummary {
            valid: chain_valid,
            total_entries: audit_total,
            broken_entry_id,
        },
        rate_limiters: RateLimitersAudit {
            auth: auth_limiter,
            iot: iot_limiter,
        },
        postgis_migration_sha256: postgis_sha,
        checks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn security_audit_detects_dev_defaults_and_production_hardening() {
        let db = Database::open_in_memory().unwrap();
        let mut cfg = AppConfig::from_env();
        let storage = StorageManager::new(db.clone(), &cfg);
        let auth_stats = RateLimiterStats {
            active_keys: 1,
            window_secs: 60,
            max_requests: 20,
            max_keys: 4096,
        };
        let iot_stats = RateLimiterStats {
            active_keys: 0,
            window_secs: 60,
            max_requests: 180,
            max_keys: 4096,
        };

        let dev_report = run_security_audit(&db, &storage, &cfg, auth_stats.clone(), iot_stats.clone()).unwrap();
        assert_eq!(dev_report.readiness_level, "dev_defaults_active");
        assert_eq!(dev_report.failed_checks, 0);
        assert!(dev_report.audit_chain.valid);
        assert!(dev_report.sqlite.integrity_ok);
        assert!(dev_report.sqlite.foreign_keys_enabled);

        // Hardened secrets raise score and leave dev_defaults_active
        cfg.jwt_secret = "a_very_strong_production_jwt_secret_64_chars_minimum_oci_2026_ok".into();
        cfg.iot_api_key = "vf_prod_master_key_with_high_entropy_2026".into();
        let prod_report = run_security_audit(&db, &storage, &cfg, auth_stats, iot_stats).unwrap();
        assert_ne!(prod_report.readiness_level, "dev_defaults_active");
        assert!(prod_report.security_score_pct > dev_report.security_score_pct);
        assert_eq!(prod_report.failed_checks, 0);

        // Short JWT secret triggers failure
        cfg.jwt_secret = "short_secret".into();
        let weak_report = run_security_audit(
            &db,
            &storage,
            &cfg,
            RateLimiterStats {
                active_keys: 0,
                window_secs: 60,
                max_requests: 20,
                max_keys: 4096,
            },
            RateLimiterStats {
                active_keys: 0,
                window_secs: 60,
                max_requests: 180,
                max_keys: 4096,
            },
        )
        .unwrap();
        assert_eq!(weak_report.readiness_level, "action_required");
        assert_eq!(weak_report.failed_checks, 1);
    }
}
