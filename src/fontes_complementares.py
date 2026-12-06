"""Confere os dados e o modelo da Parte 1 com três fontes independentes.

1. Cadastro Vitícola do RS (Embrapa Uva e Vinho, edições 2008-2012 e 2013-2015): área e produção por município,
   cultivar e ano, declaradas pelos viticultores. Dá um segundo rendimento municipal, independente do IBGE.
2. SISDEVIN (Secretaria da Agricultura do RS): uva recebida pelas vinícolas do estado, por safra. Só há total estadual
   público, então a comparação é por ano.
3. INMET, estações automáticas A840 (Bento Gonçalves) e A804 (Santana do Livramento): clima medido no chão, para
   conferir os índices calculados com a reanálise ERA5.

Os arquivos de entrada estão em dados/brutos (cadastro_viticola_2008_2015.csv, sisdevin_rs.csv,
inmet_indices_safra.csv); `coletar_cadastro()` e `coletar_inmet()` mostram como foram obtidos. Rodar da raiz:

    python src/fontes_complementares.py
"""
from __future__ import annotations

import json
from pathlib import Path

import matplotlib.pyplot as plt
import numpy as np
import pandas as pd
from scipy import stats
from sklearn.base import clone

import modelagem as M

RAIZ = Path(__file__).resolve().parents[1]
BRUTOS, PROC, RES, FIG = (RAIZ / "dados" / "brutos", RAIZ / "dados" / "processados", RAIZ / "resultados",
                          RAIZ / "figuras")
ROXO, CINZA, LARANJA, VERDE = "#7b2d8b", "#9a9a9a", "#d35400", "#2e7d32"
ESTACOES = {"A840": "Bento Gonçalves", "A804": "Sant'Ana do Livramento"}
URL_CADASTRO = "https://www.cnpuv.embrapa.br/cadastro-viticola/{edicao}/dados/js/dados/{arquivo}"
URL_INMET = "https://portal.inmet.gov.br/uploads/dadoshistoricos/{ano}.zip"


# --------------------------------------------------------------------------- coleta (documentação do que foi baixado)
def coletar_cadastro() -> pd.DataFrame:
    """Lê os arquivos de dados do site do Cadastro Vitícola e soma área e produção por município, ano e classe.

    Classes do Cadastro: V vinífera, A americana, H híbrida, O outras."""
    import requests

    sel = pd.read_csv(BRUTOS / "municipios_selecionados.csv")
    alvo = {_chave(m.split(" - ")[0]): m.split(" - ")[0] for m in sel.municipio}   # nomes vêm como "Bento Gonçalves - RS"
    alvo[_chave("Santana do Livramento")] = "Sant'Ana do Livramento"
    linhas = []
    for edicao in ("rs-2008-2012", "rs-2013-2015"):
        txt = requests.get(URL_CADASTRO.format(edicao=edicao, arquivo="cultivaresMunicipioT.js"), timeout=60).content.decode("utf-8")
        for d in json.loads(txt[txt.index("["): txt.rindex("]") + 1]):
            m = alvo.get(_chave(d["nomemunicipio"]))
            if m:
                linhas.append({"municipio": m, "ano": int(d["ano"]), "classe": d.get("classif") or "O",
                               "area": float(d["totarea"]), "prod": float(d["totproducao"])})
    t = pd.DataFrame(linhas).pivot_table(index=["municipio", "ano"], columns="classe", values=["area", "prod"],
                                         aggfunc="sum", fill_value=0)
    print("classes:", sorted(t.columns.levels[1]), "| municípios:", t.index.get_level_values(0).nunique(), flush=True)
    out = pd.DataFrame({"area_ha": t["area"].sum(axis=1), "prod_t": t["prod"].sum(axis=1)})
    for c in "VAHO":
        out[f"area_{c}"] = t[("area", c)] if ("area", c) in t.columns else 0.0
        out[f"prod_{c}"] = t[("prod", c)] if ("prod", c) in t.columns else 0.0
    return out.reset_index()


# Os índices das estações do INMET são calculados em src/inmet.py (python src/inmet.py).


def conferir_cadastro() -> float:
    """Baixa de novo o Cadastro Vitícola e compara com o CSV salvo; devolve a maior diferença."""
    novo = coletar_cadastro().set_index(["municipio", "ano"]).sort_index()
    salvo = pd.read_csv(BRUTOS / "cadastro_viticola_2008_2015.csv").set_index(["municipio", "ano"]).sort_index()
    cols = [c for c in salvo.columns if c in novo.columns]
    dif = (novo.loc[salvo.index, cols] - salvo[cols]).abs().max()
    print(dif.round(3).to_string())
    return float(dif.max())


def _chave(s: str) -> str:
    import unicodedata
    return "".join(ch for ch in unicodedata.normalize("NFD", s).lower() if ch.isalpha())


