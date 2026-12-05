//! Extensoes do planejador ReAct do Copiloto IA (Sprints AI-9+).

use serde_json::Value;

/// Passos extras (ferramenta, argumentos, pensamento) acrescentados ao plano inicial do Copiloto.
pub fn extra_plan_steps(_norm: &str, _parcel_id_opt: Option<&str>) -> Vec<(String, Value, String)> {
    Vec::new()
}
