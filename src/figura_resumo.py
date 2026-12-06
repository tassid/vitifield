"""Figura-resumo do trabalho (figuras/00_resumo.png): dados, modelos e resultados das duas partes e o que as liga."""
from pathlib import Path

import matplotlib.pyplot as plt
from matplotlib.patches import FancyArrowPatch, FancyBboxPatch

FIG = Path(__file__).resolve().parents[1] / "figuras"
ROXO, VERDE, CINZA, CLARO = "#7b2d8b", "#2e7d32", "#555555", "#f4eef6"


def caixa(ax, x, y, w, h, titulo, corpo, cor):
    ax.add_patch(FancyBboxPatch((x, y), w, h, boxstyle="round,pad=0.02,rounding_size=0.03", fc=CLARO, ec=cor, lw=1.6))
    ax.text(x + w / 2, y + h - 0.07, titulo, ha="center", va="top", fontsize=11.5, weight="bold", color=cor)
    ax.text(x + w / 2, y + h - 0.2, corpo, ha="center", va="top", fontsize=9.6, color="#222", linespacing=1.35)


def seta(ax, x0, y0, x1, y1, cor=CINZA):
    ax.add_patch(FancyArrowPatch((x0, y0), (x1, y1), arrowstyle="-|>", mutation_scale=16, color=cor, lw=1.6))


def main():
    fig, ax = plt.subplots(figsize=(14, 5.4))
    ax.set(xlim=(0, 4.95), ylim=(0.05, 1.95))
    ax.axis("off")
    w, h = 1.08, 0.58
    xs = (0.05, 1.37, 2.69)
    linhas = [
        (1.2, ROXO, "Parte 1 · município",
         [("Dados", "IBGE (rendimento, 2001 a 2025)\nERA5 (clima diário)\n18 municípios do RS"),
          ("Modelos", "8 regressores com validação\npor ano; k-means; 5 classificadores\nmodelo antecipado (até novembro)"),
          ("Resultado", "Lasso: −14% de erro vs média\nchuva e radiação na floração\nconferido com Cadastro, SISDEVIN e INMET")]),
        (0.2, VERDE, "Parte 2 · vinhedo",
         [("Dados", "WGISD (Embrapa)\n300 fotos, 4.430 cachos\n5 cultivares viníferas"),
          ("Modelos", "YOLO26n ajustado\ncinco tamanhos comparados\nlimiar escolhido na validação"),
          ("Resultado", "AP@0,5 de 0,87\nerro de 1,7 cacho por foto\nbagas por foto: r = 0,75")])]
    for y, cor, nome, etapas in linhas:
        ax.text(0.05, y + h + 0.06, nome, fontsize=12.5, weight="bold", color=cor)
        for x, (t, c) in zip(xs, etapas):
            caixa(ax, x, y, w, h, t, c, cor)
        seta(ax, xs[0] + w + 0.03, y + h / 2, xs[1] - 0.03, y + h / 2, cor)
        seta(ax, xs[1] + w + 0.03, y + h / 2, xs[2] - 0.03, y + h / 2, cor)
    # ligação
    x0 = xs[2] + w + 0.22
    ax.add_patch(FancyBboxPatch((x0, 0.45), 0.95, 1.05, boxstyle="round,pad=0.02,rounding_size=0.03", fc="#fff6e0",
                                ec="#d35400", lw=1.6))
    ax.text(x0 + 0.475, 1.44, "O que liga as partes", ha="center", va="top", fontsize=11.5, weight="bold", color="#d35400")
    ax.text(x0 + 0.475, 1.27, "chuva na floração\n↓\nmenos bagas por cacho\n(desavinho)\n↓\na câmera estima\nas bagas de cada foto",
            ha="center", va="top", fontsize=9.8, linespacing=1.3)
    seta(ax, xs[2] + w + 0.03, 1.2 + h / 2, x0 - 0.03, 1.2, "#d35400")
    seta(ax, xs[2] + w + 0.03, 0.2 + h / 2, x0 - 0.03, 0.75, "#d35400")
    fig.tight_layout()
    fig.savefig(FIG / "00_resumo.png", dpi=200, bbox_inches="tight")
    plt.close(fig)


if __name__ == "__main__":
    main()
