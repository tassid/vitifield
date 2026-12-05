pub mod postgis;
pub mod snapshot;
pub mod sqlite;

use serde::Serialize;

use crate::config::AppConfig;
use crate::db::Database;
use crate::models::{Parcel, PropertyOut};
use crate::storage::postgis::{
    MigrationError, PostgisAdapter, PostgisCheckResult, PostgisMigrationRunResult,
    PostgisStatusSummary,
};
use crate::storage::snapshot::{build_state_snapshot, ExportStateOptions, StateSnapshot};
use crate::storage::sqlite::{SqliteRepository, SqliteStatusInfo};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StorageBackendKind {
    Sqlite,
    Postgis,
}

impl StorageBackendKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Sqlite => "sqlite",
            Self::Postgis => "postgis",
        }
    }
}

/// Contrato de repositorio dual-backend para leitura padronizada de dominio.
pub trait StorageRepository: Send + Sync {
    fn backend_kind(&self) -> StorageBackendKind;
    fn list_properties(&self) -> Result<Vec<PropertyOut>, String>;
    fn list_parcels(&self, property_id: Option<&str>) -> Result<Vec<Parcel>, String>;
}

impl StorageRepository for SqliteRepository {
    fn backend_kind(&self) -> StorageBackendKind {
        StorageBackendKind::Sqlite
    }

    fn list_properties(&self) -> Result<Vec<PropertyOut>, String> {
        SqliteRepository::list_properties(self)
    }

    fn list_parcels(&self, property_id: Option<&str>) -> Result<Vec<Parcel>, String> {
        SqliteRepository::list_parcels(self, property_id)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct StorageStatusReport {
    pub configured_mode: String,
    pub active_backend: StorageBackendKind,
    pub dual_backend_ready: bool,
    pub sqlite: SqliteStatusInfo,
    pub postgis: PostgisStatusSummary,
    pub export_endpoint: &'static str,
    pub check_endpoint: &'static str,
    pub migrate_endpoint: &'static str,
}

#[derive(Clone)]
pub struct StorageManager {
    configured_mode: String,
    active_backend: StorageBackendKind,
    sqlite: SqliteRepository,
    postgis: PostgisAdapter,
}

impl StorageManager {
    pub fn new(db: Database, cfg: &AppConfig) -> Self {
        let sqlite = SqliteRepository::new(db, cfg.db_path.clone());
        let postgis = PostgisAdapter::new(cfg.database_url.clone(), cfg.migrations_dir.clone());
        let configured_mode = cfg.storage_backend.clone();

        // SQLite embarcado e sempre o backend operacional padrao garantido;
        // o modo "postgis"/"postgres" ativa o adaptador PostGIS como alvo primario de sincronizacao/migracao.
        let active_backend = if matches!(configured_mode.as_str(), "postgis" | "postgres")
            && postgis.is_configured()
        {
            StorageBackendKind::Postgis
        } else {
            StorageBackendKind::Sqlite
        };

        Self {
            configured_mode,
            active_backend,
            sqlite,
            postgis,
        }
    }

    pub fn active_backend(&self) -> StorageBackendKind {
        self.active_backend
    }

    pub fn sqlite(&self) -> &SqliteRepository {
        &self.sqlite
    }

    pub fn postgis(&self) -> &PostgisAdapter {
        &self.postgis
    }

    pub fn status(&self) -> Result<StorageStatusReport, String> {
        let sqlite = self.sqlite.status()?;
        let postgis = self.postgis.status_summary();
        Ok(StorageStatusReport {
            configured_mode: self.configured_mode.clone(),
            active_backend: self.active_backend,
            dual_backend_ready: postgis.migration_plan.statements_count > 0,
            sqlite,
            postgis,
            export_endpoint: "/api/v1/admin/export-state",
            check_endpoint: "/api/v1/admin/storage/postgis/check",
            migrate_endpoint: "/api/v1/admin/storage/postgis/migrate",
        })
    }

    pub async fn check_postgis(
        &self,
        override_dsn: Option<&str>,
        timeout_ms: Option<u64>,
    ) -> Result<PostgisCheckResult, String> {
        self.postgis.check_connectivity(override_dsn, timeout_ms).await
    }

    pub async fn run_postgis_migrations(
        &self,
        override_dsn: Option<&str>,
        dry_run: bool,
        force: bool,
        timeout_ms: Option<u64>,
    ) -> Result<PostgisMigrationRunResult, MigrationError> {
        self.postgis
            .run_migrations(override_dsn, dry_run, force, timeout_ms)
            .await
    }

    pub fn export_full_state(&self, opts: &ExportStateOptions) -> Result<StateSnapshot, String> {
        build_state_snapshot(&self.sqlite, self.active_backend.as_str(), opts)
    }
}
