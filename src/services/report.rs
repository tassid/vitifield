use chrono::Utc;

use crate::models::{AlertOut, IoTReadingOut, Parcel};
use crate::services::prescription;

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn render_parcel_report_html(
    parcel: &Parcel,
    readings: &[IoTReadingOut],
    alerts: &[AlertOut],
) -> String {
    let now = Utc::now().format("%d/%m/%Y %H:%M UTC").to_string();
    let fc = prescription::build_variable_rate_geojson(parcel);
    let spray_l_ha = fc["features"][0]["properties"]["spray_prescription_l_ha"]
        .as_f64()
        .unwrap_or(0.0);
    let irr_mm = fc["features"][0]["properties"]["irrigation_mm"]
        .as_f64()
        .unwrap_or(0.0);
    let harvest_lot = fc["features"][0]["properties"]["harvest_lot"]
        .as_str()
        .unwrap_or("Lote Padrao");

    let parcel_alerts: Vec<&AlertOut> = alerts.iter().filter(|a| a.parcel_id == parcel.id).collect();
    let parcel_iot: Vec<&IoTReadingOut> = readings.iter().filter(|r| r.parcel_id == parcel.id).take(10).collect();

    let alerts_html = if parcel_alerts.is_empty() {
        "<p class=\"muted\">Nenhum alerta agronomico ativo registrado para esta parcela.</p>".to_string()
    } else {
        parcel_alerts
            .iter()
            .map(|a| {
                format!(
                    "<div class=\"alert {}\"><strong>[{} · {}]</strong> {} — {}</div>",
                    esc(&a.severity),
                    esc(&a.severity.to_uppercase()),
                    esc(&a.category),
                    esc(&a.title),
                    esc(&a.message)
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };

    let iot_html = if parcel_iot.is_empty() {
        "<p class=\"muted\">Sem leituras recentes de estacao IoT para esta parcela.</p>".to_string()
    } else {
        parcel_iot
            .iter()
            .map(|r| {
                format!(
                    "<div class=\"iot-row\"><span>{}</span> · Temp: <strong>{:.1} °C</strong> · UR: <strong>{:.0}%</strong> · Solo: <strong>{:.1}%</strong> · Molhamento: <strong>{:.1} h</strong> · Chuva: <strong>{:.1} mm</strong> ({})</div>",
                    esc(&r.recorded_at),
                    r.temperature_c,
                    r.relative_humidity_pct,
                    r.soil_moisture_pct,
                    r.leaf_wetness_hours,
                    r.precipitation_mm,
                    esc(&r.source)
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };

    format!(
        r##"<!DOCTYPE html>
<html lang="pt-BR">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>Dossie Agronomico — {name}</title>
  <style>
    body {{ font-family: Georgia, "Times New Roman", serif; color:#18201d; max-width:860px; margin:28px auto; padding:0 24px 48px; line-height:1.55; }}
    header {{ border-bottom:2px solid #1f5f46; padding-bottom:14px; margin-bottom:22px; display:flex; justify-content:space-between; align-items:flex-end; flex-wrap:wrap; gap:12px; }}
    h1 {{ margin:0; font-size:1.55rem; color:#133d2d; }}
    .meta {{ color:#4b5c54; font-size:0.88rem; font-family:system-ui,sans-serif; }}
    .btn-print {{ background:#1f5f46; color:#fff; border:none; border-radius:6px; padding:8px 14px; cursor:pointer; font-family:system-ui,sans-serif; font-size:0.88rem; }}
    section {{ margin-bottom:22px; }}
    h2 {{ font-size:1.08rem; color:#1f5f46; border-bottom:1px solid #d5dfd9; padding-bottom:4px; font-family:system-ui,sans-serif; }}
    .kpi-band {{ display:grid; grid-template-columns:repeat(auto-fit,minmax(160px,1fr)); gap:10px; font-family:system-ui,sans-serif; }}
    .kpi {{ background:#f4f7f5; border:1px solid #d5dfd9; border-radius:8px; padding:10px 12px; }}
    .kpi span {{ display:block; font-size:0.76rem; color:#54655d; text-transform:uppercase; }}
    .kpi strong {{ font-size:1.1rem; color:#132a21; }}
    .alert {{ border-left:4px solid #b45309; background:#fef7ec; padding:10px 12px; margin-bottom:8px; border-radius:4px; font-family:system-ui,sans-serif; font-size:0.9rem; }}
    .alert.critico {{ border-left-color:#b91c1c; background:#fef2f2; }}
    .iot-row {{ font-family:monospace; font-size:0.84rem; padding:6px 0; border-bottom:1px dashed #dce3df; }}
    .muted {{ color:#62726a; font-style:italic; }}
    @media print {{ .btn-print {{ display:none; }} body {{ margin:0; }} }}
  </style>
</head>
<body>
  <header>
    <div>
      <h1>Dossie Agronomico · {name}</h1>
      <div class="meta">Codigo {code} · Cultura: {crop} ({cultivar}) · Gerado em {now} · VitiField Pro v{ver}</div>
    </div>
    <button class="btn-print" onclick="window.print()">Imprimir / Salvar PDF</button>
  </header>

  <section>
    <h2>1. Caracterizacao do Talhao e Estimativa de Safra</h2>
    <div class="kpi-band">
      <div class="kpi"><span>Area / Altitude</span><strong>{area:.1} ha · {alt} m</strong></div>
      <div class="kpi"><span>Vigor Espectral</span><strong>NDVI {ndvi:.2} · NDRE {ndre:.2}</strong></div>
      <div class="kpi"><span>Sanidade Foliar</span><strong>{disease:.1}% sintomas</strong></div>
      <div class="kpi"><span>Estimativa 3D</span><strong>{clusters} cachos · {yield_t:.1} t/ha</strong></div>
      <div class="kpi"><span>Exigencia de Frio</span><strong>{chill} HF (<= 7,2 °C)</strong></div>
      <div class="kpi"><span>Maturacao</span><strong>Estagio {mat}/{mat_tot}</strong></div>
    </div>
    <p><strong>Sistema de conducao:</strong> {training}. <strong>Recomendacao operacional:</strong> {action}</p>
  </section>

  <section>
    <h2>2. Prescricao em Taxa Variavel (VRA · GeoJSON RFC 7946)</h2>
    <p>A prescricao calculada para esta parcela indica calda de pulverizacao de <strong>{spray:.0} L/ha</strong>, lamina de irrigacao complementar de <strong>{irr:.1} mm</strong> e classificacao de colheita seletiva em <strong>{lot}</strong>. O arquivo vetorial pronto para controlador de pulverizador pode ser baixado em <code>/api/v1/prescriptions/{id}/geojson</code>.</p>
  </section>

  <section>
    <h2>3. Alertas Agronomicos Ativos</h2>
    {alerts_html}
  </section>

  <section>
    <h2>4. Ultimas Leituras de Telemetria IoT (Estacao Propria ESP32)</h2>
    {iot_html}
  </section>
</body>
</html>"##,
        name = esc(&parcel.name),
        code = esc(&parcel.code),
        crop = esc(&parcel.crop_type),
        cultivar = esc(&parcel.cultivar),
        now = esc(&now),
        area = parcel.area_ha,
        alt = parcel.altitude_m,
        ndvi = parcel.ndvi_current,
        ndre = parcel.ndre_current,
        disease = parcel.disease_pct,
        clusters = parcel.clusters_3d_est,
        yield_t = parcel.estimated_yield_t_ha,
        chill = parcel.chilling_hours_req,
        mat = parcel.maturity_stage,
        mat_tot = parcel.maturity_total_stages,
        training = esc(&parcel.training_system),
        action = esc(&parcel.recommended_action),
        spray = spray_l_ha,
        irr = irr_mm,
        lot = esc(harvest_lot),
        id = esc(&parcel.id),
        alerts_html = alerts_html,
        iot_html = iot_html,
        ver = env!("CARGO_PKG_VERSION"),
    )
}

pub fn render_iot_csv(readings: &[IoTReadingOut]) -> String {
    let mut out = String::from(
        "id;parcel_id;recorded_at;temperature_c;relative_humidity_pct;soil_moisture_pct;leaf_wetness_hours;precipitation_mm;source\n",
    );
    for r in readings {
        out.push_str(&format!(
            "{};{};{};{:.2};{:.1};{:.1};{:.2};{:.2};{}\n",
            r.id,
            r.parcel_id,
            r.recorded_at,
            r.temperature_c,
            r.relative_humidity_pct,
            r.soil_moisture_pct,
            r.leaf_wetness_hours,
            r.precipitation_mm,
            r.source.replace(';', "_")
        ));
    }
    out
}