# --------------------------------------------------------------------------- 1. Cadastro Vitícola x IBGE
def comparar_cadastro(d: pd.DataFrame) -> tuple[pd.DataFrame, dict]:
    c = pd.read_csv(BRUTOS / "cadastro_viticola_2008_2015.csv")
    c["rend_cad"] = c.prod_t / c.area_ha
    c["pct_vinifera"] = 100 * c.area_V / c.area_ha
    m = c.merge(d[["municipio", "ano", M.ALVO, "area_colhida_ha", "producao_t"]], on=["municipio", "ano"])
    m = m.rename(columns={M.ALVO: "rend_ibge"})
    m["prev"] = _previsoes_fora_do_ano(d, m.ano.unique()).set_index(["municipio", "ano"]).loc[
        list(zip(m.municipio, m.ano)), "prev"].to_numpy()
    for col in ("rend_ibge", "rend_cad", "prev"):
        m[col + "_anom"] = m[col] - m.groupby("municipio")[col].transform("mean")
    m = m.sort_values(["municipio", "ano"])
    rep = lambda s: m.groupby("municipio")[s].diff().round(3).eq(0)[m.ano > m.ano.min()].mean()
    regional = m.groupby("ano")[["rend_ibge", "rend_cad"]].mean()
    res = {
        "n": len(m),
        "razao_area_mediana": float((m.area_colhida_ha / m.area_ha).median()),
        "razao_producao_mediana": float((m.producao_t / m.prod_t).median()),
        "r_nivel": float(stats.pearsonr(m.rend_ibge, m.rend_cad)[0]),
        "r_anomalias": float(stats.pearsonr(m.rend_ibge_anom, m.rend_cad_anom)[0]),
        "r_media_regional_anual": float(stats.pearsonr(regional.rend_ibge, regional.rend_cad)[0]),
        "repete_ano_anterior_ibge": float(rep("rend_ibge")),
        "repete_ano_anterior_cadastro": float(rep("rend_cad")),
    }
    for alvo in ("rend_ibge", "rend_cad"):
        a, p = m[alvo + "_anom"], m.prev_anom
        res[f"r_modelo_{alvo}"] = float(stats.pearsonr(a, p)[0])
        res[f"rmse_anom_modelo_{alvo}"] = float(np.sqrt(((a - p) ** 2).mean()))
        res[f"rmse_anom_sem_modelo_{alvo}"] = float(np.sqrt((a ** 2).mean()))
    res["ic95_dif_r"] = _ic_dif_r(m)
    mun = m.groupby("municipio").agg(pct_vinifera=("pct_vinifera", "mean"), rend_ibge=("rend_ibge", "mean"),
                                     rend_cad=("rend_cad", "mean"))
    mun["r_ibge_cadastro"] = m.groupby("municipio").apply(
        lambda g: stats.pearsonr(g.rend_ibge, g.rend_cad)[0], include_groups=False)
    return m, res | {"por_municipio": mun.round(3).reset_index().to_dict("records")}


def _previsoes_fora_do_ano(d: pd.DataFrame, anos) -> pd.DataFrame:
    """Lasso do trabalho reajustado sem o ano previsto (anos até 2019) ou só com 2001 a 2019 (anos de teste)."""
    import joblib
    lasso = joblib.load(RES / "modelos_uva.joblib")["Lasso"]
    cols = ["cod_ibge"] + M.CONJUNTOS["completo"]
    saida = []
    for ano in sorted(anos):
        tr = d[(d.ano <= 2019) & (d.ano != ano)]
        te = d[d.ano == ano]
        saida.append(te[["municipio", "ano", "area_colhida_ha", M.ALVO]].assign(
            prev=clone(lasso).fit(tr[cols], tr[M.ALVO]).predict(te[cols])))
    return pd.concat(saida)


def _ic_dif_r(m: pd.DataFrame, n: int = 2000) -> list[float]:
    """IC 95% da diferença entre as correlações (modelo x Cadastro) e (modelo x IBGE), reamostrando anos."""
    rng, anos, dif = np.random.default_rng(M.SEMENTE), m.ano.unique(), []
    for _ in range(n):
        q = pd.concat([m[m.ano == a] for a in rng.choice(anos, len(anos))])
        an = lambda c: q[c] - q.groupby("municipio")[c].transform("mean")
        dif.append(np.corrcoef(an("rend_cad"), an("prev"))[0, 1] - np.corrcoef(an("rend_ibge"), an("prev"))[0, 1])
    return [float(x) for x in np.percentile(dif, [2.5, 97.5])]


