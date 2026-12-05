"""
coleta_dados.py — Etapa 2 (obtenção dos dados).

Baixa, uma única vez, os três conjuntos de dados públicos usados no estudo
e os guarda em dados/brutos/. Se os arquivos já existirem, nada é baixado de novo
(o estudo pode ser refeito sem internet).

Fontes:
  1. IBGE — Produção Agrícola Municipal (PAM), tabela SIDRA 1613
     (lavouras permanentes): área colhida (ha), quantidade produzida (t)
     e rendimento médio (kg/ha) de uva (código 2748) e maçã (código 2735),
     municípios do RS (43) e SC (42), anos 2000 a 2025.
  2. Coordenadas das sedes municipais (base aberta "municipios-brasileiros",
     chaveada pelo código IBGE).
  3. Open-Meteo Historical Weather API — reanálise ERA5/ERA5-Land, dados
     diários de 01/05/1999 a 30/04/2025 no ponto da sede de cada município.

Uso:
    python src/coleta_dados.py            # baixa apenas o que falta (o clima pode levar horas: limite da API)
    python src/coleta_dados.py --forcar   # baixa tudo de novo
"""
from __future__ import annotations

import json
import sys
import time
from pathlib import Path

import pandas as pd
import requests

RAIZ = Path(__file__).resolve().parents[1]
BRUTOS = RAIZ / "dados" / "brutos"
CLIMA = BRUTOS / "clima"

PRODUTOS = {"uva": 2748, "maca": 2735}
URL_SIDRA = (
    "https://apisidra.ibge.gov.br/values/t/1613/n6/in%20n3%2043,42"
    "/v/216,214,112/p/2000-2025/c82/{codigo}"
)
URL_COORD = "https://raw.githubusercontent.com/kelvins/municipios-brasileiros/main/csv/municipios.csv"
URL_CLIMA = "https://archive-api.open-meteo.com/v1/archive"
VARIAVEIS_CLIMA = [
    "temperature_2m_max",
    "temperature_2m_min",
    "temperature_2m_mean",
    "precipitation_sum",
    "et0_fao_evapotranspiration",
    "shortwave_radiation_sum",
    "relative_humidity_2m_mean",
]
INICIO_CLIMA, FIM_CLIMA = "1999-05-01", "2025-04-30"

# Critério de seleção dos municípios (definido antes de olhar os resultados dos modelos):
AREA_MINIMA_HA = 500  # área colhida média 2000-2025
ANOS_MINIMOS = 24     # pelo menos 24 dos 26 anos com rendimento informado


def baixar(url: str, destino: Path, forcar: bool, params: dict | None = None) -> None:
    if destino.exists() and not forcar:
        print(f"  [cache] {destino.name}")
        return
    for tentativa in range(5):
        r = requests.get(url, params=params, timeout=180)
        if r.status_code == 429:
            # Limite gratuito da API de clima (por minuto, hora e dia): espera até
            # o horário de liberação informado no cabeçalho e tenta de novo.
            reset = float(r.headers.get("X-RateLimit-Reset", time.time() + 60))
            espera = max(30, int(reset - time.time()) + 5)
            print(f"  limite da API atingido, aguardando {espera // 60} min...", flush=True)
            time.sleep(espera)
            continue
        r.raise_for_status()
        destino.write_bytes(r.content)
        print(f"  [ok] {destino.name} ({len(r.content) / 1e6:.1f} MB)")
        return
    raise RuntimeError(f"falha ao baixar {url}")


