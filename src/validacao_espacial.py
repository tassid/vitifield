"""Validação deixando um município de fora (leave-one-municipality-out).

A validação principal separa anos (treino 2001-2019, teste 2020-2025), mas
todos os 18 municípios entram no treino. Aqui cada município sai do ajuste dos
coeficientes, uma vez por vez, e o modelo é avaliado nele nas safras de teste.

Dois cenários para o município deixado de fora:
  * "com histórico": a média de rendimento do município em 2001-2019 é
    conhecida (a série do IBGE existe para qualquer município), mas as safras
    dele não entram no ajuste dos coeficientes;
  * "sem histórico": o município é tratado como desconhecido e recebe a média
    geral do treino (caso de uma região sem série nenhuma).

Os hiperparâmetros são os escolhidos na validação principal
(resultados/resultados_uva.csv), para que a única coisa que mude seja quem
entra no ajuste.

Uso:  python src/validacao_espacial.py
"""
from __future__ import annotations

import ast
import json
from pathlib import Path

import numpy as np
import pandas as pd
from sklearn.impute import SimpleImputer
from sklearn.linear_model import Lasso, Ridge
from sklearn.pipeline import make_pipeline
from sklearn.preprocessing import StandardScaler

import modelagem as M

RAIZ = Path(__file__).resolve().parents[1]
RES = RAIZ / "resultados"
FIG = RAIZ / "figuras"


def _hiper(nome: str) -> dict:
    r = pd.read_csv(RES / "resultados_uva.csv")
    return ast.literal_eval(r.loc[r.Modelo == nome, "Hiperparâmetros"].iloc[0])


def _modelo(nome: str):
    h = _hiper(nome)
    base = Lasso(max_iter=50_000, **h) if nome == "Lasso" else Ridge(**h)
    return make_pipeline(SimpleImputer(strategy="median"), StandardScaler(), base)


def rodar(conjunto: str = "completo") -> pd.DataFrame:
    tab = pd.read_csv(RAIZ / "dados" / "processados" / "tabela_analitica.csv")
    d = M.preparar(tab)
    cols = M.CONJUNTOS[conjunto]
    treino_all = d[d.ano < M.ANO_INICIO_TESTE]
    teste_all = d[d.ano >= M.ANO_INICIO_TESTE]
    media_mun = treino_all.groupby("cod_ibge")[M.ALVO].mean()

    linhas = []
    for cod in sorted(d.cod_ibge.unique()):
        tr = treino_all[treino_all.cod_ibge != cod]
        te = teste_all[teste_all.cod_ibge == cod]
        if te.empty:
            continue
        media_geral = float(tr[M.ALVO].mean())
        Xtr = tr[cols].assign(media_hist_mun=tr.cod_ibge.map(media_mun))
        for nome in ("Lasso", "Ridge"):
            mod = _modelo(nome).fit(Xtr, tr[M.ALVO])
            for cenario, media in (("com histórico", media_mun[cod]), ("sem histórico", media_geral)):
                Xte = te[cols].assign(media_hist_mun=media)
                pred = mod.predict(Xte)
                for (_, row), p in zip(te.iterrows(), pred):
                    linhas.append({"municipio": row.municipio, "cod_ibge": cod, "ano": int(row.ano),
                                   "observado": row[M.ALVO], "modelo": nome, "cenario": cenario,
                                   "previsto": float(p), "ref_media_mun": float(media_mun[cod]),
                                   "ref_media_geral": media_geral})
    return pd.DataFrame(linhas)


def _rmse(a, b):
    return float(np.sqrt(np.mean((np.asarray(a) - np.asarray(b)) ** 2)))


