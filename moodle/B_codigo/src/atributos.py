"""
atributos.py — Etapas 2 e 3 (organização, preparação e engenharia de atributos).

Transforma os dados brutos em uma tabela analítica com UMA LINHA POR
(cultura, município, ano de colheita), contendo:
  * a variável-alvo: rendimento médio (kg/ha) do IBGE;
  * atributos estruturais: ano, rendimento do ano anterior;
  * atributos agroclimáticos da safra, calculados por fase fenológica.

Safra do ano Y (ano de colheita informado pelo IBGE) = 1º/maio de Y-1 a 31/mar de Y.
Fases (válidas para videira e macieira no Sul do Brasil, com pequenas diferenças
entre cultivares):
  inv  (dormência)          maio a agosto de Y-1
  pri  (brotação/floração)  setembro a novembro de Y-1
  ver  (crescimento/maturação) dezembro de Y-1 a fevereiro de Y
  col  (colheita)           março de Y
"""
from __future__ import annotations

import json
from pathlib import Path

import numpy as np
import pandas as pd

RAIZ = Path(__file__).resolve().parents[1]
BRUTOS = RAIZ / "dados" / "brutos"
PROCESSADOS = RAIZ / "dados" / "processados"

FASES = {  # mês -> fase
    5: "inv", 6: "inv", 7: "inv", 8: "inv",
    9: "pri", 10: "pri", 11: "pri",
    12: "ver", 1: "ver", 2: "ver",
    3: "col",
}

NOMES_CULTURA = {"uva": "Uva", "maca": "Maçã"}

# Descrição de cada atributo (usada no dicionário de dados e nas figuras)
DICIONARIO = {
    "rendimento_kg_ha": "Rendimento médio da produção (kg/ha) — variável-alvo (IBGE/PAM)",
    "ano": "Ano de colheita (captura a tendência tecnológica)",
    "rend_ano_anterior": "Rendimento do mesmo município no ano anterior (kg/ha)",
    "media_hist_mun": "Rendimento médio do município nos anos de treino (calculado só com o treino)",
    "horas_frio_inv": "Horas de frio < 7,2 °C na dormência (mai–ago)",
    "utah_inv": "Unidades de frio Utah na dormência (mai–ago)",
    "tmin_inv": "Temperatura mínima média na dormência (°C)",
    "geada_inv": "Dias com mínima ≤ 2 °C na dormência",
    "gd10_pri": "Graus-dia base 10 °C na brotação/floração (set–nov)",
    "geada_pri": "Dias com mínima ≤ 2 °C na brotação/floração (geada tardia)",
    "chuva_pri": "Chuva acumulada na brotação/floração (mm)",
    "rad_pri": "Radiação solar acumulada na brotação/floração (MJ/m²)",
    "gd10_ver": "Graus-dia base 10 °C no crescimento/maturação (dez–fev)",
    "tmax_ver": "Temperatura máxima média no crescimento/maturação (°C)",
    "calor_ver": "Dias com máxima ≥ 30 °C no crescimento/maturação",
    "chuva_ver": "Chuva acumulada no crescimento/maturação (mm)",
    "chuva_forte_ver": "Dias com chuva ≥ 10 mm no crescimento/maturação",
    "ur_ver": "Umidade relativa média no crescimento/maturação (%)",
    "rad_ver": "Radiação solar acumulada no crescimento/maturação (MJ/m²)",
    "balanco_ver": "Balanço hídrico chuva − ET0 no crescimento/maturação (mm)",
    "chuva_col": "Chuva acumulada no mês de colheita (março, mm)",
    "rad_col": "Radiação solar acumulada no mês de colheita (MJ/m²)",
}

# Rótulos curtos para eixos de gráficos
CURTO = {
    "horas_frio_inv": "Horas de frio (mai–ago)", "utah_inv": "Unidades Utah (mai–ago)",
    "tmin_inv": "Mínima média (mai–ago, °C)", "geada_inv": "Dias mín. ≤ 2 °C (mai–ago)",
    "gd10_pri": "Graus-dia (set–nov)", "geada_pri": "Dias mín. ≤ 2 °C (set–nov)",
    "chuva_pri": "Chuva set–nov (mm)", "rad_pri": "Radiação set–nov (MJ/m²)",
    "gd10_ver": "Graus-dia (dez–fev)", "tmax_ver": "Máxima média dez–fev (°C)",
    "calor_ver": "Dias máx. ≥ 30 °C (dez–fev)", "chuva_ver": "Chuva dez–fev (mm)",
    "chuva_forte_ver": "Dias chuva ≥ 10 mm (dez–fev)", "ur_ver": "Umidade relativa dez–fev (%)",
    "rad_ver": "Radiação dez–fev (MJ/m²)", "balanco_ver": "Chuva − ET0 dez–fev (mm)",
    "chuva_col": "Chuva em março (mm)", "rad_col": "Radiação em março (MJ/m²)",
    "ano": "Ano", "rend_ano_anterior": "Rendimento do ano anterior",
    "media_hist_mun": "Média histórica do município", "cod_ibge": "Município (média histórica)",
}

