"""Confere o alerta de geada da plataforma com a mínima medida nas estações do INMET.

A página "Alerta de geada" usa a previsão de mínima do Open-Meteo (modelo
best_match). Este script pega as previsões que o Open-Meteo de fato emitiu no
passado (Historical Forecast API, disponível desde 2022) para o ponto de cada
estação automática do INMET e compara dia a dia com a mínima medida.

Saídas:
  resultados/alerta_geada_validacao.csv   (um dia por linha)
  resultados/alerta_geada_validacao.json  (acertos, falhas e alarmes falsos)

O INMET e o Open-Meteo não são acessíveis de todo lugar; o workflow
"Conferir fontes complementares" roda este script no GitHub Actions.

Uso:  python src/validar_alerta_geada.py
"""
from __future__ import annotations

import json
from pathlib import Path

import numpy as np
import pandas as pd
import requests

import inmet

RAIZ = Path(__file__).resolve().parents[1]
RES = RAIZ / "resultados"

# coordenadas das estações automáticas (portal do INMET)
ESTACOES = {"A840": ("Bento Gonçalves", -29.1644, -51.5344),
            "A804": ("Santana do Livramento", -30.8425, -55.6131)}
ANOS = range(2022, 2026)
LIMIAR = 2.0          # mesmo limiar da plataforma
MESES_FLOR = (9, 10, 11)
URL = "https://historical-forecast-api.open-meteo.com/v1/forecast"


def _get_json(params: dict, tentativas: int = 5) -> dict:
    """O serviço às vezes demora a responder: tenta de novo, esperando cada vez mais."""
    import time
    for i in range(tentativas):
        try:
            r = requests.get(URL, params=params, timeout=180)
            r.raise_for_status()
            return r.json()
        except requests.RequestException:
            if i == tentativas - 1:
                raise
            time.sleep(15 * (i + 1))


def previsao_passada(lat: float, lon: float, ini: str, fim: str) -> pd.Series:
    partes = []
    for ano in range(int(ini[:4]), int(fim[:4]) + 1):   # um ano por pedido, para não estourar o tempo
        j = _get_json({"latitude": lat, "longitude": lon, "start_date": f"{ano}-01-01", "end_date": f"{ano}-12-31",
                       "daily": "temperature_2m_min", "timezone": "America/Sao_Paulo"})["daily"]
        partes.append(pd.Series(j["temperature_2m_min"], index=pd.to_datetime(j["time"]), dtype=float))
    return pd.concat(partes).rename("prevista")


def medida(codigo: str) -> pd.Series:
    partes = []
    for ano in ANOS:
        txt = inmet.ler_csv_estacao(ano, codigo)
        if txt is None:
            continue
        d = inmet.serie_diaria(inmet.dias_do_ano(txt, ano))
        partes.append(pd.Series(d.tn.to_numpy(), index=pd.to_datetime(d.data), name="medida"))
    return pd.concat(partes) if partes else pd.Series(dtype=float, name="medida")


def montar() -> pd.DataFrame:
    linhas = []
    for cod, (nome, lat, lon) in ESTACOES.items():
        med = medida(cod)
        prev = previsao_passada(lat, lon, f"{ANOS[0]}-01-01", f"{ANOS[-1]}-12-31")
        d = pd.concat([med, prev], axis=1).dropna()
        d["estacao"], d["municipio"] = cod, nome
        linhas.append(d)
    d = pd.concat(linhas).rename_axis("data").reset_index()
    d = d[d.data.dt.month.between(4, 11)]   # outono, inverno e primavera: quando há geada
    return d


def contagem(d: pd.DataFrame) -> dict:
    obs, prev = d.medida <= LIMIAR, d.prevista <= LIMIAR
    a, f, fa = int((obs & prev).sum()), int((obs & ~prev).sum()), int((~obs & prev).sum())
    return {"dias": int(len(d)), "dias_com_geada_medida": int(obs.sum()), "acertos": a, "falhas": f,
            "alarmes_falsos": fa,
            "taxa_de_acerto": round(a / (a + f), 3) if a + f else None,
            "fracao_de_alarmes_falsos": round(fa / (a + fa), 3) if a + fa else None,
            "erro_medio_absoluto_C": round(float(np.mean(np.abs(d.prevista - d.medida))), 2),
            "vies_C": round(float(np.mean(d.prevista - d.medida)), 2)}


def main() -> None:
    d = montar()
    RES.mkdir(exist_ok=True)
    d.to_csv(RES / "alerta_geada_validacao.csv", index=False)
    res = {"limiar_C": LIMIAR, "anos": [ANOS[0], ANOS[-1]], "fonte_previsao": "Open-Meteo Historical Forecast (best_match)",
           "abril_a_novembro": contagem(d),
           "setembro_a_novembro": contagem(d[d.data.dt.month.isin(MESES_FLOR)]),
           "por_estacao": {c: contagem(d[d.estacao == c]) for c in d.estacao.unique()}}
    (RES / "alerta_geada_validacao.json").write_text(json.dumps(res, indent=2, ensure_ascii=False))
    print(json.dumps(res, indent=2, ensure_ascii=False))


if __name__ == "__main__":
    main()
