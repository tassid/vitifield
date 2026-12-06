import plotly.graph_objects as go
import pandas as pd
import streamlit as st

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import nucleo as N  # noqa: E402

N.configurar("Rendimento")
st.title("📈 Rendimento por município")
st.caption("Modelos treinados com as safras 2001 a 2019 e testados em 2020 a 2025, sem nunca ver o teste no treino.")

d = N.tabela()
mods = N.modelos_avaliados()
nomes = sorted(d.municipio.unique())
c1, c2 = st.columns([1, 1])
mun = c1.selectbox("Município", nomes, index=nomes.index("Bento Gonçalves") if "Bento Gonçalves" in nomes else 0)
modelo = c2.selectbox("Modelo", [m for m in mods if not m.startswith("Ref.")], index=[m for m in mods if not m.startswith("Ref.")].index(N.MODELO_PRINCIPAL))

dm = d[d.municipio == mun].sort_values("ano").copy()
dm["previsto"] = mods[modelo].predict(dm[N.ATRIBUTOS])
dm["ref"] = mods["Ref. média do município"].predict(dm[N.ATRIBUTOS])

fig = go.Figure()
fig.add_vrect(x0=2019.5, x1=2025.5, fillcolor="orange", opacity=0.10, line_width=0, annotation_text="teste", annotation_position="top left")
fig.add_trace(go.Scatter(x=dm.ano, y=dm.rend_t_ha, name="observado (IBGE)", mode="lines+markers", line=dict(color="black")))
fig.add_trace(go.Scatter(x=dm.ano, y=dm.previsto, name=modelo, mode="lines+markers", line=dict(color=N.ROXO)))
fig.add_trace(go.Scatter(x=dm.ano, y=dm.ref, name="média do município (referência)", mode="lines", line=dict(color=N.CINZA, dash="dash")))
fig.update_layout(height=420, yaxis_title="rendimento (t/ha)", xaxis_title="safra", legend=dict(orientation="h", y=1.12),
                  margin=dict(l=10, r=10, t=30, b=10))
st.plotly_chart(fig, width="stretch")

teste = dm[dm.ano >= 2020]
erro_m = (teste.rend_t_ha - teste.previsto).abs().mean()
erro_r = (teste.rend_t_ha - teste.ref).abs().mean()
a, b, c = st.columns(3)
a.metric("Erro médio no teste (modelo)", f"{N.br(erro_m, 2)} t/ha")
b.metric("Erro médio no teste (referência)", f"{N.br(erro_r, 2)} t/ha")
c.metric("Diferença", f"{N.br(100 * (1 - erro_m / erro_r))}%", help="Redução do erro absoluto médio em relação à média do município, só neste município")

exporta = dm[["ano", "rend_t_ha", "previsto", "ref"] + N.A.CLIMATICOS].rename(columns={
    "rend_t_ha": "observado (t/ha)", "previsto": f"{modelo} (t/ha)", "ref": "média do município (t/ha)", **N.A.CURTO})
st.download_button(f"Baixar série de {mun} (CSV)", exporta.round(2).to_csv(index=False, sep=";", decimal=",").encode("utf-8-sig"),
                   f"rendimento_{mun}.csv", "text/csv")

st.subheader("Clima da safra")
ano = st.select_slider("Safra", options=dm.ano.tolist(), value=int(dm.ano.max()))
linha = dm[dm.ano == ano].iloc[0]
hist = d[d.municipio == mun]
tab = pd.DataFrame({
    "índice": [N.A.CURTO.get(c, c) for c in N.A.CLIMATICOS],
    f"safra {ano}": [linha[c] for c in N.A.CLIMATICOS],
    "média do município": [hist[c].mean() for c in N.A.CLIMATICOS],
})
tab["desvio (%)"] = 100 * (tab[f"safra {ano}"] / tab["média do município"].replace(0, float("nan")) - 1)
st.dataframe(tab.style.format({f"safra {ano}": "{:.1f}", "média do município": "{:.1f}", "desvio (%)": "{:+.0f}%"}),
             width="stretch", hide_index=True, height=420)

with st.expander("Comparação de todos os modelos (teste 2020 a 2025, todos os municípios)"):
    st.dataframe(N.resultados()[["Modelo", "RMSE validação (t/ha)", "RMSE (t/ha)", "MAE (t/ha)", "MAPE (%)", "R²", "p ajustado (BH)", "Ganho vs ref. média (%)"]]
                 .round(3), width="stretch", hide_index=True)
