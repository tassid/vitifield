use std::fs;
use std::path::{Path, PathBuf};

use chrono::Utc;
use serde::Serialize;

use crate::db::Database;

#[derive(Clone, Debug, Serialize)]
pub struct BackupFileInfo {
    pub filename: String,
    pub size_bytes: u64,
    pub created_at: String,
    pub path: String,
}

pub fn backups_dir_for(db_path: &Path) -> PathBuf {
    db_path
        .parent()
        .map(|p| p.join("backups"))
        .unwrap_or_else(|| PathBuf::from("./data/backups"))
}

pub fn create_snapshot(db: &Database, db_path: &Path) -> Result<BackupFileInfo, String> {
    let dir = backups_dir_for(db_path);
    fs::create_dir_all(&dir).map_err(|e| format!("Falha ao criar pasta de backups: {e}"))?;
    let stamp = Utc::now().format("%Y%m%d_%H%M%S_%3f");
    let filename = format!("vitifield_backup_{stamp}.db");
    let target = dir.join(&filename);

    db.vacuum_into(&target)?;

    let size_bytes = fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
    Ok(BackupFileInfo {
        filename,
        size_bytes,
        created_at: Utc::now().to_rfc3339(),
        path: target.to_string_lossy().to_string(),
    })
}

pub fn list_snapshots(db_path: &Path) -> Result<Vec<BackupFileInfo>, String> {
    let dir = backups_dir_for(db_path);
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    let entries = fs::read_dir(&dir).map_err(|e| format!("Falha lendo diretorio de backups: {e}"))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("db") {
            continue;
        }
        let meta = entry.metadata().ok();
        let size_bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let modified = meta
            .and_then(|m| m.modified().ok())
            .map(|t| chrono::DateTime::<Utc>::from(t).to_rfc3339())
            .unwrap_or_default();
        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            out.push(BackupFileInfo {
                filename: name.to_string(),
                size_bytes,
                created_at: modified,
                path: path.to_string_lossy().to_string(),
            });
        }
    }
    out.sort_by(|a, b| b.filename.cmp(&a.filename));
    Ok(out)
}