CLIMATICOS = [c for c in DICIONARIO if c.endswith(("_inv", "_pri", "_ver", "_col"))]
CLIMATICOS_ANTECIPADOS = [c for c in CLIMATICOS if c.endswith(("_inv", "_pri"))]  # conhecidos em 30/nov
ESTRUTURAIS = ["ano", "rend_ano_anterior", "media_hist_mun"]


# --------------------------------------------------------------------------- dados brutos
def ler_pam() -> pd.DataFrame:
    """PAM de uva e maçã em formato largo (uma linha por município e ano)."""
    partes = []
    for cultura, codigo in {"uva": 2748, "maca": 2735}.items():
        registros = json.loads((BRUTOS / f"pam_{codigo}.json").read_text(encoding="utf-8"))[1:]
        df = pd.DataFrame(registros)
        df["V"] = pd.to_numeric(df["V"], errors="coerce")
        largo = df.pivot_table(index=["D1C", "D1N", "D3N"], columns="D2C", values="V").reset_index()
        largo = largo.rename(columns={"D1C": "cod_ibge", "D1N": "municipio", "D3N": "ano",
                                      "216": "area_colhida_ha", "214": "producao_t",
                                      "112": "rendimento_kg_ha"})
        largo["cod_ibge"] = largo["cod_ibge"].astype(int)
        largo["ano"] = largo["ano"].astype(int)
        largo["cultura"] = cultura
        partes.append(largo)
    return pd.concat(partes, ignore_index=True)


def ler_clima(cod_ibge: int) -> tuple[pd.DataFrame, float]:
    """Série diária de um município e a altitude do ponto usada pela API."""
    bruto = json.loads((BRUTOS / "clima" / f"{cod_ibge}.json").read_text(encoding="utf-8"))
    d = pd.DataFrame(bruto["daily"])
    d["time"] = pd.to_datetime(d["time"])
    d = d.rename(columns={
        "time": "data", "temperature_2m_max": "tmax", "temperature_2m_min": "tmin",
        "temperature_2m_mean": "tmed", "precipitation_sum": "chuva",
        "et0_fao_evapotranspiration": "et0", "shortwave_radiation_sum": "rad",
        "relative_humidity_2m_mean": "ur",
    })
    return d, float(bruto.get("elevation", np.nan))


# --------------------------------------------------------------------------- índices de frio
def temperaturas_horarias(tmin: np.ndarray, tmax: np.ndarray) -> np.ndarray:
    """
    Estima 24 temperaturas horárias por dia a partir da mínima e da máxima diárias.

    Modelo cossenoidal simples: mínima às 6 h, máxima às 15 h; entre 15 h e as 6 h
    do dia seguinte a temperatura cai até a mínima do dia seguinte. É uma
    aproximação clássica, necessária porque a série horária de 26 anos excederia
    o limite gratuito da API de clima.
    """
    n = len(tmin)
    tmin_seg = np.append(tmin[1:], tmin[-1])  # mínima do dia seguinte
    horas = np.arange(24)
    T = np.empty((n, 24))
    for h in horas:
        if h < 6:  # madrugada: continuação do resfriamento iniciado às 15 h do dia anterior
            tmax_ant = np.insert(tmax[:-1], 0, tmax[0])
            frac = (h + 9) / 15
            T[:, h] = tmax_ant - (tmax_ant - tmin) * (1 - np.cos(np.pi * frac)) / 2
        elif h <= 15:  # aquecimento
            frac = (h - 6) / 9
            T[:, h] = tmin + (tmax - tmin) * (1 - np.cos(np.pi * frac)) / 2
        else:  # resfriamento até a mínima do dia seguinte
            frac = (h - 15) / 15
            T[:, h] = tmax - (tmax - tmin_seg) * (1 - np.cos(np.pi * frac)) / 2
    return T


def peso_utah(t: np.ndarray) -> np.ndarray:
    """Pesos do modelo Utah (Richardson et al., 1974) para cada temperatura horária."""
    w = np.zeros_like(t)
    w[(t > 1.4) & (t <= 2.4)] = 0.5
    w[(t > 2.4) & (t <= 9.1)] = 1.0
    w[(t > 9.1) & (t <= 12.4)] = 0.5
    w[(t > 15.9) & (t <= 18.0)] = -0.5
    w[t > 18.0] = -1.0
    return w


