"""Atualiza os índices climáticos das safras recentes usados na página "Próximas safras" da plataforma.

Baixa o clima diário da ERA5 (Open-Meteo) desde 1º de maio de 2025 até seis dias atrás (o atraso da reanálise), para os
18 municípios, e calcula os índices de `atributos.py` só nas fases do ciclo que já terminaram. Roda todo mês no
GitHub Actions (.github/workflows/atualizar_previsao.yml) e grava dados/processados/indices_safras_recentes.json.

    python src/atualizar_safras_recentes.py
"""
from __future__ import annotations

import datetime as dt
import json
import time
from pathlib import Path

import pandas as pd
import requests

import atributos as A
from coleta_dados import URL_CLIMA, VARIAVEIS_CLIMA

RAIZ = Path(__file__).resolve().parents[1]
SAIDA = RAIZ / "dados" / "processados" / "indices_safras_recentes.json"
INICIO = "2025-05-01"
FIM_FASE = {"inv": (8, 31), "pri": (11, 30), "ver": (2, 28), "col": (3, 31)}   # mês e dia do fim de cada fase
ANO_FIM = {"inv": -1, "pri": -1, "ver": 0, "col": 0}                           # fase termina no ano Y-1 ou Y


def baixar(lat: float, lon: float, fim: str) -> pd.DataFrame:
    params = {"latitude": lat, "longitude": lon, "start_date": INICIO, "end_date": fim,
              "daily": ",".join(VARIAVEIS_CLIMA), "timezone": "America/Sao_Paulo"}
    for tentativa in range(5):
        r = requests.get(URL_CLIMA, params=params, timeout=120)
        if r.status_code == 429:
            time.sleep(60 * (tentativa + 1))
            continue
        r.raise_for_status()
        d = pd.DataFrame(r.json()["daily"])
        d["time"] = pd.to_datetime(d["time"])
        return d.rename(columns={"time": "data", "temperature_2m_max": "tmax", "temperature_2m_min": "tmin",
                                 "temperature_2m_mean": "tmed", "precipitation_sum": "chuva",
                                 "et0_fao_evapotranspiration": "et0", "shortwave_radiation_sum": "rad",
                                 "relative_humidity_2m_mean": "ur"}).dropna(subset=["tmax", "tmin"])
    raise RuntimeError("limite da API do Open-Meteo")


def fases_completas(safra: int, ultimo_dia: dt.date) -> list[str]:
    return [f for f, (m, d) in FIM_FASE.items() if dt.date(safra + ANO_FIM[f], m, d) <= ultimo_dia]


def main() -> None:
    fim = dt.date.today() - dt.timedelta(days=6)
    sel = pd.read_csv(RAIZ / "dados" / "brutos" / "municipios_selecionados.csv").drop_duplicates("cod_ibge")
    saida, ultimo = {}, None
    for cod, lat, lon in sel[["cod_ibge", "latitude", "longitude"]].itertuples(index=False):
        clima = baixar(lat, lon, fim.isoformat())
        ultimo = clima.data.max().date()
        ind = A.atributos_safra(clima, anos=(2026, 2100)).set_index("ano")
        saida[str(cod)] = {}
        for safra in ind.index:
            fases = fases_completas(int(safra), ultimo)
            cols = [c for c in A.CLIMATICOS if c.rsplit("_", 1)[1] in fases]
            if cols:
                saida[str(cod)][str(int(safra))] = {c: round(float(ind.loc[safra, c]), 3) for c in cols}
        time.sleep(1)
    doc = {"fonte": f"ERA5 via Open-Meteo, {INICIO} a {ultimo}; índices de src/atributos.py, só nas fases já encerradas",
           "ate": str(ultimo), "municipios": saida}
    SAIDA.write_text(json.dumps(doc, ensure_ascii=False, indent=1), encoding="utf-8")
    print(f"clima até {ultimo}; safras: {sorted({s for m in saida.values() for s in m})}")


if __name__ == "__main__":
    main()
