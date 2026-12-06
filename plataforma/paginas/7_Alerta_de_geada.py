import sys
from pathlib import Path

import pandas as pd
import plotly.express as px
import streamlit as st

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import nucleo as N  # noqa: E402

N.configurar("Alerta de geada")
st.title("Alerta de geada")
st.markdown(
    "Mínima prevista para os próximos 7 dias em cada município, com a previsão do tempo do Open-Meteo (modelos "
    "numéricos de previsão, atualizados a cada hora). **Mínima até 2 °C** indica risco de geada e **até 0 °C**, de geada "
    "forte. O risco pesa mais de setembro a novembro, na brotação e na floração, quando a geada queima os brotos; no "
    "inverno, com a videira dormente, o frio é desejável.")

mun = N.municipios()
try:
    prev = N.previsao_minimas(tuple(mun.latitude.round(3)), tuple(mun.longitude.round(3)))
except Exception as e:  # sem internet ou serviço fora do ar
    st.error(f"Não foi possível obter a previsão agora ({e.__class__.__name__}). Tente de novo em alguns minutos.")
    st.stop()

prev.index = mun.municipio
mes = pd.Timestamp(prev.columns[0]).month
fase = {9: "brotação", 10: "floração", 11: "floração"}.get(mes)
if fase:
    st.warning(f"Época de {fase}: uma geada agora pode reduzir a safra. Na Parte 1, dias com mínima até 2 °C de "
               "setembro a novembro aparecem entre os fatores que reduzem o rendimento.")

minima = prev.min(axis=1)
risco = pd.cut(minima, [-50, 0, 2, 50], labels=["geada forte", "risco de geada", "sem risco"])
a, b, c = st.columns(3)
a.metric("Municípios com risco", f"{int((minima <= 2).sum())} de {len(minima)}")
b.metric("Menor mínima prevista", f"{N.br(minima.min())} °C", minima.idxmin(), delta_color="off", delta_arrow="off")
c.metric("Dia mais frio", pd.Timestamp(prev.min().idxmin()).strftime("%d/%m"))

tab = prev.copy()
DIAS = ["seg", "ter", "qua", "qui", "sex", "sáb", "dom"]
tab.columns = [f"{DIAS[pd.Timestamp(d).weekday()]} {pd.Timestamp(d):%d/%m}" for d in tab.columns]
tab.insert(0, "situação", risco.astype(str))
cor = lambda v: ("background-color:#f3c4c4" if v <= 0 else "background-color:#fbe3c2" if v <= 2 else "") if isinstance(v, (int, float)) else ""
tab = tab.loc[minima.sort_values().index]
st.dataframe(N.tabela_br(tab, 1).map(cor), width="stretch", height=670)

fig = px.scatter_map(mun.assign(minima=minima.values), lat="latitude", lon="longitude", color="minima", hover_name="municipio",
                     color_continuous_scale="RdBu", range_color=[-3, 12], zoom=6.3, center={"lat": -29.4, "lon": -52.3},
                     size=[14] * len(mun), size_max=14, map_style="open-street-map",
                     labels={"minima": "mínima (°C)"}, hover_data={"latitude": False, "longitude": False, "minima": ":.1f"})
fig.update_layout(height=380, margin=dict(l=0, r=0, t=0, b=0))
st.plotly_chart(N.grafico_br(fig), width="stretch")
st.caption("A previsão tem a resolução dos modelos globais e regionais e não vê a geada de baixada: use como alerta, e "
           "confira no termômetro do vinhedo.")
with st.expander("Quanto este alerta acerta"):
    st.markdown(
        "As previsões que o Open-Meteo emitiu de 2022 a 2025 foram comparadas, dia a dia, com a mínima medida nas estações "
        "do INMET em Bento Gonçalves e Santana do Livramento, de abril a novembro (`src/validar_alerta_geada.py`). "
        "Das 57 geadas medidas (mínima até 2 °C), o alerta avisou 36 (63%), e 19 dos 55 alertas foram alarmes falsos "
        "(35%). O erro médio da mínima foi de 1,4 °C. Em Bento Gonçalves, a previsão sai mais fria que o medido "
        "(1,0 °C em média): avisou 16 das 19 geadas, mas metade dos alertas foi falsa. Em Santana do Livramento, sai "
        "mais quente (0,6 °C): avisou só 20 das 38 geadas. De setembro a novembro, houve só 2 geadas medidas nesses "
        "quatro anos, poucas para medir o acerto na floração.")
