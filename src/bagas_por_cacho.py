"""Liga as duas partes: estima as bagas por cacho a partir das caixas do YOLO26n.

A Parte 1 mostrou que a chuva na floração é o fator climático que mais derruba o rendimento. O mecanismo agronômico é o
desavinho: flores que não viram baga, cachos com menos bagas. Este módulo testa se a câmera da Parte 2 consegue medir
essa variável. O WGISD traz as bagas visíveis marcadas uma a uma (contribuição de Deng et al. em `contrib/berries`):

1. em cada caixa anotada, conta as bagas marcadas dentro dela;
2. ajusta, no treino, a relação log(bagas) = a + b·log(área da caixa em % da foto);
3. avalia no teste com as caixas anotadas e, depois, com as caixas detectadas pelo YOLO26n (cadeia completa).

A foto CDY_2018 fica de fora, porque as bagas dela estão desalinhadas das caixas (ver a análise exploratória).
Precisa do WGISD em dados/wgisd (o notebook 06 o baixa). Rodar da raiz:

    python src/bagas_por_cacho.py
"""
from __future__ import annotations

import json
from pathlib import Path

import matplotlib.pyplot as plt
import numpy as np
import pandas as pd
from PIL import Image
from scipy import stats

RAIZ = Path(__file__).resolve().parents[1]
WGISD, RES, FIG = RAIZ / "dados" / "wgisd", RAIZ / "resultados", RAIZ / "figuras"
PESOS = RAIZ / "modelos" / "yolo26n_wgisd_best.pt"
EXCLUIR = {"CDY_2018"}
ROXO, CINZA, LARANJA = "#7b2d8b", "#9a9a9a", "#d35400"
CULTIVARES = {"CDY": "Chardonnay", "CFR": "Cabernet Franc", "CSV": "Cabernet Sauvignon", "SVB": "Sauvignon Blanc",
              "SYH": "Syrah"}


def _caixas(nome: str, w: int, h: int) -> np.ndarray:
    b = np.loadtxt(WGISD / "data" / f"{nome}.txt", ndmin=2)
    cx, cy, bw, bh = b[:, 1] * w, b[:, 2] * h, b[:, 3] * w, b[:, 4] * h
    return np.c_[cx - bw / 2, cy - bh / 2, cx + bw / 2, cy + bh / 2]


def _bagas(nome: str) -> np.ndarray:
    return np.loadtxt(WGISD / "contrib" / "berries" / f"{nome}-berries.txt", ndmin=2)


def _area_pct(b: np.ndarray, w: int, h: int) -> np.ndarray:
    return (b[:, 2] - b[:, 0]) * (b[:, 3] - b[:, 1]) / (w * h) * 100


def tabela_caixas() -> pd.DataFrame:
    """Uma linha por caixa anotada: área em % da foto e bagas marcadas dentro."""
    linhas = []
    for divisao in ("train", "test"):
        for nome in (WGISD / f"{divisao}.txt").read_text().split():
            if nome in EXCLUIR:
                continue
            w, h = Image.open(WGISD / "data" / f"{nome}.jpg").size
            b, p = _caixas(nome, w, h), _bagas(nome)
            dentro = [int(((p[:, 0] >= x0) & (p[:, 0] <= x1) & (p[:, 1] >= y0) & (p[:, 1] <= y1)).sum())
                      for x0, y0, x1, y1 in b]
            for a, k in zip(_area_pct(b, w, h), dentro):
                linhas.append({"foto": nome, "divisao": divisao, "cultivar": nome[:3], "area_pct": a, "bagas": k})
    d = pd.DataFrame(linhas)
    return d[d.bagas > 0].reset_index(drop=True)


def ajustar(d: pd.DataFrame) -> np.ndarray:
    tr = d[d.divisao == "train"]
    return np.polyfit(np.log(tr.area_pct), np.log(tr.bagas), 1)


def prever(coef: np.ndarray, area_pct) -> np.ndarray:
    return np.exp(np.polyval(coef, np.log(np.asarray(area_pct, dtype=float))))


def avaliar_deteccoes(d: pd.DataFrame, coef: np.ndarray, conf: float = 0.25) -> pd.DataFrame:
    """Cadeia completa no teste: foto → caixas do YOLO26n → bagas estimadas, comparadas com as bagas marcadas."""
    from ultralytics import YOLO
    modelo = YOLO(str(PESOS))
    linhas = []
    for nome in (WGISD / "test.txt").read_text().split():
        if nome in EXCLUIR:
            continue
        img = Image.open(WGISD / "data" / f"{nome}.jpg").convert("RGB")
        w, h = img.size
        r = modelo.predict(np.array(img)[:, :, ::-1], conf=conf, imgsz=640, device="cpu", verbose=False)[0]
        b = r.boxes.xyxy.numpy()
        linhas.append({"foto": nome, "cultivar": nome[:3], "cachos_detectados": len(b),
                       "bagas_estimadas": float(prever(coef, _area_pct(b, w, h)).sum()) if len(b) else 0.0,
                       "bagas_marcadas_nas_caixas": int(d[d.foto == nome].bagas.sum()),
                       "bagas_marcadas_na_foto": len(_bagas(nome))})
    return pd.DataFrame(linhas)


