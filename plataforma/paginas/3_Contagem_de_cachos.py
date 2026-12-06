import io
import sys
import zipfile
from pathlib import Path

import numpy as np
import pandas as pd
import plotly.express as px
import streamlit as st
from PIL import Image, ImageDraw

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import nucleo as N  # noqa: E402

N.configurar("Cachos")
st.title("Contagem de cachos")
st.markdown("Envie as fotos de uma passagem pela fileira, feitas com uma câmera no trator ou com o celular. O sistema conta os "
            "cachos de cada foto e monta uma planilha. Fotos com localização aparecem no mapa.")

c1, c2, c3, c4 = st.columns(4)
conf = c1.select_slider("Rigor da detecção", options=[round(x * 0.05, 2) for x in range(1, 19)], value=0.25, format_func=lambda v: N.br(v, 2),
                        help="Quanto maior, menos cachos duvidosos entram na conta. O valor 0,25 foi o que mais acertou nos testes.")
fator = c2.select_slider("Correção da contagem", options=[round(1 + x / 100, 2) for x in range(-10, 31)], value=1.08, format_func=lambda v: N.br(v, 2),
                         help="O sistema conta cerca de 7% a menos que uma pessoa. O valor 1,08 compensa isso.")
peso = c3.number_input("Peso médio do cacho (g)", 0, 2000, 0, 10, help="Opcional. Com o peso médio da cultivar, a planilha estima a carga em kg.")
agrupar = c4.selectbox("Talhão", ["não agrupar", "parte do nome antes do primeiro _"],
                       help="Exemplo: talhao3_001.jpg e talhao3_002.jpg somam no talhão talhao3.")

if N.NO_NAVEGADOR:
    st.info("Na versão on-line, a contagem usa as 4 fotos de exemplo, porque o detector precisa do PyTorch, que não roda no "
            "navegador. Para contar os cachos das suas fotos, rode a plataforma no computador (veja a página Sobre).")
enviadas = st.file_uploader("Fotos (JPG ou PNG)", type=["jpg", "jpeg", "png"], accept_multiple_files=True, disabled=N.NO_NAVEGADOR)
fotos = [(f.name, f.getvalue()) for f in enviadas or []]
exemplo = N.RAIZ / "plataforma" / "fotos_exemplo"
if not fotos and exemplo.exists() and st.checkbox("Usar 4 fotos de exemplo", value=True):
    fotos = [(p.name, p.read_bytes()) for p in sorted(exemplo.glob("*.jpg"))]
if not fotos:
    st.info("Envie uma ou mais fotos para começar.")
    st.stop()

linhas, anotadas = [], []
barra = st.progress(0.0, "Analisando as fotos")
for i, (nome, conteudo) in enumerate(fotos):
    img = Image.open(io.BytesIO(conteudo))
    gps = N.gps_da_foto(img)
    img = img.convert("RGB")
    r = N.detectar(conteudo, conf)
    if r is None:
        continue
    n = len(r["conf"])
    areas = r["xywhn"][:, 2] * r["xywhn"][:, 3] * 100 if n else np.array([])
    linha = {"foto": nome, "talhão": nome.split("_")[0] if agrupar != "não agrupar" and "_" in nome else "",
             "cachos contados": n, "cachos com correção": round(n * fator),
             "tamanho médio do cacho (% da foto)": round(float(areas.mean()), 2) if n else 0.0,
             "certeza média (0 a 1)": round(float(r["conf"].mean()), 2) if n else 0.0,
             "latitude": gps[0] if gps else None, "longitude": gps[1] if gps else None}
    if peso:
        linha["carga estimada (kg)"] = round(n * fator * peso / 1000, 2)
    linhas.append(linha)
    d = ImageDraw.Draw(img)
    for x1, y1, x2, y2 in r["xyxy"]:
        d.rectangle([x1, y1, x2, y2], outline=(123, 45, 139), width=max(2, img.width // 300))
    anotadas.append((nome, img, n))
    barra.progress((i + 1) / len(fotos), f"Analisando as fotos ({i + 1} de {len(fotos)})")
barra.empty()

tab = pd.DataFrame(linhas)
if agrupar == "não agrupar":
    tab = tab.drop(columns="talhão")
a, b, c = st.columns(3)
n_gps = int(tab.latitude.notna().sum())
a.metric("Fotos", len(tab), f"{n_gps} com localização" if n_gps else None, delta_color="off", delta_arrow="off")
b.metric("Cachos contados", int(tab["cachos contados"].sum()), f"{N.br(tab['cachos contados'].mean())} por foto",
         delta_color="off", delta_arrow="off")
if peso:
    c.metric("Carga estimada", f"{N.br(tab['carga estimada (kg)'].sum(), 1)} kg", "com correção", delta_color="off", delta_arrow="off")
else:
    c.metric("Cachos com correção", int(tab["cachos com correção"].sum()))

if "talhão" in tab:
    st.subheader("Por talhão")
    agg = {"fotos": ("foto", "count"), "cachos contados": ("cachos contados", "sum"),
           "cachos por foto": ("cachos contados", "mean"), "tamanho médio do cacho (% da foto)": ("tamanho médio do cacho (% da foto)", "mean")}
    if peso:
        agg["carga estimada (kg)"] = ("carga estimada (kg)", "sum")
    st.dataframe(N.tabela_br(tab.groupby("talhão").agg(**agg).reset_index(), 2), width="stretch", hide_index=True)

if tab.latitude.notna().any():
    st.subheader("Mapa")
    geo = tab.dropna(subset=["latitude"])
    fig = px.scatter_map(geo, lat="latitude", lon="longitude", size="cachos contados", color="cachos contados",
                         color_continuous_scale="Purples", hover_name="foto", zoom=17, size_max=22, map_style="open-street-map")
    fig.update_layout(height=380, margin=dict(l=0, r=0, t=0, b=0))
    N.grafico_br(fig)
    st.plotly_chart(fig, width="stretch")

st.subheader("Planilha")
st.dataframe(N.tabela_br(tab.drop(columns=[c for c in ("latitude", "longitude") if tab[c].isna().all()]),
                         {"tamanho médio do cacho (% da foto)": 2, "certeza média (0 a 1)": 2, "carga estimada (kg)": 2,
                          "latitude": 6, "longitude": 6, "cachos contados": 0, "cachos com correção": 0}), width="stretch", hide_index=True)
zbuf = io.BytesIO()
with zipfile.ZipFile(zbuf, "w", zipfile.ZIP_DEFLATED) as z:
    for nome, img, _ in anotadas:
        b_ = io.BytesIO(); img.save(b_, "JPEG", quality=85); z.writestr(f"anotada_{Path(nome).stem}.jpg", b_.getvalue())
d1, d2 = st.columns(2)
d1.download_button("Baixar planilha (CSV)", tab.to_csv(index=False, sep=";", decimal=",").encode("utf-8-sig"),
                   "contagem_cachos.csv", "text/csv")
d2.download_button("Baixar fotos anotadas (ZIP)", zbuf.getvalue(), "fotos_anotadas.zip", "application/zip")

st.subheader("Fotos com os cachos marcados")
cols = st.columns(2)
for i, (nome, img, n) in enumerate(anotadas):
    cols[i % 2].image(img, caption=f"{nome}: {n} cachos", width="stretch")

st.caption("O modelo aprendeu com fotos de um vinhedo e de cinco cultivares viníferas. Cachos escondidos pelas folhas não aparecem, "
           "e o tamanho na foto não é o peso do cacho.")