# --------------------------------------------------------------------------- 2. SISDEVIN x IBGE x modelo
def comparar_sisdevin(d: pd.DataFrame, ibge_rs: dict[int, float]) -> tuple[pd.DataFrame, dict]:
    s = pd.read_csv(BRUTOS / "sisdevin_rs.csv")
    s["ibge_rs_mil_t"] = s.ano.map(ibge_rs) / 1000
    p = _previsoes_fora_do_ano(d, range(2001, 2026))
    reg = p.groupby("ano").apply(lambda g: pd.Series({
        "rend_obs": np.average(g[M.ALVO], weights=g.area_colhida_ha),
        "rend_prev": np.average(g.prev, weights=g.area_colhida_ha)}), include_groups=False).reset_index()
    x = s.merge(reg, on="ano")
    res = {"anos": x.ano.tolist()}
    for a, b in (("uva_industrializada_mil_t", "ibge_rs_mil_t"), ("uva_industrializada_mil_t", "rend_prev"),
                 ("ibge_rs_mil_t", "rend_prev"), ("rend_obs", "rend_prev")):
        r, pv = stats.pearsonr(x[a], x[b])
        res[f"r_{a}_x_{b}"], res[f"p_{a}_x_{b}"] = float(r), float(pv)
    # a série muda de fonte em 2015 (Ibravin/Conab antes, SEAPI depois): correlações por fase
    x["fase"] = np.where(x.ano <= 2014, "2009-2014", "2015 em diante")
    res["por_fase"] = {}
    for fase, g in x.groupby("fase"):
        f = {"n": int(len(g))}
        for a, b in (("uva_industrializada_mil_t", "ibge_rs_mil_t"), ("uva_industrializada_mil_t", "rend_prev")):
            r, pv = stats.pearsonr(g[a], g[b])
            f[f"r_{a}_x_{b}"], f[f"p_{a}_x_{b}"] = float(r), float(pv)
        res["por_fase"][fase] = f
    return x, res


# --------------------------------------------------------------------------- 3. INMET x ERA5
def comparar_inmet(d: pd.DataFrame) -> tuple[pd.DataFrame, dict]:
    i = pd.read_csv(BRUTOS / "inmet_indices_safra.csv")
    i["municipio"] = i.estacao.map(ESTACOES)
    m = i.merge(d, left_on=["municipio", "safra"], right_on=["municipio", "ano"], suffixes=("_inmet", ""))
    linhas = []
    for v in [c for c in i.columns if c not in ("estacao", "safra", "municipio", "horas_frio_cos_inv")]:
        for est, q in m.groupby("estacao"):
            q = q[[v + "_inmet", v]].dropna()
            if len(q) >= 5:
                linhas.append({"atributo": v, "estacao": est, "n": len(q), "INMET": q[v + "_inmet"].mean(),
                               "ERA5": q[v].mean(), "viés (ERA5 − INMET)": (q[v] - q[v + "_inmet"]).mean(),
                               "r": stats.pearsonr(q[v + "_inmet"], q[v])[0]})
    t = pd.DataFrame(linhas)
    q = i[["horas_frio_inv", "horas_frio_cos_inv"]].dropna()
    res = {"r_mediana": float(t.r.median()),
           "horas_frio_metodo_r": float(stats.pearsonr(q.horas_frio_inv, q.horas_frio_cos_inv)[0]),
           "horas_frio_metodo_vies": float((q.horas_frio_cos_inv - q.horas_frio_inv).mean()), "horas_frio_metodo_n": len(q)}
    return t, res


