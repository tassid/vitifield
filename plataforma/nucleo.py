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
# Na versão on-line (GitHub Pages) o Python roda dentro do navegador (Pyodide), sem PyTorch nem arquivos .joblib.
NO_NAVEGADOR = sys.platform == "emscripten"
DETECCOES_EXEMPLO = RAIZ / "plataforma" / "web" / "deteccoes_exemplo.json"


def configurar(titulo: str) -> None:
    st.set_page_config(page_title=f"{titulo} | VitiField", page_icon=":material/eco:", layout="wide")
    st.sidebar.markdown("**VitiField**  \nPrevisão da safra de uva")
    st.sidebar.caption("Projeto final TCA30, PPGTCA/UTFPR")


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


@st.cache_resource(show_spinner="Ajustando os modelos (só na primeira vez)")
def modelos_avaliados() -> dict:
    """Modelos treinados com as safras 2001 a 2019 (os mesmos avaliados no relatório)."""
    if not NO_NAVEGADOR:
        try:
            import joblib
            return joblib.load(RES / "modelos_uva.joblib")
        except Exception:
            pass
    return reconstruir_modelos()


def reconstruir_modelos() -> dict:
    """Reajusta cada modelo nas safras 2001 a 2019 com os hiperparâmetros escolhidos no notebook 04.

    Usado quando o arquivo .joblib não pode ser lido (versão on-line ou outra versão do scikit-learn)."""
    import ast
    import warnings
    from sklearn.base import clone

    hiper = pd.read_csv(RES / "resultados_uva.csv").set_index("Modelo")["Hiperparâmetros"]
    Xtr, ytr, *_ = M.dividir(tabela(), M.CONJUNTOS["completo"])
    modelos = {}
    for nome, (est, grade) in M.catalogo_modelos().items():
        curtos = ast.literal_eval(hiper.get(nome, "{}"))
        params = {next(k for k in grade if k.split("__")[-1] == c): v for c, v in curtos.items()}
        m = clone(est).set_params(**params)
        m.set_params(**{k: 1 for k in m.get_params() if k.endswith("n_jobs")})   # o navegador não tem processos paralelos
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            modelos[nome] = m.fit(Xtr, ytr)
    return modelos


@st.cache_resource
def modelo_producao():
    """Lasso reajustado com todas as safras (2001 a 2025), com o alpha escolhido na validação, para simular safras novas."""
    from sklearn.base import clone
    avaliado = modelos_avaliados()[MODELO_PRINCIPAL]
    d = tabela()
    return clone(avaliado).fit(d[ATRIBUTOS], d[M.ALVO])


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


def chave_foto(conteudo: bytes) -> str:
    import hashlib
    return hashlib.sha1(conteudo).hexdigest()


@st.cache_data
def deteccoes_exemplo() -> dict:
    """Detecções do YOLO26n nas fotos de exemplo, feitas no computador com rigor 0,05 (o navegador não roda PyTorch)."""
    return json.loads(DETECCOES_EXEMPLO.read_text(encoding="utf-8")) if DETECCOES_EXEMPLO.exists() else {}


CLASSES = ["abaixo", "normal", "acima"]


@st.cache_resource
def classificador_producao():
    """Regressão logística (C = 1, escolhida na validação do notebook 07) reajustada com todas as safras.

    Classe da safra: anomalia em relação à média do município, com limiares nos tercis de todas as safras.
    Devolve o modelo e os limiares (em % de anomalia)."""
    from sklearn.impute import SimpleImputer
    from sklearn.linear_model import LogisticRegression
    from sklearn.pipeline import Pipeline
    from sklearn.preprocessing import StandardScaler

    d = tabela().copy()
    d["anomalia"] = 100 * (d.rend_t_ha / d.groupby("cod_ibge").rend_t_ha.transform("mean") - 1)
    q1, q2 = np.quantile(d.anomalia, [1 / 3, 2 / 3])
    y = np.where(d.anomalia < q1, "abaixo", np.where(d.anomalia > q2, "acima", "normal"))
    clf = Pipeline([("imputacao", SimpleImputer(strategy="median")), ("padronizacao", StandardScaler()),
                    ("modelo", LogisticRegression(C=1.0, max_iter=5000))])
    clf.fit(d[A.CLIMATICOS + ["ano"]], y)
    return clf, (float(q1), float(q2))


