import numpy as np
import pandas as pd
import plotly.graph_objects as go
import streamlit as st

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import nucleo as N  # noqa: E402

N.configurar("Simulador")
st.title("Simulador de safra")
st.markdown("Parta do clima de uma safra real, aplique um cenário ou ajuste os valores e veja o rendimento previsto e a chance de a "
            "safra ficar abaixo, perto ou acima do normal do município.")

d = N.tabela()
modelo = N.modelo_producao()
clf, (q1, q2) = N.classificador_producao()
limites = {c: (float(d[c].min()), float(d[c].max())) for c in N.A.CLIMATICOS}
nomes = sorted(d.municipio.unique())

c1, c2, c3 = st.columns([1, 0.6, 1])
mun = c1.selectbox("Município", nomes, index=nomes.index("Bento Gonçalves") if "Bento Gonçalves" in nomes else 0)
dm = d[d.municipio == mun].sort_values("ano")
ano = c2.selectbox("Safra de partida", dm.ano.tolist()[::-1])
cenario = c3.selectbox("Cenário", list(N.CENARIOS), help="Uma mudança pronta aplicada ao clima da safra de partida")
base = dm[dm.ano == ano].iloc[[0]].copy()
partida = N.aplicar_cenario(base, cenario, limites)
st.caption(f"Cenário: {N.CENARIOS[cenario][0]}.")

# índices com peso no Lasso, do maior para o menor
coef = dict(zip(modelo.named_steps["media_mun"].transform(base[N.ATRIBUTOS]).columns, modelo.named_steps["modelo"].coef_))
ativos = sorted([c for c in N.A.CLIMATICOS if abs(coef.get(c, 0)) > 1e-9], key=lambda c: -abs(coef[c]))

with st.expander("Ajustar o clima à mão", expanded=False):
    st.caption(f"Aparecem só os {len(ativos)} fatores que o modelo usa. Os limites são o menor e o maior valor já registrados nos 18 municípios.")
    sim = partida.copy()
    cols = st.columns(3)
    for i, c in enumerate(ativos):
        lo, hi = limites[c]
        lo, hi = float(np.floor(lo)), float(np.ceil(hi))   # valores inteiros: sem ponto decimal na tela
        sim[c] = cols[i % 3].slider(N.A.CURTO.get(c, c), lo, hi, float(round(partida[c].iloc[0])), step=1.0, format="%.0f",
                                    key=f"{mun}-{ano}-{cenario}-{c}")

prev_base = float(modelo.predict(base[N.ATRIBUTOS])[0])
prev_sim = float(modelo.predict(sim[N.ATRIBUTOS])[0])
media = float(dm.rend_t_ha.mean())
prob = N.probabilidades(clf, sim)

st.divider()
a, b, c = st.columns(3)
a.metric("Rendimento previsto", f"{N.br(prev_sim)} t/ha",
         f"{N.br(prev_sim - prev_base, 2)} t/ha vs clima real de {ano}" if abs(prev_sim - prev_base) >= 0.005 else None)
b.metric(f"IBGE em {ano}", f"{N.br(float(base.rend_t_ha.iloc[0]))} t/ha", delta_arrow="off", delta_color="off",
         delta=f"média do município: {N.br(media)} t/ha")
c.metric("Safra mais provável", prob.idxmax(), f"{N.br(100 * prob.max(), 0)}% de chance", delta_color="off", delta_arrow="off")

fig = go.Figure(go.Bar(x=[100 * prob[k] for k in N.CLASSES], y=N.CLASSES, orientation="h",
                       marker_color=["#c0392b", N.CINZA, N.VERDE], text=[f"{N.br(100 * prob[k], 0)}%" for k in N.CLASSES],
                       textposition="outside"))
fig.update_layout(height=170, xaxis=dict(range=[0, 105], title="chance (%)"), margin=dict(l=10, r=10, t=10, b=10))
N.grafico_br(fig)
st.markdown(f"**Chance da safra.** Abaixo do normal: mais de {N.br(abs(q1))}% abaixo da média do município. "
            f"Acima do normal: mais de {N.br(q2)}% acima.")
st.plotly_chart(fig, width="stretch")

esq, dir_ = st.columns([1.1, 1])
with esq:
    st.subheader("O que puxa a previsão")
    contrib = N.contribuicoes(modelo, sim, dm).sort_values()
    contrib = contrib[contrib.abs() > 0.01]
    fig = go.Figure(go.Bar(x=contrib.values, y=contrib.index, orientation="h",
                           marker_color=[N.VERDE if v > 0 else "#c0392b" for v in contrib.values]))
    fig.update_layout(height=max(260, 28 * len(contrib)), xaxis_title="t/ha a mais ou a menos que numa safra típica do município",
                      margin=dict(l=10, r=10, t=10, b=10))
    N.grafico_br(fig)
    st.plotly_chart(fig, width="stretch")
    st.caption("Verde aumenta a previsão, vermelho diminui. Os fatores do clima andam juntos, então a barra mostra o peso que o "
               "modelo dá a cada um, não uma relação de causa e efeito.")
with dir_:
    st.subheader(f"Cenários para {mun}, safra {ano}")
    linhas = []
    for nome in N.CENARIOS:
        s = N.aplicar_cenario(base, nome, limites)
        p = float(modelo.predict(s[N.ATRIBUTOS])[0])
        pr = N.probabilidades(clf, s)
        linhas.append({"cenário": nome, "previsão (t/ha)": p, "diferença (t/ha)": p - prev_base,
                       "chance abaixo (%)": 100 * pr["abaixo"], "chance acima (%)": 100 * pr["acima"]})
    tab = pd.DataFrame(linhas)
    st.dataframe(N.tabela_br(tab, {"previsão (t/ha)": 1, "diferença (t/ha)": 2, "chance abaixo (%)": 0, "chance acima (%)": 0}),
                 hide_index=True, width="stretch")
    st.download_button("Baixar cenários (CSV)", tab.round(2).to_csv(index=False, sep=";", decimal=",").encode("utf-8-sig"),
                       f"cenarios_{mun}_{ano}.csv", "text/csv")
