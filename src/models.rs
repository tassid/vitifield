use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Parcel {
    pub id: String,
    #[serde(default = "default_property_id")]
    pub property_id: String,
    pub code: String,
    pub name: String,
    pub crop_type: String, // "uva" | "maca"
    pub cultivar: String,
    pub area_ha: f64,
    pub altitude_m: i32,
    pub training_system: String,
    pub chilling_hours_req: i32,
    pub ndvi_current: f64,
    pub ndre_current: f64,
    pub disease_pct: f64,
    pub clusters_3d_est: i64,
    pub estimated_yield_t_ha: f64,
    pub maturity_stage: i32,
    pub maturity_total_stages: i32,
    pub recommended_action: String,
    pub geometry: Value,
    pub bbox: Vec<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ParcelCreateIn {
    pub id: Option<String>,
    pub property_id: Option<String>,
    pub code: String,
    pub name: String,
    pub crop_type: String, // "uva" | "maca"
    pub cultivar: String,
    pub area_ha: f64,
    #[serde(default = "default_alt")]
    pub altitude_m: i32,
    #[serde(default = "default_training")]
    pub training_system: String,
    #[serde(default = "default_chilling")]
    pub chilling_hours_req: i32,
    #[serde(default = "default_ndvi")]
    pub ndvi_current: f64,
    #[serde(default = "default_ndre")]
    pub ndre_current: f64,
    #[serde(default)]
    pub disease_pct: f64,
    #[serde(default = "default_clusters")]
    pub clusters_3d_est: i64,
    #[serde(default = "default_yield")]
    pub estimated_yield_t_ha: f64,
    #[serde(default = "default_mat")]
    pub maturity_stage: i32,
    #[serde(default = "default_action")]
    pub recommended_action: String,
    pub geometry: Option<Value>,
    pub bbox: Option<Vec<f64>>,
}

pub fn default_property_id() -> String { "prop-vacaria-01".into() }
fn default_alt() -> i32 { 970 }
fn default_training() -> String { "Espaldeira vertical (VSP)".into() }
fn default_chilling() -> i32 { 300 }
fn default_ndvi() -> f64 { 0.65 }
fn default_ndre() -> f64 { 0.48 }
fn default_clusters() -> i64 { 12000 }
fn default_yield() -> f64 { 9.0 }
fn default_mat() -> i32 { 3 }
fn default_action() -> String { "Monitoramento inicial ativo.".into() }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IoTReadingIn {
    pub parcel_id: String,
    pub temperature_c: f64,
    pub relative_humidity_pct: f64,
    pub soil_moisture_pct: f64,
    #[serde(default)]
    pub leaf_wetness_hours: f64,
    #[serde(default)]
    pub precipitation_mm: f64,
    #[serde(default = "default_iot_source")]
    pub source: String,
}

fn default_iot_source() -> String {
    "estacao_propria_esp32".to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IoTReadingOut {
    pub id: i64,
    pub parcel_id: String,
    pub recorded_at: String,
    pub temperature_c: f64,
    pub relative_humidity_pct: f64,
    pub soil_moisture_pct: f64,
    pub leaf_wetness_hours: f64,
    pub precipitation_mm: f64,
    pub source: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AlertOut {
    pub id: i64,
    pub parcel_id: String,
    pub category: String,  // "geada" | "mildio" | "sarna" | "hidrico"
    pub severity: String,  // "critico" | "alto" | "moderado"
    pub title: String,
    pub message: String,
    pub created_at: String,
    pub resolved: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FieldLogIn {
    pub parcel_id: String,
    pub operation_type: String, // "pulverizacao" | "irrigacao" | "poda" | "raleio" | "colheita"
    pub product_name: String,
    #[serde(default)]
    pub dose_per_ha: f64,
    #[serde(default = "def_unit")]
    pub unit: String,
    #[serde(default)]
    pub cost_brl_ha: f64,
    #[serde(default)]
    pub phi_days: i64, // Periodo de carencia antes da colheita (dias)
    #[serde(default)]
    pub notes: String,
}

fn def_unit() -> String { "L/ha".into() }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FieldLogOut {
    pub id: i64,
    pub parcel_id: String,
    pub operation_type: String,
    pub product_name: String,
    pub dose_per_ha: f64,
    pub unit: String,
    pub cost_brl_ha: f64,
    pub phi_days: i64,
    pub operator_email: String,
    pub notes: String,
    pub performed_at: String,
    pub harvest_safe_after: String,
    pub phi_active: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RegisterRequest {
    pub email: String,
    pub name: String,
    pub password: String,
    #[serde(default = "default_role")]
    pub role: String,
}

fn default_role() -> String { "produtor".into() }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UserRecord {
    pub id: i64,
    pub email: String,
    pub name: String,
    pub role: String,
    pub password_salt: String,
    pub password_hash: String,
    pub created_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OptimizerRequest {
    #[serde(default = "default_priority")]
    pub priority: String,
    pub parcel_ids: Option<Vec<String>>,
}

fn default_priority() -> String {
    "balanced".to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JsonRpcRequest {
    pub jsonrpc: Option<String>,
    pub id: Option<Value>,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<Value>,
}

// --- Sprint 4 (v5.3.0): Multi-Propriedade, Chaves IoT SHA-256 e Trilha de Auditoria ---

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PropertyOut {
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
    pub created_at: String,
    pub updated_at: String,
    pub parcels_count: usize,
    pub parcels_area_ha: f64,
    pub active_iot_keys_count: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PropertyCreateIn {
    pub id: Option<String>,
    pub code: String,
    pub name: String,
    #[serde(default = "default_prop_region")]
    pub region: String,
    pub municipality: String,
    #[serde(default = "default_state_code")]
    pub state_code: String,
    #[serde(default = "default_alt")]
    pub altitude_avg_m: i32,
    #[serde(default = "default_lat")]
    pub center_lat: f64,
    #[serde(default = "default_lon")]
    pub center_lon: f64,
    pub total_area_ha: f64,
    #[serde(default = "default_owner_name")]
    pub owner_name: String,
    #[serde(default)]
    pub car_code: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PropertyUpdateIn {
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

fn default_prop_region() -> String { "Campos de Cima da Serra".into() }
fn default_state_code() -> String { "RS".into() }
fn default_lat() -> f64 { -28.514 }
fn default_lon() -> f64 { -50.882 }
fn default_owner_name() -> String { "Produtor Independente".into() }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IoTApiKeyCreateIn {
    pub name: String,
    pub station_id: String,
    #[serde(default = "default_property_id")]
    pub property_id: String,
    pub parcel_id: Option<String>,
    #[serde(default = "default_iot_scopes")]
    pub scopes: String,
    pub expires_in_days: Option<i64>,
}

fn default_iot_scopes() -> String { "iot:write,lorawan:write".into() }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IoTApiKeyOut {
    pub id: i64,
    pub name: String,
    pub station_id: String,
    pub property_id: String,
    pub parcel_id: Option<String>,
    pub key_prefix: String,
    pub scopes: String,
    pub created_by: String,
    pub created_at: String,
    pub last_used_at: Option<String>,
    pub usage_count: i64,
    pub expires_at: Option<String>,
    pub revoked: bool,
    pub revoked_at: Option<String>,
    pub revoked_by: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IoTApiKeyCreatedOut {
    pub api_key: String,
    pub warning: String,
    pub key: IoTApiKeyOut,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AuditLogOut {
    pub id: i64,
    pub occurred_at: String,
    pub actor_email: String,
    pub actor_role: String,
    pub method: String,
    pub path: String,
    pub action: String,
    pub resource_type: String,
    pub resource_id: String,
    pub status_code: i32,
    pub client_ip: String,
    pub summary: String,
    pub metadata: Value,
    pub entry_hash: String,
}

// --- Sprint 5 (v5.4.0): Storage Dual-Backend (SQLite / PostGIS) & Exportacao de Estado ---

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SanitizedUserOut {
    pub id: i64,
    pub email: String,
    pub name: String,
    pub role: String,
    pub created_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VisionLogOut {
    pub id: i64,
    pub parcel_id: String,
    pub analyzed_at: String,
    pub engine: String,
    pub clusters_detected: i64,
    pub lesion_pct: f64,
    pub elapsed_ms: f64,
    #[serde(default)]
    pub cultivar: String,
    #[serde(default = "default_plants_in_frame")]
    pub plants_in_frame: f64,
    #[serde(default)]
    pub clusters_per_plant: f64,
    #[serde(default)]
    pub kg_per_plant: f64,
    #[serde(default)]
    pub estimated_yield_t_ha: f64,
    #[serde(default)]
    pub canopy_severity_pct: f64,
    #[serde(default = "default_hb_grade")]
    pub horsfall_barratt_grade: u8,
    #[serde(default = "default_hb_label")]
    pub horsfall_barratt_label: String,
    #[serde(default = "default_severity_class")]
    pub severity_class: String,
    #[serde(default)]
    pub canopy_coverage_pct: f64,
    #[serde(default)]
    pub lesion_spots_detected: i64,
    #[serde(default)]
    pub execution_provider: String,
}

fn default_plants_in_frame() -> f64 { 1.0 }
fn default_hb_grade() -> u8 { 1 }
fn default_hb_label() -> String { "0% (Sadio)".into() }
fn default_severity_class() -> String { "sadio".into() }

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PostgisCheckRequest {
    pub database_url: Option<String>,
    pub timeout_ms: Option<u64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PostgisMigrateRequest {
    pub database_url: Option<String>,
    #[serde(default)]
    pub dry_run: bool,
    #[serde(default)]
    pub force: bool,
    pub timeout_ms: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CopilotChatRequest {
    pub message: String,
    pub session_id: Option<String>,
    pub parcel_id: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
    #[serde(default)]
    pub max_steps: Option<usize>,
    #[serde(default)]
    pub offline: Option<bool>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CopilotToolTrace {
    pub name: String,
    pub ok: bool,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thought: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CopilotEvidenceMetric {
    pub label: String,
    pub value: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CopilotEvidenceCard {
    pub id: String,
    pub step: usize,
    pub tool_name: String,
    pub category: String,
    pub title: String,
    pub status: String,
    pub summary: String,
    pub metrics: Vec<CopilotEvidenceMetric>,
    pub duration_ms: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CopilotReactStep {
    pub step: usize,
    pub phase: String,
    pub thought: String,
    pub tool_name: String,
    pub arguments: Value,
    pub ok: bool,
    pub observation: String,
    pub duration_ms: f64,
    pub evidence: CopilotEvidenceCard,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CopilotDecisionVerdict {
    pub verdict: String,
    pub headline: String,
    pub parcel_id: String,
    pub blockers: Vec<String>,
    pub cautions: Vec<String>,
    pub recommended_window: Option<String>,
    pub confidence_pct: u8,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CopilotReactTracePayload {
    #[serde(default)]
    pub react_steps: Vec<CopilotReactStep>,
    #[serde(default)]
    pub evidence_cards: Vec<CopilotEvidenceCard>,
    #[serde(default)]
    pub decision: Option<CopilotDecisionVerdict>,
    #[serde(default)]
    pub chained_followups: usize,
    /// Sprint AI-9: citacoes RAG BM25 usadas para fundamentar a resposta
    #[serde(default)]
    pub citations: Vec<Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CopilotChatResponse {
    pub session_id: String,
    pub reply: String,
    pub provider_used: String,
    pub model_used: String,
    pub elapsed_ms: f64,
    pub tools_executed: Vec<CopilotToolTrace>,
    #[serde(default)]
    pub react_steps: Vec<CopilotReactStep>,
    #[serde(default)]
    pub evidence_cards: Vec<CopilotEvidenceCard>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<CopilotDecisionVerdict>,
    #[serde(default)]
    pub chained_followups: usize,
    /// Sprint AI-9: citacoes RAG BM25 usadas para fundamentar a resposta
    #[serde(default)]
    pub citations: Vec<Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CopilotMessageOut {
    pub id: i64,
    pub session_id: String,
    pub role: String,
    pub content: String,
    pub provider: String,
    pub model: String,
    pub tools_used: Vec<CopilotToolTrace>,
    #[serde(default)]
    pub react_steps: Vec<CopilotReactStep>,
    #[serde(default)]
    pub evidence_cards: Vec<CopilotEvidenceCard>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<CopilotDecisionVerdict>,
    #[serde(default)]
    pub chained_followups: usize,
    pub elapsed_ms: f64,
    pub created_at: String,
}