def probabilidades(clf, linha: pd.DataFrame) -> pd.Series:
    p = clf.predict_proba(linha[A.CLIMATICOS + ["ano"]])[0]
    return pd.Series(p, index=clf.classes_).reindex(CLASSES)


# cenários prontos: (descrição, {atributo: (operação, valor)}); "x" multiplica, "+" soma
CENARIOS = {
    "Clima real da safra": ("o clima observado na safra de partida", {}),
    "Floração chuvosa": ("50% mais chuva e 10% menos radiação de setembro a novembro",
                         {"chuva_pri": ("x", 1.5), "rad_pri": ("x", 0.9)}),
    "Floração seca e ensolarada": ("40% menos chuva e 8% mais radiação de setembro a novembro",
                                   {"chuva_pri": ("x", 0.6), "rad_pri": ("x", 1.08)}),
    "Geada tardia": ("3 dias a mais com mínima até 2 °C na floração", {"geada_pri": ("+", 3)}),
    "Colheita chuvosa": ("o dobro de chuva em março", {"chuva_col": ("x", 2.0)}),
    "Inverno ameno": ("4 dias a menos de geada no inverno", {"geada_inv": ("+", -4)}),
}


def aplicar_cenario(base: pd.DataFrame, nome: str, limites: dict) -> pd.DataFrame:
    s = base.copy()
    for c, (op, v) in CENARIOS[nome][1].items():
        novo = s[c] * v if op == "x" else s[c] + v
        lo, hi = limites[c]
        s[c] = novo.clip(lo, hi)
    return s


def gps_da_foto(img) -> tuple[float, float] | None:
    """Latitude e longitude gravadas no EXIF da foto (celulares e câmeras com GPS), ou None."""
    try:
        gps = img.getexif().get_ifd(0x8825)
    except Exception:
        return None
    if not gps or 2 not in gps or 4 not in gps:
        return None

    def graus(v):
        g, m, s = (float(x) for x in v)
        return g + m / 60 + s / 3600

    lat, lon = graus(gps[2]), graus(gps[4])
    if str(gps.get(1, "N")).upper().startswith("S"):
        lat = -lat
    if str(gps.get(3, "E")).upper().startswith("W"):
        lon = -lon
    return lat, lon


@st.cache_data(show_spinner=False, max_entries=500)
def detectar(conteudo: bytes, conf: float) -> dict | None:
    """Roda o YOLO26n numa foto (bytes) e guarda o resultado; mudar outros controles não roda o modelo de novo.

    No navegador usa as detecções já feitas das fotos de exemplo e devolve None para fotos novas."""
    if NO_NAVEGADOR:
        r = deteccoes_exemplo().get(chave_foto(conteudo))
        if r is None:
            return None
        manter = np.asarray(r["conf"]) >= conf
        return {k: np.asarray(r[k], dtype=float).reshape(-1, 4)[manter] for k in ("xyxy", "xywhn")} | {"conf": np.asarray(r["conf"])[manter]}
    import io
    from PIL import Image
    img = Image.open(io.BytesIO(conteudo)).convert("RGB")
    r = detector().predict(np.array(img)[:, :, ::-1], conf=conf, imgsz=640, device="cpu", verbose=False)[0]
    return {"xyxy": r.boxes.xyxy.numpy(), "xywhn": r.boxes.xywhn.numpy(), "conf": r.boxes.conf.numpy()}


ATRIBUTOS_ANTECIPADOS = ["cod_ibge"] + M.CONJUNTOS["antecipado"]
RMSE_TESTE = {"completo": 3.751, "antecipado": 3.877, "referência": 4.370}   # Lasso no teste 2020 a 2025 (notebook 04)


@st.cache_resource
def modelo_antecipado():
    """Lasso (mesmo alpha do modelo principal) com só o clima até novembro (dormência e floração), reajustado com todas as safras."""
    from sklearn.base import clone
    avaliado = modelos_avaliados()[MODELO_PRINCIPAL]
    d = tabela()
    return clone(avaliado).fit(d[ATRIBUTOS_ANTECIPADOS], d[M.ALVO])


