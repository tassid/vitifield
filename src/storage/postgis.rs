use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::Serialize;
use sha2::{Digest, Sha256};
use tokio::time::timeout;
use tokio_postgres::NoTls;

pub const EMBEDDED_POSTGIS_SQL: &str = include_str!("../../infra/migrations/postgis.sql");
pub const POSTGIS_MIGRATION_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const POSTGIS_MIGRATION_FILENAME: &str = "postgis.sql";

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ParsedPostgresDsn {
    pub scheme: String,
    pub host: String,
    pub port: u16,
    pub database: String,
    pub username: String,
    pub has_password: bool,
    pub sslmode: Option<String>,
    pub sanitized_url: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct MigrationPlan {
    pub version: String,
    pub filename: String,
    pub source: String,
    pub path: String,
    pub bytes: usize,
    pub checksum_sha256: String,
    pub statements_count: usize,
    pub extensions: Vec<String>,
    pub tables: Vec<String>,
    pub indexes: Vec<String>,
    pub seed_inserts: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct PostgisStatusSummary {
    pub configured: bool,
    pub sanitized_dsn: Option<String>,
    pub dsn_valid: bool,
    pub dsn_error: Option<String>,
    pub host: Option<String>,
    pub port: Option<u16>,
    pub database: Option<String>,
    pub migration_plan: MigrationPlan,
}

#[derive(Clone, Debug, Serialize)]
pub struct PostgisCheckResult {
    pub configured: bool,
    pub reachable: bool,
    pub latency_ms: f64,
    pub sanitized_dsn: Option<String>,
    pub host: Option<String>,
    pub port: Option<u16>,
    pub database: Option<String>,
    pub user: Option<String>,
    pub postgres_version: Option<String>,
    pub postgis_version: Option<String>,
    pub postgis_available: bool,
    pub tables_present: Vec<String>,
    pub expected_tables_count: usize,
    pub migration_table_present: bool,
    pub applied_versions: Vec<String>,
    pub error_kind: Option<String>,
    pub detail: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct PostgisMigrationRunResult {
    pub dry_run: bool,
    pub applied: bool,
    pub already_applied: bool,
    pub forced: bool,
    pub elapsed_ms: f64,
    pub sanitized_dsn: Option<String>,
    pub plan: MigrationPlan,
    pub statements_executed: usize,
    pub tables_after: Vec<String>,
    pub detail: String,
}

#[derive(Clone)]
pub struct PostgisAdapter {
    default_dsn: Option<String>,
    migrations_dir: PathBuf,
}

impl PostgisAdapter {
    pub fn new(default_dsn: Option<String>, migrations_dir: PathBuf) -> Self {
        Self {
            default_dsn: default_dsn.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
            migrations_dir,
        }
    }

    pub fn is_configured(&self) -> bool {
        self.default_dsn.is_some()
    }

    pub fn default_dsn(&self) -> Option<&str> {
        self.default_dsn.as_deref()
    }

    pub fn migrations_file_path(&self) -> PathBuf {
        self.migrations_dir.join(POSTGIS_MIGRATION_FILENAME)
    }

    pub fn load_migration_sql(&self) -> (String, String, String) {
        let path = self.migrations_file_path();
        if path.exists() {
            if let Ok(content) = fs::read_to_string(&path) {
                if !content.trim().is_empty() {
                    return (
                        content,
                        "filesystem".to_string(),
                        path.to_string_lossy().to_string(),
                    );
                }
            }
        }
        (
            EMBEDDED_POSTGIS_SQL.to_string(),
            "embedded_binary".to_string(),
            format!("embedded://infra/migrations/{POSTGIS_MIGRATION_FILENAME}"),
        )
    }

    pub fn build_migration_plan(&self) -> MigrationPlan {
        let (sql, source, path) = self.load_migration_sql();
        analyze_migration_sql(&sql, &source, &path)
    }

    pub fn status_summary(&self) -> PostgisStatusSummary {
        let plan = self.build_migration_plan();
        match self.default_dsn.as_deref() {
            None => PostgisStatusSummary {
                configured: false,
                sanitized_dsn: None,
                dsn_valid: false,
                dsn_error: None,
                host: None,
                port: None,
                database: None,
                migration_plan: plan,
            },
            Some(dsn) => match parse_and_sanitize_dsn(dsn) {
                Ok(parsed) => PostgisStatusSummary {
                    configured: true,
                    sanitized_dsn: Some(parsed.sanitized_url),
                    dsn_valid: true,
                    dsn_error: None,
                    host: Some(parsed.host),
                    port: Some(parsed.port),
                    database: Some(parsed.database),
                    migration_plan: plan,
                },
                Err(err) => PostgisStatusSummary {
                    configured: true,
                    sanitized_dsn: None,
                    dsn_valid: false,
                    dsn_error: Some(err),
                    host: None,
                    port: None,
                    database: None,
                    migration_plan: plan,
                },
            },
        }
    }

    pub async fn check_connectivity(
        &self,
        override_dsn: Option<&str>,
        timeout_ms: Option<u64>,
    ) -> Result<PostgisCheckResult, String> {
        let plan = self.build_migration_plan();
        let raw_dsn = override_dsn
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or(self.default_dsn.as_deref());

        let Some(dsn) = raw_dsn else {
            return Ok(PostgisCheckResult {
                configured: false,
                reachable: false,
                latency_ms: 0.0,
                sanitized_dsn: None,
                host: None,
                port: None,
                database: None,
                user: None,
                postgres_version: None,
                postgis_version: None,
                postgis_available: false,
                tables_present: Vec::new(),
                expected_tables_count: plan.tables.len(),
                migration_table_present: false,
                applied_versions: Vec::new(),
                error_kind: Some("not_configured".to_string()),
                detail: "Nenhuma DATABASE_URL configurada. Informe database_url no corpo da requisicao ou defina DATABASE_URL no ambiente.".to_string(),
            });
        };

        let parsed = parse_and_sanitize_dsn(dsn)?;
        let wait = Duration::from_millis(timeout_ms.unwrap_or(3000).clamp(250, 15_000));
        let t0 = Instant::now();

        let connect_res = timeout(wait, tokio_postgres::connect(dsn, NoTls)).await;
        let latency_ms = (t0.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;

        let (client, connection) = match connect_res {
            Err(_) => {
                return Ok(PostgisCheckResult {
                    configured: true,
                    reachable: false,
                    latency_ms,
                    sanitized_dsn: Some(parsed.sanitized_url),
                    host: Some(parsed.host),
                    port: Some(parsed.port),
                    database: Some(parsed.database),
                    user: Some(parsed.username),
                    postgres_version: None,
                    postgis_version: None,
                    postgis_available: false,
                    tables_present: Vec::new(),
                    expected_tables_count: plan.tables.len(),
                    migration_table_present: false,
                    applied_versions: Vec::new(),
                    error_kind: Some("timeout".to_string()),
                    detail: format!(
                        "Timeout após {} ms aguardando handshake PostgreSQL.",
                        wait.as_millis()
                    ),
                });
            }
            Ok(Err(err)) => {
                let (kind, detail) = classify_pg_error(&err.to_string());
                return Ok(PostgisCheckResult {
                    configured: true,
                    reachable: false,
                    latency_ms,
                    sanitized_dsn: Some(parsed.sanitized_url),
                    host: Some(parsed.host),
                    port: Some(parsed.port),
                    database: Some(parsed.database),
                    user: Some(parsed.username),
                    postgres_version: None,
                    postgis_version: None,
                    postgis_available: false,
                    tables_present: Vec::new(),
                    expected_tables_count: plan.tables.len(),
                    migration_table_present: false,
                    applied_versions: Vec::new(),
                    error_kind: Some(kind),
                    detail,
                });
            }
            Ok(Ok(pair)) => pair,
        };

        let conn_task = tokio::spawn(async move {
            let _ = connection.await;
        });

        let ver_row = timeout(
            wait,
            client.query_one(
                "SELECT version(), current_database(), current_user::text",
                &[],
            ),
        )
        .await;

        let (pg_ver, current_db, current_user) = match ver_row {
            Ok(Ok(row)) => (
                Some(row.get::<_, String>(0)),
                Some(row.get::<_, String>(1)),
                Some(row.get::<_, String>(2)),
            ),
            Ok(Err(e)) => {
                conn_task.abort();
                return Ok(PostgisCheckResult {
                    configured: true,
                    reachable: false,
                    latency_ms,
                    sanitized_dsn: Some(parsed.sanitized_url),
                    host: Some(parsed.host),
                    port: Some(parsed.port),
                    database: Some(parsed.database),
                    user: Some(parsed.username),
                    postgres_version: None,
                    postgis_version: None,
                    postgis_available: false,
                    tables_present: Vec::new(),
                    expected_tables_count: plan.tables.len(),
                    migration_table_present: false,
                    applied_versions: Vec::new(),
                    error_kind: Some("query_error".to_string()),
                    detail: format!("Conexão aberta, mas consulta de versao falhou: {e}"),
                });
            }
            Err(_) => {
                conn_task.abort();
                return Ok(PostgisCheckResult {
                    configured: true,
                    reachable: false,
                    latency_ms,
                    sanitized_dsn: Some(parsed.sanitized_url),
                    host: Some(parsed.host),
                    port: Some(parsed.port),
                    database: Some(parsed.database),
                    user: Some(parsed.username),
                    postgres_version: None,
                    postgis_version: None,
                    postgis_available: false,
                    tables_present: Vec::new(),
                    expected_tables_count: plan.tables.len(),
                    migration_table_present: false,
                    applied_versions: Vec::new(),
                    error_kind: Some("timeout".to_string()),
                    detail: "Timeout consultando versao do PostgreSQL.".to_string(),
                });
            }
        };

        let postgis_version: Option<String> = client
            .query_opt("SELECT extversion FROM pg_extension WHERE extname = 'postgis'", &[])
            .await
            .ok()
            .flatten()
            .map(|r| r.get::<_, String>(0));

        let tables_present: Vec<String> = client
            .query(
                "SELECT table_name FROM information_schema.tables WHERE table_schema = 'public' AND table_type = 'BASE TABLE' ORDER BY table_name",
                &[],
            )
            .await
            .map(|rows| rows.into_iter().map(|r| r.get::<_, String>(0)).collect())
            .unwrap_or_default();

        let migration_table_present = tables_present.iter().any(|t| t == "schema_migrations");
        let applied_versions: Vec<String> = if migration_table_present {
            client
                .query(
                    "SELECT version FROM schema_migrations ORDER BY applied_at ASC",
                    &[],
                )
                .await
                .map(|rows| rows.into_iter().map(|r| r.get::<_, String>(0)).collect())
                .unwrap_or_default()
        } else {
            Vec::new()
        };

        let total_ms = (t0.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
        drop(client);
        let _ = conn_task.await;

        let postgis_available = postgis_version.is_some();
        let detail = if postgis_available {
            format!(
                "PostgreSQL + PostGIS {} conectado com sucesso ({} tabela(s) em public).",
                postgis_version.as_deref().unwrap_or("ativo"),
                tables_present.len()
            )
        } else {
            format!(
                "PostgreSQL conectado ({} tabela(s) em public), mas extensao PostGIS ainda não esta instalada; execute postgis.sql para criar CREATE EXTENSION postgis.",
                tables_present.len()
            )
        };

        Ok(PostgisCheckResult {
            configured: true,
            reachable: true,
            latency_ms: total_ms,
            sanitized_dsn: Some(parsed.sanitized_url),
            host: Some(parsed.host),
            port: Some(parsed.port),
            database: current_db.or(Some(parsed.database)),
            user: current_user.or(Some(parsed.username)),
            postgres_version: pg_ver,
            postgis_version,
            postgis_available,
            tables_present,
            expected_tables_count: plan.tables.len(),
            migration_table_present,
            applied_versions,
            error_kind: None,
            detail,
        })
    }

    pub async fn run_migrations(
        &self,
        override_dsn: Option<&str>,
        dry_run: bool,
        force: bool,
        timeout_ms: Option<u64>,
    ) -> Result<PostgisMigrationRunResult, MigrationError> {
        let t0 = Instant::now();
        let (sql, source, path) = self.load_migration_sql();
        let plan = analyze_migration_sql(&sql, &source, &path);
        if plan.statements_count == 0 {
            return Err(MigrationError::BadRequest(
                "Script de migracao postgis.sql vazio ou sem comandos SQL validos.".to_string(),
            ));
        }

        let raw_dsn = override_dsn
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or(self.default_dsn.as_deref());

        if dry_run {
            let sanitized = match raw_dsn {
                Some(dsn) => Some(
                    parse_and_sanitize_dsn(dsn)
                        .map_err(MigrationError::BadRequest)?
                        .sanitized_url,
                ),
                None => None,
            };
            let elapsed_ms = (t0.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
            return Ok(PostgisMigrationRunResult {
                dry_run: true,
                applied: false,
                already_applied: false,
                forced: force,
                elapsed_ms,
                sanitized_dsn: sanitized,
                statements_executed: 0,
                tables_after: Vec::new(),
                detail: format!(
                    "Simulacao (dry-run) concluida: {} comandos SQL validados em {} ({} extensoes, {} tabelas, {} indices, SHA-256 {}...).",
                    plan.statements_count,
                    plan.filename,
                    plan.extensions.len(),
                    plan.tables.len(),
                    plan.indexes.len(),
                    &plan.checksum_sha256[..12]
                ),
                plan,
            });
        }

        let Some(dsn) = raw_dsn else {
            return Err(MigrationError::BadRequest(
                "DATABASE_URL ausente para execucao real da migracao. Use dry_run=true para simular ou informe database_url.".to_string(),
            ));
        };
        let parsed = parse_and_sanitize_dsn(dsn).map_err(MigrationError::BadRequest)?;
        let wait = Duration::from_millis(timeout_ms.unwrap_or(5000).clamp(500, 30_000));

        let (client, connection) = match timeout(wait, tokio_postgres::connect(dsn, NoTls)).await {
            Err(_) => {
                return Err(MigrationError::UpstreamUnavailable(format!(
                    "Timeout após {} ms conectando ao PostGIS ({}) para aplicar migracoes.",
                    wait.as_millis(),
                    parsed.sanitized_url
                )));
            }
            Ok(Err(e)) => {
                let (_, msg) = classify_pg_error(&e.to_string());
                return Err(MigrationError::UpstreamUnavailable(format!(
                    "Falha conectando ao PostGIS ({}): {msg}",
                    parsed.sanitized_url
                )));
            }
            Ok(Ok(pair)) => pair,
        };

        let conn_task = tokio::spawn(async move {
            let _ = connection.await;
        });

        // Garantir tabela de controle de migracoes antes de checar idempotencia
        let ensure_sql = "CREATE TABLE IF NOT EXISTS schema_migrations (
            version TEXT PRIMARY KEY,
            filename TEXT NOT NULL,
            checksum_sha256 CHAR(64) NOT NULL,
            statements_count INTEGER NOT NULL CHECK (statements_count > 0),
            applied_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )";
        if let Err(e) = client.batch_execute(ensure_sql).await {
            conn_task.abort();
            return Err(MigrationError::ExecutionFailed(format!(
                "Erro criando tabela schema_migrations: {e}"
            )));
        }

        let existing_checksum: Option<String> = client
            .query_opt(
                "SELECT checksum_sha256 FROM schema_migrations WHERE version = $1",
                &[&plan.version],
            )
            .await
            .ok()
            .flatten()
            .map(|r| r.get::<_, String>(0).trim().to_string());

        if !force && existing_checksum.as_deref() == Some(plan.checksum_sha256.as_str()) {
            let tables_after = query_public_tables(&client).await;
            let elapsed_ms = (t0.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
            drop(client);
            let _ = conn_task.await;
            return Ok(PostgisMigrationRunResult {
                dry_run: false,
                applied: false,
                already_applied: true,
                forced: false,
                elapsed_ms,
                sanitized_dsn: Some(parsed.sanitized_url),
                statements_executed: 0,
                tables_after,
                detail: format!(
                    "Migracao v{} ({}) ja aplicada com mesmo checksum SHA-256. Use force=true para reaplicar.",
                    plan.version, plan.filename
                ),
                plan,
            });
        }

        match timeout(Duration::from_secs(30), client.batch_execute(&sql)).await {
            Err(_) => {
                conn_task.abort();
                return Err(MigrationError::ExecutionFailed(
                    "Timeout (30s) executando script postgis.sql.".to_string(),
                ));
            }
            Ok(Err(e)) => {
                conn_task.abort();
                return Err(MigrationError::ExecutionFailed(format!(
                    "Erro SQL ao aplicar postgis.sql: {e}"
                )));
            }
            Ok(Ok(())) => {}
        }
        if let Err(e) = client
            .execute(
                "INSERT INTO schema_migrations (version, filename, checksum_sha256, statements_count, applied_at)
                 VALUES ($1, $2, $3, $4, NOW())
                 ON CONFLICT (version) DO UPDATE SET
                   filename = EXCLUDED.filename,
                   checksum_sha256 = EXCLUDED.checksum_sha256,
                   statements_count = EXCLUDED.statements_count,
                   applied_at = NOW()",
                &[
                    &plan.version,
                    &plan.filename,
                    &plan.checksum_sha256,
                    &(plan.statements_count as i32),
                ],
            )
            .await
        {
            conn_task.abort();
            return Err(MigrationError::ExecutionFailed(format!(
                "Migracao executada, mas erro registrando versao em schema_migrations: {e}"
            )));
        }

        let tables_after = query_public_tables(&client).await;
        let elapsed_ms = (t0.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
        drop(client);
        let _ = conn_task.await;

        Ok(PostgisMigrationRunResult {
            dry_run: false,
            applied: true,
            already_applied: false,
            forced: force,
            elapsed_ms,
            sanitized_dsn: Some(parsed.sanitized_url),
            statements_executed: plan.statements_count,
            tables_after,
            detail: format!(
                "Migracao PostGIS v{} aplicada com sucesso ({} comandos executados).",
                plan.version, plan.statements_count
            ),
            plan,
        })
    }
}

#[derive(Debug)]
pub enum MigrationError {
    BadRequest(String),
    UpstreamUnavailable(String),
    ExecutionFailed(String),
}

async fn query_public_tables(client: &tokio_postgres::Client) -> Vec<String> {
    client
        .query(
            "SELECT table_name FROM information_schema.tables WHERE table_schema = 'public' AND table_type = 'BASE TABLE' ORDER BY table_name",
            &[],
        )
        .await
        .map(|rows| rows.into_iter().map(|r| r.get::<_, String>(0)).collect())
        .unwrap_or_default()
}

fn classify_pg_error(msg: &str) -> (String, String) {
    let low = msg.to_lowercase();
    if low.contains("refused") || low.contains("10061") {
        (
            "connection_refused".to_string(),
            format!("Conexão TCP recusada pelo servidor PostgreSQL: {msg}"),
        )
    } else if low.contains("timed out") || low.contains("timeout") {
        (
            "timeout".to_string(),
            format!("Tempo limite excedido ao conectar ao PostgreSQL: {msg}"),
        )
    } else if low.contains("password") || low.contains("authentication") || low.contains("28p01") {
        (
            "auth_failed".to_string(),
            format!("Falha de autenticação no PostgreSQL (usuário/senha): {msg}"),
        )
    } else if low.contains("ssl") || low.contains("tls") {
        (
            "tls_required".to_string(),
            format!("Servidor PostgreSQL exige TLS/SSL: {msg}"),
        )
    } else if low.contains("dns")
        || low.contains("lookup")
        || low.contains("no such host")
        || low.contains("11001")
    {
        (
            "dns_error".to_string(),
            format!("Host PostgreSQL não resolvido via DNS: {msg}"),
        )
    } else {
        ("connection_error".to_string(), msg.to_string())
    }
}

/// Faz parsing seguro de URLs `postgres://` / `postgresql://` e mascara a senha.
pub fn parse_and_sanitize_dsn(raw: &str) -> Result<ParsedPostgresDsn, String> {
    let trimmed = raw.trim();
    let (scheme, rest) = if let Some(r) = trimmed.strip_prefix("postgres://") {
        ("postgres", r)
    } else if let Some(r) = trimmed.strip_prefix("postgresql://") {
        ("postgresql", r)
    } else {
        return Err(
            "DSN inválida: utilize o formato 'postgres://usuário:senha@host:5432/banco' ou 'postgresql://...'."
                .to_string(),
        );
    };

    if rest.is_empty() {
        return Err("DSN incompleta: informe host e banco de dados.".to_string());
    }

    let (before_query, query_part) = match rest.split_once('?') {
        Some((a, b)) => (a, Some(b)),
        None => (rest, None),
    };

    let (authority, path_part) = match before_query.split_once('/') {
        Some((a, b)) => (a, b),
        None => (before_query, ""),
    };

    let (userinfo, hostport) = match authority.rsplit_once('@') {
        Some((u, h)) => (Some(u), h),
        None => (None, authority),
    };

    if hostport.trim().is_empty() {
        return Err("DSN inválida: host do servidor PostgreSQL ausente.".to_string());
    }

    let (host, port) = if let Some(stripped) = hostport.strip_prefix('[') {
        // IPv6 literal: [::1]:5432
        let (ipv6, after) = stripped
            .split_once(']')
            .ok_or_else(|| "DSN inválida: endereco IPv6 sem fechamento ']'.".to_string())?;
        let p = if let Some(p_str) = after.strip_prefix(':') {
            p_str
                .parse::<u16>()
                .map_err(|_| format!("Porta PostgreSQL inválida: '{p_str}'."))?
        } else if after.is_empty() {
            5432
        } else {
            return Err("DSN inválida após endereco IPv6.".to_string());
        };
        (format!("[{ipv6}]"), p)
    } else if let Some((h, p_str)) = hostport.rsplit_once(':') {
        if h.trim().is_empty() {
            return Err("DSN inválida: host vazio antes da porta.".to_string());
        }
        let p = p_str
            .parse::<u16>()
            .map_err(|_| format!("Porta PostgreSQL inválida: '{p_str}'."))?;
        (h.trim().to_string(), p)
    } else {
        (hostport.trim().to_string(), 5432)
    };

    if port == 0 {
        return Err("Porta PostgreSQL deve ser entre 1 e 65535.".to_string());
    }

    let (username, has_password) = match userinfo {
        Some(u) => match u.split_once(':') {
            Some((user, pass)) => (user.to_string(), !pass.is_empty()),
            None => (u.to_string(), false),
        },
        None => ("postgres".to_string(), false),
    };

    let database = if path_part.trim().is_empty() {
        "postgres".to_string()
    } else {
        path_part.trim().to_string()
    };

    let sslmode = query_part.and_then(|q| {
        q.split('&')
            .filter_map(|kv| kv.split_once('='))
            .find(|(k, _)| k.eq_ignore_ascii_case("sslmode"))
            .map(|(_, v)| v.to_string())
    });

    let sanitized_auth = if has_password {
        format!("{username}:***@")
    } else if userinfo.is_some() {
        format!("{username}@")
    } else {
        String::new()
    };
    let sanitized_query = query_part.map(|q| format!("?{q}")).unwrap_or_default();
    let sanitized_url = format!("{scheme}://{sanitized_auth}{host}:{port}/{database}{sanitized_query}");

    Ok(ParsedPostgresDsn {
        scheme: scheme.to_string(),
        host,
        port,
        database,
        username,
        has_password,
        sslmode,
        sanitized_url,
    })
}

/// Divide script SQL PostgreSQL respeitando strings `'...'`, blocos `$$...$$`, `--` e `/* ... */`.
pub fn split_sql_statements(sql: &str) -> Vec<String> {
    let mut statements = Vec::new();
    let mut current = String::new();
    let bytes = sql.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut in_single_quote = false;
    let mut in_line_comment = false;
    let mut in_block_comment = false;
    let mut in_dollar_quote = false;

    while i < len {
        let ch = sql[i..].chars().next().unwrap();
        let ch_len = ch.len_utf8();

        if in_line_comment {
            if ch == '\n' {
                in_line_comment = false;
                current.push('\n');
            }
            i += ch_len;
            continue;
        }

        if in_block_comment {
            if ch == '*' && i + 1 < len && bytes[i + 1] == b'/' {
                in_block_comment = false;
                i += 2;
            } else {
                i += ch_len;
            }
            continue;
        }

        if in_dollar_quote {
            if ch == '$' && i + 1 < len && bytes[i + 1] == b'$' {
                in_dollar_quote = false;
                current.push_str("$$");
                i += 2;
            } else {
                current.push(ch);
                i += ch_len;
            }
            continue;
        }

        if in_single_quote {
            current.push(ch);
            if ch == '\'' {
                if i + 1 < len && bytes[i + 1] == b'\'' {
                    current.push('\'');
                    i += 2;
                    continue;
                }
                in_single_quote = false;
            }
            i += ch_len;
            continue;
        }

        // Fora de literais e comentarios
        if ch == '-' && i + 1 < len && bytes[i + 1] == b'-' {
            in_line_comment = true;
            i += 2;
            continue;
        }
        if ch == '/' && i + 1 < len && bytes[i + 1] == b'*' {
            in_block_comment = true;
            i += 2;
            continue;
        }
        if ch == '$' && i + 1 < len && bytes[i + 1] == b'$' {
            in_dollar_quote = true;
            current.push_str("$$");
            i += 2;
            continue;
        }
        if ch == '\'' {
            in_single_quote = true;
            current.push(ch);
            i += ch_len;
            continue;
        }
        if ch == ';' {
            let trimmed = current.trim();
            if !trimmed.is_empty() {
                statements.push(trimmed.to_string());
            }
            current.clear();
            i += 1;
            continue;
        }

        current.push(ch);
        i += ch_len;
    }

    let tail = current.trim();
    if !tail.is_empty() {
        statements.push(tail.to_string());
    }
    statements
}

pub fn sha256_hex(input: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

pub fn analyze_migration_sql(sql: &str, source: &str, path: &str) -> MigrationPlan {
    let stmts = split_sql_statements(sql);
    let mut extensions = Vec::new();
    let mut tables = Vec::new();
    let mut indexes = Vec::new();
    let mut seed_inserts = 0usize;

    for stmt in &stmts {
        let tokens: Vec<&str> = stmt.split_whitespace().collect();
        if tokens.len() < 3 {
            continue;
        }
        let upper0 = tokens[0].to_ascii_uppercase();
        let upper1 = tokens[1].to_ascii_uppercase();

        if upper0 == "CREATE" && upper1 == "EXTENSION" {
            if let Some(name) = extract_ddl_name(&tokens, 2) {
                extensions.push(name);
            }
        } else if upper0 == "CREATE" && upper1 == "TABLE" {
            if let Some(name) = extract_ddl_name(&tokens, 2) {
                tables.push(name);
            }
        } else if upper0 == "CREATE" && upper1 == "INDEX" {
            if let Some(name) = extract_ddl_name(&tokens, 2) {
                indexes.push(name);
            }
        } else if upper0 == "INSERT" && upper1 == "INTO" {
            seed_inserts += 1;
        }
    }

    MigrationPlan {
        version: POSTGIS_MIGRATION_VERSION.to_string(),
        filename: Path::new(path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(POSTGIS_MIGRATION_FILENAME)
            .to_string(),
        source: source.to_string(),
        path: path.to_string(),
        bytes: sql.len(),
        checksum_sha256: sha256_hex(sql.as_bytes()),
        statements_count: stmts.len(),
        extensions,
        tables,
        indexes,
        seed_inserts,
    }
}

fn extract_ddl_name(tokens: &[&str], start_idx: usize) -> Option<String> {
    let mut idx = start_idx;
    if idx + 2 < tokens.len()
        && tokens[idx].eq_ignore_ascii_case("IF")
        && tokens[idx + 1].eq_ignore_ascii_case("NOT")
        && tokens[idx + 2].eq_ignore_ascii_case("EXISTS")
    {
        idx += 3;
    }
    tokens.get(idx).map(|raw| {
        raw.trim_matches(|c: char| c == '"' || c == '(' || c == ';')
            .to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dsn_parser_and_password_redaction() {
        let p = parse_and_sanitize_dsn(
            "postgres://vitifield:segredo_super_123@db.internal:5433/vitifield_prod?sslmode=disable",
        )
        .expect("DSN válida deve fazer parse");
        assert_eq!(p.host, "db.internal");
        assert_eq!(p.port, 5433);
        assert_eq!(p.database, "vitifield_prod");
        assert_eq!(p.username, "vitifield");
        assert!(p.has_password);
        assert_eq!(p.sslmode.as_deref(), Some("disable"));
        assert!(!p.sanitized_url.contains("segredo_super_123"));
        assert!(p.sanitized_url.contains("vitifield:***@db.internal:5433/vitifield_prod"));

        // Default port 5432 and postgresql:// scheme
        let p2 = parse_and_sanitize_dsn("postgresql://agro@127.0.0.1/campo").unwrap();
        assert_eq!(p2.port, 5432);
        assert!(!p2.has_password);
        assert_eq!(p2.sanitized_url, "postgresql://agro@127.0.0.1:5432/campo");

        // Invalid schemes & ports must fail
        assert!(parse_and_sanitize_dsn("mysql://root:123@localhost/db").is_err());
        assert!(parse_and_sanitize_dsn("postgres://user:pass@localhost:99999/db").is_err());
        assert!(parse_and_sanitize_dsn("postgres://").is_err());
    }

    #[test]
    fn test_sql_splitter_handles_comments_quotes_and_dollar_blocks() {
        let sample = r#"
            -- comentario com ponto e virgula; ignorado
            CREATE TABLE demo (id INT, note TEXT DEFAULT 'a;b''c');
            /* bloco comentado; tambem ignorado */
            CREATE FUNCTION f() RETURNS INT AS $$ BEGIN RETURN 1; END; $$ LANGUAGE plpgsql;
        "#;
        let stmts = split_sql_statements(sample);
        assert_eq!(stmts.len(), 2);
        assert!(stmts[0].starts_with("CREATE TABLE demo"));
        assert!(stmts[0].contains("'a;b''c'"));
        assert!(stmts[1].contains("$$ BEGIN RETURN 1; END; $$"));
    }

    #[test]
    fn test_embedded_postgis_sql_migration_plan() {
        let plan = analyze_migration_sql(
            EMBEDDED_POSTGIS_SQL,
            "embedded_binary",
            "infra/migrations/postgis.sql",
        );
        assert_eq!(plan.checksum_sha256.len(), 64);
        assert!(plan.extensions.iter().any(|e| e == "postgis"));
        assert!(plan.extensions.iter().any(|e| e == "pgcrypto"));
        assert!(plan.tables.len() >= 15, "Esperado >=15 tabelas, obtido {:?}", plan.tables);
        assert!(plan.tables.iter().any(|t| t == "schema_migrations"));
        assert!(plan.tables.iter().any(|t| t == "properties"));
        assert!(plan.tables.iter().any(|t| t == "parcels"));
        assert!(plan.tables.iter().any(|t| t == "api_keys"));
        assert!(plan.tables.iter().any(|t| t == "audit_logs"));
        assert!(plan.tables.iter().any(|t| t == "harvest_history"));
        assert!(plan.tables.iter().any(|t| t == "disease_observations"));
        assert!(plan.tables.iter().any(|t| t == "ml_whatif_runs"));
        assert!(plan.tables.iter().any(|t| t == "ml_anomaly_scans"));
        assert!(plan.tables.iter().any(|t| t == "rag_documents"));
        assert!(plan.indexes.len() >= 14);
        assert!(plan.seed_inserts >= 7);
    }
}