def resumo(d: pd.DataFrame, coef: np.ndarray, f: pd.DataFrame) -> dict:
    te = d[d.divisao == "test"]
    p = prever(coef, te.area_pct)
    erro = lambda est, ref: float((np.abs(est - ref) / ref).mean() * 100)
    return {
        "caixas": len(d), "caixas_teste": len(te),
        "bagas_por_cacho_mediana": {CULTIVARES[k]: float(v) for k, v in d.groupby("cultivar").bagas.median().items()},
        "coef_log_log": {"intercepto": float(coef[1]), "inclinacao": float(coef[0])},
        "spearman_area_bagas_todas": float(stats.spearmanr(d.area_pct, d.bagas)[0]),
        "teste_por_cacho_r": float(stats.pearsonr(p, te.bagas)[0]),
        "teste_por_cacho_erro_pct": erro(p, te.bagas),
        "deteccao_por_foto_r": float(stats.pearsonr(f.bagas_estimadas, f.bagas_marcadas_na_foto)[0]),
        "deteccao_por_foto_erro_pct": erro(f.bagas_estimadas, f.bagas_marcadas_na_foto),
        "deteccao_por_foto_vies_pct": float(((f.bagas_estimadas - f.bagas_marcadas_na_foto) /
                                             f.bagas_marcadas_na_foto).mean() * 100),
        "contagem_de_cachos_x_bagas_r": float(stats.pearsonr(f.cachos_detectados, f.bagas_marcadas_na_foto)[0]),
        "fotos_teste": len(f),
    }


def figura(d: pd.DataFrame, coef: np.ndarray, f: pd.DataFrame, r: dict) -> None:
    plt.rcParams.update({"font.size": 12})
    fig, axs = plt.subplots(1, 2, figsize=(12.5, 4.8))
    ax = axs[0]
    te = d[d.divisao == "test"]
    ax.scatter(d[d.divisao == "train"].area_pct, d[d.divisao == "train"].bagas, s=6, alpha=0.25, color=CINZA,
               label="cachos de treino")
    ax.scatter(te.area_pct, te.bagas, s=9, alpha=0.6, color=ROXO, label="cachos de teste")
    xs = np.geomspace(d.area_pct.min(), d.area_pct.max(), 100)
    ax.plot(xs, prever(coef, xs), color=LARANJA, lw=2.2, label="ajuste no treino")
    ax.set(xscale="log", yscale="log", xlabel="área da caixa (% da foto)", ylabel="bagas visíveis no cacho",
           title=f"Tamanho do cacho e bagas (r = {r['teste_por_cacho_r']:.2f} no teste)".replace(".", ","))
    ax.legend(frameon=False, fontsize=10, loc="upper left")
    ax = axs[1]
    for cv, g in f.groupby("cultivar"):
        ax.scatter(g.bagas_marcadas_na_foto, g.bagas_estimadas, s=30, alpha=0.8, label=CULTIVARES[cv])
    lim = [0, max(f.bagas_marcadas_na_foto.max(), f.bagas_estimadas.max()) * 1.05]
    ax.plot(lim, lim, "--", color="#555", lw=1)
    ax.set(xlim=lim, ylim=lim, xlabel="bagas marcadas na foto", ylabel="bagas estimadas pelas caixas do YOLO26n",
           title=f"Cadeia completa, por foto de teste (r = {r['deteccao_por_foto_r']:.2f})".replace(".", ","))
    ax.legend(frameon=False, fontsize=9, loc="upper left")
    for a in axs:
        a.spines[["top", "right"]].set_visible(False)
        a.grid(alpha=0.25)
    fig.tight_layout()
    fig.savefig(FIG / "06_bagas_por_cacho.png", dpi=200)
    plt.close(fig)


def main() -> None:
    d = tabela_caixas()
    coef = ajustar(d)
    f = avaliar_deteccoes(d, coef)
    r = resumo(d, coef, f)
    d.to_csv(RES / "bagas_por_caixa.csv", index=False)
    f.to_csv(RES / "bagas_por_foto_teste.csv", index=False)
    (RES / "bagas_por_cacho.json").write_text(json.dumps(r, ensure_ascii=False, indent=1), encoding="utf-8")
    figura(d, coef, f, r)
    print(json.dumps(r, ensure_ascii=False, indent=1))


if __name__ == "__main__":
    main()
