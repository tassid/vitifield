use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::db::{Database, SeasonChillCacheRow, SqliteDiagnosticsRaw, TableCountsRaw};
use crate::models::{
    AlertOut, AuditLogOut, FieldLogOut, IoTApiKeyOut, IoTReadingOut, Parcel, PropertyOut,
    SanitizedUserOut, VisionLogOut,
};
use crate::services::edge::EdgeNodeRecord;
use crate::services::spray::SavedSprayPlanOut;

#[derive(Clone, Debug, Serialize)]
pub struct SqliteStatusInfo {
    pub engine: String,
    pub sqlite_version: String,
    pub path: String,
    pub in_memory: bool,
    pub file_exists: bool,
    pub disk_size_bytes: u64,
    pub estimated_db_bytes: u64,
    pub journal_mode: String,
    pub page_count: u64,
    pub page_size: u64,
    pub table_counts: TableCountsRaw,
    pub total_rows: usize,
}

#[derive(Clone)]
pub struct SqliteRepository {
    db: Database,
    db_path: PathBuf,
}

impl SqliteRepository {
    pub fn new(db: Database, db_path: PathBuf) -> Self {
        Self { db, db_path }
    }

    pub fn database(&self) -> &Database {
        &self.db
    }

    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    pub fn status(&self) -> Result<SqliteStatusInfo, String> {
        let raw: SqliteDiagnosticsRaw = self.db.sqlite_diagnostics()?;
        let path_str = self.db_path.to_string_lossy().to_string();
        let file_exists = self.db_path.exists();
        let disk_size_bytes = fs::metadata(&self.db_path).map(|m| m.len()).unwrap_or(0);
        let in_memory = path_str == ":memory:" || !file_exists && raw.journal_mode == "memory";
        let tc = &raw.table_counts;
        let total_rows = tc.users
            + tc.properties
            + tc.parcels
            + tc.iot_readings
            + tc.alerts
            + tc.vision_logs
            + tc.field_logs
            + tc.season_chill_cache
            + tc.api_keys
            + tc.audit_logs
            + tc.spray_plans
            + tc.edge_nodes
            + tc.harvest_history
            + tc.disease_observations
            + tc.ml_whatif_runs
            + tc.ml_anomaly_scans
            + tc.rag_documents;

        Ok(SqliteStatusInfo {
            engine: "sqlite3-bundled".to_string(),
            sqlite_version: raw.sqlite_version,
            path: path_str,
            in_memory,
            file_exists,
            disk_size_bytes,
            estimated_db_bytes: raw.estimated_size_bytes,
            journal_mode: raw.journal_mode,
            page_count: raw.page_count,
            page_size: raw.page_size,
            table_counts: raw.table_counts,
            total_rows,
        })
    }

    pub fn list_properties(&self) -> Result<Vec<PropertyOut>, String> {
        self.db.list_properties()
    }

    pub fn get_property(&self, id: &str) -> Result<Option<PropertyOut>, String> {
        self.db.get_property(id)
    }

    pub fn list_parcels(&self, property_id: Option<&str>) -> Result<Vec<Parcel>, String> {
        self.db.list_parcels_by_property(property_id)
    }

    pub fn list_all_iot(&self) -> Result<Vec<IoTReadingOut>, String> {
        self.db.list_all_iot_ordered()
    }

    pub fn list_all_alerts(&self) -> Result<Vec<AlertOut>, String> {
        self.db.list_all_alerts_ordered()
    }

    pub fn list_all_field_logs(&self) -> Result<Vec<FieldLogOut>, String> {
        self.db.list_all_field_logs_ordered()
    }

    pub fn list_vision_logs(&self, limit: usize) -> Result<Vec<VisionLogOut>, String> {
        self.db.list_vision_logs(limit)
    }

    pub fn list_season_chill_cache(&self) -> Result<Vec<SeasonChillCacheRow>, String> {
        self.db.list_season_chill_cache()
    }

    pub fn list_api_keys(&self, property_id: Option<&str>) -> Result<Vec<IoTApiKeyOut>, String> {
        self.db.list_api_keys(property_id, true)
    }

    pub fn list_users_sanitized(&self) -> Result<Vec<SanitizedUserOut>, String> {
        self.db.list_users_sanitized()
    }

    pub fn list_all_spray_plans(&self) -> Result<Vec<SavedSprayPlanOut>, String> {
        self.db.list_all_spray_plans_ordered()
    }

    pub fn list_all_edge_nodes(&self) -> Result<Vec<EdgeNodeRecord>, String> {
        self.db.list_all_edge_nodes_ordered()
    }

    pub fn list_all_audit_logs(&self) -> Result<Vec<AuditLogOut>, String> {
        self.db.list_all_audit_logs_ordered()
    }

    pub fn verify_audit_chain(&self) -> Result<(bool, Option<i64>, usize), String> {
        self.db.verify_all_audit_chain()
    }
}
