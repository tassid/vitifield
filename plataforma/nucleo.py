"""Funções compartilhadas pelas páginas da plataforma: caminhos, dados e modelos (com cache do Streamlit)."""
from __future__ import annotations

import json
import sys
from pathlib import Path

import numpy as np
import pandas as pd
import streamlit as st

RAIZ = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(RAIZ / "src"))

import atributos as A  # noqa: E402
import modelagem as M  # noqa: E402

DADOS, RES, FIG, MODELOS = RAIZ / "dados", RAIZ / "resultados", RAIZ / "figuras", RAIZ / "modelos"
ROXO, AZUL, LARANJA, VERDE, CINZA = "#7b2d8b", "#2e86c1", "#d35400", "#1e8449", "#9a9a9a"
ATRIBUTOS = ["cod_ibge"] + M.CONJUNTOS["completo"]
MODELO_PRINCIPAL = "Lasso"


def configurar(titulo: str) -> None:
    st.set_page_config(page_title=f"VitiField | {titulo}", page_icon="🍇", layout="wide")
    st.sidebar.markdown("### 🍇 VitiField\nIA na estimativa da safra de uva")
    st.sidebar.caption("Projeto final TCA30, PPGTCA/UTFPR. Dados públicos: IBGE, ERA5 e WGISD.")


def br(v: float, casas: int = 1) -> str:
    """Número no formato brasileiro (vírgula decimal, ponto de milhar)."""
    s = f"{v:,.{casas}f}"
    return s.replace(",", "X").replace(".", ",").replace("X", ".")


@st.cache_data
def tabela() -> pd.DataFrame:
    """Safras 2001 a 2025 por município, com rendimento em t/ha e os índices climáticos."""
    tab = pd.read_csv(DADOS / "processados" / "tabela_analitica.csv")
    d = M.preparar(tab, "uva")
    coords = pd.read_csv(DADOS / "brutos" / "municipios_selecionados.csv")[["cod_ibge", "latitude", "longitude", "area_media_ha"]]
    return d.merge(coords, on="cod_ibge", how="left")


@st.cache_data
def municipios() -> pd.DataFrame:
    d = tabela()
    g = d.groupby(["cod_ibge", "municipio"]).agg(
        rendimento_medio=("rend_t_ha", "mean"), cv=("rend_t_ha", lambda s: 100 * s.std() / s.mean()),
        area_media_ha=("area_media_ha", "first"), latitude=("latitude", "first"), longitude=("longitude", "first"),
        altitude_m=("altitude_m", "first"), ultima_safra=("rend_t_ha", "last")).reset_index()
    grupos = RES / "agrupamento_municipios.csv"
    if grupos.exists():
        gr = pd.read_csv(grupos)
        g["grupo"] = g.municipio.map(dict(zip(gr.municipio, gr.grupo_nome)))
    return g


@st.cache_resource
def modelos_avaliados() -> dict:
    """Modelos treinados com as safras 2001 a 2019 (os mesmos avaliados no relatório)."""
    import joblib
    return joblib.load(RES / "modelos_uva.joblib")


@st.cache_resource
def modelo_producao():
    """Lasso reajustado com todas as safras (2001 a 2025), com o alpha escolhido na validação, para simular safras novas."""
    import joblib
    from sklearn.base import clone
    avaliado = joblib.load(RES / "modelos_uva.joblib")[MODELO_PRINCIPAL]
    d = tabela()
    m = clone(avaliado).fit(d[ATRIBUTOS], d[M.ALVO])
    return m


@st.cache_data
def resultados() -> pd.DataFrame:
    return pd.read_csv(RES / "tabela_comparacao_uva.csv")


@st.cache_data
def json_res(nome: str) -> dict:
    p = RES / nome
    return json.loads(p.read_text(encoding="utf-8")) if p.exists() else {}


def contribuicoes(modelo, linha: pd.DataFrame, base: pd.DataFrame) -> pd.Series:
    """Quanto cada atributo empurra a previsão (t/ha) em relação a uma linha de base, num modelo linear em pipeline."""
    pipe = modelo
    X = pipe.named_steps["media_mun"].transform(linha[ATRIBUTOS])
    Xb = pipe.named_steps["media_mun"].transform(base[ATRIBUTOS])
    Z = pipe.named_steps["padronizacao"].transform(pipe.named_steps["imputacao"].transform(X))
    Zb = pipe.named_steps["padronizacao"].transform(pipe.named_steps["imputacao"].transform(Xb))
    coef = pipe.named_steps["modelo"].coef_
    nomes = [A.CURTO.get(c, {"media_hist_mun": "Média do município", "ano": "Ano", "rend_ano_anterior": "Rendimento do ano anterior"}.get(c, c))
             for c in X.columns]
    return pd.Series((Z[0] - Zb.mean(axis=0)) * coef, index=nomes)


@st.cache_resource
def detector():
    from ultralytics import YOLO
    return YOLO(str(MODELOS / "yolo26n_wgisd_best.pt"))
