"""Índices climáticos por safra a partir das estações automáticas do INMET.

Lê os arquivos anuais de dados históricos do INMET (https://portal.inmet.gov.br/dadoshistoricos). Cada ano é um .zip
de cerca de 100 MB com todas as estações; para não baixar o pacote inteiro, o módulo lê só o diretório do zip e o
arquivo da estação pedida, com requisições HTTP parciais (Range). Depois agrega a série horária em dias (fuso UTC-3) e
calcula os mesmos índices de `atributos.py` para cada safra:

    python src/inmet.py             # gera dados/brutos/inmet_indices_safra.csv
    python src/inmet.py --conferir  # recalcula e compara com o CSV salvo

Regras (as mesmas do CSV publicado):
  dia válido para temperatura: pelo menos 20 horas medidas; chuva: 20 horas; umidade: 20 horas; radiação: 8 horas;
  horas de frio medidas: horas abaixo de 7,2 °C, escaladas para 24 h quando faltam horas;
  horas de frio pelo método cossenoidal (o mesmo usado na ERA5), com a máxima do dia anterior e a mínima do seguinte;
  fase válida: pelo menos 90% dos dias com dado; somas escaladas para o número de dias da fase.
"""
from __future__ import annotations

import io
import math
import struct
import sys
import zlib
from pathlib import Path

import numpy as np
import pandas as pd

RAIZ = Path(__file__).resolve().parents[1]
SAIDA = RAIZ / "dados" / "brutos" / "inmet_indices_safra.csv"
URL = "https://portal.inmet.gov.br/uploads/dadoshistoricos/{ano}.zip"
ESTACOES = ("A840", "A804")  # Bento Gonçalves e Santana do Livramento
FASE = {5: "inv", 6: "inv", 7: "inv", 8: "inv", 9: "pri", 10: "pri", 11: "pri", 12: "ver", 1: "ver", 2: "ver", 3: "col"}
ESPERADO = {"inv": 123, "pri": 91, "ver": 90, "col": 31}
COLUNAS = ["chuva_col", "rad_col", "gd10_pri", "geada_pri", "chuva_pri", "rad_pri", "gd10_ver", "tmax_ver", "calor_ver",
           "chuva_ver", "ur_ver", "rad_ver", "horas_frio_inv", "horas_frio_cos_inv", "tmin_inv", "geada_inv"]


# --------------------------------------------------------------------------- leitura parcial do zip
def _get(url: str, ini: int | None = None, fim: int | None = None, sufixo: int | None = None):
    import requests
    h = {"Range": f"bytes=-{sufixo}"} if sufixo else ({"Range": f"bytes={ini}-{fim}"} if ini is not None else {})
    r = requests.get(url, headers=h, timeout=120)
    r.raise_for_status()
    return r


def _diretorio(ano: int) -> list[dict]:
    url = URL.format(ano=ano)
    r = _get(url, sufixo=200_000)
    buf = r.content
    total = int(r.headers["content-range"].split("/")[1])
    inicio = total - len(buf)
    e = buf.rfind(b"PK\x05\x06")
    n, cd = struct.unpack_from("<H", buf, e + 10)[0], struct.unpack_from("<I", buf, e + 16)[0]
    p, ents = cd - inicio, []
    for _ in range(n):
        meth = struct.unpack_from("<H", buf, p + 10)[0]
        csize, usize, nl, xl, cl = struct.unpack_from("<IIHHH", buf, p + 20)
        off = struct.unpack_from("<I", buf, p + 42)[0]
        ents.append({"nome": buf[p + 46:p + 46 + nl].decode("latin1"), "csize": csize, "off": off, "meth": meth})
        p += 46 + nl + xl + cl
    return ents


def ler_csv_estacao(ano: int, codigo: str) -> str | None:
    """Texto do CSV horário de uma estação num ano, ou None se ela não está no arquivo."""
    try:
        ents = _diretorio(ano)
    except Exception:
        return None
    e = next((x for x in ents if f"_{codigo}_" in x["nome"]), None)
    if e is None:
        return None
    b = _get(URL.format(ano=ano), e["off"], e["off"] + 30 + 1024 + e["csize"]).content
    nl, xl = struct.unpack_from("<HH", b, 26)
    comp = b[30 + nl + xl:30 + nl + xl + e["csize"]]
    raw = comp if e["meth"] == 0 else zlib.decompress(comp, -15)
    return raw.decode("latin1")