@st.cache_data
def previsoes_recentes() -> pd.DataFrame:
    """Previsão da safra 2026 (clima completo, IBGE ainda não publicou) e da safra 2027 (antecipada, clima até 30/11/2026)."""
    bruto = json.loads((DADOS / "processados" / "indices_safras_recentes.json").read_text(encoding="utf-8"))["municipios"]
    d = tabela()
    mun = municipios().set_index("cod_ibge")
    ultimo = d.sort_values("ano").groupby("cod_ibge").last()
    linhas = []
    for cod, safras in bruto.items():
        cod = int(cod)
        r26 = {"cod_ibge": cod, "ano": 2026, "rend_ano_anterior": float(ultimo.loc[cod, "rend_t_ha"]), **safras["2026"]}
        x26 = pd.DataFrame([r26])
        p26 = float(modelo_producao().predict(x26[ATRIBUTOS])[0])
        r27 = {"cod_ibge": cod, "ano": 2027, "rend_ano_anterior": p26, **safras["2027"]}
        if all(c in safras["2027"] for c in A.CLIMATICOS):   # verão e colheita já encerrados: modelo completo
            p27 = float(modelo_producao().predict(pd.DataFrame([r27])[ATRIBUTOS])[0])
        else:
            p27 = float(modelo_antecipado().predict(pd.DataFrame([r27]).reindex(columns=ATRIBUTOS_ANTECIPADOS))[0])
        media = float(mun.loc[cod, "rendimento_medio"])
        prob = probabilidades(classificador_producao()[0], x26.reindex(columns=A.CLIMATICOS + ["ano"]))
        linhas.append({"cod_ibge": cod, "municipio": mun.loc[cod, "municipio"], "latitude": mun.loc[cod, "latitude"],
                       "longitude": mun.loc[cod, "longitude"], "área (ha)": mun.loc[cod, "area_media_ha"],
                       "média 2001-2025 (t/ha)": media, "safra 2025 observada (t/ha)": float(ultimo.loc[cod, "rend_t_ha"]),
                       "safra 2026 prevista (t/ha)": p26, "2026 vs média (%)": 100 * (p26 / media - 1),
                       "chance 2026 abaixo (%)": 100 * prob["abaixo"], "chance 2026 acima (%)": 100 * prob["acima"],
                       "safra 2027 antecipada (t/ha)": p27, "2027 vs média (%)": 100 * (p27 / media - 1),
                       "chuva na floração 2027 (mm)": safras["2027"]["chuva_pri"],
                       "radiação na floração 2027 (MJ/m²)": safras["2027"]["rad_pri"]})
    return pd.DataFrame(linhas).sort_values("área (ha)", ascending=False)


def tabela_br(df: pd.DataFrame, casas: int | dict = 1):
    """Tabela com números no formato brasileiro (vírgula decimal, ponto de milhar)."""
    num = df.select_dtypes("number").columns
    fmt = {c: (casas.get(c, 1) if isinstance(casas, dict) else casas) for c in num}
    return df.style.format({c: (lambda v, k=k: "" if pd.isna(v) else br(v, k)) for c, k in fmt.items()})


def grafico_br(fig):
    """Gráfico Plotly com vírgula decimal e fonte da plataforma."""
    fig.update_layout(separators=",.", font=dict(family="sans-serif", size=13))
    return fig


@st.cache_data(ttl=3600, show_spinner="Buscando a previsão do tempo")
def previsao_minimas(lats: tuple, lons: tuple) -> pd.DataFrame:
    """Mínimas diárias previstas (°C) para os próximos 7 dias, uma linha por coordenada (Open-Meteo)."""
    url = ("https://api.open-meteo.com/v1/forecast?latitude=" + ",".join(map(str, lats)) + "&longitude=" +
           ",".join(map(str, lons)) + "&daily=temperature_2m_min&timezone=America%2FSao_Paulo&forecast_days=7")
    if NO_NAVEGADOR:
        from pyodide.http import open_url
        dados = json.loads(open_url(url).read())
    else:
        import urllib.request
        with urllib.request.urlopen(url, timeout=30) as r:
            dados = json.loads(r.read())
    dados = dados if isinstance(dados, list) else [dados]
    return pd.DataFrame([d["daily"]["temperature_2m_min"] for d in dados], columns=dados[0]["daily"]["time"])


def clima_ate() -> tuple[str, bool]:
    """Data do último dia de clima nas safras recentes e se a safra 2027 já tem o ciclo completo."""
    doc = json.loads((DADOS / "processados" / "indices_safras_recentes.json").read_text(encoding="utf-8"))
    ate = doc.get("ate", "2026-11-30")
    completa = all(c in next(iter(doc["municipios"].values())).get("2027", {}) for c in A.CLIMATICOS)
    return pd.Timestamp(ate).strftime("%d/%m/%Y"), completa