def resumo(p: pd.DataFrame) -> dict:
    principal = pd.read_csv(RES / "previsoes_teste_uva.csv")
    out = {"n_municipios": int(p.cod_ibge.nunique()), "n_previsoes": int(len(p) // 4)}
    base = p[(p.modelo == "Lasso") & (p.cenario == "com histórico")]
    out["rmse_ref_media_mun"] = _rmse(base.observado, base.ref_media_mun)
    out["rmse_ref_media_geral"] = _rmse(base.observado, base.ref_media_geral)
    for nome in ("Lasso", "Ridge"):
        out[f"rmse_{nome}_validacao_principal"] = _rmse(principal.observado, principal[nome])
        for cen in ("com histórico", "sem histórico"):
            s = p[(p.modelo == nome) & (p.cenario == cen)]
            chave = f"rmse_{nome}_{'com' if cen == 'com histórico' else 'sem'}_historico"
            out[chave] = _rmse(s.observado, s.previsto)
        s = p[(p.modelo == nome) & (p.cenario == "com histórico")].copy()
        s["erro_mod"] = (s.observado - s.previsto) ** 2
        s["erro_ref"] = (s.observado - s.ref_media_mun) ** 2
        por_mun = s.groupby("municipio")[["erro_mod", "erro_ref"]].mean() ** 0.5
        out[f"{nome}_municipios_que_ganham_da_media"] = int((por_mun.erro_mod < por_mun.erro_ref).sum())
    return out


def tabela_municipios(p: pd.DataFrame) -> pd.DataFrame:
    s = p[(p.modelo == "Lasso") & (p.cenario == "com histórico")]
    g = s.groupby("municipio").apply(
        lambda x: pd.Series({"RMSE Lasso (t/ha)": _rmse(x.observado, x.previsto),
                             "RMSE média do município (t/ha)": _rmse(x.observado, x.ref_media_mun)}),
        include_groups=False)
    g["Ganho (%)"] = 100 * (1 - g["RMSE Lasso (t/ha)"] / g["RMSE média do município (t/ha)"])
    return g.sort_values("Ganho (%)", ascending=False).round(2)


def figura(tab: pd.DataFrame, res: dict) -> Path:
    import matplotlib
    matplotlib.use("Agg")
    import matplotlib.pyplot as plt

    fig, ax = plt.subplots(figsize=(8, 5.2))
    cores = ["#2C6E49" if v > 0 else "#A23B3B" for v in tab["Ganho (%)"]]
    ax.barh(tab.index[::-1], tab["Ganho (%)"][::-1], color=cores[::-1])
    ax.axvline(0, color="#333", lw=0.8)
    piso = -40   # Sant'Ana do Livramento passa muito disso: corta a barra e escreve o valor
    ax.set_xlim(piso - 2, max(45, tab["Ganho (%)"].max() + 5))
    for i, (nome, v) in enumerate(tab["Ganho (%)"][::-1].items()):
        if v < piso:
            ax.text(piso + 1, i, f"{v:.0f}%", va="center", ha="left", fontsize=8, color="white", fontweight="bold")
    ax.set_xlabel("Redução do RMSE em relação à média do município (%)")
    ax.set_title(f"Lasso com cada município fora do ajuste: ganha da média em "
                 f"{res['Lasso_municipios_que_ganham_da_media']} de {res['n_municipios']}", fontsize=11)
    ax.spines[["top", "right"]].set_visible(False)
    fig.tight_layout()
    FIG.mkdir(exist_ok=True)
    caminho = FIG / "10_validacao_espacial.png"
    fig.savefig(caminho, dpi=200)
    plt.close(fig)
    return caminho


def main() -> None:
    p = rodar()
    p.to_csv(RES / "validacao_espacial_previsoes.csv", index=False)
    res = resumo(p)
    tab = tabela_municipios(p)
    tab.to_csv(RES / "validacao_espacial_municipios.csv")
    (RES / "validacao_espacial.json").write_text(json.dumps(res, indent=2, ensure_ascii=False))
    figura(tab, res)
    print(json.dumps(res, indent=2, ensure_ascii=False))
    print(tab.to_string())


if __name__ == "__main__":
    main()
