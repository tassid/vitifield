"""
modelagem.py: Etapas 4 e 5 (aplicação dos algoritmos, avaliação e comparação).

Decisões metodológicas (explicadas no relatório):
  * Alvo em t/ha (rendimento_kg_ha / 1000), mais legível.
  * Divisão temporal: TREINO = safras 2001-2019; TESTE = safras 2020-2025.
    O teste simula o uso real: prever anos que o modelo nunca viu.
  * Ajuste de hiperparâmetros só no treino, com validação cruzada agrupada por
    ano (GroupKFold, 5 grupos): todos os municípios de um mesmo ano ficam no
    mesmo grupo, evitando que o modelo "veja" o clima do ano que está prevendo.
  * A média histórica do município é calculada DENTRO de cada treino
    (transformador MediaMunicipal), para não vazar informação do teste.
"""
from __future__ import annotations

import time
import warnings

import numpy as np
import pandas as pd
from scipy import stats
from sklearn.base import BaseEstimator, RegressorMixin, TransformerMixin, clone
from sklearn.compose import TransformedTargetRegressor
from sklearn.ensemble import HistGradientBoostingRegressor, RandomForestRegressor
from sklearn.impute import SimpleImputer
from sklearn.linear_model import Lasso, LinearRegression, Ridge
from sklearn.metrics import mean_absolute_error, mean_absolute_percentage_error, mean_squared_error, r2_score
from sklearn.model_selection import GridSearchCV, GroupKFold
from sklearn.neighbors import KNeighborsRegressor
from sklearn.neural_network import MLPRegressor
from sklearn.pipeline import Pipeline
from sklearn.preprocessing import StandardScaler
from sklearn.svm import SVR

from atributos import CLIMATICOS, CLIMATICOS_ANTECIPADOS

SEMENTE = 42
ANO_INICIO = 2001          # a safra 2000 só fornece o "rendimento do ano anterior" de 2001
ANO_INICIO_TESTE = 2020
ALVO = "rend_t_ha"

CONJUNTOS = {
    "estrutural": ["ano", "rend_ano_anterior"],
    "completo": ["ano", "rend_ano_anterior"] + CLIMATICOS,
    "antecipado": ["ano", "rend_ano_anterior"] + CLIMATICOS_ANTECIPADOS,
}


# --------------------------------------------------------------------------- transformadores
class MediaMunicipal(BaseEstimator, TransformerMixin):
    """Troca o código do município pela média do alvo naquele município NO TREINO."""

    def fit(self, X: pd.DataFrame, y):
        y = pd.Series(np.asarray(y), index=X.index)
        self.medias_ = y.groupby(X["cod_ibge"]).mean()
        self.media_global_ = float(y.mean())
        return self

    def transform(self, X: pd.DataFrame) -> pd.DataFrame:
        X = X.copy()
        X["media_hist_mun"] = X["cod_ibge"].map(self.medias_).fillna(self.media_global_)
        return X.drop(columns="cod_ibge")


class BaselineMediaMunicipal(BaseEstimator, RegressorMixin):
    """Referência 1: prevê sempre a média histórica do município."""

    def fit(self, X, y):
        self.enc_ = MediaMunicipal().fit(X, y)
        return self

    def predict(self, X):
        return self.enc_.transform(X)["media_hist_mun"].to_numpy()


class BaselineAnoAnterior(BaseEstimator, RegressorMixin):
    """Referência 2 (persistência): prevê o rendimento do ano anterior."""

    def fit(self, X, y):
        self.enc_ = MediaMunicipal().fit(X, y)
        return self

    def predict(self, X):
        reserva = self.enc_.transform(X)["media_hist_mun"].to_numpy()
        lag = X["rend_ano_anterior"].to_numpy(dtype=float)
        return np.where(np.isnan(lag), reserva, lag)


