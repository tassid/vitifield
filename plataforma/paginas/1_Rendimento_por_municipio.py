import plotly.graph_objects as go
import pandas as pd
import streamlit as st

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import nucleo as N  # noqa: E402

N.configurar("Rendimento")
st.title("Rendimento por município")
st.caption("Linha preta: rendimento publicado pelo IBGE. Linha roxa: previsão do modelo. A faixa laranja marca as safras 2020 a 2025, "
           "que o modelo não viu no treino.")

d = N.tabela()
mods = N.modelos_avaliados()
nomes = sorted(d.municipio.unique())
c1, c2 = st.columns([1, 1])
mun = c1.selectbox("Município", nomes, index=nomes.index("Bento Gonçalves") if "Bento Gonçalves" in nomes else 0)
modelo = c2.selectbox("Modelo", [m for m in mods if not m.startswith("Ref.")], index=[m for m in mods if not m.startswith("Ref.")].index(N.MODELO_PRINCIPAL),
                      help="O Lasso foi o modelo escolhido no projeto. Os outros ficam para comparação.")

dm = d[d.municipio == mun].sort_values("ano").copy()
dm["previsto"] = mods[modelo].predict(dm[N.ATRIBUTOS])
dm["ref"] = mods["Ref. média do município"].predict(dm[N.ATRIBUTOS])

fig = go.Figure()
fig.add_vrect(x0=2019.5, x1=2025.5, fillcolor="orange", opacity=0.10, line_width=0, annotation_text="safras de teste", annotation_position="top left")
fig.add_trace(go.Scatter(x=dm.ano, y=dm.rend_t_ha, name="IBGE", mode="lines+markers", line=dict(color="black")))
fig.add_trace(go.Scatter(x=dm.ano, y=dm.previsto, name=f"previsão ({modelo})", mode="lines+markers", line=dict(color=N.ROXO)))
fig.add_trace(go.Scatter(x=dm.ano, y=dm.ref, name="média do município", mode="lines", line=dict(color=N.CINZA, dash="dash")))
fig.update_layout(height=420, yaxis_title="rendimento (t/ha)", xaxis_title="safra", legend=dict(orientation="h", y=1.12),
                  margin=dict(l=10, r=10, t=30, b=10))
N.grafico_br(fig)
st.plotly_chart(fig, width="stretch")

teste = dm[dm.ano >= 2020]
erro_m = (teste.rend_t_ha - teste.previsto).abs().mean()
erro_r = (teste.rend_t_ha - teste.ref).abs().mean()
a, b, c = st.columns(3)
a.metric("Erro médio do modelo, 2020 a 2025", f"{N.br(erro_m, 2)} t/ha")
b.metric("Erro repetindo a média do município", f"{N.br(erro_r, 2)} t/ha")
c.metric("Redução do erro", f"{N.br(100 * (1 - erro_m / erro_r))}%", help="Só neste município. Erro absoluto médio por safra.")

exporta = dm[["ano", "rend_t_ha", "previsto", "ref"] + N.A.CLIMATICOS].rename(columns={
    "rend_t_ha": "observado (t/ha)", "previsto": f"{modelo} (t/ha)", "ref": "média do município (t/ha)", **N.A.CURTO})
st.download_button(f"Baixar série de {mun} (CSV)", exporta.round(2).to_csv(index=False, sep=";", decimal=",").encode("utf-8-sig"),
                   f"rendimento_{mun}.csv", "text/csv")

st.subheader("Clima da safra")
ano = st.select_slider("Safra", options=dm.ano.tolist(), value=int(dm.ano.max()))
linha = dm[dm.ano == ano].iloc[0]
hist = d[d.municipio == mun]
tab = pd.DataFrame({
    "fator": [N.A.CURTO.get(c, c) for c in N.A.CLIMATICOS],
    f"safra {ano}": [linha[c] for c in N.A.CLIMATICOS],
    "média do município": [hist[c].mean() for c in N.A.CLIMATICOS],
})
tab["diferença (%)"] = 100 * (tab[f"safra {ano}"] / tab["média do município"].replace(0, float("nan")) - 1)
st.dataframe(N.tabela_br(tab, {f"safra {ano}": 1, "média do município": 1, "diferença (%)": 0}),
             width="stretch", hide_index=True, height=420)

with st.expander("Detalhes técnicos: comparação dos modelos nos 18 municípios, safras 2020 a 2025"):
    st.dataframe(N.tabela_br(N.resultados()[["Modelo", "RMSE validação (t/ha)", "RMSE (t/ha)", "MAE (t/ha)", "MAPE (%)", "R²", "p ajustado (BH)", "Ganho vs ref. média (%)"]], 3), width="stretch", hide_index=True)
