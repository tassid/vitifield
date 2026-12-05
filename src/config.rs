use std::env;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub host: String,
    pub port: u16,
    pub db_path: PathBuf,
    pub storage_backend: String,
    pub database_url: Option<String>,
    pub migrations_dir: PathBuf,
    pub frontend_dir: PathBuf,
    pub onnx_model_path: PathBuf,
    pub onnx_dylib_path: Option<PathBuf>,
    pub onnx_conf_threshold: f32,
    pub onnx_iou_threshold: f32,
    pub jwt_secret: String,
    pub iot_api_key: String,
    pub alert_webhook_url: Option<String>,
    pub default_lat: f64,
    pub default_lon: f64,
    pub default_altitude_m: i32,
    pub open_meteo_url: String,
    pub open_meteo_archive_url: String,
    pub copernicus_stac_url: String,
    pub llm_provider: String,
    pub ollama_url: String,
    pub ollama_model: String,
    pub openai_base_url: Option<String>,
    pub openai_api_key: Option<String>,
    pub openai_model: String,
}

impl AppConfig {
    pub fn from_env() -> Self {
        let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let database_url = env::var("DATABASE_URL")
            .or_else(|_| env::var("VITIFIELD_DATABASE_URL"))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let storage_backend = env::var("VITIFIELD_STORAGE_BACKEND")
            .ok()
            .map(|s| s.trim().to_lowercase())
            .filter(|s| matches!(s.as_str(), "sqlite" | "postgis" | "postgres" | "auto"))
            .unwrap_or_else(|| "sqlite".to_string());

        Self {
            host: env::var("VITIFIELD_HOST").unwrap_or_else(|_| "0.0.0.0".to_string()),
            port: env::var("VITIFIELD_PORT")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(8080),
            db_path: env::var("VITIFIELD_DB_PATH")
                .map(PathBuf::from)
                .unwrap_or_else(|_| cwd.join("data").join("vitifield_rs.db")),
            storage_backend,
            database_url,
            migrations_dir: env::var("VITIFIELD_MIGRATIONS_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|_| cwd.join("infra").join("migrations")),
            frontend_dir: env::var("VITIFIELD_FRONTEND_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|_| cwd.join("frontend")),
            onnx_model_path: env::var("VITIFIELD_ONNX_MODEL")
                .map(PathBuf::from)
                .unwrap_or_else(|_| cwd.join("models").join("vitifield_wgisd.onnx")),
            onnx_dylib_path: env::var("ORT_DYLIB_PATH")
                .or_else(|_| env::var("VITIFIELD_ORT_DYLIB_PATH"))
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .map(PathBuf::from),
            onnx_conf_threshold: env::var("VITIFIELD_ONNX_CONF")
                .ok()
                .and_then(|v| v.parse::<f32>().ok())
                .map(|v| v.clamp(0.05, 0.95))
                .unwrap_or(0.25),
            onnx_iou_threshold: env::var("VITIFIELD_ONNX_IOU")
                .ok()
                .and_then(|v| v.parse::<f32>().ok())
                .map(|v| v.clamp(0.05, 0.95))
                .unwrap_or(0.45),
            jwt_secret: env::var("VITIFIELD_JWT_SECRET")
                .unwrap_or_else(|_| "vitifield_dev_jwt_secret_change_in_oci_prod_2026".to_string()),
            iot_api_key: env::var("VITIFIELD_IOT_API_KEY")
                .unwrap_or_else(|_| "vf_iot_demo_key_2026".to_string()),
            alert_webhook_url: env::var("VITIFIELD_ALERT_WEBHOOK_URL").ok().filter(|s| !s.trim().is_empty()),
            default_lat: env::var("VITIFIELD_LAT")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(-28.514),
            default_lon: env::var("VITIFIELD_LON")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(-50.882),
            default_altitude_m: env::var("VITIFIELD_ALTITUDE_M")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(970),
            open_meteo_url: env::var("OPEN_METEO_URL")
                .unwrap_or_else(|_| "https://api.open-meteo.com/v1/forecast".to_string()),
            open_meteo_archive_url: env::var("OPEN_METEO_ARCHIVE_URL")
                .unwrap_or_else(|_| "https://archive-api.open-meteo.com/v1/archive".to_string()),
            copernicus_stac_url: env::var("COPERNICUS_STAC_URL")
                .unwrap_or_else(|_| "https://stac.dataspace.copernicus.eu/v1/search".to_string()),
            llm_provider: env::var("VITIFIELD_LLM_PROVIDER")
                .ok()
                .map(|s| s.trim().to_lowercase())
                .filter(|s| matches!(s.as_str(), "auto" | "ollama" | "openai" | "local_router"))
                .unwrap_or_else(|| "auto".to_string()),
            ollama_url: env::var("OLLAMA_URL")
                .unwrap_or_else(|_| "http://127.0.0.1:11434".to_string()),
            ollama_model: env::var("OLLAMA_MODEL")
                .unwrap_or_else(|_| "qwen2.5:7b".to_string()),
            openai_base_url: env::var("VITIFIELD_LLM_URL")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            openai_api_key: env::var("VITIFIELD_LLM_API_KEY")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            openai_model: env::var("VITIFIELD_LLM_MODEL")
                .unwrap_or_else(|_| "gpt-4o-mini".to_string()),
        }
    }
}
