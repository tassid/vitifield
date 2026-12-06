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


def test_fontes_complementares():
    """As três conferências rodam e mantêm os resultados que o relatório cita."""
    import pandas as pd
    import fontes_complementares as F
    d = M.preparar(pd.read_csv(F.PROC / "tabela_analitica.csv"))
    m, rc = F.comparar_cadastro(d)
    assert len(m) == 144 and rc["r_modelo_rend_cad"] > rc["r_modelo_rend_ibge"] + 0.2
    _, rs = F.comparar_sisdevin(d, F.IBGE_RS)
    assert rs["r_uva_industrializada_mil_t_x_ibge_rs_mil_t"] > 0.9
    t, ri = F.comparar_inmet(d)
    assert ri["r_mediana"] > 0.8 and ri["horas_frio_metodo_r"] > 0.9


def test_bagas_por_cacho():
    """Ligação entre as partes: o tamanho da caixa prevê as bagas visíveis (precisa do WGISD baixado)."""
    import json
    import pytest
    import bagas_por_cacho as B
    if not (B.WGISD / "contrib" / "berries").exists():
        r = json.loads((B.RES / "bagas_por_cacho.json").read_text(encoding="utf-8"))
        assert r["teste_por_cacho_r"] > 0.7 and r["deteccao_por_foto_r"] > 0.7
        pytest.skip("WGISD não baixado; conferido só o resultado salvo")
    d = B.tabela_caixas()
    assert len(d) == 4385
    coef = B.ajustar(d)
    te = d[d.divisao == "test"]
    assert np.corrcoef(B.prever(coef, te.area_pct), te.bagas)[0, 1] > 0.7


def test_validacao_espacial_tira_o_municipio_do_ajuste(monkeypatch):
    import validacao_espacial as V
    vistos = []
    original = V._modelo

    def espiao(nome):
        m = original(nome)
        fit = m.fit

        def fit_espiao(X, y):
            vistos.append(len(X))
            return fit(X, y)
        m.fit = fit_espiao
        return m
    monkeypatch.setattr(V, "_modelo", espiao)
    p = V.rodar()
    tab = pd.read_csv(RAIZ / "dados" / "processados" / "tabela_analitica.csv")
    d = M.preparar(tab)
    n_treino = int((d.ano < M.ANO_INICIO_TESTE).sum())
    assert all(v < n_treino for v in vistos)           # nunca usa todos os municípios
    assert p.cod_ibge.nunique() == 18
    assert set(p.cenario) == {"com histórico", "sem histórico"}


def test_ap_perfeito_e_nulo():
    import incerteza_ap_yolo as Y
    gt = np.array([[0, 0, 10, 10], [20, 20, 30, 30]], float)
    perfeito = Y.casar(gt.copy(), np.array([0.9, 0.8]), gt)
    assert np.isclose(Y.ap([perfeito]), 1.0, atol=0.01)
    errado = Y.casar(np.array([[50, 50, 60, 60]], float), np.array([0.9]), gt)
    assert Y.ap([errado]) < 0.01
