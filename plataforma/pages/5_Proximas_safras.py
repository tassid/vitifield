import sys
from pathlib import Path

import plotly.express as px
import plotly.graph_objects as go
import streamlit as st

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import nucleo as N  # noqa: E402

N.configurar("Próximas safras")
st.title("🔮 Próximas safras")
st.markdown(
    "Previsões com o clima real mais recente (ERA5 até 30/11/2026):\n"
    "1. **Safra 2026**, colhida em março de 2026, com o clima completo. O IBGE ainda não publicou o rendimento dela.\n"
    "2. **Safra 2027**, a próxima colheita, prevista **antes da maturação**, só com o clima da dormência e da floração "
    "(maio a novembro de 2026). O rendimento de 2026 entra como o previsto acima.")

p = N.previsoes_recentes()
area = p["área (ha)"]
reg = lambda c: float((p[c] * area).sum() / area.sum())   # média regional ponderada pela área
med = reg("média 2001-2025 (t/ha)")
a, b, c = st.columns(3)
a.metric("Média histórica regional", f"{N.br(med)} t/ha", "ponderada pela área", delta_color="off", delta_arrow="off")
b.metric("Safra 2026 prevista", f"{N.br(reg('safra 2026 prevista (t/ha)'))} t/ha",
         f"{N.br(100 * (reg('safra 2026 prevista (t/ha)') / med - 1))}% vs média", delta_color="normal")
c.metric("Safra 2027 antecipada", f"{N.br(reg('safra 2027 antecipada (t/ha)'))} t/ha",
         f"{N.br(100 * (reg('safra 2027 antecipada (t/ha)') / med - 1))}% vs média", delta_color="normal")
st.caption(f"Erro típico por município (RMSE no teste 2020 a 2025): {N.br(N.RMSE_TESTE['completo'], 2)} t/ha com o clima completo e "
           f"{N.br(N.RMSE_TESTE['antecipado'], 2)} t/ha com o clima até novembro; a média do município erra {N.br(N.RMSE_TESTE['referência'], 2)} t/ha.")

safra = st.radio("Safra no mapa", ["2027 antecipada", "2026 prevista"], horizontal=True)
col = "2027 vs média (%)" if safra.startswith("2027") else "2026 vs média (%)"
lim = max(abs(p[col].min()), abs(p[col].max()))
fig = px.scatter_map(p, lat="latitude", lon="longitude", color=col, size="área (ha)", size_max=28, hover_name="municipio",
                     color_continuous_scale="RdYlGn", range_color=[-lim, lim], zoom=6.3, center={"lat": -29.4, "lon": -52.3},
                     map_style="open-street-map", hover_data={"latitude": False, "longitude": False, col: ":.1f"})
fig.update_layout(height=420, margin=dict(l=0, r=0, t=0, b=0))
st.plotly_chart(fig, width="stretch")

g = p.sort_values("safra 2027 antecipada (t/ha)")
fig = go.Figure()
fig.add_trace(go.Bar(y=g.municipio, x=g["média 2001-2025 (t/ha)"], name="média 2001-2025", orientation="h", marker_color=N.CINZA))
fig.add_trace(go.Bar(y=g.municipio, x=g["safra 2026 prevista (t/ha)"], name="2026 prevista", orientation="h", marker_color=N.AZUL))
fig.add_trace(go.Bar(y=g.municipio, x=g["safra 2027 antecipada (t/ha)"], name="2027 antecipada", orientation="h", marker_color=N.ROXO,
                     error_x=dict(type="constant", value=N.RMSE_TESTE["antecipado"], thickness=1, color="#999")))
fig.update_layout(barmode="group", height=720, xaxis_title="rendimento (t/ha); barra de erro = RMSE do modelo antecipado",
                  legend=dict(orientation="h", y=1.04), margin=dict(l=10, r=10, t=30, b=10))
st.plotly_chart(fig, width="stretch")

st.subheader("Tabela")
st.dataframe(p.drop(columns=["cod_ibge", "latitude", "longitude"]).round(1), width="stretch", hide_index=True)
st.download_button("Baixar previsões (CSV)", p.drop(columns=["latitude", "longitude"]).round(2)
                   .to_csv(index=False, sep=";", decimal=",").encode("utf-8-sig"), "previsoes_safras_2026_2027.csv", "text/csv")

st.info("Leitura: a floração de 2026 (setembro a novembro), que define a safra 2027, foi mais chuvosa e menos ensolarada que a de 2025. "
        "Como chuva e pouca luz na floração reduzem o pegamento dos cachos, o modelo antecipa uma safra 2027 abaixo da de 2026. "
        "É uma estimativa feita antes do verão: um verão seco pode compensar parte da perda, e granizo ou chuva forte na colheita podem piorá-la.")