def ler_pam(produto: str) -> pd.DataFrame:
    """Converte o JSON do SIDRA em tabela larga: uma linha por município e ano."""
    registros = json.loads((BRUTOS / f"pam_{PRODUTOS[produto]}.json").read_text(encoding="utf-8"))[1:]
    df = pd.DataFrame(registros)
    # '-' (zero), '...' (não disponível) e 'X' (sigilo) viram ausentes
    df["V"] = pd.to_numeric(df["V"], errors="coerce")
    largo = df.pivot_table(index=["D1C", "D1N", "D3N"], columns="D2C", values="V").reset_index()
    largo = largo.rename(columns={"D1C": "cod_ibge", "D1N": "municipio", "D3N": "ano",
                                  "216": "area_colhida_ha", "214": "producao_t", "112": "rendimento_kg_ha"})
    largo["cod_ibge"] = largo["cod_ibge"].astype(int)
    largo["ano"] = largo["ano"].astype(int)
    largo["cultura"] = produto
    return largo


def selecionar_municipios(pam: pd.DataFrame) -> pd.DataFrame:
    resumo = pam.groupby(["cultura", "cod_ibge", "municipio"]).agg(
        area_media_ha=("area_colhida_ha", "mean"),
        anos_validos=("rendimento_kg_ha", lambda s: int((s > 0).sum())),
    ).reset_index()
    return resumo[(resumo.area_media_ha >= AREA_MINIMA_HA) & (resumo.anos_validos >= ANOS_MINIMOS)]


def main(forcar: bool = False, baixar_clima: bool = True) -> None:
    """
    baixar_clima=False usa apenas o clima já salvo em dados/brutos/clima (sem internet).
    Municípios que atendem ao critério de área mas não têm série climática salva ficam
    de fora da análise e são listados em municipios_sem_clima.csv.
    """
    BRUTOS.mkdir(parents=True, exist_ok=True)
    CLIMA.mkdir(parents=True, exist_ok=True)

    print("1/3 IBGE PAM (SIDRA 1613)")
    for codigo in PRODUTOS.values():
        baixar(URL_SIDRA.format(codigo=codigo), BRUTOS / f"pam_{codigo}.json", forcar)

    # Totais de 2025 (Brasil, RS e SC), usados só para contextualizar a relevância do problema
    baixar("https://apisidra.ibge.gov.br/values/t/1613/n1/all/n3/43,42/v/216,214,215/p/2025/c82/2748,2735",
           BRUTOS / "pam_brasil_uf_2025.json", forcar)

    print("2/3 Coordenadas das sedes municipais")
    baixar(URL_COORD, BRUTOS / "municipios_coordenadas.csv", forcar)

    pam = pd.concat([ler_pam(p) for p in PRODUTOS], ignore_index=True)
    selecionados = selecionar_municipios(pam)
    coords = pd.read_csv(BRUTOS / "municipios_coordenadas.csv")[["codigo_ibge", "latitude", "longitude"]]
    selecionados = selecionados.merge(coords, left_on="cod_ibge", right_on="codigo_ibge").drop(columns="codigo_ibge")
    print(f"   {len(selecionados)} pares cultura-município atendem ao critério de área")

    print("3/3 Clima diário (Open-Meteo / ERA5)")
    if baixar_clima:
        for cod, lat, lon in selecionados[["cod_ibge", "latitude", "longitude"]].drop_duplicates("cod_ibge").itertuples(index=False):
            params = {"latitude": lat, "longitude": lon, "start_date": INICIO_CLIMA, "end_date": FIM_CLIMA,
                      "daily": ",".join(VARIAVEIS_CLIMA), "timezone": "America/Sao_Paulo"}
            baixar(URL_CLIMA, CLIMA / f"{cod}.json", forcar, params)
            time.sleep(1)

    com_clima = selecionados.cod_ibge.apply(lambda c: (CLIMA / f"{c}.json").exists())
    selecionados[~com_clima].to_csv(BRUTOS / "municipios_sem_clima.csv", index=False)
    selecionados[com_clima].to_csv(BRUTOS / "municipios_selecionados.csv", index=False)
    print(f"   {int(com_clima.sum())} pares com série climática; {int((~com_clima).sum())} sem clima (ficam fora da análise)")


if __name__ == "__main__":
    main(forcar="--forcar" in sys.argv)
