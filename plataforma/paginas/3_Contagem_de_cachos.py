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
st.title("📷 Contagem de cachos")
st.markdown("Envie as fotos de uma passagem pela fileira (por exemplo, com a câmera no trator ou com o celular). O **YOLO26n** "
            "treinado no WGISD encontra os cachos e devolve uma planilha por foto. Se as fotos tiverem GPS, elas aparecem no mapa.")

c1, c2, c3, c4 = st.columns(4)
conf = c1.slider("Limiar de confiança", 0.05, 0.9, 0.25, 0.05, help="0,25 foi o limiar escolhido na validação do projeto")
fator = c2.number_input("Fator de calibração", 0.5, 2.0, 1.08, 0.01,
                        help="O modelo contou 7% a menos que a anotação no teste; 1,08 corrige essa subcontagem")
peso = c3.number_input("Peso médio do cacho (g)", 0, 2000, 0, 10, help="Opcional: com o peso médio da cultivar, estima a carga por foto")
agrupar = c4.selectbox("Talhão", ["não agrupar", "parte do nome antes do primeiro _"],
                       help="Ex.: fotos talhao3_001.jpg e talhao3_002.jpg somam no talhão 'talhao3'")

enviadas = st.file_uploader("Fotos (JPG ou PNG)", type=["jpg", "jpeg", "png"], accept_multiple_files=True)
fotos = [(f.name, f.getvalue()) for f in enviadas or []]
exemplo = N.RAIZ / "plataforma" / "fotos_exemplo"
if not fotos and exemplo.exists() and st.checkbox("Usar as fotos de exemplo (4 fotos do teste do WGISD)", value=True):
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
    n = len(r["conf"])
    areas = r["xywhn"][:, 2] * r["xywhn"][:, 3] * 100 if n else np.array([])
    linha = {"foto": nome, "talhão": nome.split("_")[0] if agrupar != "não agrupar" and "_" in nome else "",
             "cachos detectados": n, "cachos estimados (calibrado)": round(n * fator),
             "área média do cacho (% da foto)": round(float(areas.mean()), 2) if n else 0.0,
             "confiança média": round(float(r["conf"].mean()), 2) if n else 0.0,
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
a.metric("Fotos analisadas", len(tab), f"{int(tab.latitude.notna().sum())} com GPS", delta_color="off", delta_arrow="off")
b.metric("Cachos detectados", int(tab["cachos detectados"].sum()), f"{N.br(tab['cachos detectados'].mean())} por foto",
         delta_color="off", delta_arrow="off")
if peso:
    c.metric("Carga estimada", f"{N.br(tab['carga estimada (kg)'].sum(), 1)} kg", "com calibração", delta_color="off", delta_arrow="off")
else:
    c.metric("Cachos estimados (calibrado)", int(tab["cachos estimados (calibrado)"].sum()))

if "talhão" in tab:
    st.subheader("Por talhão")
    agg = {"fotos": ("foto", "count"), "cachos detectados": ("cachos detectados", "sum"),
           "cachos por foto": ("cachos detectados", "mean"), "área média do cacho (% da foto)": ("área média do cacho (% da foto)", "mean")}
    if peso:
        agg["carga estimada (kg)"] = ("carga estimada (kg)", "sum")
    st.dataframe(tab.groupby("talhão").agg(**agg).round(2), width="stretch")

if tab.latitude.notna().any():
    st.subheader("Mapa das fotos")
    geo = tab.dropna(subset=["latitude"])
    fig = px.scatter_map(geo, lat="latitude", lon="longitude", size="cachos detectados", color="cachos detectados",
                         color_continuous_scale="Purples", hover_name="foto", zoom=17, size_max=22, map_style="open-street-map")
    fig.update_layout(height=380, margin=dict(l=0, r=0, t=0, b=0))
    st.plotly_chart(fig, width="stretch")

st.subheader("Planilha por foto")
st.dataframe(tab.drop(columns=[c for c in ("latitude", "longitude") if tab[c].isna().all()]), width="stretch", hide_index=True)
zbuf = io.BytesIO()
with zipfile.ZipFile(zbuf, "w", zipfile.ZIP_DEFLATED) as z:
    for nome, img, _ in anotadas:
        b_ = io.BytesIO(); img.save(b_, "JPEG", quality=85); z.writestr(f"anotada_{Path(nome).stem}.jpg", b_.getvalue())
d1, d2 = st.columns(2)
d1.download_button("Baixar planilha (CSV)", tab.to_csv(index=False, sep=";", decimal=",").encode("utf-8-sig"),
                   "contagem_cachos.csv", "text/csv")
d2.download_button("Baixar fotos anotadas (ZIP)", zbuf.getvalue(), "fotos_anotadas.zip", "application/zip")

st.subheader("Detecções")
cols = st.columns(2)
for i, (nome, img, n) in enumerate(anotadas):
    cols[i % 2].image(img, caption=f"{nome}: {n} cachos", width="stretch")

st.caption("Limitações: modelo treinado com fotos de um vinhedo de cinco cultivares viníferas; cachos atrás das folhas não aparecem; "
           "a área da caixa mede o tamanho aparente do cacho, não o peso.")
