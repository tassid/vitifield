use crate::models::Parcel;
use crate::services::prescription;

fn esc_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Exporta prescricao VRA da parcela em formato KML 2.2 compativel com Google Earth Pro,
/// QGIS e aplicativos de campo Android/iOS.
pub fn build_prescription_kml(parcel: &Parcel) -> String {
    let fc = prescription::build_variable_rate_geojson(parcel);
    let mut placemarks = String::new();

    if let Some(features) = fc.get("features").and_then(|f| f.as_array()) {
        for (idx, feat) in features.iter().enumerate() {
            let props = &feat["properties"];
            let zone_name = props["zone_label"]
                .as_str()
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("Zona {}", idx + 1));
            let spray = props["spray_prescription_l_ha"].as_f64().unwrap_or(0.0);
            let irr = props["irrigation_mm"].as_f64().unwrap_or(0.0);
            let lot = props["harvest_lot"].as_str().unwrap_or("Padrao");
            let ndvi = props["ndvi_zone"].as_f64().unwrap_or(parcel.ndvi_current);

            // Cor KML em formato AABBGGRR (alpha + azul + verde + vermelho)
            let style_id = if spray >= 340.0 {
                "zonaAlta"
            } else if spray >= 240.0 {
                "zonaMedia"
            } else {
                "zonaBaixa"
            };

            let mut coord_str = String::new();
            if let Some(rings) = feat["geometry"]["coordinates"].as_array() {
                if let Some(outer) = rings.first().and_then(|r| r.as_array()) {
                    for pt in outer {
                        if let Some(pair) = pt.as_array() {
                            if pair.len() >= 2 {
                                let lon = pair[0].as_f64().unwrap_or(0.0);
                                let lat = pair[1].as_f64().unwrap_or(0.0);
                                coord_str.push_str(&format!("{lon:.6},{lat:.6},0 "));
                            }
                        }
                    }
                }
            }

            placemarks.push_str(&format!(
                r#"    <Placemark>
      <name>{zname} — {spray:.0} L/ha</name>
      <description><![CDATA[
        <b>Parcela:</b> {pname} ({pcode})<br/>
        <b>Cultivar:</b> {cult}<br/>
        <b>NDVI Zona:</b> {ndvi:.2}<br/>
        <b>Pulverizacao VRA:</b> {spray:.0} L/ha<br/>
        <b>Irrigacao:</b> {irr:.1} mm<br/>
        <b>Lote Colheita:</b> {lot}
      ]]></description>
      <styleUrl>#{style}</styleUrl>
      <Polygon>
        <outerBoundaryIs><LinearRing><coordinates>{coords}</coordinates></LinearRing></outerBoundaryIs>
      </Polygon>
    </Placemark>
"#,
                zname = esc_xml(&zone_name),
                spray = spray,
                pname = esc_xml(&parcel.name),
                pcode = esc_xml(&parcel.code),
                cult = esc_xml(&parcel.cultivar),
                ndvi = ndvi,
                irr = irr,
                lot = esc_xml(lot),
                style = style_id,
                coords = coord_str.trim()
            ));
        }
    }

    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<kml xmlns="http://www.opengis.net/kml/2.2">
  <Document>
    <name>Prescricao VRA — {name} ({code})</name>
    <description>Mapa de taxa variavel gerado pelo VitiField Pro (Rust Native Engine)</description>
    <Style id="zonaAlta">
      <LineStyle><color>ff2a32d9</color><width>2</width></LineStyle>
      <PolyStyle><color>662a32d9</color></PolyStyle>
    </Style>
    <Style id="zonaMedia">
      <LineStyle><color>ff167ac9</color><width>2</width></LineStyle>
      <PolyStyle><color>66167ac9</color></PolyStyle>
    </Style>
    <Style id="zonaBaixa">
      <LineStyle><color>ff77a135</color><width>2</width></LineStyle>
      <PolyStyle><color>6677a135</color></PolyStyle>
    </Style>
{placemarks}  </Document>
</kml>
"#,
        name = esc_xml(&parcel.name),
        code = esc_xml(&parcel.code),
        placemarks = placemarks
    )
}