# --------------------------------------------------------------------------- atributos por safra
def atributos_safra(clima: pd.DataFrame) -> pd.DataFrame:
    """Calcula os atributos agroclimáticos de cada safra (ano de colheita)."""
    c = clima.copy()
    c["mes"] = c.data.dt.month
    # temperaturas horárias calculadas na série contínua (antes de filtrar os meses)
    horarias = temperaturas_horarias(c.tmin.to_numpy(), c.tmax.to_numpy())
    c["horas_frio"] = (horarias < 7.2).sum(axis=1)
    c["utah"] = peso_utah(horarias).sum(axis=1)
    c = c[c.mes.isin(FASES)].copy()
    c["fase"] = c.mes.map(FASES)
    c["safra"] = np.where(c.mes >= 5, c.data.dt.year + 1, c.data.dt.year)
    c["gd10"] = np.clip(c.tmed - 10, 0, None)
    c["geada"] = (c.tmin <= 2).astype(int)
    c["calor"] = (c.tmax >= 30).astype(int)
    c["chuva_forte"] = (c.chuva >= 10).astype(int)
    c["balanco"] = c.chuva - c.et0

    g = c.groupby(["safra", "fase"])
    soma = g[["horas_frio", "utah", "gd10", "geada", "calor", "chuva", "chuva_forte", "rad", "balanco"]].sum()
    media = g[["tmin", "tmax", "ur"]].mean()
    agg = soma.join(media).unstack("fase")

    out = pd.DataFrame(index=agg.index)
    out["horas_frio_inv"] = agg[("horas_frio", "inv")]
    out["utah_inv"] = agg[("utah", "inv")]
    out["tmin_inv"] = agg[("tmin", "inv")]
    out["geada_inv"] = agg[("geada", "inv")]
    out["gd10_pri"] = agg[("gd10", "pri")]
    out["geada_pri"] = agg[("geada", "pri")]
    out["chuva_pri"] = agg[("chuva", "pri")]
    out["rad_pri"] = agg[("rad", "pri")]
    out["gd10_ver"] = agg[("gd10", "ver")]
    out["tmax_ver"] = agg[("tmax", "ver")]
    out["calor_ver"] = agg[("calor", "ver")]
    out["chuva_ver"] = agg[("chuva", "ver")]
    out["chuva_forte_ver"] = agg[("chuva_forte", "ver")]
    out["ur_ver"] = agg[("ur", "ver")]
    out["rad_ver"] = agg[("rad", "ver")]
    out["balanco_ver"] = agg[("balanco", "ver")]
    out["chuva_col"] = agg[("chuva", "col")]
    out["rad_col"] = agg[("rad", "col")]
    # só safras completas (a série começa em maio/1999 e termina em abril/2025)
    out = out[(out.index >= 2000) & (out.index <= 2025)]
    return out.reset_index().rename(columns={"safra": "ano"})


def montar_tabela_analitica(salvar: bool = True) -> pd.DataFrame:
    """Junta produção e clima. Retorna a tabela usada em todas as etapas seguintes."""
    sel = pd.read_csv(BRUTOS / "municipios_selecionados.csv")
    pam = ler_pam()
    pam = pam.merge(sel[["cultura", "cod_ibge"]], on=["cultura", "cod_ibge"])  # só os selecionados

    blocos = []
    for cod in sel.cod_ibge.unique():
        clima, altitude = ler_clima(cod)
        a = atributos_safra(clima)
        a["cod_ibge"] = cod
        a["altitude_m"] = altitude
        blocos.append(a)
    clima_safras = pd.concat(blocos, ignore_index=True)

    tab = pam.merge(clima_safras, on=["cod_ibge", "ano"], how="left")
    tab["municipio"] = tab["municipio"].str.replace(r" - (RS|SC)$", "", regex=True)
    tab["uf"] = np.where(tab.cod_ibge.astype(str).str.startswith("43"), "RS", "SC")
    tab = tab.sort_values(["cultura", "cod_ibge", "ano"]).reset_index(drop=True)
    # rendimento do ano anterior: informação conhecida antes da colheita
    tab["rend_ano_anterior"] = tab.groupby(["cultura", "cod_ibge"])["rendimento_kg_ha"].shift(1)
    if salvar:
        PROCESSADOS.mkdir(parents=True, exist_ok=True)
        tab.to_csv(PROCESSADOS / "tabela_analitica.csv", index=False, encoding="utf-8")
    return tab
