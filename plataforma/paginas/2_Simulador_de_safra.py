import pandas as pd
import plotly.graph_objects as go
import streamlit as st

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import nucleo as N  # noqa: E402

N.configurar("Simulador")
st.title("🌦️ Simulador de safra")
st.markdown("Escolha um município e uma safra de partida, aplique um cenário ou mude o clima à mão e veja o rendimento previsto. "
            "O simulador usa o **Lasso**, o modelo escolhido no projeto, reajustado com todas as safras de 2001 a 2025, e a "
            "**regressão logística** para a chance de a safra ficar abaixo, perto ou acima do normal do município.")

d = N.tabela()
modelo = N.modelo_producao()
clf, (q1, q2) = N.classificador_producao()
limites = {c: (float(d[c].min()), float(d[c].max())) for c in N.A.CLIMATICOS}
nomes = sorted(d.municipio.unique())

c1, c2, c3 = st.columns([1, 0.6, 1])
mun = c1.selectbox("Município", nomes, index=nomes.index("Bento Gonçalves") if "Bento Gonçalves" in nomes else 0)
dm = d[d.municipio == mun].sort_values("ano")
ano = c2.selectbox("Safra de partida", dm.ano.tolist()[::-1])
cenario = c3.selectbox("Cenário", list(N.CENARIOS), help="Aplica uma mudança pronta sobre o clima da safra de partida")
base = dm[dm.ano == ano].iloc[[0]].copy()
partida = N.aplicar_cenario(base, cenario, limites)
st.caption(f"Cenário: {N.CENARIOS[cenario][0]}.")

# índices com peso no Lasso, do maior para o menor
coef = dict(zip(modelo.named_steps["media_mun"].transform(base[N.ATRIBUTOS]).columns, modelo.named_steps["modelo"].coef_))
ativos = sorted([c for c in N.A.CLIMATICOS if abs(coef.get(c, 0)) > 1e-9], key=lambda c: -abs(coef[c]))

with st.expander(f"Ajuste fino do clima ({len(ativos)} índices que o Lasso usa)", expanded=False):
    st.caption("Faixas: mínimo e máximo já observados nos 18 municípios. Os outros 12 índices têm peso zero no Lasso.")
    sim = partida.copy()
    cols = st.columns(3)
    for i, c in enumerate(ativos):
        lo, hi = limites[c]
        passo, fmt = (1.0, "%.0f") if hi - lo > 20 else (0.1, "%.1f")
        sim[c] = cols[i % 3].slider(N.A.CURTO.get(c, c), lo, hi, round(float(partida[c].iloc[0]), 1), step=passo, format=fmt,
                                    key=f"{mun}-{ano}-{cenario}-{c}")

prev_base = float(modelo.predict(base[N.ATRIBUTOS])[0])
prev_sim = float(modelo.predict(sim[N.ATRIBUTOS])[0])
media = float(dm.rend_t_ha.mean())
prob = N.probabilidades(clf, sim)

st.divider()
a, b, c = st.columns(3)
a.metric("Rendimento previsto", f"{N.br(prev_sim)} t/ha", f"{N.br(prev_sim - prev_base, 2)} t/ha vs clima real de {ano}")
b.metric(f"Observado em {ano} (IBGE)", f"{N.br(float(base.rend_t_ha.iloc[0]))} t/ha", delta_arrow="off", delta_color="off",
         delta=f"média do município: {N.br(media)} t/ha")
c.metric("Safra mais provável", prob.idxmax(), f"{N.br(100 * prob.max(), 0)}% de chance", delta_color="off", delta_arrow="off")

fig = go.Figure(go.Bar(x=[100 * prob[k] for k in N.CLASSES], y=N.CLASSES, orientation="h",
                       marker_color=["#c0392b", N.CINZA, N.VERDE], text=[f"{N.br(100 * prob[k], 0)}%" for k in N.CLASSES],
                       textposition="outside"))
fig.update_layout(height=170, xaxis=dict(range=[0, 105], title="probabilidade (%)"), margin=dict(l=10, r=10, t=10, b=10))
st.markdown(f"**Chance da safra** (abaixo: anomalia menor que {N.br(q1)}%; acima: maior que {N.br(q2)}% em relação à média do município)")
st.plotly_chart(fig, width="stretch")

esq, dir_ = st.columns([1.1, 1])
with esq:
    st.subheader("Por que o modelo prevê isso")
    contrib = N.contribuicoes(modelo, sim, dm).sort_values()
    contrib = contrib[contrib.abs() > 0.01]
    fig = go.Figure(go.Bar(x=contrib.values, y=contrib.index, orientation="h",
                           marker_color=[N.VERDE if v > 0 else "#c0392b" for v in contrib.values]))
    fig.update_layout(height=max(260, 28 * len(contrib)), xaxis_title="efeito na previsão (t/ha) vs safra média do município",
                      margin=dict(l=10, r=10, t=10, b=10))
    st.plotly_chart(fig, width="stretch")
    st.caption("Efeito = peso do Lasso × desvio do atributo em relação à média do município (em desvios-padrão). "
               "Os atributos são correlacionados, então o efeito descreve o modelo, não uma relação de causa.")
with dir_:
    st.subheader(f"Todos os cenários para {mun}, {ano}")
    linhas = []
    for nome in N.CENARIOS:
        s = N.aplicar_cenario(base, nome, limites)
        p = float(modelo.predict(s[N.ATRIBUTOS])[0])
        pr = N.probabilidades(clf, s)
        linhas.append({"cenário": nome, "rendimento previsto (t/ha)": p, "vs clima real (t/ha)": p - prev_base,
                       "chance abaixo (%)": 100 * pr["abaixo"], "chance acima (%)": 100 * pr["acima"]})
    tab = pd.DataFrame(linhas)
    st.dataframe(tab.style.format({"rendimento previsto (t/ha)": "{:.1f}", "vs clima real (t/ha)": "{:+.2f}",
                                   "chance abaixo (%)": "{:.0f}", "chance acima (%)": "{:.0f}"}), hide_index=True, width="stretch")
    st.download_button("Baixar cenários (CSV)", tab.round(2).to_csv(index=False, sep=";", decimal=",").encode("utf-8-sig"),
                       f"cenarios_{mun}_{ano}.csv", "text/csv")
