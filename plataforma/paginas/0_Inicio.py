"""Página inicial da plataforma."""
import plotly.express as px
import streamlit as st

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import nucleo as N  # noqa: E402

N.configurar("Início")
st.title("🍇 VitiField: IA na estimativa da safra de uva")
st.markdown(
    "Plataforma do projeto final de **Inteligência Artificial aplicada ao agronegócio** (PPGTCA/UTFPR). "
    "Ela junta os modelos do projeto em duas escalas: o **município**, com a previsão do rendimento a partir do clima, "
    "e o **parreiral**, com a contagem de cachos em fotos."
)

res = N.resultados().set_index("Modelo")
yolo = N.json_res("yolo26_metricas.json").get("metricas", {}).get("test", {})
cont = N.json_res("yolo26_contagem_resumo.json")
mun = N.municipios()

c1, c2, c3, c4 = st.columns(4)
c1.metric("Municípios acompanhados", len(mun), "RS, 26 safras", delta_color="off", delta_arrow="off")
c2.metric("Erro da previsão (Lasso)", f"{N.br(res.loc['Lasso', 'MAPE (%)'])}%",
          f"-{N.br(res.loc['Lasso', 'Ganho vs ref. média (%)'])}% vs média do município", delta_color="inverse")
c3.metric("Detecção de cachos (AP@0,5)", N.br(yolo.get("mAP50", 0.866), 2), "teste oficial do WGISD", delta_color="off", delta_arrow="off")
c4.metric("Erro na contagem", f"{N.br(cont.get('MAE (cachos/imagem)', 1.7))} cacho/foto", f"r = {N.br(cont.get('r de Pearson', 0.94), 2)}", delta_color="off", delta_arrow="off")

st.divider()
esq, dir_ = st.columns([1.3, 1])
with esq:
    st.subheader("Municípios")
    fig = px.scatter_map(mun, lat="latitude", lon="longitude", size="area_media_ha", color="rendimento_medio",
                         color_continuous_scale="Purples", hover_name="municipio", size_max=28, zoom=6.3,
                         center={"lat": -29.4, "lon": -52.3}, map_style="open-street-map",
                         hover_data={"rendimento_medio": ":.1f", "area_media_ha": ":.0f", "latitude": False, "longitude": False},
                         labels={"rendimento_medio": "t/ha (média)", "area_media_ha": "área colhida (ha)"})
    fig.update_layout(height=430, margin=dict(l=0, r=0, t=0, b=0))
    st.plotly_chart(fig, width="stretch")
with dir_:
    st.subheader("O que dá para fazer aqui")
    st.markdown(
        "1. **Rendimento por município**: série histórica, previsão do modelo e o clima de cada safra.\n"
        "2. **Simulador de safra**: mude o clima de uma safra e veja o rendimento previsto e o porquê.\n"
        "3. **Contagem de cachos**: envie fotos do parreiral e receba a planilha com cachos e tamanho por foto.\n"
        "4. **Grupos e classes**: regiões parecidas em clima e produtividade e a safra abaixo, normal ou acima.\n"
    )
    st.info("Use o menu à esquerda para trocar de página.")
    st.caption("Fontes: IBGE, Produção Agrícola Municipal (tabela 1613); reanálise ERA5 via Open-Meteo; "
               "WGISD (Santos et al., 2020); Ultralytics YOLO26.")