# --------------------------------------------------------------------------- modelos
def _pipe(modelo, escalar: bool = True) -> Pipeline:
    passos = [("media_mun", MediaMunicipal()), ("imputacao", SimpleImputer(strategy="median"))]
    if escalar:
        passos.append(("padronizacao", StandardScaler()))
    passos.append(("modelo", modelo))
    return Pipeline(passos)


def _alvo_padronizado(modelo):
    """SVR e redes neurais funcionam melhor com o alvo também padronizado."""
    return TransformedTargetRegressor(regressor=modelo, transformer=StandardScaler())


def catalogo_modelos() -> dict[str, tuple[object, dict]]:
    """Nome -> (estimador, grade de hiperparâmetros)."""
    return {
        "Ref. média do município": (BaselineMediaMunicipal(), {}),
        "Ref. ano anterior": (BaselineAnoAnterior(), {}),
        "Regressão linear": (_pipe(LinearRegression()), {}),
        "Ridge": (_pipe(Ridge()), {"modelo__alpha": [0.1, 1, 10, 30, 100, 300]}),
        "Lasso": (_pipe(Lasso(max_iter=50_000)), {"modelo__alpha": [0.01, 0.03, 0.1, 0.3, 1]}),
        "k-NN": (_pipe(KNeighborsRegressor()),
                 {"modelo__n_neighbors": [5, 10, 20, 40], "modelo__weights": ["uniform", "distance"]}),
        "SVR (RBF)": (_pipe(_alvo_padronizado(SVR(kernel="rbf"))),
                      {"modelo__regressor__C": [0.3, 1, 3, 10], "modelo__regressor__epsilon": [0.1, 0.3]}),
        "Random Forest": (_pipe(RandomForestRegressor(n_estimators=400, random_state=SEMENTE, n_jobs=-1), escalar=False),
                          {"modelo__max_depth": [None, 8], "modelo__min_samples_leaf": [1, 3, 5],
                           "modelo__max_features": [0.33, 0.66, 1.0]}),
        "Gradient Boosting": (_pipe(HistGradientBoostingRegressor(random_state=SEMENTE, max_iter=300), escalar=False),
                              {"modelo__learning_rate": [0.03, 0.1], "modelo__max_depth": [2, 3, None],
                               "modelo__min_samples_leaf": [10, 20], "modelo__l2_regularization": [0.0, 1.0]}),
        # L-BFGS: otimizador recomendado pelo scikit-learn para conjuntos pequenos (centenas de linhas)
        "Rede neural (MLP)": (_pipe(_alvo_padronizado(MLPRegressor(solver="lbfgs", max_iter=3000,
                                                                     random_state=SEMENTE))),
                              {"modelo__regressor__hidden_layer_sizes": [(8,), (16,), (16, 8)],
                               "modelo__regressor__alpha": [1.0, 10.0, 30.0, 100.0, 300.0]}),
    }


# --------------------------------------------------------------------------- dados
def preparar(tab: pd.DataFrame, cultura: str = "uva") -> pd.DataFrame:
    d = tab[(tab.cultura == cultura) & (tab.ano >= ANO_INICIO)].copy()
    d = d.dropna(subset=["rendimento_kg_ha"])
    d[ALVO] = d.rendimento_kg_ha / 1000
    d["rend_ano_anterior"] = d.rend_ano_anterior / 1000
    return d.reset_index(drop=True)


def dividir(d: pd.DataFrame, colunas: list[str]):
    treino, teste = d[d.ano < ANO_INICIO_TESTE], d[d.ano >= ANO_INICIO_TESTE]
    cols = ["cod_ibge"] + colunas
    return treino[cols], treino[ALVO], teste[cols], teste[ALVO], treino.ano


# --------------------------------------------------------------------------- métricas
def metricas(y_true, y_pred) -> dict:
    y_true, y_pred = np.asarray(y_true), np.asarray(y_pred)
    rmse = float(np.sqrt(mean_squared_error(y_true, y_pred)))
    return {
        "RMSE (t/ha)": rmse,
        "MAE (t/ha)": float(mean_absolute_error(y_true, y_pred)),
        "MAPE (%)": float(100 * mean_absolute_percentage_error(y_true, y_pred)),
        "R²": float(r2_score(y_true, y_pred)),
        "RMSE relativo (%)": float(100 * rmse / np.mean(y_true)),
    }


