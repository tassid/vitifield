#!/usr/bin/env python3
"""VitiField Pro — Benchmark cientifico e de stress da IA (Sprint AI-11, v6.11.0).

Sobe o binario release em um banco temporario e mede, ao vivo e so com a biblioteca padrao:
  1. Regressao (R² validado em 5 dobras) e classificacao (ROC-AUC macro) dos modelos treinados.
  2. Anomalias IoT: 7 estacoes sinteticas, 5 falhas injetadas de tipos diferentes, 2 limpas
     -> revocacao por tipo, falsos positivos e latencia da varredura inline.
  3. RAG BM25: 20 perguntas com gabarito -> Hit@1, Hit@3, MRR e latencia.
  4. Decodificador YOLOv8: caixas sinteticas com reversao de letterbox -> erro maximo em pixels,
     NMS e latencia.
  5. Copiloto multi-ferramenta: ferramentas distintas executadas e citacoes.
  6. Carga concorrente: 24 workers sobre 6 rotas de IA -> vazao, p50/p95/p99 e erros.
  7. Binario (tamanho) e RAM do processo.

Uso:
  python3 scripts/benchmark_ai_v7.py                      # usa target/release/vitifield-rs
  python3 scripts/benchmark_ai_v7.py --requests 1200 --workers 24 --out resultado.json
"""
import argparse
import json
import math
import os
import platform
import statistics
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timedelta, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EXE = "vitifield-rs.exe" if os.name == "nt" else "vitifield-rs"

RAG_GOLD = [
    ("quanto tempo de folha molhada a sarna precisa para infectar a macieira", "kb-sarna-mills"),
    ("chuva de 10 mm com broto de 10 cm e temperatura acima de 10 graus causa mildio?", "kb-mildio-epidemiologia"),
    ("fungicida sistemico curativo para mildio quantos dias depois da infeccao", "kb-mildio-manejo"),
    ("po branco nas folhas da videira com tempo seco", "kb-oidio"),
    ("podridao cinzenta nos cachos perto da colheita", "kb-botrytis"),
    ("lesao olho de passarinho em broto novo da uva", "kb-antracnose-uva"),
    ("folhas caidas ureia no outono para reduzir inoculo de sarna", "kb-sarna-manejo"),
    ("desfolha no verao na gala por colletotrichum", "kb-mancha-gala"),
    ("quantas horas abaixo de 7,2 graus a fuji precisa", "kb-horas-frio"),
    ("cianamida hidrogenada depois de inverno quente", "kb-quebra-dormencia"),
    ("a partir de quantos graus negativos a flor aberta morre na geada", "kb-geada"),
    ("tela contra granizo reduz cor vermelha da maca", "kb-granizo"),
    ("soma termica temperatura base 10 para prever floracao", "kb-graus-dia"),
    ("vpd alto e solo seco fechamento dos estomatos", "kb-deficit-hidrico"),
    ("ndre clorofila nitrogenio dossel fechado", "kb-ndvi-ndre"),
    ("indice de ravaz equilibrio entre poda e producao", "kb-raleio-uva"),
    ("melhor janela de vento e delta t para pulverizar sem deriva", "kb-deriva"),
    ("manchas escuras na polpa da maca no armazenamento falta de calcio", "kb-calcio-bitter-pit"),
    ("armadilha mcphail nivel de controle mosca", "kb-mosca-frutas"),
    ("sensor de umidade travado repetindo valor na estacao", "kb-sensores-iot"),
]


