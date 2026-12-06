import sys
from pathlib import Path

import plotly.express as px
import plotly.graph_objects as go
import streamlit as st

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import nucleo as N  # noqa: E402

N.configurar("Próximas safras")
st.title("Próximas safras")
ATE, COMPLETA = N.clima_ate()
st.markdown(
    f"Previsão com o clima registrado até {ATE} (atualizado todo mês).\n"
    "1. **Safra 2026**, colhida em março: o IBGE ainda não publicou o rendimento.\n"
    "2. **Safra 2027**, colheita em março de 2027: estimativa antecipada, só com o clima do inverno e da floração. "
    "Ela deve ser refeita quando houver o clima do verão.")

p = N.previsoes_recentes()
area = p["área (ha)"]
reg = lambda c: float((p[c] * area).sum() / area.sum())   # média regional ponderada pela área
med = reg("média 2001-2025 (t/ha)")
a, b, c = st.columns(3)
a.metric("Média de 2001 a 2025", f"{N.br(med)} t/ha", "média da região, pesada pela área", delta_color="off", delta_arrow="off")
b.metric("Safra 2026", f"{N.br(reg('safra 2026 prevista (t/ha)'))} t/ha",
         f"{N.br(100 * (reg('safra 2026 prevista (t/ha)') / med - 1))}% vs média", delta_color="normal")
c.metric("Safra 2027 (antecipada)", f"{N.br(reg('safra 2027 antecipada (t/ha)'))} t/ha",
         f"{N.br(100 * (reg('safra 2027 antecipada (t/ha)') / med - 1))}% vs média", delta_color="normal")
st.caption(f"Margem de erro típica por município: cerca de {N.br(N.RMSE_TESTE['completo'])} t/ha para a safra 2026 e "
           f"{N.br(N.RMSE_TESTE['antecipado'])} t/ha para a 2027. Repetir a média do município erra {N.br(N.RMSE_TESTE['referência'])} t/ha.")

safra = st.radio("Mostrar no mapa", ["2027 antecipada", "2026 prevista"], horizontal=True)
col = "2027 vs média (%)" if safra.startswith("2027") else "2026 vs média (%)"
lim = max(abs(p[col].min()), abs(p[col].max()))
fig = px.scatter_map(p, lat="latitude", lon="longitude", color=col, size="área (ha)", size_max=28, hover_name="municipio",
                     color_continuous_scale="RdYlGn", range_color=[-lim, lim], zoom=6.3, center={"lat": -29.4, "lon": -52.3},
                     map_style="open-street-map", hover_data={"latitude": False, "longitude": False, col: ":.1f"})
fig.update_layout(height=420, margin=dict(l=0, r=0, t=0, b=0))
N.grafico_br(fig)
st.plotly_chart(fig, width="stretch")

g = p.sort_values("safra 2027 antecipada (t/ha)")
fig = go.Figure()
fig.add_trace(go.Bar(y=g.municipio, x=g["média 2001-2025 (t/ha)"], name="média 2001-2025", orientation="h", marker_color=N.CINZA))
fig.add_trace(go.Bar(y=g.municipio, x=g["safra 2026 prevista (t/ha)"], name="2026 prevista", orientation="h", marker_color=N.AZUL))
fig.add_trace(go.Bar(y=g.municipio, x=g["safra 2027 antecipada (t/ha)"], name="2027 antecipada", orientation="h", marker_color=N.ROXO,
                     error_x=dict(type="constant", value=N.RMSE_TESTE["antecipado"], thickness=1, color="#999")))
N.grafico_br(fig)
fig.update_layout(barmode="group", height=720, xaxis_title="rendimento (t/ha); o traço na barra roxa é a margem de erro típica",
                  legend=dict(orientation="h", y=1.04), margin=dict(l=10, r=10, t=30, b=10))
st.plotly_chart(fig, width="stretch")

st.subheader("Tabela")
st.dataframe(N.tabela_br(p.drop(columns=["cod_ibge", "latitude", "longitude"]), {"área (ha)": 0}), width="stretch", hide_index=True)
st.download_button("Baixar previsões (CSV)", p.drop(columns=["latitude", "longitude"]).round(2)
                   .to_csv(index=False, sep=";", decimal=",").encode("utf-8-sig"), "previsoes_safras_2026_2027.csv", "text/csv")

st.markdown("**Por que 2027 deve ficar abaixo de 2026.** A floração de setembro a novembro de 2026 teve mais chuva e menos sol que a de "
            "2025, e isso reduz o pegamento dos cachos. A estimativa é anterior ao verão: um verão seco pode compensar parte da perda, "
            "e granizo ou chuva forte na colheita podem piorar.")