def ic_bootstrap_rmse(y_true, y_pred, n: int = 2000, semente: int = SEMENTE) -> tuple[float, float]:
    """Intervalo de confiança de 95% do RMSE por reamostragem (bootstrap)."""
    rng = np.random.default_rng(semente)
    y_true, y_pred = np.asarray(y_true), np.asarray(y_pred)
    idx = rng.integers(0, len(y_true), size=(n, len(y_true)))
    rmses = np.sqrt(((y_true[idx] - y_pred[idx]) ** 2).mean(axis=1))
    return float(np.percentile(rmses, 2.5)), float(np.percentile(rmses, 97.5))


def teste_wilcoxon(y_true, pred_a, pred_b) -> float:
    """p-valor do teste de Wilcoxon pareado sobre os erros absolutos de dois modelos."""
    ea, eb = np.abs(np.asarray(y_true) - pred_a), np.abs(np.asarray(y_true) - pred_b)
    if np.allclose(ea, eb):
        return 1.0
    return float(stats.wilcoxon(ea, eb).pvalue)


# --------------------------------------------------------------------------- experimento
def treinar_todos(d: pd.DataFrame, colunas: list[str], modelos: dict | None = None):
    """Ajusta todos os modelos e devolve (tabela de resultados, previsões no teste, modelos ajustados)."""
    Xtr, ytr, Xte, yte, grupos = dividir(d, colunas)
    cv = GroupKFold(n_splits=5)
    modelos = modelos or catalogo_modelos()
    linhas, previsoes, ajustados = [], {}, {}
    for nome, (est, grade) in modelos.items():
        t0 = time.perf_counter()
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            busca = GridSearchCV(clone(est), grade or {}, cv=cv, scoring="neg_root_mean_squared_error", n_jobs=-1)
            busca.fit(Xtr, ytr, groups=grupos)
        seg = time.perf_counter() - t0
        melhor = busca.best_estimator_
        pred = melhor.predict(Xte)
        m = metricas(yte, pred)
        lo, hi = ic_bootstrap_rmse(yte, pred)
        linhas.append({"Modelo": nome, "RMSE validação (t/ha)": -busca.best_score_, **m,
                       "IC95% inf": lo, "IC95% sup": hi, "Tempo de ajuste (s)": seg,
                       "Hiperparâmetros": {k.split("__")[-1]: v for k, v in busca.best_params_.items()}})
        previsoes[nome] = pred
        ajustados[nome] = melhor
    res = pd.DataFrame(linhas)
    ref = previsoes["Ref. média do município"]
    res["p-valor vs ref. média"] = [teste_wilcoxon(yte, previsoes[n], ref) for n in res.Modelo]
    # Correção de Benjamini-Hochberg: são vários testes ao mesmo tempo (um por modelo)
    testados = ~res.Modelo.str.startswith("Ref. média")
    res["p ajustado (BH)"] = np.nan
    res.loc[testados, "p ajustado (BH)"] = stats.false_discovery_control(res.loc[testados, "p-valor vs ref. média"])
    prev = pd.DataFrame(previsoes, index=yte.index)
    prev.insert(0, "observado", yte.values)
    prev.insert(0, "ano", d.loc[yte.index, "ano"].values)
    prev.insert(0, "municipio", d.loc[yte.index, "municipio"].values)
    return res, prev, ajustados


def escolher_melhor(res: pd.DataFrame) -> str:
    """
    Escolhe o melhor modelo pelo erro na VALIDAÇÃO CRUZADA (dados de treino), e não
    pelo teste: escolher olhando o teste deixaria o resultado otimista.
    """
    candidatos = res[~res.Modelo.str.startswith("Ref.")]
    return candidatos.sort_values("RMSE validação (t/ha)").iloc[0]["Modelo"]
