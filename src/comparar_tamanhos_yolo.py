"""Compara os cinco tamanhos do YOLO26 no teste do WGISD com o YOLO26n ajustado neste trabalho.

Lê dados/experimentos_yolo26/*.csv e resultados/yolo26_metricas.json e gera:
  resultados/yolo26_tamanhos.csv, resultados/yolo26_tamanhos_por_cultivar.csv,
  figuras/06_tamanhos_yolo26.png e figuras/06_tamanhos_por_cultivar.png

    python src/comparar_tamanhos_yolo.py
"""
from __future__ import annotations

import json
from pathlib import Path

import matplotlib.pyplot as plt
import numpy as np
import pandas as pd

RAIZ = Path(__file__).resolve().parents[1]
EXP, RES, FIG = RAIZ / "dados" / "experimentos_yolo26", RAIZ / "resultados", RAIZ / "figuras"
ORDEM = ["YOLO26n", "YOLO26s", "YOLO26m", "YOLO26l", "YOLO26x"]
CULTIVARES = {"CDY": "Chardonnay", "CFR": "Cabernet Franc", "CSV": "Cabernet Sauvignon", "SVB": "Sauvignon Blanc", "SYH": "Syrah"}
ROXO, CINZA, LARANJA = "#7b2d8b", "#9a9a9a", "#d35400"


def _nome(m: str) -> str:
    return "YOLO26" + m[-1].lower()


def tabela_tamanhos() -> pd.DataFrame:
    t = pd.read_csv(EXP / "comparativo_teste.csv")
    t["Modelo"] = t.Modelo.map(_nome)
    t = t.set_index("Modelo").loc[ORDEM].reset_index()
    out = pd.DataFrame({
        "Modelo": t.Modelo, "Parâmetros (M)": t["Params (M)"], "GFLOPs": t.GFLOPs,
        "Inferência na GPU (ms)": t["Inferência (ms)"],
        "Precisão": t["Precisão"] / 100, "Revocação": t.Recall / 100, "F1": t.F1 / 100,
        "AP@0,5": t["mAP@0.5"] / 100, "AP@0,75": t["mAP@0.75"] / 100, "mAP@0,5:0,95": t["mAP@[0.5:0.95]"] / 100,
        "Melhor época (val)": t["Melhor época (val)"], "Treino (min)": 60 * t["Tempo de treino (h)"],
    })
    return out


def tabela_cultivares() -> pd.DataFrame:
    g = pd.read_csv(EXP / "comparativo_por_cultivar.csv")
    g["Modelo"] = g.Modelo.map(_nome)
    g["Cultivar"] = g.Grupo.map(CULTIVARES)
    g["AP@0,5"] = g["mAP@0.5"] / 100
    g["mAP@0,5:0,95"] = g["mAP@[0.5:0.95]"] / 100
    return g[["Modelo", "Grupo", "Cultivar", "Imagens", "Instâncias", "AP@0,5", "mAP@0,5:0,95"]]


def figura_tamanhos(t: pd.DataFrame, nosso: dict) -> None:
    fig, axs = plt.subplots(1, 2, figsize=(11, 4.2))
    for ax, col, chave in ((axs[0], "AP@0,5", "mAP50"), (axs[1], "mAP@0,5:0,95", "mAP50_95")):
        ax.plot(t["Parâmetros (M)"], t[col], "-o", color=ROXO, lw=2, ms=7, label="300 épocas, hiperparâmetros padrão")
        for _, r in t.iterrows():
            ax.annotate(r.Modelo[-1], (r["Parâmetros (M)"], r[col]), textcoords="offset points", xytext=(0, 8),
                        ha="center", fontsize=10, color=ROXO, fontweight="bold")
        ax.scatter([2.53], [nosso[chave]], marker="*", s=220, color=LARANJA, zorder=5,
                   label="YOLO26n deste trabalho (80 épocas, ajustado)")
        ax.set_xscale("log")
        ax.xaxis.set_minor_locator(plt.NullLocator())
        ax.set_xticks([2.5, 5, 10, 20, 50]); ax.set_xticklabels(["2,5", "5", "10", "20", "50"])
        ax.set_xlabel("parâmetros (milhões, escala log)")
        ax.set_ylabel(col + " no teste")
        ax.yaxis.set_major_formatter(plt.FuncFormatter(lambda v, _: f"{v:.3f}".replace(".", ",")))
        ax.margins(y=0.15)
        ax.grid(alpha=0.3)
        ax.spines[["top", "right"]].set_visible(False)
    h, l = axs[0].get_legend_handles_labels()
    fig.legend(h, l, loc="lower center", ncol=2, fontsize=9.5, frameon=False)
    axs[0].set_title("IoU de 0,5", fontsize=11)
    axs[1].set_title("média dos IoU de 0,5 a 0,95", fontsize=11)
    fig.tight_layout(rect=(0, 0.08, 1, 1))
    fig.savefig(FIG / "06_tamanhos_yolo26.png", dpi=200)
    plt.close(fig)


def figura_cultivares(g: pd.DataFrame) -> None:
    m = g.pivot(index="Cultivar", columns="Modelo", values="AP@0,5")[ORDEM]
    m = m.loc[m.mean(axis=1).sort_values(ascending=False).index]
    fig, ax = plt.subplots(figsize=(7.5, 3.6))
    im = ax.imshow(m.values, cmap="Purples", vmin=0.6, vmax=0.95, aspect="auto")
    ax.set_xticks(range(len(ORDEM)), [o[-1] for o in ORDEM])
    ax.set_yticks(range(len(m)), m.index)
    ax.set_xlabel("tamanho do YOLO26")
    for i in range(m.shape[0]):
        for j in range(m.shape[1]):
            v = m.values[i, j]
            ax.text(j, i, f"{v:.2f}".replace(".", ","), ha="center", va="center", fontsize=10,
                    color="white" if v > 0.82 else "#1f2430")
    cb = fig.colorbar(im, ax=ax, fraction=0.04, pad=0.02)
    cb.set_label("AP@0,5 no teste")
    cb.ax.yaxis.set_major_formatter(plt.FuncFormatter(lambda v, _: f"{v:.2f}".replace(".", ",")))
    fig.tight_layout()
    fig.savefig(FIG / "06_tamanhos_por_cultivar.png", dpi=200)
    plt.close(fig)


def main() -> None:
    nosso = json.loads((RES / "yolo26_metricas.json").read_text(encoding="utf-8"))["metricas"]["test"]
    t, g = tabela_tamanhos(), tabela_cultivares()
    t.to_csv(RES / "yolo26_tamanhos.csv", index=False)
    g.to_csv(RES / "yolo26_tamanhos_por_cultivar.csv", index=False)
    figura_tamanhos(t, nosso)
    figura_cultivares(g)
    print(t.round(3).to_string(index=False))
    print(g.pivot(index="Cultivar", columns="Modelo", values="AP@0,5")[ORDEM].round(3))
    print("nosso n:", {k: round(v, 3) for k, v in nosso.items()})


if __name__ == "__main__":
    main()