# ---------------------------------------------------------------------------
# Cliente HTTP e servidor
# ---------------------------------------------------------------------------
class Server:
    def __init__(self, binary: Path, port: int):
        self.binary, self.port = binary, port
        self.base = f"http://127.0.0.1:{port}"
        self.proc = None
        self.tmp = None

    def __enter__(self):
        if not self.binary.exists():
            sys.exit(f"Binario nao encontrado: {self.binary} (rode 'cargo build --release')")
        self.tmp = tempfile.TemporaryDirectory(prefix="vf_bench_v7_")
        env = dict(os.environ, VITIFIELD_HOST="127.0.0.1", VITIFIELD_PORT=str(self.port),
                   VITIFIELD_DB_PATH=str(Path(self.tmp.name) / "bench.db"), RUST_LOG="warn")
        self.proc = subprocess.Popen([str(self.binary)], cwd=str(ROOT), env=env,
                                     stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        for _ in range(150):
            try:
                if self.req("GET", "/api/v1/health")[0] == 200:
                    return self
            except Exception:
                time.sleep(0.1)
        self.__exit__()
        sys.exit("Servidor nao respondeu em /api/v1/health")

    def __exit__(self, *exc):
        if self.proc:
            self.proc.terminate()
            try:
                self.proc.wait(timeout=5)
            except Exception:
                self.proc.kill()
        time.sleep(0.3)
        try:
            self.tmp.cleanup()
        except Exception:
            pass

    def req(self, method, path, body=None, token=None, timeout=60):
        data = json.dumps(body).encode() if body is not None else None
        hdrs = {"Content-Type": "application/json"} if body is not None else {}
        if token:
            hdrs["Authorization"] = f"Bearer {token}"
        r = urllib.request.Request(self.base + path, data=data, method=method, headers=hdrs)
        t0 = time.perf_counter()
        try:
            with urllib.request.urlopen(r, timeout=timeout) as resp:
                raw = resp.read()
                st = resp.status
        except urllib.error.HTTPError as e:
            raw, st = e.read(), e.code
        ms = (time.perf_counter() - t0) * 1000.0
        try:
            val = json.loads(raw) if raw else None
        except ValueError:
            val = raw.decode(errors="replace")
        return st, val, ms

    def ok(self, method, path, body=None, token=None, expect=200):
        st, val, ms = self.req(method, path, body, token)
        if st != expect:
            raise AssertionError(f"{method} {path} -> {st}: {str(val)[:300]}")
        return val, ms

    def ram_mb(self):
        pid = self.proc.pid
        try:
            if os.name == "nt":
                out = subprocess.check_output(["powershell", "-NoProfile", "-Command", f"(Get-Process -Id {pid}).WorkingSet64"], text=True)
                return round(int(out.strip()) / 1048576.0, 2)
            out = subprocess.check_output(["ps", "-o", "rss=", "-p", str(pid)], text=True)
            return round(int(out.strip()) / 1024.0, 2)
        except Exception:
            return None


def pct(values, p):
    s = sorted(values)
    if not s:
        return 0.0
    k = (len(s) - 1) * p / 100.0
    lo, hi = math.floor(k), math.ceil(k)
    return s[lo] if lo == hi else s[lo] + (s[hi] - s[lo]) * (k - lo)


# ---------------------------------------------------------------------------
# Dados sinteticos de sensores com falhas injetadas
# ---------------------------------------------------------------------------
def diurnal(parcel, hours, offset):
    base = datetime(2026, 11, 1, tzinfo=timezone.utc)
    rows = []
    for h in range(hours):
        ang = (h % 24) / 24.0 * 2 * math.pi
        rows.append({
            "parcel_id": parcel,
            "recorded_at": (base + timedelta(hours=h)).isoformat().replace("+00:00", "Z"),
            "temperature_c": 18.0 + offset + 6.0 * math.sin(ang) + ((h * 7) % 5) * 0.05,
            "relative_humidity_pct": 70.0 - 15.0 * math.sin(ang) + ((h * 3) % 7) * 0.1,
            "soil_moisture_pct": 30.0 - h * 0.02 + ((h * 5) % 3) * 0.05,
            "source": "esp32",
        })
    return rows


def faulty_fleet():
    s1 = diurnal("est-pico", 96, 0.0)
    s1[40]["temperature_c"] += 15.0
    s2 = diurnal("est-congelado", 96, 1.0)
    for r in s2[30:42]:
        r["relative_humidity_pct"] = 61.7
    s3 = diurnal("est-deriva", 96, -1.0)
    for i, r in enumerate(s3):
        r["temperature_c"] += i * 0.06
    s4 = diurnal("est-faixa", 96, 0.5)
    s4[60]["soil_moisture_pct"] = 97.0
    s5 = diurnal("est-lacuna", 96, -0.5)
    del s5[50:62]
    clean = diurnal("est-limpa-a", 96, 0.3) + diurnal("est-limpa-b", 96, -0.3)
    expected = {
        "est-pico": {"pico_irreal", "outlier_mad"},
        "est-congelado": {"sensor_congelado"},
        "est-deriva": {"deriva"},
        "est-faixa": {"fora_faixa_plausivel"},
        "est-lacuna": {"lacuna_transmissao"},
    }
    return s1 + s2 + s3 + s4 + s5 + clean, expected, ["est-limpa-a", "est-limpa-b"]


# ---------------------------------------------------------------------------
# Etapas
# ---------------------------------------------------------------------------
def bench_models(s):
    first, first_ms = s.ok("GET", "/api/v1/ai/status?probe=false")
    retrain_ms = []
    for _ in range(3):
        _, ms = s.ok("GET", "/api/v1/ml/models")
        retrain_ms.append(ms)
    ml = first["ml"]
    return {
        "yield_cv_r2": ml["yield_cv_r2"],
        "yield_cv_mae_t_ha": ml["yield_cv_mae_t_ha"],
        "yield_samples": ml["yield_samples"],
        "disease_macro_roc_auc": ml["disease_macro_roc_auc"],
        "disease_samples": ml["disease_samples"],
        "grade_a_models": ml["grade_a_models"],
        "models_trained": ml["models_trained"],
        "total_train_ms": ml["total_train_ms"],
        "first_status_with_training_http_ms": round(first_ms, 2),
        "catalog_http_ms_mean": round(statistics.mean(retrain_ms), 2),
    }


def bench_anomalies(s, token):
    readings, expected, clean = faulty_fleet()
    times, rep = [], None
    for _ in range(5):
        rep, ms = s.ok("POST", "/api/v1/ml/anomalies/scan", {"readings": readings, "persist": False}, token)
        times.append(ms)
    found = {}
    for a in rep["anomalies"]:
        found.setdefault(a["parcel_id"], set()).add(a["kind"])
    by_kind = {st: bool(found.get(st, set()) & kinds) for st, kinds in expected.items()}
    fp = {st: sorted(found.get(st, set())) for st in clean}
    rel = {x["parcel_id"]: x["reliability_score"] for x in rep["stations"]}
    return {
        "readings": len(readings),
        "stations": rep["summary"]["stations"],
        "detected_by_fault": by_kind,
        "recall": round(sum(by_kind.values()) / len(by_kind), 4),
        "false_positive_kinds_on_clean": fp,
        "clean_stations_specificity": all(not v for v in fp.values()),
        "reliability_scores": rel,
        "engine_compute_us": rep["compute_us"],
        "scan_http_ms_mean": round(statistics.mean(times), 2),
    }


def bench_rag(s):
    hits1 = hits3 = 0
    rr, eng, http = [], [], []
    misses = []
    for q, want in RAG_GOLD:
        r, ms = s.ok("POST", "/api/v1/rag/search", {"query": q, "top_k": 5})
        ids = [h["doc_id"] for h in r["results"]]
        http.append(ms)
        eng.append(r["search_us"])
        hits1 += ids[:1] == [want]
        hits3 += want in ids[:3]
        rr.append(1.0 / (ids.index(want) + 1) if want in ids else 0.0)
        if ids[:1] != [want]:
            misses.append({"query": q, "expected": want, "got": ids[:3]})
    n = len(RAG_GOLD)
    return {"queries": n, "hit_at_1": round(hits1 / n, 4), "hit_at_3": round(hits3 / n, 4), "mrr": round(sum(rr) / n, 4),
            "engine_us_mean": round(statistics.mean(eng), 1), "http_ms_mean": round(statistics.mean(http), 2), "misses": misses}


def bench_yolo(s):
    # Imagem 1280x720 => escala 0,5, pad vertical 140. Gabarito em pixels originais.
    body = {"orig_w": 1280, "orig_h": 720, "num_classes": 1, "num_anchors": 8400, "boxes": [
        {"cx": 150.0, "cy": 240.0, "w": 100.0, "h": 100.0, "confidence": 0.92, "anchor_index": 10},
        {"cx": 155.0, "cy": 240.0, "w": 100.0, "h": 100.0, "confidence": 0.80, "anchor_index": 11},
        {"cx": 500.0, "cy": 300.0, "w": 80.0, "h": 60.0, "confidence": 0.70, "anchor_index": 500},
        {"cx": 300.0, "cy": 300.0, "w": 50.0, "h": 50.0, "confidence": 0.10, "anchor_index": 900},
    ]}
    gold = [[200, 100, 400, 300], [920, 260, 1080, 380]]
    res = {}
    for layout, transposed in (("channels_first_1x5x8400", False), ("transposed_1x8400x5", True)):
        times, out = [], None
        for _ in range(10):
            out, ms = s.ok("POST", "/api/v1/vision/onnx/decode-test", dict(body, transposed=transposed))
            times.append(ms)
        dec = out.get("decode", out)
        dets = dec["detections"]
        err = max(abs(a - b) for d, g in zip(dets, gold) for a, b in zip(d["bbox_px"], g)) if len(dets) == 2 else None
        res[layout] = {"detections": len(dets), "suppressed_by_nms": dec["suppressed_by_nms"],
                       "max_bbox_error_px": err, "decode_ms": dec["decode_ms"], "http_ms_mean": round(statistics.mean(times), 2)}
    bad = s.req("POST", "/api/v1/vision/onnx/decode-test", {"num_classes": 0, "num_anchors": 0})[0]
    res["invalid_shape_status"] = bad
    return res


def bench_copilot(s):
    cop, ms = s.ok("POST", "/api/v1/copilot/chat", {
        "message": "Para a P3: qual o risco de mildio, a previsao de produtividade e os sensores estao confiaveis?",
        "parcel_id": "p3", "provider": "local_router", "offline": True})
    tools = [t["name"] for t in cop["tools_executed"]]
    return {"tools_executed": tools, "distinct_tools": len(set(tools)), "citations": len(cop.get("citations") or []),
            "reply_chars": len(cop.get("reply") or ""), "http_ms": round(ms, 2)}


def bench_load(s, workers, total):
    routes = [
        ("POST", "/api/v1/rag/search", {"query": "mildio chuva molhamento foliar", "top_k": 3}),
        ("GET", "/api/v1/ai/status?probe=false", None),
        ("GET", "/api/v1/ml/models", None),
        ("POST", "/api/v1/ml/what-if", {"parcel_id": "p1", "temperature_delta_c": 2.0}),
        ("GET", "/api/v1/ml/anomalies", None),
        ("POST", "/api/v1/vision/onnx/decode-test", {"orig_w": 1280, "orig_h": 720, "boxes": [{"cx": 150.0, "cy": 240.0, "w": 100.0, "h": 100.0, "confidence": 0.9}]}),
    ]

    def one(i):
        m, p, b = routes[i % len(routes)]
        st, _, ms = s.req(m, p, b)
        return p, st, ms

    t0 = time.perf_counter()
    with ThreadPoolExecutor(max_workers=workers) as ex:
        results = list(ex.map(one, range(total)))
    wall = time.perf_counter() - t0
    lat = [r[2] for r in results]
    errors = [r for r in results if r[1] != 200]
    per_route = {}
    for p, st, ms in results:
        per_route.setdefault(p, []).append(ms)
    return {
        "workers": workers, "requests": total, "errors": len(errors),
        "error_samples": [{"route": e[0], "status": e[1]} for e in errors[:5]],
        "wall_s": round(wall, 3), "throughput_rps": round(total / wall, 1),
        "p50_ms": round(pct(lat, 50), 2), "p95_ms": round(pct(lat, 95), 2), "p99_ms": round(pct(lat, 99), 2), "max_ms": round(max(lat), 2),
        "per_route_p95_ms": {k: round(pct(v, 95), 2) for k, v in per_route.items()},
    }


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--bin", default=str(ROOT / "target" / "release" / EXE))
    ap.add_argument("--port", type=int, default=18700)
    ap.add_argument("--workers", type=int, default=24)
    ap.add_argument("--requests", type=int, default=1200)
    ap.add_argument("--out", default=str(ROOT / "scripts" / "benchmark_ai_v7.json"))
    a = ap.parse_args()

    binary = Path(a.bin)
    with Server(binary, a.port) as s:
        health, _ = s.ok("GET", "/api/v1/health")
        login, _ = s.ok("POST", "/api/v1/auth/login", {"email": "admin@vitifield.local", "password": os.environ.get("VITIFIELD_BENCH_ADMIN_PASSWORD", "vitifield2026")})
        token = login["token"]
        report = {
            "suite": "VitiField Pro AI-11 benchmark cientifico",
            "version": health["version"],
            "generated_at": datetime.now(timezone.utc).isoformat(),
            "host": {"os": platform.system(), "machine": platform.machine(), "python": platform.python_version(), "cpu_count": os.cpu_count()},
            "binary_size_mb": round(binary.stat().st_size / 1048576.0, 2),
            "mcp_tools": health.get("mcp_tools_count"),
        }
        report["ml_models"] = bench_models(s)
        report["iot_anomalies"] = bench_anomalies(s, token)
        report["rag_bm25"] = bench_rag(s)
        report["yolov8_decoder"] = bench_yolo(s)
        report["copilot_multi_tool"] = bench_copilot(s)
        report["ram_before_load_mb"] = s.ram_mb()
        report["concurrent_load"] = bench_load(s, a.workers, a.requests)
        report["ram_after_load_mb"] = s.ram_mb()

    y = report["yolov8_decoder"]
    report["checks"] = {
        "r2_cv_above_0_95": report["ml_models"]["yield_cv_r2"] > 0.95,
        "roc_auc_above_0_90": report["ml_models"]["disease_macro_roc_auc"] > 0.90,
        "anomaly_recall_100": report["iot_anomalies"]["recall"] == 1.0,
        "anomaly_zero_false_positive": report["iot_anomalies"]["clean_stations_specificity"],
        "rag_hit3_at_least_0_9": report["rag_bm25"]["hit_at_3"] >= 0.9,
        "yolo_bbox_error_le_1px": all(y[k]["max_bbox_error_px"] is not None and y[k]["max_bbox_error_px"] <= 1 for k in ("channels_first_1x5x8400", "transposed_1x8400x5")),
        "yolo_invalid_400": y["invalid_shape_status"] == 400,
        "copilot_3_tools": report["copilot_multi_tool"]["distinct_tools"] >= 3,
        "load_zero_errors": report["concurrent_load"]["errors"] == 0,
    }
    report["all_checks_passed"] = all(report["checks"].values())
    Path(a.out).write_text(json.dumps(report, indent=2, ensure_ascii=False), encoding="utf-8")
    print(json.dumps(report, indent=2, ensure_ascii=False))
    sys.exit(0 if report["all_checks_passed"] else 1)


if __name__ == "__main__":
    main()
