import io
from pathlib import Path

import numpy as np
import pandas as pd
import streamlit as st
from PIL import Image, ImageDraw

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import nucleo as N  # noqa: E402

N.configurar("Cachos")
st.title("📷 Contagem de cachos")
st.markdown("Envie fotos da fileira (por exemplo, as de uma passagem com a câmera no trator). O **YOLO26n** treinado no WGISD "
            "encontra os cachos e devolve uma planilha com o número de cachos e o tamanho médio por foto.")

c1, c2, c3 = st.columns(3)
conf = c1.slider("Limiar de confiança", 0.05, 0.9, 0.25, 0.05, help="0,25 foi o limiar escolhido na validação do projeto")
peso = c2.number_input("Peso médio do cacho (g)", 0, 2000, 0, 10, help="Opcional: com o peso médio da cultivar, a planilha estima a carga por foto")
fator = c3.number_input("Fator de calibração", 0.5, 2.0, 1.08, 0.01,
                        help="O modelo contou 7% a menos que a anotação no teste; 1,08 corrige essa subcontagem")

fotos = st.file_uploader("Fotos (JPG ou PNG)", type=["jpg", "jpeg", "png"], accept_multiple_files=True)
exemplo = N.RAIZ / "plataforma" / "fotos_exemplo"
if not fotos and exemplo.exists() and st.checkbox("Usar as fotos de exemplo (4 fotos do teste do WGISD)", value=True):
    fotos = [p for p in sorted(exemplo.glob("*.jpg"))]

if not fotos:
    st.info("Envie uma ou mais fotos para começar.")
    st.stop()

modelo = N.detector()
linhas, desenhos = [], []
barra = st.progress(0.0, "Analisando as fotos")
for i, f in enumerate(fotos):
    nome = f.name
    img = Image.open(f if isinstance(f, Path) else io.BytesIO(f.getvalue())).convert("RGB")
    r = modelo.predict(np.array(img)[:, :, ::-1], conf=conf, imgsz=640, device="cpu", verbose=False)[0]
    n = len(r.boxes)
    areas = (r.boxes.xywhn[:, 2] * r.boxes.xywhn[:, 3]).numpy() * 100 if n else np.array([])
    linhas.append({"foto": nome, "cachos detectados": n, "cachos estimados (calibrado)": round(n * fator),
                   "área média do cacho (% da foto)": round(float(areas.mean()), 2) if n else 0.0,
                   "confiança média": round(float(r.boxes.conf.mean()), 2) if n else 0.0})
    if peso:
        linhas[-1]["carga estimada (kg)"] = round(n * fator * peso / 1000, 2)
    d = ImageDraw.Draw(img)
    for x1, y1, x2, y2 in r.boxes.xyxy.numpy():
        d.rectangle([x1, y1, x2, y2], outline=(123, 45, 139), width=max(2, img.width // 300))
    desenhos.append((nome, img, n))
    barra.progress((i + 1) / len(fotos), f"Analisando as fotos ({i + 1} de {len(fotos)})")
barra.empty()

tab = pd.DataFrame(linhas)
a, b, c = st.columns(3)
a.metric("Fotos analisadas", len(tab))
b.metric("Cachos detectados", int(tab["cachos detectados"].sum()), f"{N.br(tab['cachos detectados'].mean())} por foto", delta_color="off", delta_arrow="off")
if peso:
    c.metric("Carga estimada", f"{N.br(tab['carga estimada (kg)'].sum(), 1)} kg", "com calibração", delta_color="off", delta_arrow="off")
else:
    c.metric("Cachos estimados (calibrado)", int(tab["cachos estimados (calibrado)"].sum()))

st.dataframe(tab, width="stretch", hide_index=True)
st.download_button("Baixar planilha (CSV)", tab.to_csv(index=False, sep=";", decimal=",").encode("utf-8-sig"),
                   "contagem_cachos.csv", "text/csv")

st.subheader("Detecções")
cols = st.columns(2)
for i, (nome, img, n) in enumerate(desenhos):
    cols[i % 2].image(img, caption=f"{nome}: {n} cachos", width="stretch")

st.caption("Limitações: modelo treinado com fotos de um vinhedo de cinco cultivares viníferas; cachos atrás das folhas não aparecem; "
           "a área da caixa mede o tamanho aparente do cacho, não o peso.")