# --------------------------------------------------------------------------- série diária
def _num(s: str) -> float:
    s = s.strip().replace(",", ".")
    if s in ("", "-9999"):
        return math.nan
    try:
        v = float(s)
    except ValueError:
        return math.nan
    return math.nan if v <= -9999 else v


def dias_do_ano(txt: str, ano: int) -> dict[str, dict]:
    """Agrega as horas em dias locais (UTC-3), guardando só os dias do próprio ano do arquivo."""
    linhas = txt.splitlines()
    hi = next(i for i, l in enumerate(linhas) if l.upper().startswith("DATA") and ";HORA" in l.upper())
    cab = [c.upper() for c in linhas[hi].split(";")]
    import re
    col = lambda pad: next((i for i, c in enumerate(cab) if re.search(pad, c)), -1)
    c = {"pr": col("PRECIPITA"), "rad": col("RADIA"), "t": col("BULBO SECO"), "tx": col("M.XIMA NA HORA"),
         "tn": col("M.NIMA NA HORA"), "ur": col("UMIDADE RELATIVA DO AR, HOR")}
    dias: dict[str, dict] = {}
    for l in linhas[hi + 1:]:
        f = l.split(";")
        if len(f) < 5:
            continue
        digitos = re.sub(r"\D", "", f[1])[:4]
        if not digitos:
            continue
        hora = int(digitos.ljust(4, "0")[:2])
        data = pd.Timestamp(f[0].replace("/", "-")) + pd.Timedelta(hours=hora - 3)
        k = data.strftime("%Y-%m-%d")
        o = dias.setdefault(k, {"n": 0, "pr": 0.0, "npr": 0, "rad": 0.0, "nrad": 0, "tx": -99.0, "tn": 99.0,
                                "ts": 0.0, "ur": 0.0, "nur": 0, "hf": 0})
        g = lambda chave: _num(f[c[chave]]) if 0 <= c[chave] < len(f) else math.nan
        t, tx, tn, pr, rad, ur = g("t"), g("tx"), g("tn"), g("pr"), g("rad"), g("ur")
        if not math.isnan(t):
            o["n"] += 1; o["ts"] += t; o["hf"] += t < 7.2
        if not math.isnan(tx):
            o["tx"] = max(o["tx"], tx)
        elif not math.isnan(t):
            o["tx"] = max(o["tx"], t)
        if not math.isnan(tn):
            o["tn"] = min(o["tn"], tn)
        elif not math.isnan(t):
            o["tn"] = min(o["tn"], t)
        if not math.isnan(pr):
            o["pr"] += pr; o["npr"] += 1
        if not math.isnan(rad):
            o["nrad"] += 1
            if rad > 0:
                o["rad"] += rad
        if not math.isnan(ur):
            o["ur"] += ur; o["nur"] += 1
    return {k: v for k, v in dias.items() if k.startswith(str(ano))}


def serie_diaria(dias: dict[str, dict]) -> pd.DataFrame:
    linhas = []
    for k in sorted(dias):
        o, ok = dias[k], dias[k]["n"] >= 20
        linhas.append({"data": k, "ok": ok, "tx": o["tx"] if ok else np.nan, "tn": o["tn"] if ok else np.nan,
                       "tm": o["ts"] / o["n"] if ok else np.nan, "hf": o["hf"] * 24 / o["n"] if ok else np.nan,
                       "pr": o["pr"] if o["npr"] >= 20 else np.nan,
                       "rad": o["rad"] / 1000 if o["nrad"] >= 8 else np.nan,
                       "ur": o["ur"] / o["nur"] if o["nur"] >= 20 else np.nan})
    d = pd.DataFrame(linhas)
    d["hfc"] = _horas_frio_cosseno(d)
    d["mes"] = d.data.str[5:7].astype(int)
    d["ano"] = d.data.str[:4].astype(int)
    return d


def _horas_frio_cosseno(d: pd.DataFrame) -> np.ndarray:
    tx, tn, ok = d.tx.to_numpy(), d.tn.to_numpy(), d.ok.to_numpy()
    out = np.full(len(d), np.nan)
    for i in range(len(d)):
        ip, is_ = (i - 1 if i > 0 else i), (i + 1 if i + 1 < len(d) else i)
        if not ok[i] or np.isnan(tx[ip]) or np.isnan(tn[is_]):
            continue
        c = 0
        for h in range(24):
            if h < 6:
                fr = (h + 9) / 15; T = tx[ip] - (tx[ip] - tn[i]) * (1 - math.cos(math.pi * fr)) / 2
            elif h <= 15:
                fr = (h - 6) / 9; T = tn[i] + (tx[i] - tn[i]) * (1 - math.cos(math.pi * fr)) / 2
            else:
                fr = (h - 15) / 15; T = tx[i] - (tx[i] - tn[is_]) * (1 - math.cos(math.pi * fr)) / 2
            c += T < 7.2
        out[i] = c
    return out


