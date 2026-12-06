import plotly.graph_objects as go
import streamlit as st

import nucleo as N

N.configurar("Simulador")
st.title("🌦️ Simulador de safra")
st.markdown("Escolha um município e uma safra de partida, mude o clima e veja o rendimento previsto. "
            "O simulador usa o **Lasso**, o modelo escolhido no projeto, reajustado com todas as safras de 2001 a 2025.")

d = N.tabela()
modelo = N.modelo_producao()
nomes = sorted(d.municipio.unique())
c1, c2 = st.columns(2)
mun = c1.selectbox("Município", nomes, index=nomes.index("Bento Gonçalves") if "Bento Gonçalves" in nomes else 0)
dm = d[d.municipio == mun].sort_values("ano")
ano = c2.selectbox("Safra de partida", dm.ano.tolist()[::-1])
base = dm[dm.ano == ano].iloc[[0]].copy()

# os índices que mais pesam no modelo aparecem primeiro
coef = dict(zip(modelo.named_steps["media_mun"].transform(base[N.ATRIBUTOS]).columns, modelo.named_steps["modelo"].coef_))
ordem = sorted(N.A.CLIMATICOS, key=lambda c: -abs(coef.get(c, 0)))
ativos = [c for c in ordem if abs(coef.get(c, 0)) > 1e-9]

st.subheader("Clima da safra simulada")
st.caption(f"Índices que o Lasso usa ({len(ativos)} de 18); os outros têm peso zero no modelo. Faixas: mínimo e máximo já observados no município.")
sim = base.copy()
cols = st.columns(3)
for i, c in enumerate(ativos):
    lo, hi = float(d[c].min()), float(d[c].max())
    passo, fmt = (1.0, "%.0f") if hi - lo > 20 else (0.1, "%.1f")
    sim[c] = cols[i % 3].slider(N.A.CURTO.get(c, c), lo, hi, round(float(base[c].iloc[0]), 1), step=passo, format=fmt)

prev_base = float(modelo.predict(base[N.ATRIBUTOS])[0])
prev_sim = float(modelo.predict(sim[N.ATRIBUTOS])[0])
media = float(dm.rend_t_ha.mean())

st.divider()
a, b, c = st.columns(3)
a.metric("Rendimento previsto", f"{N.br(prev_sim)} t/ha", f"{N.br(prev_sim - prev_base, 2)} t/ha vs clima real de {ano}")
b.metric(f"Observado em {ano} (IBGE)", f"{N.br(float(base.rend_t_ha.iloc[0]))} t/ha")
c.metric("Média do município", f"{N.br(media)} t/ha", f"{N.br(100 * (prev_sim / media - 1))}% na simulação", delta_color="normal")

contrib = N.contribuicoes(modelo, sim, dm).sort_values()
contrib = contrib[contrib.abs() > 0.01]
fig = go.Figure(go.Bar(x=contrib.values, y=contrib.index, orientation="h",
                       marker_color=[N.VERDE if v > 0 else "#c0392b" for v in contrib.values]))
fig.update_layout(height=max(280, 26 * len(contrib)), xaxis_title="efeito na previsão (t/ha), em relação a uma safra média do município",
                  margin=dict(l=10, r=10, t=10, b=10))
st.subheader("Por que o modelo prevê isso")
st.plotly_chart(fig, width="stretch")
st.caption("Efeito de cada atributo = peso do Lasso × desvio do atributo em relação à média do município (em desvios-padrão). "
           "Os atributos são correlacionados entre si, então o efeito descreve o modelo, não uma relação de causa.")
