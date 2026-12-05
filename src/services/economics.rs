use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::models::Parcel;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct EconomicsRequest {
    pub parcel_id: Option<String>,
    /// Preco de venda da uva vinifera (R$/kg) — padrao de referencia ilustrativo R$ 5,80/kg
    #[serde(default = "def_grape_price")]
    pub grape_price_brl_kg: f64,
    /// Preco de venda da maca (R$/kg) — padrao de referencia ilustrativo R$ 3,20/kg
    #[serde(default = "def_apple_price")]
    pub apple_price_brl_kg: f64,
    /// Custo convencional anual de pulverizacao + defensivos (R$/ha)
    #[serde(default = "def_spray_cost")]
    pub conventional_spray_cost_brl_ha: f64,
    /// Numero de estacoes ESP32 instaladas (custo unitario estimado R$ 439,00)
    #[serde(default = "def_nodes")]
    pub esp32_nodes_count: usize,
    /// Reducao estimada de perdas fitossanitarias/geada com alerta antecipado (%)
    #[serde(default = "def_loss_avoided")]
    pub avoided_loss_pct: f64,
}

fn def_grape_price() -> f64 { 5.80 }
fn def_apple_price() -> f64 { 3.20 }
fn def_spray_cost() -> f64 { 4200.0 }
fn def_nodes() -> usize { 2 }
fn def_loss_avoided() -> f64 { 6.5 }

pub fn simulate_economics(parcels: &[Parcel], req: &EconomicsRequest) -> Value {
    let selected: Vec<&Parcel> = if let Some(pid) = &req.parcel_id {
        parcels.iter().filter(|p| &p.id == pid).collect()
    } else {
        parcels.iter().collect()
    };

    let mut total_area_ha = 0.0;
    let mut total_gross_revenue_brl = 0.0;
    let mut total_vra_savings_brl = 0.0;
    let mut total_avoided_loss_brl = 0.0;
    let mut details = Vec::new();

    for p in &selected {
        let price_kg = if p.crop_type == "maca" {
            req.apple_price_brl_kg
        } else {
            req.grape_price_brl_kg
        };
        let total_kg = p.area_ha * p.estimated_yield_t_ha * 1000.0;
        let gross_rev = total_kg * price_kg;

        // Economia de calda VRA proporcional as subzonas saudaveis (entre 14% e 30%)
        let vra_savings_pct = (30.0 - p.disease_pct * 1.1).clamp(14.0, 30.0);
        let vra_savings_brl = p.area_ha * req.conventional_spray_cost_brl_ha * (vra_savings_pct / 100.0);

        // Perda evitada por alertas antecipados de geada/mildio/sarna
        let avoided_loss_brl = gross_rev * (req.avoided_loss_pct.clamp(0.0, 30.0) / 100.0);

        total_area_ha += p.area_ha;
        total_gross_revenue_brl += gross_rev;
        total_vra_savings_brl += vra_savings_brl;
        total_avoided_loss_brl += avoided_loss_brl;

        details.push(json!({
            "parcel_id": p.id,
            "parcel_name": p.name,
            "crop_type": p.crop_type,
            "area_ha": p.area_ha,
            "estimated_production_kg": total_kg.round(),
            "gross_revenue_brl": (gross_rev * 100.0).round() / 100.0,
            "vra_spray_savings_pct": (vra_savings_pct * 10.0).round() / 10.0,
            "vra_spray_savings_brl": (vra_savings_brl * 100.0).round() / 100.0,
            "avoided_loss_brl": (avoided_loss_brl * 100.0).round() / 100.0
        }));
    }

    let hardware_capex_brl = (req.esp32_nodes_count as f64) * 439.0;
    let cloud_opex_annual_brl = 0.0; // Oracle Cloud Always Free (Ampere A1 2 OCPU / 12 GB RAM)
    let total_annual_benefit_brl = total_vra_savings_brl + total_avoided_loss_brl;
    let net_first_year_gain_brl = total_annual_benefit_brl - hardware_capex_brl - cloud_opex_annual_brl;
    let payback_days = if total_annual_benefit_brl > 0.0 {
        ((hardware_capex_brl / total_annual_benefit_brl) * 365.0).round()
    } else {
        0.0
    };
    let roi_pct = if hardware_capex_brl > 0.0 {
        ((net_first_year_gain_brl / hardware_capex_brl) * 100.0).round()
    } else {
        0.0
    };

    json!({
        "model_note": "Simulacao ilustrativa parametrizavel baseada nos dados das parcelas, economia VRA de calda e custo BOM ESP32 (~R$ 439/no) com hospedagem OCI Always Free (R$ 0/mes).",
        "summary": {
            "parcels_evaluated": selected.len(),
            "total_area_ha": (total_area_ha * 100.0).round() / 100.0,
            "total_gross_revenue_brl": (total_gross_revenue_brl * 100.0).round() / 100.0,
            "vra_input_savings_brl": (total_vra_savings_brl * 100.0).round() / 100.0,
            "avoided_climate_disease_loss_brl": (total_avoided_loss_brl * 100.0).round() / 100.0,
            "total_annual_benefit_brl": (total_annual_benefit_brl * 100.0).round() / 100.0,
            "hardware_capex_esp32_brl": hardware_capex_brl,
            "cloud_opex_oci_always_free_brl": cloud_opex_annual_brl,
            "net_first_year_gain_brl": (net_first_year_gain_brl * 100.0).round() / 100.0,
            "estimated_payback_days": payback_days,
            "first_year_roi_pct": roi_pct
        },
        "parcels": details
    })
}
