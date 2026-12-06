"""Página inicial da plataforma."""
import plotly.express as px
import streamlit as st

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import nucleo as N  # noqa: E402

N.configurar("Início")
st.title("VitiField")
st.markdown(
    "Previsão da safra de uva nos 18 principais municípios produtores do Rio Grande do Sul e contagem de cachos em fotos do "
    "parreiral. Feito com dados públicos: produção do IBGE, clima da reanálise ERA5 e fotos do conjunto WGISD."
)

res = N.resultados().set_index("Modelo")
yolo = N.json_res("yolo26_metricas.json").get("metricas", {}).get("test", {})
cont = N.json_res("yolo26_contagem_resumo.json")
mun = N.municipios()

c1, c2, c3, c4 = st.columns(4)
c1.metric("Municípios", len(mun), "26 safras cada", delta_color="off", delta_arrow="off")
c2.metric("Erro da previsão", f"{N.br(res.loc['Lasso', 'MAPE (%)'])}%",
          f"-{N.br(res.loc['Lasso', 'Ganho vs ref. média (%)'])}% vs média do município", delta_color="inverse",
          help="Erro percentual médio por município nas safras 2020 a 2025, que o modelo não viu no treino (MAPE do Lasso).")
c3.metric("Acerto na detecção de cachos", N.br(yolo.get("mAP50", 0.866), 2), "de 0 a 1", delta_color="off", delta_arrow="off",
          help="AP@0,5 do YOLO26n no teste oficial do WGISD.")
c4.metric("Erro na contagem", f"{N.br(cont.get('MAE (cachos/imagem)', 1.7))} cacho", "por foto", delta_color="off", delta_arrow="off",
          help=f"Erro médio por foto no teste do WGISD; correlação de {N.br(cont.get('r de Pearson', 0.94), 2)} com a contagem feita à mão.")

st.divider()
esq, dir_ = st.columns([1.3, 1])
with esq:
    st.subheader("Municípios")
    fig = px.scatter_map(mun, lat="latitude", lon="longitude", size="area_media_ha", color="rendimento_medio",
                         color_continuous_scale="Purples", hover_name="municipio", size_max=28, zoom=6.3,
                         center={"lat": -29.4, "lon": -52.3}, map_style="open-street-map",
                         hover_data={"rendimento_medio": ":.1f", "area_media_ha": ":.0f", "latitude": False, "longitude": False},
                         labels={"rendimento_medio": "t/ha (média)", "area_media_ha": "área colhida (ha)"})
    N.grafico_br(fig)
    fig.update_layout(height=430, margin=dict(l=0, r=0, t=0, b=0))
    st.plotly_chart(fig, width="stretch")
with dir_:
    st.subheader("Páginas")
    st.markdown(
        "1. **Rendimento por município:** o que o IBGE registrou, o que o modelo previu e o clima de cada safra.\n"
        "2. **Simulador de safra:** mude o clima de uma safra e veja o efeito no rendimento.\n"
        "3. **Próximas safras:** previsão para 2026 e 2027 com o clima mais recente.\n"
        "4. **Alerta de geada:** mínima prevista para os próximos 7 dias em cada município.\n"
        "5. **Contagem de cachos:** envie fotos da fileira e receba uma planilha com os cachos de cada foto.\n"
        "6. **Grupos e classes:** municípios parecidos e a chance de a safra ficar abaixo ou acima do normal.\n"
    )
    st.caption("Fontes: IBGE, Produção Agrícola Municipal (tabela 1613); reanálise ERA5 via Open-Meteo; "
               "WGISD (Santos et al., 2020); Ultralytics YOLO26.")