# --------------------------------------------------------------------------- figuras
def figura(m: pd.DataFrame, rc: dict, x: pd.DataFrame, t: pd.DataFrame) -> None:
    plt.rcParams.update({"font.size": 12})
    fig, axs = plt.subplots(1, 3, figsize=(15, 5.6))
    ax = axs[0]
    for alvo, cor, nome in (("rend_ibge", CINZA, "IBGE"), ("rend_cad", ROXO, "Cadastro Vitícola")):
        r = rc[f"r_modelo_{alvo}"]
        ax.scatter(m.prev_anom, m[alvo + "_anom"], s=16, alpha=0.6, color=cor,
                   label=f"{nome} (r = {r:.2f})".replace(".", ","))
    lim = [-7, 9]
    ax.plot(lim, lim, "--", color="#555", lw=1)
    ax.set(xlim=(-6, 6), ylim=(-7, 9), xlabel="anomalia prevista pelo Lasso (t/ha)", ylabel="anomalia observada (t/ha)",
           title="Rendimento municipal, 2008 a 2015")
    ax.legend(frameon=False, fontsize=9, loc="upper left")

    ax = axs[1]
    x = x.set_index("ano").reindex(range(x.ano.min(), x.ano.max() + 1)).reset_index()  # quebra a linha em 2020 e 2021
    z = lambda s: (s - s.mean()) / s.std()
    ax.plot(x["ano"], z(x.uva_industrializada_mil_t), "-o", color=ROXO, lw=2, ms=5, label="SISDEVIN (uva recebida)")
    ax.plot(x["ano"], z(x.ibge_rs_mil_t), "-s", color=CINZA, lw=1.5, ms=4, label="IBGE (produção do RS)")
    ax.plot(x["ano"], z(x.rend_prev), "-^", color=LARANJA, lw=1.5, ms=4, label="Lasso (rendimento previsto)")
    ax.axhline(0, color="#bbb", lw=0.8)
    ax.set(xlabel="safra", ylabel="desvio da média (desvios-padrão)", title="Safra estadual")
    ax.legend(frameon=False, fontsize=8.5, loc="lower left")

    ax = axs[2]
    nomes = {"horas_frio_inv": "horas de frio", "tmin_inv": "mínima (inv.)", "geada_inv": "geada (inv.)",
             "gd10_pri": "graus-dia (pri.)", "geada_pri": "geada (pri.)", "chuva_pri": "chuva (pri.)",
             "rad_pri": "radiação (pri.)", "gd10_ver": "graus-dia (ver.)", "tmax_ver": "máxima (ver.)",
             "calor_ver": "dias ≥ 30 °C", "chuva_ver": "chuva (ver.)", "ur_ver": "umidade (ver.)",
             "rad_ver": "radiação (ver.)", "chuva_col": "chuva (mar.)", "rad_col": "radiação (mar.)"}
    p = t.pivot(index="atributo", columns="estacao", values="r").reindex(list(nomes)).dropna(how="all")
    yy = np.arange(len(p))
    ax.barh(yy + 0.2, p["A840"], height=0.38, color=ROXO, label="Bento Gonçalves")
    ax.barh(yy - 0.2, p["A804"], height=0.38, color=CINZA, label="Santana do Livramento")
    ax.set_yticks(yy, [nomes[a] for a in p.index], fontsize=9)
    ax.invert_yaxis()
    ax.axvline(0, color="#555", lw=0.8)
    ax.set(xlim=(-0.5, 1.02), xlabel="correlação entre ERA5 e estação (r)")
    ax.set_title("Clima: ERA5 x estação do INMET", pad=30)
    ax.legend(frameon=False, fontsize=8.5, loc="lower center", bbox_to_anchor=(0.45, 1.0), ncol=2)
    for a in axs:
        a.spines[["top", "right"]].set_visible(False)
        a.grid(alpha=0.25)
        a.xaxis.set_major_formatter(plt.FuncFormatter(lambda v, _: f"{v:g}".replace(".", ",")))
        a.yaxis.set_major_formatter(plt.FuncFormatter(lambda v, _: f"{v:g}".replace(".", ",")))
    axs[2].yaxis.set_major_formatter(plt.NullFormatter())
    axs[2].set_yticks(yy, [nomes[a] for a in p.index], fontsize=9)
    fig.tight_layout()
    fig.savefig(FIG / "08_fontes_complementares.png", dpi=200)
    plt.close(fig)


IBGE_RS = {2008: 776964, 2009: 737363, 2010: 694518, 2011: 830286, 2012: 840251, 2013: 807693, 2014: 812517,
           2015: 876215, 2016: 413735, 2017: 956887, 2018: 823698, 2019: 667239, 2020: 735342, 2021: 951254,
           2022: 734982, 2023: 904794, 2024: 686651, 2025: 959241}  # SIDRA 1613, RS, produção de uva (t)


def main() -> None:
    import warnings
    warnings.filterwarnings("ignore")
    d = M.preparar(pd.read_csv(PROC / "tabela_analitica.csv"))
    m, rc = comparar_cadastro(d)
    x, rs = comparar_sisdevin(d, IBGE_RS)
    t, ri = comparar_inmet(d)
    m.to_csv(RES / "fontes_cadastro_x_ibge.csv", index=False)
    x.to_csv(RES / "fontes_sisdevin_x_ibge.csv", index=False)
    t.round(3).to_csv(RES / "fontes_inmet_x_era5.csv", index=False)
    (RES / "fontes_complementares.json").write_text(json.dumps({"cadastro": rc, "sisdevin": rs, "inmet": ri},
                                                               ensure_ascii=False, indent=1), encoding="utf-8")
    figura(m, rc, x, t)
    print(json.dumps({k: v for k, v in rc.items() if k != "por_municipio"}, indent=1, ensure_ascii=False))
    print(json.dumps(rs, indent=1))
    print(json.dumps(ri, indent=1))
    print(t.round(2).to_string(index=False))


if __name__ == "__main__":
    import sys
    if "--conferir-cadastro" in sys.argv:
        print("pior diferença:", conferir_cadastro())
    else:
        main()
