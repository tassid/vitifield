import pandas as pd
import plotly.express as px
import streamlit as st

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import nucleo as N  # noqa: E402

N.configurar("Grupos e classes")
st.title("🧩 Grupos de municípios e classes de safra")

mun = N.municipios()
st.subheader("Grupos (k-means, k = 3)")
st.markdown("Os municípios foram agrupados pelo rendimento médio, pela variabilidade do rendimento e por sete índices climáticos médios.")
cores = {"Serra alta": N.ROXO, "Vales quentes": "#d9a441", "Campanha": N.AZUL}
fig = px.scatter_map(mun.dropna(subset=["grupo"]), lat="latitude", lon="longitude", color="grupo", color_discrete_map=cores,
                     size="area_media_ha", size_max=26, hover_name="municipio", zoom=6, center={"lat": -29.6, "lon": -52.8},
                     map_style="open-street-map", hover_data={"rendimento_medio": ":.1f", "latitude": False, "longitude": False, "area_media_ha": False})
fig.update_layout(height=420, margin=dict(l=0, r=0, t=0, b=0))
st.plotly_chart(fig, width="stretch")
p = N.RES / "agrupamento_resumo.csv"
if p.exists():
    r = pd.read_csv(p).rename(columns={"grupo": "grupo", "municipios": "municípios", "rendimento": "rendimento (t/ha)",
                                       "cv_rendimento": "CV do rendimento (%)", "horas_frio_inv": "horas de frio",
                                       "gd10_ver": "graus-dia no verão", "chuva_ver": "chuva no verão (mm)", "ur_ver": "umidade no verão (%)"})
    st.dataframe(r, width="stretch", hide_index=True)

st.divider()
st.subheader("Safra abaixo, normal ou acima")
st.markdown("Cada safra foi classificada pela anomalia em relação à média do município nas safras de treino (tercis). "
            "Os classificadores usam os 18 índices climáticos e o ano.")
c = N.RES / "classificacao_resultados.csv"
if c.exists():
    st.dataframe(pd.read_csv(c).drop(columns=["Hiperparâmetros"], errors="ignore").round(3), width="stretch", hide_index=True)
a, b = st.columns([1.2, 1])
if (N.FIG / "07_classificacao.png").exists():
    a.image(str(N.FIG / "07_classificacao.png"), caption="F1 macro no teste e matriz de confusão da regressão logística", width="stretch")
if (N.FIG / "07_arvore_decisao.png").exists():
    b.image(str(N.FIG / "07_arvore_decisao.png"), caption="Árvore de decisão rasa: chuva na floração e frio no inverno", width="stretch")
