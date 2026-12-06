"""Incerteza do AP@0,5 do YOLO26n no teste do WGISD (bootstrap por foto).

O teste do WGISD tem 27 fotos. Para saber se uma diferença de 1 ou 2 pontos
de AP entre tamanhos de rede é real, este script reamostra as fotos do teste
com reposição e recalcula o AP@0,5 em cada reamostragem. A largura do
intervalo mostra o tamanho do ruído que vem só da escolha das fotos.

Uso:  python src/incerteza_ap_yolo.py PESOS.pt PASTA_WGISD_YOLO
Saída: resultados/yolo26_incerteza_ap.json
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

import numpy as np

RAIZ = Path(__file__).resolve().parents[1]
SEMENTE, N_BOOT, IOU = 42, 2000, 0.5


def _iou(a: np.ndarray, b: np.ndarray) -> np.ndarray:
    x1 = np.maximum(a[:, None, 0], b[None, :, 0]); y1 = np.maximum(a[:, None, 1], b[None, :, 1])
    x2 = np.minimum(a[:, None, 2], b[None, :, 2]); y2 = np.minimum(a[:, None, 3], b[None, :, 3])
    inter = np.clip(x2 - x1, 0, None) * np.clip(y2 - y1, 0, None)
    area = lambda r: (r[:, 2] - r[:, 0]) * (r[:, 3] - r[:, 1])
    return inter / (area(a)[:, None] + area(b)[None, :] - inter)


def casar(pred: np.ndarray, conf: np.ndarray, gt: np.ndarray) -> tuple[np.ndarray, np.ndarray, int]:
    """Marca cada detecção como acerto (1) ou erro (0), na ordem de confiança."""
    ordem = np.argsort(-conf)
    pred, conf = pred[ordem], conf[ordem]
    tp = np.zeros(len(pred))
    if len(gt) and len(pred):
        m = _iou(pred, gt)
        usado = np.zeros(len(gt), bool)
        for i in range(len(pred)):
            j = np.where(~usado & (m[i] >= IOU))[0]
            if len(j):
                k = j[np.argmax(m[i, j])]
                usado[k] = True
                tp[i] = 1
    return conf, tp, len(gt)


def ap(itens: list[tuple[np.ndarray, np.ndarray, int]]) -> float:
    conf = np.concatenate([c for c, _, _ in itens]); tp = np.concatenate([t for _, t, _ in itens])
    n_gt = sum(n for _, _, n in itens)
    o = np.argsort(-conf); tp = tp[o]
    ctp, cfp = np.cumsum(tp), np.cumsum(1 - tp)
    rec = ctp / max(n_gt, 1); prec = ctp / np.maximum(ctp + cfp, 1e-9)
    # interpolação de 101 pontos (COCO), a mesma do Ultralytics
    mrec = np.concatenate(([0.0], rec, [1.0])); mpre = np.concatenate(([1.0], prec, [0.0]))
    mpre = np.flip(np.maximum.accumulate(np.flip(mpre)))
    x = np.linspace(0, 1, 101)
    return float(np.trapezoid(np.interp(x, mrec, mpre), x))


def main(pesos: str, pasta: str) -> None:
    from ultralytics import YOLO
    pasta = Path(pasta)
    modelo = YOLO(pesos)
    itens = []
    for img in sorted((pasta / "images" / "test").glob("*.jpg")):
        r = modelo.predict(str(img), conf=0.001, iou=0.7, max_det=300, verbose=False)[0]
        h, w = r.orig_shape
        lab = pasta / "labels" / "test" / (img.stem + ".txt")
        g = np.loadtxt(lab, ndmin=2) if lab.exists() and lab.stat().st_size else np.zeros((0, 5))
        gt = np.c_[(g[:, 1] - g[:, 3] / 2) * w, (g[:, 2] - g[:, 4] / 2) * h,
                   (g[:, 1] + g[:, 3] / 2) * w, (g[:, 2] + g[:, 4] / 2) * h]
        itens.append(casar(r.boxes.xyxy.cpu().numpy(), r.boxes.conf.cpu().numpy(), gt))
    base = ap(itens)
    rng = np.random.default_rng(SEMENTE)
    boot = [ap([itens[i] for i in rng.integers(0, len(itens), len(itens))]) for _ in range(N_BOOT)]
    lo, hi = np.percentile(boot, [2.5, 97.5])
    res = {"modelo": Path(pesos).name, "fotos_teste": len(itens), "ap50": round(base, 4),
           "ic95_inf": round(float(lo), 4), "ic95_sup": round(float(hi), 4),
           "meia_largura_pontos": round(float(hi - lo) / 2 * 100, 1), "reamostragens": N_BOOT}
    (RAIZ / "resultados" / "yolo26_incerteza_ap.json").write_text(json.dumps(res, indent=2, ensure_ascii=False))
    print(json.dumps(res, indent=2, ensure_ascii=False))


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