# --------------------------------------------------------------------------- índices por safra
DEFS = [
    ("horas_frio_inv", "inv", "soma", lambda d: d.hf), ("horas_frio_cos_inv", "inv", "soma", lambda d: d.hfc),
    ("tmin_inv", "inv", "media", lambda d: d.tn), ("geada_inv", "inv", "soma", lambda d: (d.tn <= 2).where(d.tn.notna())),
    ("gd10_pri", "pri", "soma", lambda d: (d.tm - 10).clip(lower=0)),
    ("geada_pri", "pri", "soma", lambda d: (d.tn <= 2).where(d.tn.notna())),
    ("chuva_pri", "pri", "soma", lambda d: d.pr), ("rad_pri", "pri", "soma", lambda d: d.rad),
    ("gd10_ver", "ver", "soma", lambda d: (d.tm - 10).clip(lower=0)), ("tmax_ver", "ver", "media", lambda d: d.tx),
    ("calor_ver", "ver", "soma", lambda d: (d.tx >= 30).where(d.tx.notna())), ("chuva_ver", "ver", "soma", lambda d: d.pr),
    ("ur_ver", "ver", "media", lambda d: d.ur), ("rad_ver", "ver", "soma", lambda d: d.rad),
    ("chuva_col", "col", "soma", lambda d: d.pr), ("rad_col", "col", "soma", lambda d: d.rad),
]


def indices_safra(d: pd.DataFrame) -> pd.DataFrame:
    d = d[d.mes.isin(FASE)].copy()
    d["fase"] = d.mes.map(FASE)
    d["safra"] = np.where(d.mes >= 5, d.ano + 1, d.ano)
    linhas = {}
    for (safra, fase), g in d.groupby(["safra", "fase"]):
        for nome, f, tipo, fn in DEFS:
            if f != fase:
                continue
            v = fn(g).astype(float).dropna()
            if len(v) / ESPERADO[fase] < 0.9:
                continue
            val = v.mean() * ESPERADO[fase] if tipo == "soma" else v.mean()
            linhas.setdefault(safra, {})[nome] = round(val + 1e-9, 1)
    return pd.DataFrame.from_dict(linhas, orient="index").rename_axis("safra").reset_index()


def calcular(estacoes=ESTACOES, anos=range(2001, 2027)) -> pd.DataFrame:
    blocos = []
    for cod in estacoes:
        dias = {}
        for ano in anos:
            txt = ler_csv_estacao(ano, cod)
            if txt:
                dias.update(dias_do_ano(txt, ano))
                print(cod, ano, "ok", flush=True)
        t = indices_safra(serie_diaria(dias))
        t.insert(0, "estacao", cod)
        blocos.append(t)
    out = pd.concat(blocos, ignore_index=True)
    out = out[["estacao", "safra"] + [c for c in COLUNAS if c in out.columns]]
    return out.dropna(how="all", subset=[c for c in COLUNAS if c in out.columns])


def conferir(novo: pd.DataFrame) -> float:
    salvo = pd.read_csv(SAIDA)
    m = salvo.merge(novo, on=["estacao", "safra"], how="outer", suffixes=("_salvo", "_novo"), indicator=True)
    print("linhas só no salvo:", (m._merge == "left_only").sum(), "| só no novo:", (m._merge == "right_only").sum())
    pior = 0.0
    for c in COLUNAS:
        a, b = m[c + "_salvo"], m[c + "_novo"]
        so_um = (a.isna() != b.isna()).sum()
        dif = (a - b).abs().max()
        pior = max(pior, 0 if math.isnan(dif) else dif)
        print(f"{c:20s} diferença máxima {dif:.2f}   valores presentes só em um dos dois: {so_um}")
    return pior


if __name__ == "__main__":
    t = calcular()
    if "--conferir" in sys.argv:
        print("pior diferença:", conferir(t))
    else:
        t.to_csv(SAIDA, index=False)
        print(f"{len(t)} safras salvas em {SAIDA}")
