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
        "<p class=\"muted\">Sem leituras recentes de estação IoT para esta parcela.</p>".to_string()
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
  <title>Relatório Agronômico · {name}</title>
  <link rel="preconnect" href="https://fonts.googleapis.com" />
  <link rel="preconnect" href="https://fonts.gstatic.com" crossorigin />
  <link href="https://fonts.googleapis.com/css2?family=IBM+Plex+Mono:wght@400;500&family=IBM+Plex+Sans:wght@400;500;600&display=swap" rel="stylesheet" />
  <style>
    * {{ box-sizing: border-box; }}
    body {{ font-family: "IBM Plex Sans", -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif; color:#161616; background:#f4f4f4; margin:0; padding:0 0 48px; line-height:1.48; }}
    header {{ background:#161616; color:#f4f4f4; padding:18px 28px; margin-bottom:24px; display:flex; justify-content:space-between; align-items:center; flex-wrap:wrap; gap:12px; border-bottom:2px solid #0f62fe; }}
    h1 {{ margin:0; font-size:1.35rem; font-weight:600; color:#ffffff; }}
    .meta {{ color:#c6c6c6; font-size:0.84rem; margin-top:4px; }}
    .btn-print {{ background:#0f62fe; color:#fff; border:none; border-radius:0; padding:10px 16px; cursor:pointer; font-family:inherit; font-size:0.875rem; font-weight:500; }}
    .btn-print:hover {{ background:#0353e9; }}
    .doc-body {{ max-width:900px; margin:0 auto; padding:0 24px; }}
    section {{ background:#ffffff; border:1px solid #e0e0e0; padding:18px 20px; margin-bottom:16px; }}
    h2 {{ font-size:1rem; font-weight:600; color:#161616; border-bottom:1px solid #e0e0e0; padding-bottom:8px; margin:0 0 14px; }}
    .kpi-band {{ display:grid; grid-template-columns:repeat(auto-fit,minmax(160px,1fr)); gap:10px; }}
    .kpi {{ background:#f4f4f4; border:1px solid #e0e0e0; border-top:2px solid #0f62fe; padding:10px 12px; }}
    .kpi span {{ display:block; font-size:0.72rem; color:#525252; text-transform:uppercase; letter-spacing:0.04em; }}
    .kpi strong {{ font-family:"IBM Plex Mono", monospace; font-size:1.02rem; color:#161616; display:block; margin-top:4px; }}
    .alert {{ border-left:3px solid #b28600; background:#fcf4d6; padding:10px 12px; margin-bottom:8px; font-size:0.88rem; }}
    .alert.critico {{ border-left-color:#da1e28; background:#fff1f1; }}
    .iot-row {{ font-family:"IBM Plex Mono", monospace; font-size:0.8rem; padding:7px 0; border-bottom:1px solid #e0e0e0; }}
    .muted {{ color:#525252; font-size:0.88rem; }}
    @media print {{ .btn-print {{ display:none; }} body {{ background:#ffffff; }} section {{ break-inside:avoid; }} }}
  </style>
</head>
<body>
  <header>
    <div>
      <h1>Relatório agronômico · {name}</h1>
      <div class="meta">Código {code} · Cultura: {crop} ({cultivar}) · Gerado em {now} · VitiField Pro v{ver}</div>
    </div>
    <button class="btn-print" onclick="window.print()">Imprimir / Salvar PDF</button>
  </header>

  <div class="doc-body">
  <section>
    <h2>1. Caracterização do talhão e estimativa de safra</h2>
    <div class="kpi-band">
      <div class="kpi"><span>Área / Altitude</span><strong>{area:.1} ha · {alt} m</strong></div>
      <div class="kpi"><span>Vigor espectral</span><strong>NDVI {ndvi:.2} · NDRE {ndre:.2}</strong></div>
      <div class="kpi"><span>Sanidade foliar</span><strong>{disease:.1}% sintomas</strong></div>
      <div class="kpi"><span>Estimativa 3D</span><strong>{clusters} cachos · {yield_t:.1} t/ha</strong></div>
      <div class="kpi"><span>Exigência de frio</span><strong>{chill} HF (≤ 7,2 °C)</strong></div>
      <div class="kpi"><span>Maturação</span><strong>Estágio {mat}/{mat_tot}</strong></div>
    </div>
    <p><strong>Sistema de condução:</strong> {training}. <strong>Recomendação operacional:</strong> {action}</p>
  </section>

  <section>
    <h2>2. Prescrição em taxa variável (VRA)</h2>
    <p>A prescrição calculada para esta parcela indica calda de pulverização de <strong>{spray:.0} L/ha</strong>, lâmina de irrigação complementar de <strong>{irr:.1} mm</strong> e classificação de colheita seletiva em <strong>{lot}</strong>. O arquivo vetorial pronto para controlador de pulverizador pode ser baixado em <code>/api/v1/prescriptions/{id}/geojson</code>.</p>
  </section>

  <section>
    <h2>3. Alertas agronômicos ativos</h2>
    {alerts_html}
  </section>

  <section>
    <h2>4. Últimas leituras de sensores em campo</h2>
    {iot_html}
  </section>
  </div>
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
