"""Cálculos agroclimáticos: curva de temperatura horária, Utah e índices por safra."""
import numpy as np
import pandas as pd

import atributos as A


def test_curva_horaria_respeita_minima_e_maxima():
    tmin, tmax = np.array([5.0, 8.0, 3.0]), np.array([20.0, 25.0, 18.0])
    T = A.temperaturas_horarias(tmin, tmax)
    assert T.shape == (3, 24)
    assert np.allclose(T[:, 6], tmin)      # mínima às 6 h
    assert np.allclose(T[:, 15], tmax)     # máxima às 15 h
    assert (T >= tmin.min() - 1e-9).all() and (T <= tmax.max() + 1e-9).all()


def test_dia_constante_da_24_horas_iguais():
    T = A.temperaturas_horarias(np.full(4, 6.0), np.full(4, 6.0))
    assert np.allclose(T, 6.0)
    assert ((T < 7.2).sum(axis=1) == 24).all()  # 24 horas de frio por dia


def test_pesos_utah():
    t = np.array([0.0, 2.0, 5.0, 10.0, 14.0, 17.0, 25.0])
    assert A.peso_utah(t).tolist() == [0.0, 0.5, 1.0, 0.5, 0.0, -0.5, -1.0]


def _clima_sintetico():
    datas = pd.date_range("1999-05-01", "2001-04-30", freq="D")
    n = len(datas)
    return pd.DataFrame({"data": datas, "tmin": np.full(n, 10.0), "tmax": np.full(n, 20.0), "tmed": np.full(n, 15.0),
                         "chuva": np.full(n, 2.0), "et0": np.full(n, 3.0), "rad": np.full(n, 15.0), "ur": np.full(n, 80.0)})


def test_safra_vai_de_maio_a_marco():
    s = A.atributos_safra(_clima_sintetico()).set_index("ano")
    assert set(s.index) == {2000, 2001}
    # set a nov tem 91 dias: chuva de 2 mm/dia e graus-dia de 5 por dia (15 - 10)
    assert s.loc[2000, "chuva_pri"] == 2.0 * 91
    assert s.loc[2000, "gd10_pri"] == 5.0 * 91
    assert s.loc[2000, "chuva_col"] == 2.0 * 31          # março
    assert s.loc[2000, "balanco_ver"] == (2.0 - 3.0) * 91  # dez (31) + jan (31) + fev de 2000 (29)
    assert s.loc[2000, "geada_inv"] == 0 and s.loc[2000, "calor_ver"] == 0
