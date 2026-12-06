"""Regras da modelagem que protegem contra vazamento de informação."""
import numpy as np
import pandas as pd

import modelagem as M
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[1]


def test_media_municipal_usa_so_o_treino():
    X = pd.DataFrame({"cod_ibge": [1, 1, 2, 2], "ano": [2001, 2002, 2001, 2002]})
    enc = M.MediaMunicipal().fit(X, [10.0, 20.0, 30.0, 50.0])
    novo = pd.DataFrame({"cod_ibge": [1, 2, 3], "ano": [2030, 2030, 2030]})
    out = enc.transform(novo)
    assert out.media_hist_mun.tolist() == [15.0, 40.0, 27.5]   # município novo recebe a média global
    assert "cod_ibge" not in out


def test_referencia_ano_anterior_cai_na_media_sem_lag():
    X = pd.DataFrame({"cod_ibge": [1, 1], "rend_ano_anterior": [12.0, np.nan]})
    ref = M.BaselineAnoAnterior().fit(X, [10.0, 20.0])
    assert ref.predict(X).tolist() == [12.0, 15.0]


def test_metricas_basicas():
    m = M.metricas(np.array([10.0, 20.0]), np.array([12.0, 18.0]))
    assert np.isclose(m["RMSE (t/ha)"], 2.0) and np.isclose(m["MAE (t/ha)"], 2.0)


def test_divisao_temporal_sem_sobreposicao():
    d = M.preparar(pd.read_csv(RAIZ / "dados" / "processados" / "tabela_analitica.csv"), "uva")
    assert d.ano.min() == M.ANO_INICIO and d.cod_ibge.nunique() == 18
    Xtr, ytr, Xte, yte, _ = M.dividir(d, M.CONJUNTOS["completo"])
    assert d.loc[Xtr.index, "ano"].max() < M.ANO_INICIO_TESTE <= d.loc[Xte.index, "ano"].min()
