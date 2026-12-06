use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Duration, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::json;

use crate::auth;
use crate::models::{
    default_property_id, AlertOut, AuditLogOut, FieldLogIn, FieldLogOut, IoTApiKeyOut, IoTReadingIn,
    IoTReadingOut, Parcel, ParcelCreateIn, PropertyOut, SanitizedUserOut, UserRecord, VisionLogOut,
};
use crate::services::edge::{classify_rf_link_quality, EdgeNodeRecord, EdgeNodeUpsert};
use crate::services::governance::{
    compute_audit_entry_hash, verify_audit_chain, NormalizedPropertyCreate, NormalizedPropertyUpdate,
    GENESIS_AUDIT_HASH,
};
use crate::services::ml_disease::{self, DiseaseObservationIn, DiseaseObservationOut};
use crate::services::ml_yield::{self, HarvestRecordIn, HarvestRecordOut};
use crate::services::spray::{SavedSprayPlanOut, SprayPlanResult};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeletePropertyOutcome {
    Deleted,
    NotFound,
    HasLinkedParcels(usize),
}

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Erro criando diretorio DB: {e}"))?;
        }
        let conn = Connection::open(path).map_err(|e| format!("Erro abrindo SQLite: {e}"))?;
        let _ = conn.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA busy_timeout=5000; PRAGMA foreign_keys=ON;",
        );
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.init_schema_and_seed()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory().map_err(|e| format!("Erro SQLite memoria: {e}"))?;
        let _ = conn.execute_batch("PRAGMA foreign_keys=ON;");
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.init_schema_and_seed()?;
        Ok(db)
    }

    fn init_schema_and_seed(&self) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS users (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                email TEXT UNIQUE NOT NULL,
                name TEXT NOT NULL,
                role TEXT NOT NULL,
                password_salt TEXT NOT NULL,
                password_hash TEXT NOT NULL,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS parcels (
                id TEXT PRIMARY KEY,
                code TEXT NOT NULL,
                name TEXT NOT NULL,
                crop_type TEXT NOT NULL,
                cultivar TEXT NOT NULL,
                area_ha REAL NOT NULL,
                altitude_m INTEGER NOT NULL,
                training_system TEXT NOT NULL,
                chilling_hours_req INTEGER NOT NULL,
                ndvi_current REAL NOT NULL,
                ndre_current REAL NOT NULL,
                disease_pct REAL NOT NULL,
                clusters_3d_est INTEGER NOT NULL,
                estimated_yield_t_ha REAL NOT NULL,
                maturity_stage INTEGER NOT NULL,
                recommended_action TEXT NOT NULL,
                geometry_json TEXT NOT NULL,
                bbox_json TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS iot_readings (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                parcel_id TEXT NOT NULL,
                recorded_at TEXT NOT NULL,
                temperature_c REAL NOT NULL,
                relative_humidity_pct REAL NOT NULL,
                soil_moisture_pct REAL NOT NULL,
                leaf_wetness_hours REAL NOT NULL,
                precipitation_mm REAL NOT NULL,
                source TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS alerts (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                parcel_id TEXT NOT NULL,
                category TEXT NOT NULL,
                severity TEXT NOT NULL,
                title TEXT NOT NULL,
                message TEXT NOT NULL,
                created_at TEXT NOT NULL,
                resolved INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS vision_logs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                parcel_id TEXT NOT NULL,
                analyzed_at TEXT NOT NULL,
                engine TEXT NOT NULL,
                clusters_detected INTEGER NOT NULL,
                lesion_pct REAL NOT NULL,
                elapsed_ms REAL NOT NULL,
                cultivar TEXT NOT NULL DEFAULT '',
                plants_in_frame REAL NOT NULL DEFAULT 1.0,
                clusters_per_plant REAL NOT NULL DEFAULT 0.0,
                kg_per_plant REAL NOT NULL DEFAULT 0.0,
                estimated_yield_t_ha REAL NOT NULL DEFAULT 0.0,
                canopy_severity_pct REAL NOT NULL DEFAULT 0.0,
                horsfall_barratt_grade INTEGER NOT NULL DEFAULT 1,
                horsfall_barratt_label TEXT NOT NULL DEFAULT '0% (Sadio)',
                severity_class TEXT NOT NULL DEFAULT 'sadio',
                canopy_coverage_pct REAL NOT NULL DEFAULT 0.0,
                lesion_spots_detected INTEGER NOT NULL DEFAULT 0,
                execution_provider TEXT NOT NULL DEFAULT 'rust_native_image_cc_fallback',
                analytics_json TEXT NOT NULL DEFAULT '{}'
            );

            CREATE INDEX IF NOT EXISTS idx_vision_logs_parcel_time ON vision_logs (parcel_id, analyzed_at DESC, id DESC);

            CREATE TABLE IF NOT EXISTS field_logs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                parcel_id TEXT NOT NULL,
                operation_type TEXT NOT NULL,
                product_name TEXT NOT NULL,
                dose_per_ha REAL NOT NULL,
                unit TEXT NOT NULL,
                cost_brl_ha REAL NOT NULL,
                phi_days INTEGER NOT NULL DEFAULT 0,
                operator_email TEXT NOT NULL,
                notes TEXT NOT NULL,
                performed_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS season_chill_cache (
                cache_key TEXT PRIMARY KEY,
                season_year INTEGER NOT NULL,
                lat REAL NOT NULL,
                lon REAL NOT NULL,
                start_date TEXT NOT NULL,
                end_date TEXT NOT NULL,
                data_origin TEXT NOT NULL,
                source_label TEXT NOT NULL,
                is_synthetic INTEGER NOT NULL DEFAULT 0,
                hours_count INTEGER NOT NULL,
                series_json TEXT NOT NULL,
                cached_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS properties (
                id TEXT PRIMARY KEY,
                code TEXT UNIQUE NOT NULL,
                name TEXT NOT NULL,
                region TEXT NOT NULL,
                municipality TEXT NOT NULL,
                state_code TEXT NOT NULL,
                altitude_avg_m INTEGER NOT NULL,
                center_lat REAL NOT NULL,
                center_lon REAL NOT NULL,
                total_area_ha REAL NOT NULL,
                owner_name TEXT NOT NULL,
                car_code TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS api_keys (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                station_id TEXT NOT NULL,
                property_id TEXT NOT NULL DEFAULT 'prop-vacaria-01',
                parcel_id TEXT,
                key_prefix TEXT NOT NULL,
                key_hash TEXT UNIQUE NOT NULL,
                scopes TEXT NOT NULL DEFAULT 'iot:write,lorawan:write',
                created_by TEXT NOT NULL,
                created_at TEXT NOT NULL,
                last_used_at TEXT,
                usage_count INTEGER NOT NULL DEFAULT 0,
                expires_at TEXT,
                revoked INTEGER NOT NULL DEFAULT 0,
                revoked_at TEXT,
                revoked_by TEXT
            );

            CREATE INDEX IF NOT EXISTS idx_api_keys_hash ON api_keys (key_hash);
            CREATE INDEX IF NOT EXISTS idx_api_keys_property ON api_keys (property_id);

            CREATE TABLE IF NOT EXISTS audit_logs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                occurred_at TEXT NOT NULL,
                actor_email TEXT NOT NULL,
                actor_role TEXT NOT NULL,
                method TEXT NOT NULL,
                path TEXT NOT NULL,
                action TEXT NOT NULL,
                resource_type TEXT NOT NULL,
                resource_id TEXT NOT NULL,
                status_code INTEGER NOT NULL,
                client_ip TEXT NOT NULL,
                summary TEXT NOT NULL,
                metadata_json TEXT NOT NULL DEFAULT '{}',
                entry_hash TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_audit_logs_occurred ON audit_logs (id DESC);
            CREATE INDEX IF NOT EXISTS idx_audit_logs_actor ON audit_logs (actor_email);
            CREATE INDEX IF NOT EXISTS idx_audit_logs_action ON audit_logs (action);

            CREATE TABLE IF NOT EXISTS spray_plans (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                parcel_id TEXT NOT NULL,
                created_by TEXT NOT NULL,
                created_at TEXT NOT NULL,
                volume_mode TEXT NOT NULL,
                area_ha REAL NOT NULL,
                gross_mix_volume_l REAL NOT NULL,
                tank_capacity_l REAL NOT NULL,
                total_tanks_count INTEGER NOT NULL,
                total_operation_hours REAL NOT NULL,
                total_cost_brl REAL NOT NULL,
                max_phi_days INTEGER NOT NULL DEFAULT 0,
                operational_verdict TEXT NOT NULL,
                recommended_window_start TEXT,
                recommended_window_end TEXT,
                notes TEXT NOT NULL DEFAULT '',
                plan_json TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_spray_plans_parcel ON spray_plans (parcel_id, id DESC);

            CREATE TABLE IF NOT EXISTS edge_nodes (
                device_id TEXT PRIMARY KEY,
                parcel_id TEXT NOT NULL,
                gateway_id TEXT NOT NULL DEFAULT 'gw-fazenda-vacaria-01',
                protocol TEXT NOT NULL DEFAULT 'lorawan_au915',
                dev_eui TEXT NOT NULL DEFAULT '',
                sub_band TEXT NOT NULL DEFAULT 'AU915-SB2',
                spreading_factor INTEGER,
                frequency_mhz REAL,
                last_rssi_dbm INTEGER,
                last_snr_db REAL,
                link_quality TEXT NOT NULL DEFAULT 'desconhecido',
                battery_v REAL,
                packets_total INTEGER NOT NULL DEFAULT 1,
                buffered_replays_total INTEGER NOT NULL DEFAULT 0,
                last_payload_b64 TEXT NOT NULL DEFAULT '',
                last_seen_at TEXT NOT NULL,
                created_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_edge_nodes_parcel ON edge_nodes (parcel_id);
            CREATE INDEX IF NOT EXISTS idx_edge_nodes_seen ON edge_nodes (last_seen_at DESC);

            CREATE TABLE IF NOT EXISTS copilot_messages (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                session_id TEXT NOT NULL,
                role TEXT NOT NULL,
                content TEXT NOT NULL,
                provider TEXT NOT NULL DEFAULT 'local_grounded_router',
                model TEXT NOT NULL DEFAULT '',
                tools_used_json TEXT NOT NULL DEFAULT '[]',
                react_trace_json TEXT NOT NULL DEFAULT '{}',
                elapsed_ms REAL NOT NULL DEFAULT 0.0,
                created_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_copilot_messages_session ON copilot_messages (session_id, id DESC);

            CREATE TABLE IF NOT EXISTS harvest_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                parcel_id TEXT NOT NULL,
                season_year INTEGER NOT NULL,
                crop_type TEXT NOT NULL,
                cultivar TEXT NOT NULL,
                ndvi_mean REAL NOT NULL,
                ndre_mean REAL NOT NULL,
                chilling_hours REAL NOT NULL,
                gdd_accumulated REAL NOT NULL,
                rainfall_mm REAL NOT NULL,
                disease_severity_pct REAL NOT NULL,
                clusters_per_plant REAL NOT NULL,
                soil_moisture_pct REAL NOT NULL,
                altitude_m INTEGER NOT NULL,
                actual_yield_t_ha REAL NOT NULL,
                source TEXT NOT NULL DEFAULT 'seed_historico',
                notes TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_harvest_history_parcel_year ON harvest_history (parcel_id, season_year DESC);
            CREATE INDEX IF NOT EXISTS idx_harvest_history_crop_year ON harvest_history (crop_type, season_year DESC);

            CREATE TABLE IF NOT EXISTS disease_observations (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                parcel_id TEXT NOT NULL,
                observed_at TEXT NOT NULL,
                crop_type TEXT NOT NULL,
                cultivar TEXT NOT NULL,
                temperature_c REAL NOT NULL,
                relative_humidity_pct REAL NOT NULL,
                leaf_wetness_hours_72h REAL NOT NULL,
                precipitation_mm_72h REAL NOT NULL,
                soil_moisture_pct REAL NOT NULL,
                vpd_kpa REAL NOT NULL,
                ndvi_mean REAL NOT NULL,
                ndre_mean REAL NOT NULL,
                prior_disease_pct REAL NOT NULL,
                mildio_occurred INTEGER NOT NULL,
                sarna_occurred INTEGER NOT NULL,
                deficit_hidrico_occurred INTEGER NOT NULL,
                source TEXT NOT NULL DEFAULT 'seed_epidemiologico',
                notes TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_disease_obs_parcel_time ON disease_observations (parcel_id, observed_at DESC);
            CREATE INDEX IF NOT EXISTS idx_disease_obs_crop ON disease_observations (crop_type, id DESC);

            CREATE TABLE IF NOT EXISTS ml_whatif_runs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                scenario_key TEXT NOT NULL,
                scenario_label TEXT NOT NULL,
                parcel_scope TEXT NOT NULL,
                deltas_json TEXT NOT NULL,
                baseline_total_tons REAL NOT NULL,
                scenario_total_tons REAL NOT NULL,
                delta_pct REAL NOT NULL,
                revenue_delta_brl REAL NOT NULL,
                highest_risk_parcel TEXT NOT NULL DEFAULT '',
                highest_risk_pct REAL NOT NULL DEFAULT 0,
                new_alerts INTEGER NOT NULL DEFAULT 0,
                compute_us INTEGER NOT NULL DEFAULT 0,
                actor TEXT NOT NULL DEFAULT 'anonimo',
                created_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_whatif_runs_created ON ml_whatif_runs (id DESC);
            CREATE INDEX IF NOT EXISTS idx_whatif_runs_scenario ON ml_whatif_runs (scenario_key, id DESC);

            CREATE TABLE IF NOT EXISTS ml_anomaly_scans (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                scope TEXT NOT NULL,
                readings_analyzed INTEGER NOT NULL,
                stations_count INTEGER NOT NULL,
                anomalies_count INTEGER NOT NULL,
                critical_count INTEGER NOT NULL DEFAULT 0,
                mean_reliability REAL NOT NULL,
                worst_station TEXT NOT NULL DEFAULT '',
                worst_score REAL NOT NULL DEFAULT 100,
                stations_json TEXT NOT NULL,
                compute_us INTEGER NOT NULL DEFAULT 0,
                actor TEXT NOT NULL DEFAULT 'anonimo',
                created_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_anomaly_scans_created ON ml_anomaly_scans (id DESC);

            CREATE TABLE IF NOT EXISTS rag_documents (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                title TEXT NOT NULL,
                body TEXT NOT NULL,
                crop TEXT NOT NULL DEFAULT 'geral',
                tags TEXT NOT NULL DEFAULT '',
                source TEXT NOT NULL DEFAULT 'manual',
                created_by TEXT NOT NULL,
                created_at TEXT NOT NULL
            );

            CREATE UNIQUE INDEX IF NOT EXISTS idx_rag_documents_title ON rag_documents (lower(title));
            ",
        )
        .map_err(|e| format!("Erro criando schema: {e}"))?;

        // Migracao retrocompativel: garantir coluna react_trace_json em copilot_messages
        let mut has_react_trace_col = false;
        {
            let mut pragma = conn
                .prepare("PRAGMA table_info(copilot_messages)")
                .map_err(|e| format!("Erro PRAGMA table_info(copilot_messages): {e}"))?;
            let cols = pragma
                .query_map([], |r| r.get::<_, String>(1))
                .map_err(|e| format!("Erro lendo colunas copilot_messages: {e}"))?;
            for c in cols.flatten() {
                if c == "react_trace_json" {
                    has_react_trace_col = true;
                    break;
                }
            }
        }
        if !has_react_trace_col {
            conn.execute(
                "ALTER TABLE copilot_messages ADD COLUMN react_trace_json TEXT NOT NULL DEFAULT '{}'",
                [],
            )
            .map_err(|e| format!("Erro migrando coluna react_trace_json em copilot_messages: {e}"))?;
        }

        // Migracao retrocompativel: garantir colunas agronomicas e Horsfall-Barratt em vision_logs (v6.4.0)
        {
            let mut existing_vision_cols = std::collections::HashSet::new();
            let mut pragma = conn
                .prepare("PRAGMA table_info(vision_logs)")
                .map_err(|e| format!("Erro PRAGMA table_info(vision_logs): {e}"))?;
            let cols = pragma
                .query_map([], |r| r.get::<_, String>(1))
                .map_err(|e| format!("Erro lendo colunas vision_logs: {e}"))?;
            for c in cols.flatten() {
                existing_vision_cols.insert(c);
            }
            let vision_migrations: &[(&str, &str)] = &[
                ("cultivar", "TEXT NOT NULL DEFAULT ''"),
                ("plants_in_frame", "REAL NOT NULL DEFAULT 1.0"),
                ("clusters_per_plant", "REAL NOT NULL DEFAULT 0.0"),
                ("kg_per_plant", "REAL NOT NULL DEFAULT 0.0"),
                ("estimated_yield_t_ha", "REAL NOT NULL DEFAULT 0.0"),
                ("canopy_severity_pct", "REAL NOT NULL DEFAULT 0.0"),
                ("horsfall_barratt_grade", "INTEGER NOT NULL DEFAULT 1"),
                ("horsfall_barratt_label", "TEXT NOT NULL DEFAULT '0% (Sadio)'"),
                ("severity_class", "TEXT NOT NULL DEFAULT 'sadio'"),
                ("canopy_coverage_pct", "REAL NOT NULL DEFAULT 0.0"),
                ("lesion_spots_detected", "INTEGER NOT NULL DEFAULT 0"),
                ("execution_provider", "TEXT NOT NULL DEFAULT 'rust_native_image_cc_fallback'"),
                ("analytics_json", "TEXT NOT NULL DEFAULT '{}'"),
            ];
            for &(col_name, col_def) in vision_migrations {
                if !existing_vision_cols.contains(col_name) {
                    let sql = format!("ALTER TABLE vision_logs ADD COLUMN {col_name} {col_def}");
                    conn.execute(&sql, []).map_err(|e| {
                        format!("Erro migrando coluna {col_name} em vision_logs: {e}")
                    })?;
                }
            }
            let _ = conn.execute(
                "CREATE INDEX IF NOT EXISTS idx_vision_logs_parcel_time ON vision_logs (parcel_id, analyzed_at DESC, id DESC)",
                [],
            );
        }

        // Migracao retrocompativel: garantir coluna property_id em bancos SQLite ja existentes
        let mut has_property_col = false;
        {
            let mut pragma = conn
                .prepare("PRAGMA table_info(parcels)")
                .map_err(|e| format!("Erro PRAGMA table_info(parcels): {e}"))?;
            let cols = pragma
                .query_map([], |r| r.get::<_, String>(1))
                .map_err(|e| format!("Erro lendo colunas parcels: {e}"))?;
            for c in cols.flatten() {
                if c == "property_id" {
                    has_property_col = true;
                    break;
                }
            }
        }
        if !has_property_col {
            conn.execute(
                "ALTER TABLE parcels ADD COLUMN property_id TEXT NOT NULL DEFAULT 'prop-vacaria-01'",
                [],
            )
            .map_err(|e| format!("Erro migrando coluna property_id em parcels: {e}"))?;
        }
        let _ = conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_parcels_property ON parcels (property_id)",
            [],
        );

        let now = Utc::now().to_rfc3339();

        let prop_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM properties", [], |r| r.get(0))
            .map_err(|e| format!("Erro contando properties: {e}"))?;
        if prop_count == 0 {
            conn.execute(
                "INSERT INTO properties (id, code, name, region, municipality, state_code, altitude_avg_m, center_lat, center_lon, total_area_ha, owner_name, car_code, created_at, updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
                params![
                    "prop-vacaria-01",
                    "PROP-RS-01",
                    "Vinhedo & Pomar Campos de Altitude",
                    "Campos de Cima da Serra",
                    "Vacaria",
                    "RS",
                    970,
                    -28.514,
                    -50.882,
                    25.6,
                    "Produtor Independente",
                    "RS-4322509-DEMO2026",
                    now,
                    now
                ],
            )
            .map_err(|e| format!("Erro seed property: {e}"))?;
        }

        let user_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))
            .map_err(|e| format!("Erro contando users: {e}"))?;
        if user_count == 0 {
            for (email, name, role, pass, salt) in [
                ("admin@vitifield.local", "Administrador VitiField", "admin", "vitifield2026", "vf_salt_admin_01"),
                ("agronomo@vitifield.local", "Agronomo de Campo", "agronomo", "campo2026", "vf_salt_agro_02"),
            ] {
                let hash = auth::hash_password(pass, salt);
                conn.execute(
                    "INSERT INTO users (email, name, role, password_salt, password_hash, created_at) VALUES (?1,?2,?3,?4,?5,?6)",
                    params![email, name, role, salt, hash, now],
                )
                .map_err(|e| format!("Erro seed user: {e}"))?;
            }
        }

        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM parcels", [], |r| r.get(0))
            .map_err(|e| format!("Erro contando parcelas: {e}"))?;
        if count == 0 {
            for p in default_seed_parcels() {
                conn.execute(
                    "INSERT INTO parcels (id, property_id, code, name, crop_type, cultivar, area_ha, altitude_m, training_system, chilling_hours_req, ndvi_current, ndre_current, disease_pct, clusters_3d_est, estimated_yield_t_ha, maturity_stage, recommended_action, geometry_json, bbox_json)
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19)",
                    params![
                        p.id, p.property_id, p.code, p.name, p.crop_type, p.cultivar, p.area_ha, p.altitude_m,
                        p.training_system, p.chilling_hours_req, p.ndvi_current, p.ndre_current,
                        p.disease_pct, p.clusters_3d_est, p.estimated_yield_t_ha, p.maturity_stage,
                        p.recommended_action,
                        serde_json::to_string(&p.geometry).unwrap_or_default(),
                        serde_json::to_string(&p.bbox).unwrap_or_default(),
                    ],
                )
                .map_err(|e| format!("Erro seed parcela: {e}"))?;
            }
            conn.execute(
                "INSERT INTO iot_readings (parcel_id, recorded_at, temperature_c, relative_humidity_pct, soil_moisture_pct, leaf_wetness_hours, precipitation_mm, source)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
                params!["p3", now, 17.6, 87.0, 29.2, 8.0, 12.8, "estacao_propria_esp32"],
            )
            .map_err(|e| format!("Erro seed IoT: {e}"))?;
        }

        let alert_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM alerts", [], |r| r.get(0))
            .map_err(|e| format!("Erro contando alerts: {e}"))?;
        if alert_count == 0 {
            conn.execute(
                "INSERT INTO alerts (parcel_id, category, severity, title, message, created_at, resolved) VALUES (?1,?2,?3,?4,?5,?6,0)",
                params![
                    "p3", "mildio", "alto",
                    "Risco Alto de Míldio em P3 Syrah",
                    "Leitura inicial registrou 12,8 mm de chuva e 8h de molhamento foliar a 17,6 C. Priorizar pulverização dirigida.",
                    now
                ],
            )
            .map_err(|e| format!("Erro seed alert: {e}"))?;
        }
        let fl_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM field_logs", [], |r| r.get(0))
            .map_err(|e| format!("Erro contando field_logs: {e}"))?;
        if fl_count == 0 {
            let two_days_ago = (Utc::now() - Duration::days(2)).to_rfc3339();
            conn.execute(
                "INSERT INTO field_logs (parcel_id, operation_type, product_name, dose_per_ha, unit, cost_brl_ha, phi_days, operator_email, notes, performed_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
                params![
                    "p3", "pulverizacao", "Calda Bordalesa + Fosfito K (Taxa Variavel)", 320.0, "L/ha", 210.0, 10,
                    "agronomo@vitifield.local", "Aplicação dirigida na subzona sul após alerta de míldio.", two_days_ago
                ],
            )
            .map_err(|e| format!("Erro seed field_log: {e}"))?;
            let ten_days_ago = (Utc::now() - Duration::days(10)).to_rfc3339();
            conn.execute(
                "INSERT INTO field_logs (parcel_id, operation_type, product_name, dose_per_ha, unit, cost_brl_ha, phi_days, operator_email, notes, performed_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
                params![
                    "p1", "poda", "Desfolha parcial zona de cachos", 0.0, "h/ha", 180.0, 0,
                    "agronomo@vitifield.local", "Melhoria de ventilacao e insolacao para Chardonnay.", ten_days_ago
                ],
            )
            .map_err(|e| format!("Erro seed field_log 2: {e}"))?;
        }
        let edge_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM edge_nodes", [], |r| r.get(0))
            .map_err(|e| format!("Erro contando edge_nodes: {e}"))?;
        if edge_count == 0 {
            let now_seed = Utc::now().to_rfc3339();
            let b64_p1 = crate::services::lorawan::encode_compact_10b(14.8, 79.5, 44.2, 1.5, 0.0);
            let b64_p3 = crate::services::lorawan::encode_compact_10b(17.6, 87.0, 29.2, 8.0, 12.8);
            conn.execute(
                "INSERT INTO edge_nodes (device_id, parcel_id, gateway_id, protocol, dev_eui, sub_band, spreading_factor, frequency_mhz, last_rssi_dbm, last_snr_db, link_quality, battery_v, packets_total, buffered_replays_total, last_payload_b64, last_seen_at, created_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)",
                params![
                    "lora-au915-p1-chardonnay",
                    "p1",
                    "gw-fazenda-vacaria-01",
                    "lorawan_au915",
                    "70B3D57ED0060001",
                    "AU915-SB2",
                    9i64,
                    916.8f64,
                    -91i32,
                    7.8f64,
                    "excelente",
                    4.08f64,
                    48i64,
                    2i64,
                    b64_p1,
                    now_seed,
                    now_seed
                ],
            )
            .map_err(|e| format!("Erro seed edge_node 1: {e}"))?;
            conn.execute(
                "INSERT INTO edge_nodes (device_id, parcel_id, gateway_id, protocol, dev_eui, sub_band, spreading_factor, frequency_mhz, last_rssi_dbm, last_snr_db, link_quality, battery_v, packets_total, buffered_replays_total, last_payload_b64, last_seen_at, created_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)",
                params![
                    "mqtt-gw-vacaria-p3",
                    "p3",
                    "gw-fazenda-vacaria-01",
                    "mqtt_bridge",
                    "70B3D57ED0060003",
                    "AU915-SB2",
                    10i64,
                    917.2f64,
                    -106i32,
                    1.5f64,
                    "bom",
                    3.86f64,
                    64i64,
                    7i64,
                    b64_p3,
                    now_seed,
                    now_seed
                ],
            )
            .map_err(|e| format!("Erro seed edge_node 2: {e}"))?;
        }

        let vision_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM vision_logs", [], |r| r.get(0))
            .map_err(|e| format!("Erro contando vision_logs: {e}"))?;
        if vision_count == 0 {
            let seed_parcels = default_seed_parcels();
            // Serie temporal inicial realista (14 dias atras ate ontem) calibrada pelo motor real
            let seed_inspections: &[(&str, i64, usize, usize, f64, f64, f64)] = &[
                // (parcel_id, days_ago, detected_units, lesion_spots, image_lesion_pct, green_canopy_pct, elapsed_ms)
                ("p1", 12, 14, 0, 0.35, 36.5, 1.42),
                ("p1", 2, 15, 1, 0.52, 37.8, 1.38),
                ("p2", 8, 14, 2, 2.35, 33.0, 1.51),
                ("p3", 10, 11, 2, 2.90, 29.5, 1.63),
                ("p3", 1, 10, 4, 4.85, 27.2, 1.58),
                ("p4", 4, 54, 1, 1.15, 41.0, 1.74),
            ];
            let overrides = crate::services::vision_analytics::VisionCalibrationOverrides::default();
            for &(pid, days_ago, units, l_spots, img_les, canopy, ms) in seed_inspections {
                if let Some(parcel) = seed_parcels.iter().find(|p| p.id == pid) {
                    if let Ok(an) = crate::services::vision_analytics::compute_vision_agronomic_analytics(
                        parcel, units, l_spots, img_les, canopy, 0.86, false, &overrides,
                    ) {
                        let ts = (Utc::now() - Duration::days(days_ago)).to_rfc3339();
                        let an_json = serde_json::to_string(&an).unwrap_or_else(|_| "{}".into());
                        conn.execute(
                            "INSERT INTO vision_logs (
                                parcel_id, analyzed_at, engine, clusters_detected, lesion_pct, elapsed_ms,
                                cultivar, plants_in_frame, clusters_per_plant, kg_per_plant, estimated_yield_t_ha,
                                canopy_severity_pct, horsfall_barratt_grade, horsfall_barratt_label, severity_class,
                                canopy_coverage_pct, lesion_spots_detected, execution_provider, analytics_json
                             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19)",
                            params![
                                pid,
                                ts,
                                "rust_native_image_cc_seed",
                                units as i64,
                                img_les,
                                ms,
                                parcel.cultivar,
                                an.yield_estimate.plants_in_frame,
                                an.yield_estimate.clusters_per_plant,
                                an.yield_estimate.kg_per_plant,
                                an.yield_estimate.estimated_yield_t_ha,
                                an.foliar_severity.canopy_severity_pct,
                                an.foliar_severity.grade as i64,
                                an.foliar_severity.range_label,
                                an.foliar_severity.severity_class,
                                canopy,
                                l_spots as i64,
                                "rust_native_image_cc_fallback",
                                an_json
                            ],
                        )
                        .map_err(|e| format!("Erro seed vision_logs ({pid}): {e}"))?;
                    }
                }
            }
        }

        // Seed inicial de historico de safras (30 registros: 2020-2025 x 5 parcelas) para treino ML imediato (v6.5.0)
        let harvest_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM harvest_history", [], |r| r.get(0))
            .map_err(|e| format!("Erro contando harvest_history: {e}"))?;
        if harvest_count == 0 {
            for rec in ml_yield::default_seed_harvest_history() {
                conn.execute(
                    "INSERT INTO harvest_history (
                        parcel_id, season_year, crop_type, cultivar,
                        ndvi_mean, ndre_mean, chilling_hours, gdd_accumulated,
                        rainfall_mm, disease_severity_pct, clusters_per_plant,
                        soil_moisture_pct, altitude_m, actual_yield_t_ha,
                        source, notes, created_at
                     ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)",
                    params![
                        rec.parcel_id,
                        rec.season_year,
                        rec.crop_type,
                        rec.cultivar,
                        rec.ndvi_mean,
                        rec.ndre_mean,
                        rec.chilling_hours,
                        rec.gdd_accumulated,
                        rec.rainfall_mm,
                        rec.disease_severity_pct,
                        rec.clusters_per_plant,
                        rec.soil_moisture_pct,
                        rec.altitude_m,
                        rec.actual_yield_t_ha,
                        rec.source,
                        rec.notes,
                        now
                    ],
                )
                .map_err(|e| format!("Erro seed harvest_history: {e}"))?;
            }
        }

        // Seed inicial de observacoes epidemiologicas (90 episodios multi-safra) para treino ML de doencas (v6.6.0)
        let disease_obs_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM disease_observations", [], |r| r.get(0))
            .map_err(|e| format!("Erro contando disease_observations: {e}"))?;
        if disease_obs_count == 0 {
            for obs in ml_disease::default_seed_disease_observations() {
                let vpd = obs.resolved_vpd();
                conn.execute(
                    "INSERT INTO disease_observations (
                        parcel_id, observed_at, crop_type, cultivar,
                        temperature_c, relative_humidity_pct, leaf_wetness_hours_72h,
                        precipitation_mm_72h, soil_moisture_pct, vpd_kpa,
                        ndvi_mean, ndre_mean, prior_disease_pct,
                        mildio_occurred, sarna_occurred, deficit_hidrico_occurred,
                        source, notes, created_at
                     ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19)",
                    params![
                        obs.parcel_id,
                        obs.observed_at,
                        obs.crop_type,
                        obs.cultivar,
                        obs.temperature_c,
                        obs.relative_humidity_pct,
                        obs.leaf_wetness_hours_72h,
                        obs.precipitation_mm_72h,
                        obs.soil_moisture_pct,
                        vpd,
                        obs.ndvi_mean,
                        obs.ndre_mean,
                        obs.prior_disease_pct,
                        if obs.mildio_occurred { 1i64 } else { 0i64 },
                        if obs.sarna_occurred { 1i64 } else { 0i64 },
                        if obs.deficit_hidrico_occurred { 1i64 } else { 0i64 },
                        obs.source,
                        obs.notes,
                        now
                    ],
                )
                .map_err(|e| format!("Erro seed disease_observations: {e}"))?;
            }
        }
        Ok(())
    }

    pub fn find_user_by_email(&self, email: &str) -> Result<Option<UserRecord>, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        conn.query_row(
            "SELECT id, email, name, role, password_salt, password_hash, created_at FROM users WHERE lower(email) = lower(?1)",
            params![email],
            |r| {
                Ok(UserRecord {
                    id: r.get(0)?,
                    email: r.get(1)?,
                    name: r.get(2)?,
                    role: r.get(3)?,
                    password_salt: r.get(4)?,
                    password_hash: r.get(5)?,
                    created_at: r.get(6)?,
                })
            },
        )
        .optional()
        .map_err(|e| format!("Erro buscando user: {e}"))
    }

    pub fn create_user(&self, email: &str, name: &str, role: &str, password: &str) -> Result<UserRecord, String> {
        let now = Utc::now().to_rfc3339();
        let salt = format!("vf_{}", Utc::now().timestamp_nanos_opt().unwrap_or(1));
        let hash = auth::hash_password(password, &salt);
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        conn.execute(
            "INSERT INTO users (email, name, role, password_salt, password_hash, created_at) VALUES (?1,?2,?3,?4,?5,?6)",
            params![email.to_lowercase(), name, role, salt, hash, now],
        )
        .map_err(|e| format!("Erro criando usuário (e-mail ja existe?): {e}"))?;
        let id = conn.last_insert_rowid();
        Ok(UserRecord {
            id,
            email: email.to_lowercase(),
            name: name.to_string(),
            role: role.to_string(),
            password_salt: salt,
            password_hash: hash,
            created_at: now,
        })
    }

    pub fn list_parcels(&self) -> Result<Vec<Parcel>, String> {
        self.list_parcels_by_property(None)
    }

    pub fn list_parcels_by_property(&self, property_id: Option<&str>) -> Result<Vec<Parcel>, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<Parcel> {
            let geom_str: String = r.get(17)?;
            let bbox_str: String = r.get(18)?;
            Ok(Parcel {
                id: r.get(0)?,
                property_id: r.get(1)?,
                code: r.get(2)?,
                name: r.get(3)?,
                crop_type: r.get(4)?,
                cultivar: r.get(5)?,
                area_ha: r.get(6)?,
                altitude_m: r.get(7)?,
                training_system: r.get(8)?,
                chilling_hours_req: r.get(9)?,
                ndvi_current: r.get(10)?,
                ndre_current: r.get(11)?,
                disease_pct: r.get(12)?,
                clusters_3d_est: r.get(13)?,
                estimated_yield_t_ha: r.get(14)?,
                maturity_stage: r.get(15)?,
                maturity_total_stages: 5,
                recommended_action: r.get(16)?,
                geometry: serde_json::from_str(&geom_str).unwrap_or_else(|_| json!({})),
                bbox: serde_json::from_str(&bbox_str).unwrap_or_default(),
            })
        };

        let mut out = Vec::new();
        if let Some(prop_id) = property_id {
            let mut stmt = conn
                .prepare(
                    "SELECT id, property_id, code, name, crop_type, cultivar, area_ha, altitude_m, training_system, chilling_hours_req, ndvi_current, ndre_current, disease_pct, clusters_3d_est, estimated_yield_t_ha, maturity_stage, recommended_action, geometry_json, bbox_json
                     FROM parcels WHERE property_id = ?1 ORDER BY id",
                )
                .map_err(|e| format!("Erro prepare parcels por propriedade: {e}"))?;
            let rows = stmt
                .query_map(params![prop_id], map_row)
                .map_err(|e| format!("Erro query parcels por propriedade: {e}"))?;
            for item in rows {
                out.push(item.map_err(|e| format!("Erro row parcel: {e}"))?);
            }
        } else {
            let mut stmt = conn
                .prepare(
                    "SELECT id, property_id, code, name, crop_type, cultivar, area_ha, altitude_m, training_system, chilling_hours_req, ndvi_current, ndre_current, disease_pct, clusters_3d_est, estimated_yield_t_ha, maturity_stage, recommended_action, geometry_json, bbox_json
                     FROM parcels ORDER BY id",
                )
                .map_err(|e| format!("Erro prepare parcels: {e}"))?;
            let rows = stmt
                .query_map([], map_row)
                .map_err(|e| format!("Erro query parcels: {e}"))?;
            for item in rows {
                out.push(item.map_err(|e| format!("Erro row parcel: {e}"))?);
            }
        }
        Ok(out)
    }

    pub fn get_parcel(&self, parcel_id: &str) -> Result<Option<Parcel>, String> {
        Ok(self.list_parcels()?.into_iter().find(|p| p.id == parcel_id))
    }

    pub fn create_parcel(&self, input: ParcelCreateIn) -> Result<Parcel, String> {
        let existing = self.list_parcels()?;
        let new_id = input
            .id
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("p{}", existing.len() + 1));

        let property_id = input
            .property_id
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(default_property_id);

        // Gera poligono padrao ao lado dos existentes caso o usuario nao desenhe geometria manual
        let offset = (existing.len() as f64) * 0.0022;
        let default_geom = json!({
            "type": "Polygon",
            "coordinates": [[
                [-50.8748 + offset, -28.5118],
                [-50.8726 + offset, -28.5118],
                [-50.8726 + offset, -28.5142],
                [-50.8748 + offset, -28.5142],
                [-50.8748 + offset, -28.5118]
            ]]
        });
        let default_bbox = vec![-50.8748 + offset, -28.5142, -50.8726 + offset, -28.5118];

        let parcel = Parcel {
            id: new_id,
            property_id,
            code: input.code,
            name: input.name,
            crop_type: if input.crop_type == "maca" { "maca".into() } else { "uva".into() },
            cultivar: input.cultivar,
            area_ha: input.area_ha,
            altitude_m: input.altitude_m,
            training_system: input.training_system,
            chilling_hours_req: input.chilling_hours_req,
            ndvi_current: input.ndvi_current,
            ndre_current: input.ndre_current,
            disease_pct: input.disease_pct,
            clusters_3d_est: input.clusters_3d_est,
            estimated_yield_t_ha: input.estimated_yield_t_ha,
            maturity_stage: input.maturity_stage.clamp(1, 5),
            maturity_total_stages: 5,
            recommended_action: input.recommended_action,
            geometry: input.geometry.unwrap_or(default_geom),
            bbox: input.bbox.unwrap_or(default_bbox),
        };

        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        conn.execute(
            "INSERT INTO parcels (id, property_id, code, name, crop_type, cultivar, area_ha, altitude_m, training_system, chilling_hours_req, ndvi_current, ndre_current, disease_pct, clusters_3d_est, estimated_yield_t_ha, maturity_stage, recommended_action, geometry_json, bbox_json)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19)",
            params![
                parcel.id, parcel.property_id, parcel.code, parcel.name, parcel.crop_type, parcel.cultivar, parcel.area_ha,
                parcel.altitude_m, parcel.training_system, parcel.chilling_hours_req, parcel.ndvi_current,
                parcel.ndre_current, parcel.disease_pct, parcel.clusters_3d_est, parcel.estimated_yield_t_ha,
                parcel.maturity_stage, parcel.recommended_action,
                serde_json::to_string(&parcel.geometry).unwrap_or_default(),
                serde_json::to_string(&parcel.bbox).unwrap_or_default(),
            ],
        )
        .map_err(|e| format!("Erro criando parcela: {e}"))?;
        Ok(parcel)
    }

    pub fn delete_parcel(&self, parcel_id: &str) -> Result<bool, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let n = conn
            .execute("DELETE FROM parcels WHERE id = ?1", params![parcel_id])
            .map_err(|e| format!("Erro removendo parcela: {e}"))?;
        Ok(n > 0)
    }

    pub fn insert_iot(&self, input: &IoTReadingIn) -> Result<IoTReadingOut, String> {
        self.insert_iot_at(input, None)
    }

    pub fn insert_iot_at(&self, input: &IoTReadingIn, recorded_at: Option<&str>) -> Result<IoTReadingOut, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let ts = recorded_at
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| Utc::now().to_rfc3339());
        conn.execute(
            "INSERT INTO iot_readings (parcel_id, recorded_at, temperature_c, relative_humidity_pct, soil_moisture_pct, leaf_wetness_hours, precipitation_mm, source)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![
                input.parcel_id, ts, input.temperature_c, input.relative_humidity_pct,
                input.soil_moisture_pct, input.leaf_wetness_hours, input.precipitation_mm, input.source,
            ],
        )
        .map_err(|e| format!("Erro insert IoT: {e}"))?;
        let id = conn.last_insert_rowid();
        Ok(IoTReadingOut {
            id,
            parcel_id: input.parcel_id.clone(),
            recorded_at: ts,
            temperature_c: input.temperature_c,
            relative_humidity_pct: input.relative_humidity_pct,
            soil_moisture_pct: input.soil_moisture_pct,
            leaf_wetness_hours: input.leaf_wetness_hours,
            precipitation_mm: input.precipitation_mm,
            source: input.source.clone(),
        })
    }

    pub fn list_iot(&self, limit: usize) -> Result<Vec<IoTReadingOut>, String> {
        self.list_iot_filtered(None, limit)
    }

    pub fn list_iot_filtered(&self, parcel_id: Option<&str>, limit: usize) -> Result<Vec<IoTReadingOut>, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let mut out = Vec::new();
        if let Some(pid) = parcel_id {
            let mut stmt = conn
                .prepare("SELECT id, parcel_id, recorded_at, temperature_c, relative_humidity_pct, soil_moisture_pct, leaf_wetness_hours, precipitation_mm, source FROM iot_readings WHERE parcel_id = ?1 ORDER BY id DESC LIMIT ?2")
                .map_err(|e| format!("Erro prepare IoT filtrado: {e}"))?;
            let rows = stmt
                .query_map(params![pid, limit as i64], |r| {
                    Ok(IoTReadingOut {
                        id: r.get(0)?, parcel_id: r.get(1)?, recorded_at: r.get(2)?,
                        temperature_c: r.get(3)?, relative_humidity_pct: r.get(4)?, soil_moisture_pct: r.get(5)?,
                        leaf_wetness_hours: r.get(6)?, precipitation_mm: r.get(7)?, source: r.get(8)?,
                    })
                })
                .map_err(|e| format!("Erro query IoT filtrado: {e}"))?;
            for item in rows {
                out.push(item.map_err(|e| format!("Erro row IoT: {e}"))?);
            }
        } else {
            let mut stmt = conn
                .prepare("SELECT id, parcel_id, recorded_at, temperature_c, relative_humidity_pct, soil_moisture_pct, leaf_wetness_hours, precipitation_mm, source FROM iot_readings ORDER BY id DESC LIMIT ?1")
                .map_err(|e| format!("Erro prepare IoT: {e}"))?;
            let rows = stmt
                .query_map(params![limit as i64], |r| {
                    Ok(IoTReadingOut {
                        id: r.get(0)?, parcel_id: r.get(1)?, recorded_at: r.get(2)?,
                        temperature_c: r.get(3)?, relative_humidity_pct: r.get(4)?, soil_moisture_pct: r.get(5)?,
                        leaf_wetness_hours: r.get(6)?, precipitation_mm: r.get(7)?, source: r.get(8)?,
                    })
                })
                .map_err(|e| format!("Erro query IoT: {e}"))?;
            for item in rows {
                out.push(item.map_err(|e| format!("Erro row IoT: {e}"))?);
            }
        }
        Ok(out)
    }

    pub fn insert_alert(&self, parcel_id: &str, category: &str, severity: &str, title: &str, message: &str) -> Result<AlertOut, String> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        conn.execute(
            "INSERT INTO alerts (parcel_id, category, severity, title, message, created_at, resolved) VALUES (?1,?2,?3,?4,?5,?6,0)",
            params![parcel_id, category, severity, title, message, now],
        )
        .map_err(|e| format!("Erro insert alert: {e}"))?;
        let id = conn.last_insert_rowid();
        Ok(AlertOut {
            id,
            parcel_id: parcel_id.to_string(),
            category: category.to_string(),
            severity: severity.to_string(),
            title: title.to_string(),
            message: message.to_string(),
            created_at: now,
            resolved: false,
        })
    }

    pub fn list_alerts(&self, only_active: bool) -> Result<Vec<AlertOut>, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let sql = if only_active {
            "SELECT id, parcel_id, category, severity, title, message, created_at, resolved FROM alerts WHERE resolved = 0 ORDER BY id DESC LIMIT 50"
        } else {
            "SELECT id, parcel_id, category, severity, title, message, created_at, resolved FROM alerts ORDER BY id DESC LIMIT 50"
        };
        let mut stmt = conn.prepare(sql).map_err(|e| format!("Erro prepare alerts: {e}"))?;
        let rows = stmt
            .query_map([], |r| {
                let res_i: i64 = r.get(7)?;
                Ok(AlertOut {
                    id: r.get(0)?, parcel_id: r.get(1)?, category: r.get(2)?, severity: r.get(3)?,
                    title: r.get(4)?, message: r.get(5)?, created_at: r.get(6)?, resolved: res_i != 0,
                })
            })
            .map_err(|e| format!("Erro query alerts: {e}"))?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item.map_err(|e| format!("Erro row alert: {e}"))?);
        }
        Ok(out)
    }

    pub fn resolve_alert(&self, alert_id: i64) -> Result<bool, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let n = conn
            .execute("UPDATE alerts SET resolved = 1 WHERE id = ?1", params![alert_id])
            .map_err(|e| format!("Erro resolvendo alerta: {e}"))?;
        Ok(n > 0)
    }

    pub fn log_vision(&self, parcel_id: &str, engine: &str, clusters: usize, lesion_pct: f64, elapsed_ms: f64) -> Result<i64, String> {
        let hb = crate::services::vision_analytics::classify_horsfall_barratt_grade(lesion_pct);
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO vision_logs (
                parcel_id, analyzed_at, engine, clusters_detected, lesion_pct, elapsed_ms,
                canopy_severity_pct, horsfall_barratt_grade, horsfall_barratt_label, severity_class
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![
                parcel_id,
                now,
                engine,
                clusters as i64,
                lesion_pct,
                elapsed_ms,
                lesion_pct,
                hb.grade as i64,
                hb.range_label,
                hb.severity_class
            ],
        )
        .map_err(|e| format!("Erro insert vision_log: {e}"))?;
        Ok(conn.last_insert_rowid())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn log_vision_enriched(
        &self,
        parcel_id: &str,
        engine: &str,
        clusters: usize,
        lesion_pct: f64,
        elapsed_ms: f64,
        execution_provider: &str,
        analytics: &crate::services::vision_analytics::VisionAgronomicAnalytics,
    ) -> Result<i64, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let now = Utc::now().to_rfc3339();
        let an_json = serde_json::to_string(analytics).unwrap_or_else(|_| "{}".into());
        conn.execute(
            "INSERT INTO vision_logs (
                parcel_id, analyzed_at, engine, clusters_detected, lesion_pct, elapsed_ms,
                cultivar, plants_in_frame, clusters_per_plant, kg_per_plant, estimated_yield_t_ha,
                canopy_severity_pct, horsfall_barratt_grade, horsfall_barratt_label, severity_class,
                canopy_coverage_pct, lesion_spots_detected, execution_provider, analytics_json
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19)",
            params![
                parcel_id,
                now,
                engine,
                clusters as i64,
                lesion_pct,
                elapsed_ms,
                analytics.yield_estimate.cultivar,
                analytics.yield_estimate.plants_in_frame,
                analytics.yield_estimate.clusters_per_plant,
                analytics.yield_estimate.kg_per_plant,
                analytics.yield_estimate.estimated_yield_t_ha,
                analytics.foliar_severity.canopy_severity_pct,
                analytics.foliar_severity.grade as i64,
                analytics.foliar_severity.range_label,
                analytics.foliar_severity.severity_class,
                analytics.foliar_severity.green_canopy_coverage_pct,
                analytics.foliar_severity.lesion_spots_detected as i64,
                execution_provider,
                an_json
            ],
        )
        .map_err(|e| format!("Erro insert vision_log_enriched: {e}"))?;
        Ok(conn.last_insert_rowid())
    }

    pub fn insert_field_log(&self, input: &FieldLogIn, operator_email: &str) -> Result<FieldLogOut, String> {
        let now_dt = Utc::now();
        let performed_at = now_dt.to_rfc3339();
        let phi = input.phi_days.max(0);
        let safe_dt = now_dt + Duration::days(phi);
        let harvest_safe_after = safe_dt.to_rfc3339();
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        conn.execute(
            "INSERT INTO field_logs (parcel_id, operation_type, product_name, dose_per_ha, unit, cost_brl_ha, phi_days, operator_email, notes, performed_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![
                input.parcel_id, input.operation_type, input.product_name, input.dose_per_ha,
                input.unit, input.cost_brl_ha, phi, operator_email, input.notes, performed_at
            ],
        )
        .map_err(|e| format!("Erro insert field_log: {e}"))?;
        let id = conn.last_insert_rowid();
        Ok(FieldLogOut {
            id,
            parcel_id: input.parcel_id.clone(),
            operation_type: input.operation_type.clone(),
            product_name: input.product_name.clone(),
            dose_per_ha: input.dose_per_ha,
            unit: input.unit.clone(),
            cost_brl_ha: input.cost_brl_ha,
            phi_days: phi,
            operator_email: operator_email.to_string(),
            notes: input.notes.clone(),
            performed_at,
            harvest_safe_after,
            phi_active: phi > 0,
        })
    }

    pub fn list_field_logs(&self, parcel_id: Option<&str>, limit: usize) -> Result<Vec<FieldLogOut>, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let now = Utc::now();
        let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<FieldLogOut> {
            let performed_at: String = r.get(10)?;
            let phi_days: i64 = r.get(7)?;
            let perf_dt = DateTime::parse_from_rfc3339(&performed_at)
                .map(|d| d.with_timezone(&Utc))
                .unwrap_or(now);
            let safe_dt = perf_dt + Duration::days(phi_days.max(0));
            Ok(FieldLogOut {
                id: r.get(0)?,
                parcel_id: r.get(1)?,
                operation_type: r.get(2)?,
                product_name: r.get(3)?,
                dose_per_ha: r.get(4)?,
                unit: r.get(5)?,
                cost_brl_ha: r.get(6)?,
                phi_days,
                operator_email: r.get(8)?,
                notes: r.get(9)?,
                performed_at,
                harvest_safe_after: safe_dt.to_rfc3339(),
                phi_active: phi_days > 0 && now < safe_dt,
            })
        };

        let mut out = Vec::new();
        if let Some(pid) = parcel_id {
            let mut stmt = conn
                .prepare("SELECT id, parcel_id, operation_type, product_name, dose_per_ha, unit, cost_brl_ha, phi_days, operator_email, notes, performed_at FROM field_logs WHERE parcel_id = ?1 ORDER BY id DESC LIMIT ?2")
                .map_err(|e| format!("Erro prepare field_logs: {e}"))?;
            let rows = stmt
                .query_map(params![pid, limit as i64], map_row)
                .map_err(|e| format!("Erro query field_logs: {e}"))?;
            for item in rows {
                out.push(item.map_err(|e| format!("Erro row field_log: {e}"))?);
            }
        } else {
            let mut stmt = conn
                .prepare("SELECT id, parcel_id, operation_type, product_name, dose_per_ha, unit, cost_brl_ha, phi_days, operator_email, notes, performed_at FROM field_logs ORDER BY id DESC LIMIT ?1")
                .map_err(|e| format!("Erro prepare field_logs: {e}"))?;
            let rows = stmt
                .query_map(params![limit as i64], map_row)
                .map_err(|e| format!("Erro query field_logs: {e}"))?;
            for item in rows {
                out.push(item.map_err(|e| format!("Erro row field_log: {e}"))?);
            }
        }
        Ok(out)
    }

    pub fn vacuum_into(&self, target_path: &Path) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let escaped = target_path.to_string_lossy().replace('\'', "''");
        let sql = format!("VACUUM INTO '{escaped}'");
        conn.execute(&sql, [])
            .map_err(|e| format!("Erro no backup atomico SQLite VACUUM INTO: {e}"))?;
        Ok(())
    }

    pub fn get_season_chill_cache(
        &self,
        cache_key: &str,
    ) -> Result<Option<SeasonChillCacheRow>, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        conn.query_row(
            "SELECT cache_key, season_year, lat, lon, start_date, end_date, data_origin, source_label, is_synthetic, hours_count, series_json, cached_at
             FROM season_chill_cache WHERE cache_key = ?1",
            params![cache_key],
            |r| {
                let synth_i: i64 = r.get(8)?;
                Ok(SeasonChillCacheRow {
                    cache_key: r.get(0)?,
                    season_year: r.get(1)?,
                    lat: r.get(2)?,
                    lon: r.get(3)?,
                    start_date: r.get(4)?,
                    end_date: r.get(5)?,
                    data_origin: r.get(6)?,
                    source_label: r.get(7)?,
                    is_synthetic: synth_i != 0,
                    hours_count: r.get(9)?,
                    series_json: r.get(10)?,
                    cached_at: r.get(11)?,
                })
            },
        )
        .optional()
        .map_err(|e| format!("Erro lendo cache sazonal de frio: {e}"))
    }

    pub fn upsert_season_chill_cache(&self, row: &SeasonChillCacheRow) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        conn.execute(
            "INSERT INTO season_chill_cache (cache_key, season_year, lat, lon, start_date, end_date, data_origin, source_label, is_synthetic, hours_count, series_json, cached_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)
             ON CONFLICT(cache_key) DO UPDATE SET
               data_origin = excluded.data_origin,
               source_label = excluded.source_label,
               is_synthetic = excluded.is_synthetic,
               hours_count = excluded.hours_count,
               series_json = excluded.series_json,
               cached_at = excluded.cached_at",
            params![
                row.cache_key,
                row.season_year,
                row.lat,
                row.lon,
                row.start_date,
                row.end_date,
                row.data_origin,
                row.source_label,
                if row.is_synthetic { 1 } else { 0 },
                row.hours_count,
                row.series_json,
                row.cached_at,
            ],
        )
        .map_err(|e| format!("Erro gravando cache sazonal de frio: {e}"))?;
        Ok(())
    }

    // --- Sprint 4 (v5.3.0): Multi-Propriedade (CRUD) ---

    fn map_property_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<PropertyOut> {
        let p_count: i64 = r.get(14)?;
        let p_area: f64 = r.get(15)?;
        let k_count: i64 = r.get(16)?;
        Ok(PropertyOut {
            id: r.get(0)?,
            code: r.get(1)?,
            name: r.get(2)?,
            region: r.get(3)?,
            municipality: r.get(4)?,
            state_code: r.get(5)?,
            altitude_avg_m: r.get(6)?,
            center_lat: r.get(7)?,
            center_lon: r.get(8)?,
            total_area_ha: r.get(9)?,
            owner_name: r.get(10)?,
            car_code: r.get(11)?,
            created_at: r.get(12)?,
            updated_at: r.get(13)?,
            parcels_count: p_count.max(0) as usize,
            parcels_area_ha: (p_area * 100.0).round() / 100.0,
            active_iot_keys_count: k_count.max(0) as usize,
        })
    }

    pub fn list_properties(&self) -> Result<Vec<PropertyOut>, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT
                    pr.id, pr.code, pr.name, pr.region, pr.municipality, pr.state_code,
                    pr.altitude_avg_m, pr.center_lat, pr.center_lon, pr.total_area_ha,
                    pr.owner_name, pr.car_code, pr.created_at, pr.updated_at,
                    (SELECT COUNT(*) FROM parcels pa WHERE pa.property_id = pr.id) AS parcels_count,
                    (SELECT COALESCE(SUM(pa.area_ha), 0.0) FROM parcels pa WHERE pa.property_id = pr.id) AS parcels_area_ha,
                    (SELECT COUNT(*) FROM api_keys ak WHERE ak.property_id = pr.id AND ak.revoked = 0) AS active_iot_keys_count
                 FROM properties pr
                 ORDER BY pr.created_at ASC, pr.id ASC",
            )
            .map_err(|e| format!("Erro prepare properties: {e}"))?;
        let rows = stmt
            .query_map([], Self::map_property_row)
            .map_err(|e| format!("Erro query properties: {e}"))?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item.map_err(|e| format!("Erro row property: {e}"))?);
        }
        Ok(out)
    }

    pub fn get_property(&self, id: &str) -> Result<Option<PropertyOut>, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        conn.query_row(
            "SELECT
                pr.id, pr.code, pr.name, pr.region, pr.municipality, pr.state_code,
                pr.altitude_avg_m, pr.center_lat, pr.center_lon, pr.total_area_ha,
                pr.owner_name, pr.car_code, pr.created_at, pr.updated_at,
                (SELECT COUNT(*) FROM parcels pa WHERE pa.property_id = pr.id) AS parcels_count,
                (SELECT COALESCE(SUM(pa.area_ha), 0.0) FROM parcels pa WHERE pa.property_id = pr.id) AS parcels_area_ha,
                (SELECT COUNT(*) FROM api_keys ak WHERE ak.property_id = pr.id AND ak.revoked = 0) AS active_iot_keys_count
             FROM properties pr
             WHERE pr.id = ?1",
            params![id],
            Self::map_property_row,
        )
        .optional()
        .map_err(|e| format!("Erro buscando propriedade: {e}"))
    }

    pub fn create_property(&self, norm: &NormalizedPropertyCreate) -> Result<PropertyOut, String> {
        let now = Utc::now().to_rfc3339();
        {
            let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
            conn.execute(
                "INSERT INTO properties (id, code, name, region, municipality, state_code, altitude_avg_m, center_lat, center_lon, total_area_ha, owner_name, car_code, created_at, updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
                params![
                    norm.id, norm.code, norm.name, norm.region, norm.municipality, norm.state_code,
                    norm.altitude_avg_m, norm.center_lat, norm.center_lon, norm.total_area_ha,
                    norm.owner_name, norm.car_code, now, now
                ],
            )
            .map_err(|e| format!("Erro criando propriedade (ID ou codigo ja existe?): {e}"))?;
        }
        self.get_property(&norm.id)?
            .ok_or_else(|| "Propriedade criada não encontrada.".to_string())
    }

    pub fn update_property(&self, id: &str, upd: &NormalizedPropertyUpdate) -> Result<Option<PropertyOut>, String> {
        let current = match self.get_property(id)? {
            Some(p) => p,
            None => return Ok(None),
        };
        let now = Utc::now().to_rfc3339();
        {
            let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
            conn.execute(
                "UPDATE properties SET
                    code = ?1, name = ?2, region = ?3, municipality = ?4, state_code = ?5,
                    altitude_avg_m = ?6, center_lat = ?7, center_lon = ?8, total_area_ha = ?9,
                    owner_name = ?10, car_code = ?11, updated_at = ?12
                 WHERE id = ?13",
                params![
                    upd.code.as_deref().unwrap_or(&current.code),
                    upd.name.as_deref().unwrap_or(&current.name),
                    upd.region.as_deref().unwrap_or(&current.region),
                    upd.municipality.as_deref().unwrap_or(&current.municipality),
                    upd.state_code.as_deref().unwrap_or(&current.state_code),
                    upd.altitude_avg_m.unwrap_or(current.altitude_avg_m),
                    upd.center_lat.unwrap_or(current.center_lat),
                    upd.center_lon.unwrap_or(current.center_lon),
                    upd.total_area_ha.unwrap_or(current.total_area_ha),
                    upd.owner_name.as_deref().unwrap_or(&current.owner_name),
                    upd.car_code.as_deref().unwrap_or(&current.car_code),
                    now,
                    id
                ],
            )
            .map_err(|e| format!("Erro atualizando propriedade (codigo duplicado?): {e}"))?;
        }
        self.get_property(id)
    }

    pub fn delete_property(&self, id: &str) -> Result<DeletePropertyOutcome, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let exists: i64 = conn
            .query_row("SELECT COUNT(*) FROM properties WHERE id = ?1", params![id], |r| r.get(0))
            .map_err(|e| format!("Erro verificando propriedade: {e}"))?;
        if exists == 0 {
            return Ok(DeletePropertyOutcome::NotFound);
        }
        let linked: i64 = conn
            .query_row("SELECT COUNT(*) FROM parcels WHERE property_id = ?1", params![id], |r| r.get(0))
            .map_err(|e| format!("Erro verificando parcelas vinculadas: {e}"))?;
        if linked > 0 {
            return Ok(DeletePropertyOutcome::HasLinkedParcels(linked as usize));
        }
        conn.execute("DELETE FROM api_keys WHERE property_id = ?1", params![id])
            .map_err(|e| format!("Erro limpando chaves IoT da propriedade: {e}"))?;
        conn.execute("DELETE FROM properties WHERE id = ?1", params![id])
            .map_err(|e| format!("Erro removendo propriedade: {e}"))?;
        Ok(DeletePropertyOutcome::Deleted)
    }

    // --- Sprint 4 (v5.3.0): Gestao de Chaves IoT por Estacao (SHA-256) ---

    fn map_api_key_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<IoTApiKeyOut> {
        let rev_i: i64 = r.get(12)?;
        Ok(IoTApiKeyOut {
            id: r.get(0)?,
            name: r.get(1)?,
            station_id: r.get(2)?,
            property_id: r.get(3)?,
            parcel_id: r.get(4)?,
            key_prefix: r.get(5)?,
            scopes: r.get(6)?,
            created_by: r.get(7)?,
            created_at: r.get(8)?,
            last_used_at: r.get(9)?,
            usage_count: r.get(10)?,
            expires_at: r.get(11)?,
            revoked: rev_i != 0,
            revoked_at: r.get(13)?,
            revoked_by: r.get(14)?,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_api_key(
        &self,
        name: &str,
        station_id: &str,
        property_id: &str,
        parcel_id: Option<&str>,
        key_prefix: &str,
        key_hash: &str,
        scopes: &str,
        created_by: &str,
        expires_at: Option<&str>,
    ) -> Result<IoTApiKeyOut, String> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        conn.execute(
            "INSERT INTO api_keys (name, station_id, property_id, parcel_id, key_prefix, key_hash, scopes, created_by, created_at, expires_at, revoked)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,0)",
            params![
                name.trim(),
                station_id.trim(),
                property_id.trim(),
                parcel_id.map(str::trim).filter(|s| !s.is_empty()),
                key_prefix,
                key_hash,
                scopes.trim(),
                created_by,
                now,
                expires_at
            ],
        )
        .map_err(|e| format!("Erro criando chave IoT: {e}"))?;
        let id = conn.last_insert_rowid();
        conn.query_row(
            "SELECT id, name, station_id, property_id, parcel_id, key_prefix, scopes, created_by, created_at, last_used_at, usage_count, expires_at, revoked, revoked_at, revoked_by
             FROM api_keys WHERE id = ?1",
            params![id],
            Self::map_api_key_row,
        )
        .map_err(|e| format!("Erro lendo chave IoT criada: {e}"))
    }

    pub fn list_api_keys(
        &self,
        property_id: Option<&str>,
        include_revoked: bool,
    ) -> Result<Vec<IoTApiKeyOut>, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let mut out = Vec::new();
        match (property_id, include_revoked) {
            (Some(pid), true) => {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, name, station_id, property_id, parcel_id, key_prefix, scopes, created_by, created_at, last_used_at, usage_count, expires_at, revoked, revoked_at, revoked_by
                         FROM api_keys WHERE property_id = ?1 ORDER BY id DESC",
                    )
                    .map_err(|e| format!("Erro prepare api_keys: {e}"))?;
                let rows = stmt
                    .query_map(params![pid], Self::map_api_key_row)
                    .map_err(|e| format!("Erro query api_keys: {e}"))?;
                for item in rows {
                    out.push(item.map_err(|e| format!("Erro row api_key: {e}"))?);
                }
            }
            (Some(pid), false) => {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, name, station_id, property_id, parcel_id, key_prefix, scopes, created_by, created_at, last_used_at, usage_count, expires_at, revoked, revoked_at, revoked_by
                         FROM api_keys WHERE property_id = ?1 AND revoked = 0 ORDER BY id DESC",
                    )
                    .map_err(|e| format!("Erro prepare api_keys: {e}"))?;
                let rows = stmt
                    .query_map(params![pid], Self::map_api_key_row)
                    .map_err(|e| format!("Erro query api_keys: {e}"))?;
                for item in rows {
                    out.push(item.map_err(|e| format!("Erro row api_key: {e}"))?);
                }
            }
            (None, true) => {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, name, station_id, property_id, parcel_id, key_prefix, scopes, created_by, created_at, last_used_at, usage_count, expires_at, revoked, revoked_at, revoked_by
                         FROM api_keys ORDER BY id DESC",
                    )
                    .map_err(|e| format!("Erro prepare api_keys: {e}"))?;
                let rows = stmt
                    .query_map([], Self::map_api_key_row)
                    .map_err(|e| format!("Erro query api_keys: {e}"))?;
                for item in rows {
                    out.push(item.map_err(|e| format!("Erro row api_key: {e}"))?);
                }
            }
            (None, false) => {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, name, station_id, property_id, parcel_id, key_prefix, scopes, created_by, created_at, last_used_at, usage_count, expires_at, revoked, revoked_at, revoked_by
                         FROM api_keys WHERE revoked = 0 ORDER BY id DESC",
                    )
                    .map_err(|e| format!("Erro prepare api_keys: {e}"))?;
                let rows = stmt
                    .query_map([], Self::map_api_key_row)
                    .map_err(|e| format!("Erro query api_keys: {e}"))?;
                for item in rows {
                    out.push(item.map_err(|e| format!("Erro row api_key: {e}"))?);
                }
            }
        }
        Ok(out)
    }

    pub fn find_api_key_by_hash(&self, key_hash: &str) -> Result<Option<IoTApiKeyOut>, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        conn.query_row(
            "SELECT id, name, station_id, property_id, parcel_id, key_prefix, scopes, created_by, created_at, last_used_at, usage_count, expires_at, revoked, revoked_at, revoked_by
             FROM api_keys WHERE key_hash = ?1",
            params![key_hash],
            Self::map_api_key_row,
        )
        .optional()
        .map_err(|e| format!("Erro buscando chave IoT por hash: {e}"))
    }

    pub fn touch_api_key_usage(&self, key_id: i64) -> Result<(), String> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        conn.execute(
            "UPDATE api_keys SET last_used_at = ?1, usage_count = usage_count + 1 WHERE id = ?2",
            params![now, key_id],
        )
        .map_err(|e| format!("Erro atualizando uso da chave IoT: {e}"))?;
        Ok(())
    }

    pub fn revoke_api_key(&self, key_id: i64, revoked_by: &str) -> Result<Option<IoTApiKeyOut>, String> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let existing = conn
            .query_row(
                "SELECT id, name, station_id, property_id, parcel_id, key_prefix, scopes, created_by, created_at, last_used_at, usage_count, expires_at, revoked, revoked_at, revoked_by
                 FROM api_keys WHERE id = ?1",
                params![key_id],
                Self::map_api_key_row,
            )
            .optional()
            .map_err(|e| format!("Erro buscando chave IoT para revogacao: {e}"))?;
        let Some(rec) = existing else {
            return Ok(None);
        };
        if !rec.revoked {
            conn.execute(
                "UPDATE api_keys SET revoked = 1, revoked_at = ?1, revoked_by = ?2 WHERE id = ?3",
                params![now, revoked_by, key_id],
            )
            .map_err(|e| format!("Erro revogando chave IoT: {e}"))?;
        }
        conn.query_row(
            "SELECT id, name, station_id, property_id, parcel_id, key_prefix, scopes, created_by, created_at, last_used_at, usage_count, expires_at, revoked, revoked_at, revoked_by
             FROM api_keys WHERE id = ?1",
            params![key_id],
            Self::map_api_key_row,
        )
        .optional()
        .map_err(|e| format!("Erro lendo chave IoT revogada: {e}"))
    }

    pub fn count_active_api_keys(&self) -> Result<usize, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM api_keys WHERE revoked = 0", [], |r| r.get(0))
            .map_err(|e| format!("Erro contando chaves IoT ativas: {e}"))?;
        Ok(n.max(0) as usize)
    }

    // --- Sprint 4 (v5.3.0): Trilha de Auditoria Imutavel (Hash Chain SHA-256) ---

    fn map_audit_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<AuditLogOut> {
        let meta_str: String = r.get(12)?;
        Ok(AuditLogOut {
            id: r.get(0)?,
            occurred_at: r.get(1)?,
            actor_email: r.get(2)?,
            actor_role: r.get(3)?,
            method: r.get(4)?,
            path: r.get(5)?,
            action: r.get(6)?,
            resource_type: r.get(7)?,
            resource_id: r.get(8)?,
            status_code: r.get(9)?,
            client_ip: r.get(10)?,
            summary: r.get(11)?,
            metadata: serde_json::from_str(&meta_str).unwrap_or_else(|_| json!({})),
            entry_hash: r.get(13)?,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn insert_audit_log(
        &self,
        actor_email: &str,
        actor_role: &str,
        method: &str,
        path: &str,
        action: &str,
        resource_type: &str,
        resource_id: &str,
        status_code: i32,
        client_ip: &str,
        summary: &str,
        metadata: serde_json::Value,
    ) -> Result<AuditLogOut, String> {
        let occurred_at = Utc::now().to_rfc3339();
        let meta_str = serde_json::to_string(&metadata).unwrap_or_else(|_| "{}".to_string());
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;

        let prev_hash: String = conn
            .query_row(
                "SELECT entry_hash FROM audit_logs ORDER BY id DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| format!("Erro lendo ultimo hash de auditoria: {e}"))?
            .unwrap_or_else(|| GENESIS_AUDIT_HASH.to_string());

        let entry_hash = compute_audit_entry_hash(
            &prev_hash,
            &occurred_at,
            actor_email,
            actor_role,
            method,
            path,
            action,
            resource_type,
            resource_id,
            status_code,
            summary,
        );

        conn.execute(
            "INSERT INTO audit_logs (occurred_at, actor_email, actor_role, method, path, action, resource_type, resource_id, status_code, client_ip, summary, metadata_json, entry_hash)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
            params![
                occurred_at,
                actor_email,
                actor_role,
                method,
                path,
                action,
                resource_type,
                resource_id,
                status_code,
                client_ip,
                summary,
                meta_str,
                entry_hash
            ],
        )
        .map_err(|e| format!("Erro gravando audit_log: {e}"))?;
        let id = conn.last_insert_rowid();

        Ok(AuditLogOut {
            id,
            occurred_at,
            actor_email: actor_email.to_string(),
            actor_role: actor_role.to_string(),
            method: method.to_string(),
            path: path.to_string(),
            action: action.to_string(),
            resource_type: resource_type.to_string(),
            resource_id: resource_id.to_string(),
            status_code,
            client_ip: client_ip.to_string(),
            summary: summary.to_string(),
            metadata,
            entry_hash,
        })
    }

    pub fn list_audit_logs(
        &self,
        actor: Option<&str>,
        action: Option<&str>,
        resource_type: Option<&str>,
        limit: usize,
    ) -> Result<Vec<AuditLogOut>, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, occurred_at, actor_email, actor_role, method, path, action, resource_type, resource_id, status_code, client_ip, summary, metadata_json, entry_hash
                 FROM audit_logs
                 WHERE (?1 IS NULL OR lower(actor_email) LIKE '%' || lower(?1) || '%')
                   AND (?2 IS NULL OR action = ?2)
                   AND (?3 IS NULL OR resource_type = ?3)
                 ORDER BY id DESC
                 LIMIT ?4",
            )
            .map_err(|e| format!("Erro prepare audit_logs: {e}"))?;
        let rows = stmt
            .query_map(
                params![actor, action, resource_type, limit.clamp(1, 500) as i64],
                Self::map_audit_row,
            )
            .map_err(|e| format!("Erro query audit_logs: {e}"))?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item.map_err(|e| format!("Erro row audit_log: {e}"))?);
        }
        Ok(out)
    }

    pub fn verify_all_audit_chain(&self) -> Result<(bool, Option<i64>, usize), String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, occurred_at, actor_email, actor_role, method, path, action, resource_type, resource_id, status_code, client_ip, summary, metadata_json, entry_hash
                 FROM audit_logs
                 ORDER BY id ASC",
            )
            .map_err(|e| format!("Erro prepare audit chain: {e}"))?;
        let rows = stmt
            .query_map([], Self::map_audit_row)
            .map_err(|e| format!("Erro query audit chain: {e}"))?;
        let mut all = Vec::new();
        for item in rows {
            all.push(item.map_err(|e| format!("Erro row audit chain: {e}"))?);
        }
        let total = all.len();
        let (valid, broken_id) = verify_audit_chain(&all);
        Ok((valid, broken_id, total))
    }

    pub fn count_audit_logs(&self) -> Result<usize, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM audit_logs", [], |r| r.get(0))
            .map_err(|e| format!("Erro contando audit_logs: {e}"))?;
        Ok(n.max(0) as usize)
    }

    // --- Sprint 5 (v5.4.0): Introspeccao SQLite e Exportacao Completa Sanitizada ---

    pub fn list_users_sanitized(&self) -> Result<Vec<SanitizedUserOut>, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let mut stmt = conn
            .prepare("SELECT id, email, name, role, created_at FROM users ORDER BY id ASC")
            .map_err(|e| format!("Erro prepare users: {e}"))?;
        let rows = stmt
            .query_map([], |r| {
                Ok(SanitizedUserOut {
                    id: r.get(0)?,
                    email: r.get(1)?,
                    name: r.get(2)?,
                    role: r.get(3)?,
                    created_at: r.get(4)?,
                })
            })
            .map_err(|e| format!("Erro query users: {e}"))?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item.map_err(|e| format!("Erro row user: {e}"))?);
        }
        Ok(out)
    }

    pub fn list_vision_logs(&self, limit: usize) -> Result<Vec<VisionLogOut>, String> {
        self.list_vision_logs_filtered(None, limit)
    }

    pub fn list_vision_logs_filtered(
        &self,
        parcel_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<VisionLogOut>, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<VisionLogOut> {
            let hb_raw: i64 = r.get(13)?;
            Ok(VisionLogOut {
                id: r.get(0)?,
                parcel_id: r.get(1)?,
                analyzed_at: r.get(2)?,
                engine: r.get(3)?,
                clusters_detected: r.get(4)?,
                lesion_pct: r.get(5)?,
                elapsed_ms: r.get(6)?,
                cultivar: r.get(7)?,
                plants_in_frame: r.get(8)?,
                clusters_per_plant: r.get(9)?,
                kg_per_plant: r.get(10)?,
                estimated_yield_t_ha: r.get(11)?,
                canopy_severity_pct: r.get(12)?,
                horsfall_barratt_grade: hb_raw.clamp(1, 12) as u8,
                horsfall_barratt_label: r.get(14)?,
                severity_class: r.get(15)?,
                canopy_coverage_pct: r.get(16)?,
                lesion_spots_detected: r.get(17)?,
                execution_provider: r.get(18)?,
            })
        };

        let lim = limit.clamp(1, 5000) as i64;
        let mut out = Vec::new();
        if let Some(pid) = parcel_id {
            let mut stmt = conn
                .prepare(
                    "SELECT id, parcel_id, analyzed_at, engine, clusters_detected, lesion_pct, elapsed_ms,
                            cultivar, plants_in_frame, clusters_per_plant, kg_per_plant, estimated_yield_t_ha,
                            canopy_severity_pct, horsfall_barratt_grade, horsfall_barratt_label, severity_class,
                            canopy_coverage_pct, lesion_spots_detected, execution_provider
                     FROM vision_logs WHERE parcel_id = ?1 ORDER BY analyzed_at DESC, id DESC LIMIT ?2",
                )
                .map_err(|e| format!("Erro prepare vision_logs filtrado: {e}"))?;
            let rows = stmt
                .query_map(params![pid, lim], map_row)
                .map_err(|e| format!("Erro query vision_logs filtrado: {e}"))?;
            for item in rows {
                out.push(item.map_err(|e| format!("Erro row vision_log: {e}"))?);
            }
        } else {
            let mut stmt = conn
                .prepare(
                    "SELECT id, parcel_id, analyzed_at, engine, clusters_detected, lesion_pct, elapsed_ms,
                            cultivar, plants_in_frame, clusters_per_plant, kg_per_plant, estimated_yield_t_ha,
                            canopy_severity_pct, horsfall_barratt_grade, horsfall_barratt_label, severity_class,
                            canopy_coverage_pct, lesion_spots_detected, execution_provider
                     FROM vision_logs ORDER BY analyzed_at DESC, id DESC LIMIT ?1",
                )
                .map_err(|e| format!("Erro prepare vision_logs: {e}"))?;
            let rows = stmt
                .query_map(params![lim], map_row)
                .map_err(|e| format!("Erro query vision_logs: {e}"))?;
            for item in rows {
                out.push(item.map_err(|e| format!("Erro row vision_log: {e}"))?);
            }
        }
        Ok(out)
    }

    pub fn count_vision_logs(&self) -> Result<usize, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let c: i64 = conn
            .query_row("SELECT COUNT(*) FROM vision_logs", [], |r| r.get(0))
            .map_err(|e| format!("Erro contando vision_logs: {e}"))?;
        Ok(c.max(0) as usize)
    }

    pub fn list_season_chill_cache(&self) -> Result<Vec<SeasonChillCacheRow>, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT cache_key, season_year, lat, lon, start_date, end_date, data_origin, source_label, is_synthetic, hours_count, series_json, cached_at
                 FROM season_chill_cache ORDER BY season_year DESC, cached_at DESC",
            )
            .map_err(|e| format!("Erro prepare season_chill_cache: {e}"))?;
        let rows = stmt
            .query_map([], |r| {
                let synth_i: i64 = r.get(8)?;
                Ok(SeasonChillCacheRow {
                    cache_key: r.get(0)?,
                    season_year: r.get(1)?,
                    lat: r.get(2)?,
                    lon: r.get(3)?,
                    start_date: r.get(4)?,
                    end_date: r.get(5)?,
                    data_origin: r.get(6)?,
                    source_label: r.get(7)?,
                    is_synthetic: synth_i != 0,
                    hours_count: r.get(9)?,
                    series_json: r.get(10)?,
                    cached_at: r.get(11)?,
                })
            })
            .map_err(|e| format!("Erro query season_chill_cache: {e}"))?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item.map_err(|e| format!("Erro row season_chill_cache: {e}"))?);
        }
        Ok(out)
    }

    pub fn list_all_alerts_ordered(&self) -> Result<Vec<AlertOut>, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let mut stmt = conn
            .prepare("SELECT id, parcel_id, category, severity, title, message, created_at, resolved FROM alerts ORDER BY id ASC")
            .map_err(|e| format!("Erro prepare all alerts: {e}"))?;
        let rows = stmt
            .query_map([], |r| {
                let res_i: i64 = r.get(7)?;
                Ok(AlertOut {
                    id: r.get(0)?,
                    parcel_id: r.get(1)?,
                    category: r.get(2)?,
                    severity: r.get(3)?,
                    title: r.get(4)?,
                    message: r.get(5)?,
                    created_at: r.get(6)?,
                    resolved: res_i != 0,
                })
            })
            .map_err(|e| format!("Erro query all alerts: {e}"))?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item.map_err(|e| format!("Erro row alert: {e}"))?);
        }
        Ok(out)
    }

    pub fn list_all_iot_ordered(&self) -> Result<Vec<IoTReadingOut>, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, parcel_id, recorded_at, temperature_c, relative_humidity_pct, soil_moisture_pct, leaf_wetness_hours, precipitation_mm, source
                 FROM iot_readings ORDER BY id ASC",
            )
            .map_err(|e| format!("Erro prepare all iot: {e}"))?;
        let rows = stmt
            .query_map([], |r| {
                Ok(IoTReadingOut {
                    id: r.get(0)?,
                    parcel_id: r.get(1)?,
                    recorded_at: r.get(2)?,
                    temperature_c: r.get(3)?,
                    relative_humidity_pct: r.get(4)?,
                    soil_moisture_pct: r.get(5)?,
                    leaf_wetness_hours: r.get(6)?,
                    precipitation_mm: r.get(7)?,
                    source: r.get(8)?,
                })
            })
            .map_err(|e| format!("Erro query all iot: {e}"))?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item.map_err(|e| format!("Erro row iot: {e}"))?);
        }
        Ok(out)
    }

    pub fn list_all_field_logs_ordered(&self) -> Result<Vec<FieldLogOut>, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let now = Utc::now();
        let mut stmt = conn
            .prepare(
                "SELECT id, parcel_id, operation_type, product_name, dose_per_ha, unit, cost_brl_ha, phi_days, operator_email, notes, performed_at
                 FROM field_logs ORDER BY id ASC",
            )
            .map_err(|e| format!("Erro prepare all field_logs: {e}"))?;
        let rows = stmt
            .query_map([], |r| {
                let performed_at: String = r.get(10)?;
                let phi_days: i64 = r.get(7)?;
                let perf_dt = DateTime::parse_from_rfc3339(&performed_at)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or(now);
                let safe_dt = perf_dt + Duration::days(phi_days.max(0));
                Ok(FieldLogOut {
                    id: r.get(0)?,
                    parcel_id: r.get(1)?,
                    operation_type: r.get(2)?,
                    product_name: r.get(3)?,
                    dose_per_ha: r.get(4)?,
                    unit: r.get(5)?,
                    cost_brl_ha: r.get(6)?,
                    phi_days,
                    operator_email: r.get(8)?,
                    notes: r.get(9)?,
                    performed_at,
                    harvest_safe_after: safe_dt.to_rfc3339(),
                    phi_active: phi_days > 0 && now < safe_dt,
                })
            })
            .map_err(|e| format!("Erro query all field_logs: {e}"))?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item.map_err(|e| format!("Erro row field_log: {e}"))?);
        }
        Ok(out)
    }

    pub fn list_all_audit_logs_ordered(&self) -> Result<Vec<AuditLogOut>, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, occurred_at, actor_email, actor_role, method, path, action, resource_type, resource_id, status_code, client_ip, summary, metadata_json, entry_hash
                 FROM audit_logs ORDER BY id ASC",
            )
            .map_err(|e| format!("Erro prepare all audit_logs: {e}"))?;
        let rows = stmt
            .query_map([], Self::map_audit_row)
            .map_err(|e| format!("Erro query all audit_logs: {e}"))?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item.map_err(|e| format!("Erro row audit_log: {e}"))?);
        }
        Ok(out)
    }

    pub fn insert_spray_plan(
        &self,
        plan: &SprayPlanResult,
        created_by: &str,
        notes: &str,
    ) -> Result<SavedSprayPlanOut, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let now = Utc::now().to_rfc3339();
        let parcel_id = plan
            .parcel_id
            .clone()
            .unwrap_or_else(|| "custom".to_string());
        let win_start = plan.recommended_window.as_ref().map(|w| w.start_time.clone());
        let win_end = plan.recommended_window.as_ref().map(|w| w.end_time.clone());
        let plan_json_val = serde_json::to_value(plan).map_err(|e| format!("Erro serializando spray_plan: {e}"))?;
        let plan_json_str = serde_json::to_string(&plan_json_val)
            .map_err(|e| format!("Erro string spray_plan: {e}"))?;

        conn.execute(
            "INSERT INTO spray_plans (parcel_id, created_by, created_at, volume_mode, area_ha, gross_mix_volume_l, tank_capacity_l, total_tanks_count, total_operation_hours, total_cost_brl, max_phi_days, operational_verdict, recommended_window_start, recommended_window_end, notes, plan_json)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)",
            params![
                parcel_id,
                created_by,
                now,
                plan.volume_mode,
                plan.total_area_ha,
                plan.gross_mix_volume_l,
                plan.tank_capacity_l,
                plan.total_tanks_count as i64,
                plan.total_operation_hours,
                plan.total_products_cost_brl,
                plan.max_phi_days,
                plan.operational_verdict,
                win_start,
                win_end,
                notes.trim(),
                plan_json_str,
            ],
        )
        .map_err(|e| format!("Erro gravando spray_plan: {e}"))?;
        let id = conn.last_insert_rowid();
        Ok(SavedSprayPlanOut {
            id,
            parcel_id,
            created_by: created_by.to_string(),
            created_at: now,
            volume_mode: plan.volume_mode.clone(),
            area_ha: plan.total_area_ha,
            gross_mix_volume_l: plan.gross_mix_volume_l,
            tank_capacity_l: plan.tank_capacity_l,
            total_tanks_count: plan.total_tanks_count as i64,
            total_operation_hours: plan.total_operation_hours,
            total_cost_brl: plan.total_products_cost_brl,
            max_phi_days: plan.max_phi_days,
            operational_verdict: plan.operational_verdict.clone(),
            recommended_window_start: win_start,
            recommended_window_end: win_end,
            notes: notes.trim().to_string(),
            plan_json: plan_json_val,
        })
    }

    fn map_spray_plan_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<SavedSprayPlanOut> {
        let raw_json: String = r.get(15)?;
        let plan_json = serde_json::from_str(&raw_json).unwrap_or_else(|_| json!({}));
        Ok(SavedSprayPlanOut {
            id: r.get(0)?,
            parcel_id: r.get(1)?,
            created_by: r.get(2)?,
            created_at: r.get(3)?,
            volume_mode: r.get(4)?,
            area_ha: r.get(5)?,
            gross_mix_volume_l: r.get(6)?,
            tank_capacity_l: r.get(7)?,
            total_tanks_count: r.get(8)?,
            total_operation_hours: r.get(9)?,
            total_cost_brl: r.get(10)?,
            max_phi_days: r.get(11)?,
            operational_verdict: r.get(12)?,
            recommended_window_start: r.get(13)?,
            recommended_window_end: r.get(14)?,
            notes: r.get(16)?,
            plan_json,
        })
    }

    pub fn list_spray_plans(
        &self,
        parcel_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<SavedSprayPlanOut>, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let mut out = Vec::new();
        if let Some(pid) = parcel_id.filter(|s| !s.trim().is_empty()) {
            let mut stmt = conn
                .prepare(
                    "SELECT id, parcel_id, created_by, created_at, volume_mode, area_ha, gross_mix_volume_l, tank_capacity_l, total_tanks_count, total_operation_hours, total_cost_brl, max_phi_days, operational_verdict, recommended_window_start, recommended_window_end, plan_json, notes
                     FROM spray_plans WHERE parcel_id = ?1 ORDER BY id DESC LIMIT ?2",
                )
                .map_err(|e| format!("Erro prepare spray_plans filtrado: {e}"))?;
            let rows = stmt
                .query_map(params![pid.trim(), limit as i64], Self::map_spray_plan_row)
                .map_err(|e| format!("Erro query spray_plans filtrado: {e}"))?;
            for item in rows {
                out.push(item.map_err(|e| format!("Erro row spray_plan: {e}"))?);
            }
        } else {
            let mut stmt = conn
                .prepare(
                    "SELECT id, parcel_id, created_by, created_at, volume_mode, area_ha, gross_mix_volume_l, tank_capacity_l, total_tanks_count, total_operation_hours, total_cost_brl, max_phi_days, operational_verdict, recommended_window_start, recommended_window_end, plan_json, notes
                     FROM spray_plans ORDER BY id DESC LIMIT ?1",
                )
                .map_err(|e| format!("Erro prepare spray_plans: {e}"))?;
            let rows = stmt
                .query_map(params![limit as i64], Self::map_spray_plan_row)
                .map_err(|e| format!("Erro query spray_plans: {e}"))?;
            for item in rows {
                out.push(item.map_err(|e| format!("Erro row spray_plan: {e}"))?);
            }
        }
        Ok(out)
    }

    pub fn list_all_spray_plans_ordered(&self) -> Result<Vec<SavedSprayPlanOut>, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, parcel_id, created_by, created_at, volume_mode, area_ha, gross_mix_volume_l, tank_capacity_l, total_tanks_count, total_operation_hours, total_cost_brl, max_phi_days, operational_verdict, recommended_window_start, recommended_window_end, plan_json, notes
                 FROM spray_plans ORDER BY id ASC",
            )
            .map_err(|e| format!("Erro prepare all spray_plans: {e}"))?;
        let rows = stmt
            .query_map([], Self::map_spray_plan_row)
            .map_err(|e| format!("Erro query all spray_plans: {e}"))?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item.map_err(|e| format!("Erro row spray_plan: {e}"))?);
        }
        Ok(out)
    }

    pub fn count_spray_plans(&self) -> Result<usize, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM spray_plans", [], |r| r.get(0))
            .map_err(|e| format!("Erro contando spray_plans: {e}"))?;
        Ok(n.max(0) as usize)
    }

    fn map_edge_node_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<EdgeNodeRecord> {
        let sf: Option<i64> = r.get(6)?;
        Ok(EdgeNodeRecord {
            device_id: r.get(0)?,
            parcel_id: r.get(1)?,
            gateway_id: r.get(2)?,
            protocol: r.get(3)?,
            dev_eui: r.get(4)?,
            sub_band: r.get(5)?,
            spreading_factor: sf.map(|v| v as u8),
            frequency_mhz: r.get(7)?,
            last_rssi_dbm: r.get(8)?,
            last_snr_db: r.get(9)?,
            link_quality: r.get(10)?,
            battery_v: r.get(11)?,
            packets_total: r.get(12)?,
            buffered_replays_total: r.get(13)?,
            last_payload_b64: r.get(14)?,
            last_seen_at: r.get(15)?,
            created_at: r.get(16)?,
        })
    }

    pub fn upsert_edge_node(&self, up: &EdgeNodeUpsert) -> Result<EdgeNodeRecord, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let (link_quality, _) = classify_rf_link_quality(up.last_rssi_dbm, up.last_snr_db);
        let replay_inc: i64 = if up.buffered_offline { 1 } else { 0 };
        let sf_i64 = up.spreading_factor.map(|v| v as i64);

        conn.execute(
            "INSERT INTO edge_nodes (
                device_id, parcel_id, gateway_id, protocol, dev_eui, sub_band,
                spreading_factor, frequency_mhz, last_rssi_dbm, last_snr_db,
                link_quality, battery_v, packets_total, buffered_replays_total,
                last_payload_b64, last_seen_at, created_at
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,1,?13,?14,?15,?15)
             ON CONFLICT(device_id) DO UPDATE SET
                parcel_id = excluded.parcel_id,
                gateway_id = CASE WHEN excluded.gateway_id <> '' THEN excluded.gateway_id ELSE edge_nodes.gateway_id END,
                protocol = excluded.protocol,
                dev_eui = CASE WHEN excluded.dev_eui <> '' THEN excluded.dev_eui ELSE edge_nodes.dev_eui END,
                sub_band = excluded.sub_band,
                spreading_factor = COALESCE(excluded.spreading_factor, edge_nodes.spreading_factor),
                frequency_mhz = COALESCE(excluded.frequency_mhz, edge_nodes.frequency_mhz),
                last_rssi_dbm = COALESCE(excluded.last_rssi_dbm, edge_nodes.last_rssi_dbm),
                last_snr_db = COALESCE(excluded.last_snr_db, edge_nodes.last_snr_db),
                link_quality = CASE WHEN excluded.link_quality <> 'desconhecido' THEN excluded.link_quality ELSE edge_nodes.link_quality END,
                battery_v = COALESCE(excluded.battery_v, edge_nodes.battery_v),
                packets_total = edge_nodes.packets_total + 1,
                buffered_replays_total = edge_nodes.buffered_replays_total + excluded.buffered_replays_total,
                last_payload_b64 = CASE WHEN excluded.last_payload_b64 <> '' THEN excluded.last_payload_b64 ELSE edge_nodes.last_payload_b64 END,
                last_seen_at = excluded.last_seen_at",
            params![
                up.device_id,
                up.parcel_id,
                up.gateway_id,
                up.protocol,
                up.dev_eui,
                up.sub_band,
                sf_i64,
                up.frequency_mhz,
                up.last_rssi_dbm,
                up.last_snr_db,
                link_quality,
                up.battery_v,
                replay_inc,
                up.last_payload_b64,
                up.seen_at
            ],
        )
        .map_err(|e| format!("Erro upsert edge_node: {e}"))?;

        conn.query_row(
            "SELECT device_id, parcel_id, gateway_id, protocol, dev_eui, sub_band, spreading_factor, frequency_mhz, last_rssi_dbm, last_snr_db, link_quality, battery_v, packets_total, buffered_replays_total, last_payload_b64, last_seen_at, created_at
             FROM edge_nodes WHERE device_id = ?1",
            params![up.device_id],
            Self::map_edge_node_row,
        )
        .map_err(|e| format!("Erro lendo edge_node atualizado: {e}"))
    }

    pub fn list_edge_nodes(
        &self,
        parcel_id: Option<&str>,
        gateway_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<EdgeNodeRecord>, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT device_id, parcel_id, gateway_id, protocol, dev_eui, sub_band, spreading_factor, frequency_mhz, last_rssi_dbm, last_snr_db, link_quality, battery_v, packets_total, buffered_replays_total, last_payload_b64, last_seen_at, created_at
                 FROM edge_nodes
                 WHERE (?1 IS NULL OR parcel_id = ?1)
                   AND (?2 IS NULL OR gateway_id = ?2)
                 ORDER BY last_seen_at DESC, device_id ASC
                 LIMIT ?3",
            )
            .map_err(|e| format!("Erro prepare edge_nodes: {e}"))?;
        let rows = stmt
            .query_map(params![parcel_id, gateway_id, limit as i64], Self::map_edge_node_row)
            .map_err(|e| format!("Erro query edge_nodes: {e}"))?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item.map_err(|e| format!("Erro row edge_node: {e}"))?);
        }
        Ok(out)
    }

    pub fn list_all_edge_nodes_ordered(&self) -> Result<Vec<EdgeNodeRecord>, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT device_id, parcel_id, gateway_id, protocol, dev_eui, sub_band, spreading_factor, frequency_mhz, last_rssi_dbm, last_snr_db, link_quality, battery_v, packets_total, buffered_replays_total, last_payload_b64, last_seen_at, created_at
                 FROM edge_nodes ORDER BY device_id ASC",
            )
            .map_err(|e| format!("Erro prepare all edge_nodes: {e}"))?;
        let rows = stmt
            .query_map([], Self::map_edge_node_row)
            .map_err(|e| format!("Erro query all edge_nodes: {e}"))?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item.map_err(|e| format!("Erro row edge_node: {e}"))?);
        }
        Ok(out)
    }

    pub fn count_edge_nodes(&self) -> Result<usize, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM edge_nodes", [], |r| r.get(0))
            .map_err(|e| format!("Erro contando edge_nodes: {e}"))?;
        Ok(n.max(0) as usize)
    }

    pub fn sqlite_diagnostics(&self) -> Result<SqliteDiagnosticsRaw, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let sqlite_version: String = conn
            .query_row("SELECT sqlite_version()", [], |r| r.get(0))
            .map_err(|e| format!("Erro sqlite_version: {e}"))?;
        let journal_mode: String = conn
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap_or_else(|_| "unknown".to_string());
        let page_count: i64 = conn
            .query_row("PRAGMA page_count", [], |r| r.get(0))
            .unwrap_or(0);
        let page_size: i64 = conn
            .query_row("PRAGMA page_size", [], |r| r.get(0))
            .unwrap_or(4096);
        let estimated_size_bytes = (page_count.max(0) as u64) * (page_size.max(0) as u64);

        let count_of = |table: &str| -> usize {
            let sql = format!("SELECT COUNT(*) FROM {table}");
            conn.query_row(&sql, [], |r| r.get::<_, i64>(0))
                .unwrap_or(0)
                .max(0) as usize
        };

        Ok(SqliteDiagnosticsRaw {
            sqlite_version,
            journal_mode,
            page_count: page_count.max(0) as u64,
            page_size: page_size.max(0) as u64,
            estimated_size_bytes,
            table_counts: TableCountsRaw {
                users: count_of("users"),
                properties: count_of("properties"),
                parcels: count_of("parcels"),
                iot_readings: count_of("iot_readings"),
                alerts: count_of("alerts"),
                vision_logs: count_of("vision_logs"),
                field_logs: count_of("field_logs"),
                season_chill_cache: count_of("season_chill_cache"),
                api_keys: count_of("api_keys"),
                audit_logs: count_of("audit_logs"),
                spray_plans: count_of("spray_plans"),
                edge_nodes: count_of("edge_nodes"),
                harvest_history: count_of("harvest_history"),
                disease_observations: count_of("disease_observations"),
                ml_whatif_runs: count_of("ml_whatif_runs"),
                ml_anomaly_scans: count_of("ml_anomaly_scans"),
                rag_documents: count_of("rag_documents"),
            },
        })
    }

    pub fn sqlite_security_diagnostics(&self) -> Result<SqliteSecurityDiagnostics, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let journal_mode: String = conn
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap_or_else(|_| "unknown".to_string());
        let fk: i64 = conn
            .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
            .unwrap_or(0);
        let integrity: String = conn
            .query_row("PRAGMA quick_check", [], |r| r.get(0))
            .unwrap_or_else(|_| "error".to_string());
        let users_total: i64 = conn
            .query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))
            .unwrap_or(0);
        let admin_users_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM users WHERE role = 'admin'", [], |r| r.get(0))
            .unwrap_or(0);
        let active_api_keys: i64 = conn
            .query_row("SELECT COUNT(*) FROM api_keys WHERE revoked_at IS NULL", [], |r| r.get(0))
            .unwrap_or(0);
        let revoked_api_keys: i64 = conn
            .query_row("SELECT COUNT(*) FROM api_keys WHERE revoked_at IS NOT NULL", [], |r| r.get(0))
            .unwrap_or(0);

        Ok(SqliteSecurityDiagnostics {
            journal_mode,
            foreign_keys_enabled: fk != 0,
            integrity_ok: integrity.eq_ignore_ascii_case("ok"),
            users_total: users_total.max(0) as usize,
            admin_users_count: admin_users_count.max(0) as usize,
            active_api_keys: active_api_keys.max(0) as usize,
            revoked_api_keys: revoked_api_keys.max(0) as usize,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn insert_copilot_message(
        &self,
        session_id: &str,
        role: &str,
        content: &str,
        provider: &str,
        model: &str,
        tools_used_json: &str,
        react_trace_json: &str,
        elapsed_ms: f64,
    ) -> Result<i64, String> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        conn.execute(
            "INSERT INTO copilot_messages (session_id, role, content, provider, model, tools_used_json, react_trace_json, elapsed_ms, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![
                session_id,
                role,
                content,
                provider,
                model,
                tools_used_json,
                react_trace_json,
                elapsed_ms,
                now
            ],
        )
        .map_err(|e| format!("Erro salvando mensagem do copiloto: {e}"))?;
        Ok(conn.last_insert_rowid())
    }

    pub fn list_copilot_messages(
        &self,
        session_id: &str,
        limit: usize,
    ) -> Result<Vec<crate::models::CopilotMessageOut>, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, session_id, role, content, provider, model, tools_used_json, react_trace_json, elapsed_ms, created_at
                 FROM copilot_messages
                 WHERE session_id = ?1
                 ORDER BY id DESC LIMIT ?2",
            )
            .map_err(|e| format!("Erro prepare copilot_messages: {e}"))?;
        let rows = stmt
            .query_map(params![session_id, limit as i64], |r| {
                let tools_raw: String = r.get(6)?;
                let tools_used = serde_json::from_str(&tools_raw).unwrap_or_default();
                let react_raw: String = r.get(7)?;
                let react: crate::models::CopilotReactTracePayload =
                    serde_json::from_str(&react_raw).unwrap_or_default();
                Ok(crate::models::CopilotMessageOut {
                    id: r.get(0)?,
                    session_id: r.get(1)?,
                    role: r.get(2)?,
                    content: r.get(3)?,
                    provider: r.get(4)?,
                    model: r.get(5)?,
                    tools_used,
                    react_steps: react.react_steps,
                    evidence_cards: react.evidence_cards,
                    decision: react.decision,
                    chained_followups: react.chained_followups,
                    elapsed_ms: r.get(8)?,
                    created_at: r.get(9)?,
                })
            })
            .map_err(|e| format!("Erro query copilot_messages: {e}"))?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item.map_err(|e| format!("Erro row copilot_message: {e}"))?);
        }
        out.reverse();
        Ok(out)
    }

    pub fn clear_copilot_messages(&self, session_id: &str) -> Result<usize, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let n = conn
            .execute("DELETE FROM copilot_messages WHERE session_id = ?1", params![session_id])
            .map_err(|e| format!("Erro limpando copilot_messages: {e}"))?;
        Ok(n)
    }

    // --- Sprint AI-5 (v6.5.0): Historico de Safras para ML Preditivo (harvest_history) ---

    pub fn list_harvest_history(
        &self,
        parcel_id: Option<&str>,
        crop_type: Option<&str>,
        limit: usize,
    ) -> Result<Vec<HarvestRecordOut>, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let lim = limit.clamp(1, 2000) as i64;
        let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<HarvestRecordOut> {
            Ok(HarvestRecordOut {
                id: r.get(0)?,
                parcel_id: r.get(1)?,
                season_year: r.get(2)?,
                crop_type: r.get(3)?,
                cultivar: r.get(4)?,
                ndvi_mean: r.get(5)?,
                ndre_mean: r.get(6)?,
                chilling_hours: r.get(7)?,
                gdd_accumulated: r.get(8)?,
                rainfall_mm: r.get(9)?,
                disease_severity_pct: r.get(10)?,
                clusters_per_plant: r.get(11)?,
                soil_moisture_pct: r.get(12)?,
                altitude_m: r.get(13)?,
                actual_yield_t_ha: r.get(14)?,
                source: r.get(15)?,
                notes: r.get(16)?,
                created_at: r.get(17)?,
            })
        };

        let mut out = Vec::new();
        match (parcel_id, crop_type) {
            (Some(pid), Some(crop)) => {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, parcel_id, season_year, crop_type, cultivar, ndvi_mean, ndre_mean,
                                chilling_hours, gdd_accumulated, rainfall_mm, disease_severity_pct,
                                clusters_per_plant, soil_moisture_pct, altitude_m, actual_yield_t_ha,
                                source, notes, created_at
                         FROM harvest_history
                         WHERE parcel_id = ?1 AND crop_type = ?2
                         ORDER BY season_year DESC, id DESC LIMIT ?3",
                    )
                    .map_err(|e| format!("Erro prepare harvest_history (parcel+crop): {e}"))?;
                let rows = stmt
                    .query_map(params![pid, crop, lim], map_row)
                    .map_err(|e| format!("Erro query harvest_history: {e}"))?;
                for item in rows {
                    out.push(item.map_err(|e| format!("Erro row harvest_history: {e}"))?);
                }
            }
            (Some(pid), None) => {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, parcel_id, season_year, crop_type, cultivar, ndvi_mean, ndre_mean,
                                chilling_hours, gdd_accumulated, rainfall_mm, disease_severity_pct,
                                clusters_per_plant, soil_moisture_pct, altitude_m, actual_yield_t_ha,
                                source, notes, created_at
                         FROM harvest_history
                         WHERE parcel_id = ?1
                         ORDER BY season_year DESC, id DESC LIMIT ?2",
                    )
                    .map_err(|e| format!("Erro prepare harvest_history (parcel): {e}"))?;
                let rows = stmt
                    .query_map(params![pid, lim], map_row)
                    .map_err(|e| format!("Erro query harvest_history: {e}"))?;
                for item in rows {
                    out.push(item.map_err(|e| format!("Erro row harvest_history: {e}"))?);
                }
            }
            (None, Some(crop)) => {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, parcel_id, season_year, crop_type, cultivar, ndvi_mean, ndre_mean,
                                chilling_hours, gdd_accumulated, rainfall_mm, disease_severity_pct,
                                clusters_per_plant, soil_moisture_pct, altitude_m, actual_yield_t_ha,
                                source, notes, created_at
                         FROM harvest_history
                         WHERE crop_type = ?1
                         ORDER BY season_year DESC, id DESC LIMIT ?2",
                    )
                    .map_err(|e| format!("Erro prepare harvest_history (crop): {e}"))?;
                let rows = stmt
                    .query_map(params![crop, lim], map_row)
                    .map_err(|e| format!("Erro query harvest_history: {e}"))?;
                for item in rows {
                    out.push(item.map_err(|e| format!("Erro row harvest_history: {e}"))?);
                }
            }
            (None, None) => {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, parcel_id, season_year, crop_type, cultivar, ndvi_mean, ndre_mean,
                                chilling_hours, gdd_accumulated, rainfall_mm, disease_severity_pct,
                                clusters_per_plant, soil_moisture_pct, altitude_m, actual_yield_t_ha,
                                source, notes, created_at
                         FROM harvest_history
                         ORDER BY season_year DESC, id DESC LIMIT ?1",
                    )
                    .map_err(|e| format!("Erro prepare harvest_history: {e}"))?;
                let rows = stmt
                    .query_map(params![lim], map_row)
                    .map_err(|e| format!("Erro query harvest_history: {e}"))?;
                for item in rows {
                    out.push(item.map_err(|e| format!("Erro row harvest_history: {e}"))?);
                }
            }
        }
        Ok(out)
    }

    pub fn insert_harvest_records(
        &self,
        records: &[HarvestRecordIn],
        replace_existing: bool,
    ) -> Result<usize, String> {
        let now = Utc::now().to_rfc3339();
        let mut conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let tx = conn
            .transaction()
            .map_err(|e| format!("Erro iniciando transacao harvest_history: {e}"))?;
        if replace_existing {
            tx.execute("DELETE FROM harvest_history", [])
                .map_err(|e| format!("Erro limpando harvest_history: {e}"))?;
        }
        let mut inserted = 0usize;
        {
            let mut stmt = tx
                .prepare(
                    "INSERT INTO harvest_history (
                        parcel_id, season_year, crop_type, cultivar,
                        ndvi_mean, ndre_mean, chilling_hours, gdd_accumulated,
                        rainfall_mm, disease_severity_pct, clusters_per_plant,
                        soil_moisture_pct, altitude_m, actual_yield_t_ha,
                        source, notes, created_at
                     ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)",
                )
                .map_err(|e| format!("Erro prepare insert harvest_history: {e}"))?;
            for rec in records {
                stmt.execute(params![
                    rec.parcel_id,
                    rec.season_year,
                    rec.crop_type,
                    rec.cultivar,
                    rec.ndvi_mean,
                    rec.ndre_mean,
                    rec.chilling_hours,
                    rec.gdd_accumulated,
                    rec.rainfall_mm,
                    rec.disease_severity_pct,
                    rec.clusters_per_plant,
                    rec.soil_moisture_pct,
                    rec.altitude_m,
                    rec.actual_yield_t_ha,
                    rec.source,
                    rec.notes,
                    now
                ])
                .map_err(|e| format!("Erro inserindo harvest_history: {e}"))?;
                inserted += 1;
            }
        }
        tx.commit()
            .map_err(|e| format!("Erro commit transacao harvest_history: {e}"))?;
        Ok(inserted)
    }

    pub fn count_harvest_history(&self) -> Result<usize, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let c: i64 = conn
            .query_row("SELECT COUNT(*) FROM harvest_history", [], |r| r.get(0))
            .map_err(|e| format!("Erro contando harvest_history: {e}"))?;
        Ok(c.max(0) as usize)
    }

    // --- Sprint AI-6 (v6.6.0): Observacoes Epidemiologicas para Classificador Probabilistico ML (disease_observations) ---

    pub fn list_disease_observations(
        &self,
        parcel_id: Option<&str>,
        crop_type: Option<&str>,
        limit: usize,
    ) -> Result<Vec<DiseaseObservationOut>, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let lim = limit.clamp(1, 5000) as i64;
        let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<DiseaseObservationOut> {
            let m_i: i64 = r.get(14)?;
            let s_i: i64 = r.get(15)?;
            let d_i: i64 = r.get(16)?;
            Ok(DiseaseObservationOut {
                id: r.get(0)?,
                parcel_id: r.get(1)?,
                observed_at: r.get(2)?,
                crop_type: r.get(3)?,
                cultivar: r.get(4)?,
                temperature_c: r.get(5)?,
                relative_humidity_pct: r.get(6)?,
                leaf_wetness_hours_72h: r.get(7)?,
                precipitation_mm_72h: r.get(8)?,
                soil_moisture_pct: r.get(9)?,
                vpd_kpa: r.get(10)?,
                ndvi_mean: r.get(11)?,
                ndre_mean: r.get(12)?,
                prior_disease_pct: r.get(13)?,
                mildio_occurred: m_i != 0,
                sarna_occurred: s_i != 0,
                deficit_hidrico_occurred: d_i != 0,
                source: r.get(17)?,
                notes: r.get(18)?,
                created_at: r.get(19)?,
            })
        };

        let mut out = Vec::new();
        match (parcel_id, crop_type) {
            (Some(pid), Some(crop)) => {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, parcel_id, observed_at, crop_type, cultivar,
                                temperature_c, relative_humidity_pct, leaf_wetness_hours_72h,
                                precipitation_mm_72h, soil_moisture_pct, vpd_kpa,
                                ndvi_mean, ndre_mean, prior_disease_pct,
                                mildio_occurred, sarna_occurred, deficit_hidrico_occurred,
                                source, notes, created_at
                         FROM disease_observations
                         WHERE parcel_id = ?1 AND crop_type = ?2
                         ORDER BY id DESC LIMIT ?3",
                    )
                    .map_err(|e| format!("Erro prepare disease_observations (parcel+crop): {e}"))?;
                let rows = stmt
                    .query_map(params![pid, crop, lim], map_row)
                    .map_err(|e| format!("Erro query disease_observations: {e}"))?;
                for item in rows {
                    out.push(item.map_err(|e| format!("Erro row disease_observations: {e}"))?);
                }
            }
            (Some(pid), None) => {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, parcel_id, observed_at, crop_type, cultivar,
                                temperature_c, relative_humidity_pct, leaf_wetness_hours_72h,
                                precipitation_mm_72h, soil_moisture_pct, vpd_kpa,
                                ndvi_mean, ndre_mean, prior_disease_pct,
                                mildio_occurred, sarna_occurred, deficit_hidrico_occurred,
                                source, notes, created_at
                         FROM disease_observations
                         WHERE parcel_id = ?1
                         ORDER BY id DESC LIMIT ?2",
                    )
                    .map_err(|e| format!("Erro prepare disease_observations (parcel): {e}"))?;
                let rows = stmt
                    .query_map(params![pid, lim], map_row)
                    .map_err(|e| format!("Erro query disease_observations: {e}"))?;
                for item in rows {
                    out.push(item.map_err(|e| format!("Erro row disease_observations: {e}"))?);
                }
            }
            (None, Some(crop)) => {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, parcel_id, observed_at, crop_type, cultivar,
                                temperature_c, relative_humidity_pct, leaf_wetness_hours_72h,
                                precipitation_mm_72h, soil_moisture_pct, vpd_kpa,
                                ndvi_mean, ndre_mean, prior_disease_pct,
                                mildio_occurred, sarna_occurred, deficit_hidrico_occurred,
                                source, notes, created_at
                         FROM disease_observations
                         WHERE crop_type = ?1
                         ORDER BY id DESC LIMIT ?2",
                    )
                    .map_err(|e| format!("Erro prepare disease_observations (crop): {e}"))?;
                let rows = stmt
                    .query_map(params![crop, lim], map_row)
                    .map_err(|e| format!("Erro query disease_observations: {e}"))?;
                for item in rows {
                    out.push(item.map_err(|e| format!("Erro row disease_observations: {e}"))?);
                }
            }
            (None, None) => {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, parcel_id, observed_at, crop_type, cultivar,
                                temperature_c, relative_humidity_pct, leaf_wetness_hours_72h,
                                precipitation_mm_72h, soil_moisture_pct, vpd_kpa,
                                ndvi_mean, ndre_mean, prior_disease_pct,
                                mildio_occurred, sarna_occurred, deficit_hidrico_occurred,
                                source, notes, created_at
                         FROM disease_observations
                         ORDER BY id DESC LIMIT ?1",
                    )
                    .map_err(|e| format!("Erro prepare disease_observations: {e}"))?;
                let rows = stmt
                    .query_map(params![lim], map_row)
                    .map_err(|e| format!("Erro query disease_observations: {e}"))?;
                for item in rows {
                    out.push(item.map_err(|e| format!("Erro row disease_observations: {e}"))?);
                }
            }
        }
        Ok(out)
    }

    pub fn insert_disease_observation(
        &self,
        obs: &DiseaseObservationIn,
    ) -> Result<DiseaseObservationOut, String> {
        obs.validate()?;
        let crop = ml_disease::normalize_crop_type(&obs.crop_type)?;
        let now = Utc::now().to_rfc3339();
        let observed_at = if obs.observed_at.trim().is_empty() {
            now.clone()
        } else {
            obs.observed_at.trim().to_string()
        };
        let cultivar = if obs.cultivar.trim().is_empty() {
            if crop == "maca" {
                "Gala".to_string()
            } else {
                "Chardonnay".to_string()
            }
        } else {
            obs.cultivar.trim().to_string()
        };
        let vpd = ml_disease::round4(obs.resolved_vpd());
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        conn.execute(
            "INSERT INTO disease_observations (
                parcel_id, observed_at, crop_type, cultivar,
                temperature_c, relative_humidity_pct, leaf_wetness_hours_72h,
                precipitation_mm_72h, soil_moisture_pct, vpd_kpa,
                ndvi_mean, ndre_mean, prior_disease_pct,
                mildio_occurred, sarna_occurred, deficit_hidrico_occurred,
                source, notes, created_at
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19)",
            params![
                obs.parcel_id.trim(),
                observed_at,
                crop,
                cultivar,
                obs.temperature_c,
                obs.relative_humidity_pct,
                obs.leaf_wetness_hours_72h,
                obs.precipitation_mm_72h,
                obs.soil_moisture_pct,
                vpd,
                obs.ndvi_mean,
                obs.ndre_mean,
                obs.prior_disease_pct,
                if obs.mildio_occurred { 1i64 } else { 0i64 },
                if obs.sarna_occurred { 1i64 } else { 0i64 },
                if obs.deficit_hidrico_occurred { 1i64 } else { 0i64 },
                obs.source,
                obs.notes,
                now
            ],
        )
        .map_err(|e| format!("Erro inserindo disease_observation: {e}"))?;
        let id = conn.last_insert_rowid();
        Ok(DiseaseObservationOut {
            id,
            parcel_id: obs.parcel_id.trim().to_string(),
            observed_at,
            crop_type: crop,
            cultivar,
            temperature_c: obs.temperature_c,
            relative_humidity_pct: obs.relative_humidity_pct,
            leaf_wetness_hours_72h: obs.leaf_wetness_hours_72h,
            precipitation_mm_72h: obs.precipitation_mm_72h,
            soil_moisture_pct: obs.soil_moisture_pct,
            vpd_kpa: vpd,
            ndvi_mean: obs.ndvi_mean,
            ndre_mean: obs.ndre_mean,
            prior_disease_pct: obs.prior_disease_pct,
            mildio_occurred: obs.mildio_occurred,
            sarna_occurred: obs.sarna_occurred,
            deficit_hidrico_occurred: obs.deficit_hidrico_occurred,
            source: obs.source.clone(),
            notes: obs.notes.clone(),
            created_at: now,
        })
    }

    pub fn count_disease_observations(&self) -> Result<usize, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let c: i64 = conn
            .query_row("SELECT COUNT(*) FROM disease_observations", [], |r| r.get(0))
            .map_err(|e| format!("Erro contando disease_observations: {e}"))?;
        Ok(c.max(0) as usize)
    }

    // --- Sprint AI-7 (v6.7.0): Historico de simulacoes What-If (ml_whatif_runs) ---

    pub fn insert_whatif_run(
        &self,
        resp: &crate::services::ml_lab::WhatIfResponse,
        parcel_scope: &str,
        actor: &str,
    ) -> Result<i64, String> {
        let deltas = serde_json::to_string(&resp.deltas).map_err(|e| e.to_string())?;
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        conn.execute(
            "INSERT INTO ml_whatif_runs (
                scenario_key, scenario_label, parcel_scope, deltas_json,
                baseline_total_tons, scenario_total_tons, delta_pct, revenue_delta_brl,
                highest_risk_parcel, highest_risk_pct, new_alerts, compute_us, actor, created_at
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
            params![
                resp.scenario_key,
                resp.scenario_label,
                parcel_scope,
                deltas,
                resp.farm.baseline_total_tons,
                resp.farm.scenario_total_tons,
                resp.farm.delta_pct,
                resp.farm.revenue_delta_brl,
                resp.farm.highest_risk_parcel.clone().unwrap_or_default(),
                resp.farm.highest_risk_pct,
                resp.farm.new_alerts as i64,
                resp.compute_us as i64,
                actor,
                now
            ],
        )
        .map_err(|e| format!("Erro inserindo ml_whatif_runs: {e}"))?;
        Ok(conn.last_insert_rowid())
    }

    pub fn list_whatif_runs(
        &self,
        limit: usize,
    ) -> Result<Vec<crate::services::ml_lab::WhatIfRunOut>, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, scenario_key, scenario_label, parcel_scope, deltas_json,
                        baseline_total_tons, scenario_total_tons, delta_pct, revenue_delta_brl,
                        highest_risk_parcel, highest_risk_pct, new_alerts, compute_us, actor, created_at
                 FROM ml_whatif_runs ORDER BY id DESC LIMIT ?1",
            )
            .map_err(|e| format!("Erro prepare ml_whatif_runs: {e}"))?;
        let rows = stmt
            .query_map(params![limit as i64], |r| {
                let deltas_raw: String = r.get(4)?;
                Ok(crate::services::ml_lab::WhatIfRunOut {
                    id: r.get(0)?,
                    scenario_key: r.get(1)?,
                    scenario_label: r.get(2)?,
                    parcel_scope: r.get(3)?,
                    deltas: serde_json::from_str(&deltas_raw).unwrap_or(serde_json::Value::Null),
                    baseline_total_tons: r.get(5)?,
                    scenario_total_tons: r.get(6)?,
                    delta_pct: r.get(7)?,
                    revenue_delta_brl: r.get(8)?,
                    highest_risk_parcel: r.get(9)?,
                    highest_risk_pct: r.get(10)?,
                    new_alerts: r.get(11)?,
                    compute_us: r.get(12)?,
                    actor: r.get(13)?,
                    created_at: r.get(14)?,
                })
            })
            .map_err(|e| format!("Erro query ml_whatif_runs: {e}"))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| format!("Erro row ml_whatif_runs: {e}"))?);
        }
        Ok(out)
    }

    pub fn count_whatif_runs(&self) -> Result<usize, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let c: i64 = conn
            .query_row("SELECT COUNT(*) FROM ml_whatif_runs", [], |r| r.get(0))
            .map_err(|e| format!("Erro contando ml_whatif_runs: {e}"))?;
        Ok(c.max(0) as usize)
    }

    // --- Sprint AI-8 (v6.8.0): Varreduras de anomalias IoT (ml_anomaly_scans) ---

    pub fn insert_anomaly_scan(
        &self,
        rep: &crate::services::ml_anomaly::AnomalyReport,
        scope: &str,
        actor: &str,
    ) -> Result<i64, String> {
        let stations: Vec<serde_json::Value> = rep
            .stations
            .iter()
            .map(|s| {
                serde_json::json!({
                    "station_id": s.station_id, "parcel_id": s.parcel_id, "readings": s.readings,
                    "reliability_score": s.reliability_score, "reliability_label": s.reliability_label,
                    "anomalies": s.anomalies
                })
            })
            .collect();
        let stations_json = serde_json::to_string(&stations).map_err(|e| e.to_string())?;
        let critical = rep.anomalies.iter().filter(|a| a.severity == "critica").count() as i64;
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        conn.execute(
            "INSERT INTO ml_anomaly_scans (
                scope, readings_analyzed, stations_count, anomalies_count, critical_count,
                mean_reliability, worst_station, worst_score, stations_json, compute_us, actor, created_at
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![
                scope,
                rep.summary.readings_analyzed as i64,
                rep.summary.stations as i64,
                rep.summary.anomalies_total as i64,
                critical,
                rep.summary.mean_reliability,
                rep.summary.worst_station.clone().unwrap_or_default(),
                rep.summary.worst_score,
                stations_json,
                rep.compute_us as i64,
                actor,
                now
            ],
        )
        .map_err(|e| format!("Erro inserindo ml_anomaly_scans: {e}"))?;
        Ok(conn.last_insert_rowid())
    }

    pub fn list_anomaly_scans(
        &self,
        limit: usize,
    ) -> Result<Vec<crate::services::ml_anomaly::AnomalyScanOut>, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, scope, readings_analyzed, stations_count, anomalies_count, critical_count,
                        mean_reliability, worst_station, worst_score, stations_json, compute_us, actor, created_at
                 FROM ml_anomaly_scans ORDER BY id DESC LIMIT ?1",
            )
            .map_err(|e| format!("Erro prepare ml_anomaly_scans: {e}"))?;
        let rows = stmt
            .query_map(params![limit as i64], |r| {
                let raw: String = r.get(9)?;
                Ok(crate::services::ml_anomaly::AnomalyScanOut {
                    id: r.get(0)?,
                    scope: r.get(1)?,
                    readings_analyzed: r.get(2)?,
                    stations_count: r.get(3)?,
                    anomalies_count: r.get(4)?,
                    critical_count: r.get(5)?,
                    mean_reliability: r.get(6)?,
                    worst_station: r.get(7)?,
                    worst_score: r.get(8)?,
                    stations: serde_json::from_str(&raw).unwrap_or(serde_json::Value::Null),
                    compute_us: r.get(10)?,
                    actor: r.get(11)?,
                    created_at: r.get(12)?,
                })
            })
            .map_err(|e| format!("Erro query ml_anomaly_scans: {e}"))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| format!("Erro row ml_anomaly_scans: {e}"))?);
        }
        Ok(out)
    }

    pub fn count_anomaly_scans(&self) -> Result<usize, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let c: i64 = conn
            .query_row("SELECT COUNT(*) FROM ml_anomaly_scans", [], |r| r.get(0))
            .map_err(|e| format!("Erro contando ml_anomaly_scans: {e}"))?;
        Ok(c.max(0) as usize)
    }

    // --- Sprint AI-9 (v6.9.0): RAG agronomico local (rag_documents) ---

    /// Identificador estavel desta instancia de banco (chave do cache do indice RAG).
    pub fn instance_id(&self) -> usize {
        Arc::as_ptr(&self.conn) as *const () as usize
    }

    /// Impressao digital dos registros que alimentam o indice RAG (muda quando algo e criado/resolvido).
    pub fn rag_fingerprint(&self) -> Result<String, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        conn.query_row(
            "SELECT
                (SELECT COUNT(*) || '.' || IFNULL(MAX(id),0) || '.' || IFNULL(SUM(resolved),0) FROM alerts) || '|' ||
                (SELECT COUNT(*) || '.' || IFNULL(MAX(id),0) FROM field_logs) || '|' ||
                (SELECT COUNT(*) FROM parcels) || '|' ||
                (SELECT COUNT(*) || '.' || IFNULL(MAX(id),0) FROM harvest_history) || '|' ||
                (SELECT COUNT(*) || '.' || IFNULL(MAX(id),0) FROM ml_anomaly_scans) || '|' ||
                (SELECT COUNT(*) || '.' || IFNULL(MAX(id),0) FROM rag_documents)",
            [],
            |r| r.get::<_, String>(0),
        )
        .map_err(|e| format!("Erro fingerprint RAG: {e}"))
    }

    pub fn insert_rag_document(
        &self,
        d: &crate::services::rag::RagDocumentIn,
        created_by: &str,
    ) -> Result<crate::services::rag::RagDocumentOut, String> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        conn.execute(
            "INSERT INTO rag_documents (title, body, crop, tags, source, created_by, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![d.title.trim(), d.body.trim(), d.crop, d.tags.trim(), d.source.trim(), created_by, now],
        )
        .map_err(|e| {
            if e.to_string().contains("UNIQUE") {
                "DUPLICADO".to_string()
            } else {
                format!("Erro inserindo rag_documents: {e}")
            }
        })?;
        Ok(crate::services::rag::RagDocumentOut {
            id: conn.last_insert_rowid(),
            title: d.title.trim().to_string(),
            body: d.body.trim().to_string(),
            crop: d.crop.clone(),
            tags: d.tags.trim().to_string(),
            source: d.source.trim().to_string(),
            created_by: created_by.to_string(),
            created_at: now,
        })
    }

    pub fn list_rag_documents(&self, limit: usize) -> Result<Vec<crate::services::rag::RagDocumentOut>, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let mut stmt = conn
            .prepare("SELECT id, title, body, crop, tags, source, created_by, created_at FROM rag_documents ORDER BY id DESC LIMIT ?1")
            .map_err(|e| format!("Erro prepare rag_documents: {e}"))?;
        let rows = stmt
            .query_map(params![limit as i64], |r| {
                Ok(crate::services::rag::RagDocumentOut {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    body: r.get(2)?,
                    crop: r.get(3)?,
                    tags: r.get(4)?,
                    source: r.get(5)?,
                    created_by: r.get(6)?,
                    created_at: r.get(7)?,
                })
            })
            .map_err(|e| format!("Erro query rag_documents: {e}"))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| format!("Erro row rag_documents: {e}"))?);
        }
        Ok(out)
    }

    pub fn delete_rag_document(&self, id: i64) -> Result<bool, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let n = conn
            .execute("DELETE FROM rag_documents WHERE id = ?1", params![id])
            .map_err(|e| format!("Erro removendo rag_documents: {e}"))?;
        Ok(n > 0)
    }

    pub fn count_rag_documents(&self) -> Result<usize, String> {
        let conn = self.conn.lock().map_err(|_| "Lock DB falhou".to_string())?;
        let c: i64 = conn
            .query_row("SELECT COUNT(*) FROM rag_documents", [], |r| r.get(0))
            .map_err(|e| format!("Erro contando rag_documents: {e}"))?;
        Ok(c.max(0) as usize)
    }
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct SqliteSecurityDiagnostics {
    pub journal_mode: String,
    pub foreign_keys_enabled: bool,
    pub integrity_ok: bool,
    pub users_total: usize,
    pub admin_users_count: usize,
    pub active_api_keys: usize,
    pub revoked_api_keys: usize,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct TableCountsRaw {
    pub users: usize,
    pub properties: usize,
    pub parcels: usize,
    pub iot_readings: usize,
    pub alerts: usize,
    pub vision_logs: usize,
    pub field_logs: usize,
    pub season_chill_cache: usize,
    pub api_keys: usize,
    pub audit_logs: usize,
    pub spray_plans: usize,
    pub edge_nodes: usize,
    pub harvest_history: usize,
    pub disease_observations: usize,
    pub ml_whatif_runs: usize,
    pub ml_anomaly_scans: usize,
    pub rag_documents: usize,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct SqliteDiagnosticsRaw {
    pub sqlite_version: String,
    pub journal_mode: String,
    pub page_count: u64,
    pub page_size: u64,
    pub estimated_size_bytes: u64,
    pub table_counts: TableCountsRaw,
}

#[derive(Clone, Debug)]
pub struct SeasonChillCacheRow {
    pub cache_key: String,
    pub season_year: i32,
    pub lat: f64,
    pub lon: f64,
    pub start_date: String,
    pub end_date: String,
    pub data_origin: String,
    pub source_label: String,
    pub is_synthetic: bool,
    pub hours_count: i64,
    pub series_json: String,
    pub cached_at: String,
}

fn default_seed_parcels() -> Vec<Parcel> {
    vec![
        Parcel {
            id: "p1".into(), property_id: "prop-vacaria-01".into(), code: "VF-UVA-01".into(), name: "P1 · Uva Chardonnay (Altitude)".into(),
            crop_type: "uva".into(), cultivar: "Chardonnay".into(), area_ha: 4.2, altitude_m: 972,
            training_system: "Espaldeira vertical (VSP)".into(), chilling_hours_req: 250,
            ndvi_current: 0.74, ndre_current: 0.56, disease_pct: 1.8, clusters_3d_est: 14820,
            estimated_yield_t_ha: 9.8, maturity_stage: 4, maturity_total_stages: 5,
            recommended_action: "Manter irrigação controlada e programar colheita seletiva no Lote 1.".into(),
            geometry: json!({"type":"Polygon","coordinates":[[[-50.8865,-28.5112],[-50.8832,-28.5110],[-50.8830,-28.5134],[-50.8866,-28.5136],[-50.8865,-28.5112]]]}),
            bbox: vec![-50.8866, -28.5136, -50.8830, -28.5110],
        },
        Parcel {
            id: "p2".into(), property_id: "prop-vacaria-01".into(), code: "VF-UVA-02".into(), name: "P2 · Uva Cabernet Sauvignon".into(),
            crop_type: "uva".into(), cultivar: "Cabernet Sauvignon".into(), area_ha: 5.1, altitude_m: 968,
            training_system: "Espaldeira vertical (VSP)".into(), chilling_hours_req: 350,
            ndvi_current: 0.58, ndre_current: 0.44, disease_pct: 6.4, clusters_3d_est: 16410,
            estimated_yield_t_ha: 8.9, maturity_stage: 3, maturity_total_stages: 5,
            recommended_action: "Aplicar pulverização em taxa variavel no setor leste e monitorar 6% de cachos com lesoes.".into(),
            geometry: json!({"type":"Polygon","coordinates":[[[-50.8825,-28.5110],[-50.8788,-28.5113],[-50.8790,-28.5137],[-50.8824,-28.5135],[-50.8825,-28.5110]]]}),
            bbox: vec![-50.8825, -28.5137, -50.8788, -28.5110],
        },
        Parcel {
            id: "p3".into(), property_id: "prop-vacaria-01".into(), code: "VF-UVA-03".into(), name: "P3 · Uva Syrah (Encosta Sul)".into(),
            crop_type: "uva".into(), cultivar: "Syrah".into(), area_ha: 4.8, altitude_m: 958,
            training_system: "Espaldeira vertical (VSP)".into(), chilling_hours_req: 300,
            ndvi_current: 0.43, ndre_current: 0.31, disease_pct: 14.2, clusters_3d_est: 11950,
            estimated_yield_t_ha: 6.7, maturity_stage: 3, maturity_total_stages: 5,
            recommended_action: "Intervenção prioritaria no otimizador: pulverização dirigida e reforco hídrico na subzona sul.".into(),
            geometry: json!({"type":"Polygon","coordinates":[[[-50.8866,-28.5142],[-50.8830,-28.5140],[-50.8828,-28.5166],[-50.8864,-28.5168],[-50.8866,-28.5142]]]}),
            bbox: vec![-50.8866, -28.5168, -50.8828, -28.5140],
        },
        Parcel {
            id: "p4".into(), property_id: "prop-vacaria-01".into(), code: "VF-MAC-01".into(), name: "P4 · Maçã Gala (Clima Temperado)".into(),
            crop_type: "maca".into(), cultivar: "Gala".into(), area_ha: 6.0, altitude_m: 976,
            training_system: "Lider central adensado".into(), chilling_hours_req: 600,
            ndvi_current: 0.72, ndre_current: 0.55, disease_pct: 3.5, clusters_3d_est: 28400,
            estimated_yield_t_ha: 42.5, maturity_stage: 4, maturity_total_stages: 5,
            recommended_action: "Acompanhar Tabela de Mills para sarna da macieira e validar horas de frio acumuladas (600 HF).".into(),
            geometry: json!({"type":"Polygon","coordinates":[[[-50.8823,-28.5141],[-50.8788,-28.5142],[-50.8786,-28.5167],[-50.8822,-28.5166],[-50.8823,-28.5141]]]}),
            bbox: vec![-50.8823, -28.5167, -50.8786, -28.5141],
        },
        Parcel {
            id: "p5".into(), property_id: "prop-vacaria-01".into(), code: "VF-MAC-02".into(), name: "P5 · Maçã Fuji (Alta Exigencia de Frio)".into(),
            crop_type: "maca".into(), cultivar: "Fuji".into(), area_ha: 5.5, altitude_m: 984,
            training_system: "Lider central adensado".into(), chilling_hours_req: 750,
            ndvi_current: 0.67, ndre_current: 0.51, disease_pct: 2.4, clusters_3d_est: 24900,
            estimated_yield_t_ha: 39.0, maturity_stage: 3, maturity_total_stages: 5,
            recommended_action: "Monitorar risco de geada tardia na floração (984 m) e avaliar indutor de brotação se HF < 750.".into(),
            geometry: json!({"type":"Polygon","coordinates":[[[-50.8782,-28.5118],[-50.8752,-28.5120],[-50.8754,-28.5164],[-50.8781,-28.5163],[-50.8782,-28.5118]]]}),
            bbox: vec![-50.8782, -28.5164, -50.8752, -28.5118],
        },
    ]
}
