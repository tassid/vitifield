use std::collections::HashSet;

use chrono::Utc;
use serde::Serialize;
use serde_json::Value;

use crate::models::{
    AlertOut, AuditLogOut, FieldLogOut, IoTApiKeyOut, IoTReadingOut, Parcel, PropertyOut,
    SanitizedUserOut, VisionLogOut,
};
use crate::services::edge::EdgeNodeRecord;
use crate::services::spray::SavedSprayPlanOut;
use crate::storage::postgis::sha256_hex;
use crate::storage::sqlite::SqliteRepository;

#[derive(Clone, Debug, Default)]
pub struct ExportStateOptions {
    pub property_id: Option<String>,
    pub include_season_series: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct SeasonCacheExportEntry {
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
    pub cached_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series: Option<Value>,
}

#[derive(Clone, Debug, Serialize)]
pub struct SnapshotTables {
    pub properties: Vec<PropertyOut>,
    pub parcels: Vec<Parcel>,
    pub iot_readings: Vec<IoTReadingOut>,
    pub alerts: Vec<AlertOut>,
    pub field_logs: Vec<FieldLogOut>,
    pub vision_logs: Vec<VisionLogOut>,
    pub season_chill_cache: Vec<SeasonCacheExportEntry>,
    pub api_keys: Vec<IoTApiKeyOut>,
    pub users: Vec<SanitizedUserOut>,
    pub audit_logs: Vec<AuditLogOut>,
    pub spray_plans: Vec<SavedSprayPlanOut>,
    pub edge_nodes: Vec<EdgeNodeRecord>,
}

#[derive(Clone, Debug, Serialize)]
pub struct SnapshotCounts {
    pub properties: usize,
    pub parcels: usize,
    pub iot_readings: usize,
    pub alerts: usize,
    pub field_logs: usize,
    pub vision_logs: usize,
    pub season_chill_cache: usize,
    pub api_keys: usize,
    pub users: usize,
    pub audit_logs: usize,
    pub spray_plans: usize,
    pub edge_nodes: usize,
    pub total_records: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct SnapshotIntegrity {
    pub snapshot_sha256: String,
    pub audit_chain_valid: bool,
    pub audit_broken_entry_id: Option<i64>,
    pub audit_total_entries: usize,
    pub sensitive_fields_redacted: Vec<&'static str>,
}

#[derive(Clone, Debug, Serialize)]
pub struct StateSnapshot {
    pub schema_version: String,
    pub app_version: String,
    pub exported_at: String,
    pub backend: String,
    pub scope_property_id: Option<String>,
    pub include_season_series: bool,
    pub integrity: SnapshotIntegrity,
    pub counts: SnapshotCounts,
    pub tables: SnapshotTables,
}

pub fn build_state_snapshot(
    sqlite: &SqliteRepository,
    active_backend: &str,
    opts: &ExportStateOptions,
) -> Result<StateSnapshot, String> {
    let scope_prop = opts
        .property_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let properties = if let Some(pid) = scope_prop {
        match sqlite.get_property(pid)? {
            Some(p) => vec![p],
            None => return Err(format!("NOT_FOUND:Propriedade '{pid}' nao encontrada.")),
        }
    } else {
        sqlite.list_properties()?
    };

    let parcels = sqlite.list_parcels(scope_prop)?;
    let parcel_ids: HashSet<String> = parcels.iter().map(|p| p.id.clone()).collect();

    let mut iot_readings = sqlite.list_all_iot()?;
    let mut alerts = sqlite.list_all_alerts()?;
    let mut field_logs = sqlite.list_all_field_logs()?;
    let mut vision_logs = sqlite.list_vision_logs(5000)?;
    let mut spray_plans = sqlite.list_all_spray_plans()?;
    let mut edge_nodes = sqlite.list_all_edge_nodes()?;
    if scope_prop.is_some() {
        iot_readings.retain(|r| parcel_ids.contains(&r.parcel_id));
        alerts.retain(|a| parcel_ids.contains(&a.parcel_id));
        field_logs.retain(|f| parcel_ids.contains(&f.parcel_id));
        vision_logs.retain(|v| parcel_ids.contains(&v.parcel_id));
        spray_plans.retain(|s| parcel_ids.contains(&s.parcel_id));
        edge_nodes.retain(|n| parcel_ids.contains(&n.parcel_id));
    }

    let api_keys = sqlite.list_api_keys(scope_prop)?;
    let users = sqlite.list_users_sanitized()?;
    let audit_logs = sqlite.list_all_audit_logs()?;
    let (audit_chain_valid, audit_broken_entry_id, audit_total_entries) =
        sqlite.verify_audit_chain()?;

    let raw_cache = sqlite.list_season_chill_cache()?;
    let season_chill_cache: Vec<SeasonCacheExportEntry> = raw_cache
        .into_iter()
        .map(|row| {
            let series = if opts.include_season_series {
                serde_json::from_str::<Value>(&row.series_json).ok()
            } else {
                None
            };
            SeasonCacheExportEntry {
                cache_key: row.cache_key,
                season_year: row.season_year,
                lat: row.lat,
                lon: row.lon,
                start_date: row.start_date,
                end_date: row.end_date,
                data_origin: row.data_origin,
                source_label: row.source_label,
                is_synthetic: row.is_synthetic,
                hours_count: row.hours_count,
                cached_at: row.cached_at,
                series,
            }
        })
        .collect();

    let counts = SnapshotCounts {
        properties: properties.len(),
        parcels: parcels.len(),
        iot_readings: iot_readings.len(),
        alerts: alerts.len(),
        field_logs: field_logs.len(),
        vision_logs: vision_logs.len(),
        season_chill_cache: season_chill_cache.len(),
        api_keys: api_keys.len(),
        users: users.len(),
        audit_logs: audit_logs.len(),
        spray_plans: spray_plans.len(),
        edge_nodes: edge_nodes.len(),
        total_records: properties.len()
            + parcels.len()
            + iot_readings.len()
            + alerts.len()
            + field_logs.len()
            + vision_logs.len()
            + season_chill_cache.len()
            + api_keys.len()
            + users.len()
            + audit_logs.len()
            + spray_plans.len()
            + edge_nodes.len(),
    };

    let tables = SnapshotTables {
        properties,
        parcels,
        iot_readings,
        alerts,
        field_logs,
        vision_logs,
        season_chill_cache,
        api_keys,
        users,
        audit_logs,
        spray_plans,
        edge_nodes,
    };

    let canonical_tables_json = serde_json::to_vec(&tables)
        .map_err(|e| format!("Erro serializando snapshot para SHA-256: {e}"))?;
    let snapshot_sha256 = sha256_hex(&canonical_tables_json);

    Ok(StateSnapshot {
        schema_version: "vitifield-state-v1".to_string(),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        exported_at: Utc::now().to_rfc3339(),
        backend: active_backend.to_string(),
        scope_property_id: scope_prop.map(ToString::to_string),
        include_season_series: opts.include_season_series,
        integrity: SnapshotIntegrity {
            snapshot_sha256,
            audit_chain_valid,
            audit_broken_entry_id,
            audit_total_entries,
            sensitive_fields_redacted: vec![
                "users.password_hash",
                "users.password_salt",
                "api_keys.key_hash",
                "postgis.database_url.password",
            ],
        },
        counts,
        tables,
    })
}
