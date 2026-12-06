#!/usr/bin/env python3
"""
VitiField Pro — Pipeline de Treino GPU Gratuito (WGISD -> YOLO26 -> ONNX FP32/INT8)
===================================================================================

Pronto para executar em:
  - Kaggle Notebooks (30 h/semana gratuitas de GPU NVIDIA T4)
  - Google Colab (GPU T4 gratuita)
  - Estação local Linux/Windows com CUDA ou CPU

Referência científica aberta do dataset:
  Santos, T. T., de Souza, L. L., dos Santos, A. A., & Avila, S. (2020).
  Grape detection, segmentation, and tracking using deep neural networks and
  three-dimensional association. Computers and Electronics in Agriculture, 170, 105247.
  Dataset público WGISD: https://github.com/thsant/wgisd | DOI: 10.5281/zenodo.3361736

Saídas prontas para produção na CPU ARM (Oracle Cloud Always Free Ampere A1):
  - artifacts/vitifield_wgisd.onnx       (FP32 simplificado, opset 17, 640x640)
  - artifacts/vitifield_wgisd_int8.onnx  (INT8 dinâmico via onnxruntime.quantization)
  - artifacts/metrics_summary.json       (mAP50, mAP50-95, precisão, recall e latência)

Copie o arquivo ONNX escolhido para:
  vitifield-rs/models/vitifield_wgisd.onnx

Sobre o YOLO26 (Ultralytics >= 8.4):
  - Pesos base oficiais: yolo26n.pt, yolo26s.pt e yolo26m.pt (baixados automaticamente).
  - O YOLO26 tem dois cabecalhos: um "sem NMS" (saida [1, 300, 6]) e o classico
    (saida [1, 4 + classes, 8400]). Este pipeline exporta SEMPRE o classico (nms=None),
    que e o formato lido pelo decodificador do vitifield-rs (src/services/onnx_engine.rs).
    Com 1 classe (grape_cluster) a saida e [1, 5, 8400]. A exportacao e verificada no fim.
"""

from __future__ import annotations

import argparse
import json
import os
import random
import shutil
import subprocess
import sys
import time
import urllib.request
import zipfile
from pathlib import Path
from typing import Dict, List, Optional, Tuple

WGISD_GITHUB_ZIP = "https://github.com/thsant/wgisd/archive/refs/heads/master.zip"
WGISD_ZENODO_RECORD_API = "https://zenodo.org/api/records/3361736"
IMAGE_EXTENSIONS = (".jpg", ".jpeg", ".png", ".bmp")


def log(msg: str) -> None:
    print(f"[VitiField-ML] {msg}", flush=True)


def ensure_dependencies(auto_install: bool = False) -> None:
    """Verifica pacotes necessários (ultralytics, onnx, onnxruntime, pyyaml, numpy)."""
    required = {
        "ultralytics": "ultralytics>=8.4.0",  # YOLO26 exige 8.4+
        "onnx": "onnx>=1.16.0",
        "onnxruntime": "onnxruntime>=1.19.0",
        "yaml": "pyyaml>=6.0",
        "numpy": "numpy>=1.24.0",
    }
    missing = []
    for mod, pkg in required.items():
        try:
            __import__(mod)
        except ImportError:
            missing.append(pkg)

    if missing:
        if auto_install:
            log(f"Instalando dependências ausentes: {', '.join(missing)}")
            subprocess.check_call([sys.executable, "-m", "pip", "install", "-q", *missing])
        else:
            raise SystemExit(
                "Dependências ausentes: "
                + ", ".join(missing)
                + "\nInstale com: pip install "
                + " ".join(missing)
                + " (ou execute com --install-deps)"
            )


def download_file(url: str, dest: Path) -> None:
    dest.parent.mkdir(parents=True, exist_ok=True)
    log(f"Baixando {url} -> {dest}")
    req = urllib.request.Request(url, headers={"User-Agent": "VitiFieldPro-MLOps/2.0"})
    with urllib.request.urlopen(req, timeout=180) as resp, dest.open("wb") as fp:
        shutil.copyfileobj(resp, fp)


def fetch_wgisd_dataset(work_dir: Path, local_wgisd_dir: Optional[Path] = None) -> Path:
    """Obtém o dataset público WGISD via diretório local, GitHub ZIP ou Zenodo DOI."""
    if local_wgisd_dir is not None:
        if not local_wgisd_dir.exists():
            raise FileNotFoundError(f"Diretório WGISD não encontrado: {local_wgisd_dir}")
        log(f"Usando WGISD local em {local_wgisd_dir}")
        return local_wgisd_dir

    raw_dir = work_dir / "raw_wgisd"
    existing_data = list(raw_dir.glob("**/train.txt"))
    if existing_data:
        root = existing_data[0].parent
        log(f"WGISD já presente em cache: {root}")
        return root

    raw_dir.mkdir(parents=True, exist_ok=True)
    zip_path = raw_dir / "wgisd.zip"

    downloaded = False
    try:
        download_file(WGISD_GITHUB_ZIP, zip_path)
        downloaded = True
    except Exception as exc:
        log(f"Aviso: falha ao baixar do GitHub ({exc}). Tentando registro Zenodo 10.5281/zenodo.3361736...")

    if not downloaded:
        req = urllib.request.Request(
            WGISD_ZENODO_RECORD_API,
            headers={"User-Agent": "VitiFieldPro-MLOps/2.0"},
        )
        with urllib.request.urlopen(req, timeout=60) as resp:
            meta = json.loads(resp.read().decode("utf-8"))
        files = meta.get("files", [])
        zip_entry = next((f for f in files if str(f.get("key", "")).endswith(".zip")), None)
        if not zip_entry:
            raise RuntimeError("Não foi possível localizar arquivo .zip no registro Zenodo do WGISD.")
        zenodo_url = zip_entry["links"]["self"]
        download_file(zenodo_url, zip_path)

    log(f"Extraindo {zip_path} ...")
    with zipfile.ZipFile(zip_path, "r") as zf:
        zf.extractall(raw_dir)

    candidates = list(raw_dir.glob("**/train.txt"))
    if not candidates:
        raise RuntimeError(f"Estrutura WGISD inesperada em {raw_dir}: train.txt não encontrado.")
    root = candidates[0].parent
    log(f"Dataset WGISD extraído com sucesso em: {root}")
    return root


def index_wgisd_images(root: Path) -> Dict[str, Path]:
    """Mapeia stem da imagem -> caminho completo dentro da pasta data/ do WGISD."""
    mapping: Dict[str, Path] = {}
    search_root = root / "data" if (root / "data").exists() else root
    for path in search_root.rglob("*"):
        if path.is_file() and path.suffix.lower() in IMAGE_EXTENSIONS:
            mapping[path.stem] = path
    return mapping


def sanitize_yolo_label_file(src_label: Path, dst_label: Path) -> int:
    """
    Normaliza anotações WGISD para classe única `0` (grape_cluster),
    garantindo coordenadas válidas em [0.0, 1.0] e descartando caixas degeneradas.
    """
    valid_lines: List[str] = []
    if src_label.exists():
        for raw_line in src_label.read_text(encoding="utf-8", errors="ignore").splitlines():
            parts = raw_line.strip().split()
            if len(parts) < 5:
                continue
            try:
                xc = float(parts[1])
                yc = float(parts[2])
                w = float(parts[3])
                h = float(parts[4])
            except ValueError:
                continue
            xc = min(max(xc, 0.0), 1.0)
            yc = min(max(yc, 0.0), 1.0)
            w = min(max(w, 0.0), 1.0)
            h = min(max(h, 0.0), 1.0)
            if w <= 1e-4 or h <= 1e-4:
                continue
            valid_lines.append(f"0 {xc:.6f} {yc:.6f} {w:.6f} {h:.6f}")

    dst_label.parent.mkdir(parents=True, exist_ok=True)
    dst_label.write_text("\n".join(valid_lines) + ("\n" if valid_lines else ""), encoding="utf-8")
    return len(valid_lines)


def read_split_stems(split_file: Path) -> List[str]:
    if not split_file.exists():
        return []
    stems: List[str] = []
    for line in split_file.read_text(encoding="utf-8", errors="ignore").splitlines():
        token = line.strip()
        if not token or token.startswith("#"):
            continue
        stems.append(Path(token).stem)
    return stems


def prepare_yolo_dataset(
    wgisd_root: Path,
    yolo_dir: Path,
    val_ratio: float = 0.15,
    seed: int = 42,
) -> Tuple[Path, Dict[str, int]]:
    """
    Constrói estrutura YOLO padrão:
      yolo_dataset/
        images/{train,val,test}
        labels/{train,val,test}
        data.yaml
    A divisão train/val é estratificada pelo prefixo da cultivar (ex.: CDY, CFR, CSV, SVB, SYH)
    presente no nome dos arquivos do WGISD.
    """
    import yaml

    if yolo_dir.exists():
        shutil.rmtree(yolo_dir)

    for split in ("train", "val", "test"):
        (yolo_dir / "images" / split).mkdir(parents=True, exist_ok=True)
        (yolo_dir / "labels" / split).mkdir(parents=True, exist_ok=True)

    image_index = index_wgisd_images(wgisd_root)
    if not image_index:
        raise RuntimeError(f"Nenhuma imagem encontrada em {wgisd_root}")

    train_stems = read_split_stems(wgisd_root / "train.txt")
    test_stems = read_split_stems(wgisd_root / "test.txt")

    if not train_stems:
        all_stems = sorted(image_index.keys())
        rng = random.Random(seed)
        rng.shuffle(all_stems)
        cut_test = max(1, int(len(all_stems) * 0.2))
        test_stems = all_stems[:cut_test]
        train_stems = all_stems[cut_test:]

    # Estratificação por cultivar (prefixo antes de "_" no WGISD, ex.: CDY_2015)
    by_cultivar: Dict[str, List[str]] = {}
    for stem in train_stems:
        if stem not in image_index:
            continue
        prefix = stem.split("_")[0] if "_" in stem else "default"
        by_cultivar.setdefault(prefix, []).append(stem)

    rng = random.Random(seed)
    final_train: List[str] = []
    final_val: List[str] = []

    for _prefix, items in sorted(by_cultivar.items()):
        items_sorted = sorted(items)
        rng.shuffle(items_sorted)
        n_val = max(1, int(round(len(items_sorted) * val_ratio))) if len(items_sorted) > 1 else 0
        final_val.extend(items_sorted[:n_val])
        final_train.extend(items_sorted[n_val:])

    final_test = [s for s in test_stems if s in image_index]

    stats = {
        "train_images": 0,
        "val_images": 0,
        "test_images": 0,
        "train_boxes": 0,
        "val_boxes": 0,
        "test_boxes": 0,
    }

    for split_name, stems in (("train", final_train), ("val", final_val), ("test", final_test)):
        for stem in stems:
            img_src = image_index[stem]
            lbl_src = img_src.with_suffix(".txt")
            img_dst = yolo_dir / "images" / split_name / img_src.name
            lbl_dst = yolo_dir / "labels" / split_name / f"{stem}.txt"

            shutil.copy2(img_src, img_dst)
            n_boxes = sanitize_yolo_label_file(lbl_src, lbl_dst)
            stats[f"{split_name}_images"] += 1
            stats[f"{split_name}_boxes"] += n_boxes

    data_yaml = {
        "path": str(yolo_dir.resolve()),
        "train": "images/train",
        "val": "images/val",
        "test": "images/test",
        "nc": 1,
        "names": {0: "grape_cluster"},
    }
    data_yaml_path = yolo_dir / "data.yaml"
    data_yaml_path.write_text(yaml.safe_dump(data_yaml, sort_keys=False), encoding="utf-8")

    log(
        "Dataset YOLO pronto: "
        f"train={stats['train_images']} imgs ({stats['train_boxes']} cachos), "
        f"val={stats['val_images']} imgs ({stats['val_boxes']} cachos), "
        f"test={stats['test_images']} imgs ({stats['test_boxes']} cachos)"
    )
    return data_yaml_path, stats


def train_and_evaluate(
    data_yaml: Path,
    model_weights: str,
    epochs: int,
    imgsz: int,
    batch: int,
    device: str,
    project_dir: Path,
    workers: int,
) -> Tuple[Path, Dict[str, float]]:
    """Treina YOLO26 com data augmentation específica para campo/parreiral e avalia val/test."""
    from ultralytics import YOLO

    log(f"Iniciando treino {model_weights} | epochs={epochs} | imgsz={imgsz} | batch={batch} | device={device}")
    model = YOLO(model_weights)

    results = model.train(
        data=str(data_yaml),
        epochs=epochs,
        imgsz=imgsz,
        batch=batch,
        device=device,
        workers=workers,
        project=str(project_dir),
        name="wgisd_run",
        exist_ok=True,
        pretrained=True,
        optimizer="AdamW",
        lr0=0.002,
        lrf=0.01,
        cos_lr=True,
        patience=25,
        # Data augmentation voltada para campo (variação solar, oclusão por folhas, distância)
        hsv_h=0.018,
        hsv_s=0.65,
        hsv_v=0.45,
        degrees=10.0,
        translate=0.12,
        scale=0.55,
        shear=2.0,
        fliplr=0.50,
        flipud=0.0,
        mosaic=1.0,
        mixup=0.15,
        erasing=0.25,
        close_mosaic=12,
        seed=42,
        verbose=True,
    )

    best_pt = Path(results.save_dir) / "weights" / "best.pt"
    if not best_pt.exists():
        raise FileNotFoundError(f"Peso treinado best.pt não encontrado em {best_pt}")

    best_model = YOLO(str(best_pt))

    log("Avaliando melhor checkpoint no conjunto de validação (val)...")
    val_metrics = best_model.val(data=str(data_yaml), split="val", imgsz=imgsz, device=device, verbose=False)

    log("Avaliando melhor checkpoint no conjunto de teste oficial WGISD (test)...")
    test_metrics = best_model.val(data=str(data_yaml), split="test", imgsz=imgsz, device=device, verbose=False)

    summary = {
        "val_map50": round(float(val_metrics.box.map50), 4),
        "val_map50_95": round(float(val_metrics.box.map), 4),
        "val_precision": round(float(val_metrics.box.mp), 4),
        "val_recall": round(float(val_metrics.box.mr), 4),
        "test_map50": round(float(test_metrics.box.map50), 4),
        "test_map50_95": round(float(test_metrics.box.map), 4),
        "test_precision": round(float(test_metrics.box.mp), 4),
        "test_recall": round(float(test_metrics.box.mr), 4),
    }
    log(
        "Métricas WGISD (test): "
        f"mAP50={summary['test_map50']:.4f} | mAP50-95={summary['test_map50_95']:.4f} | "
        f"Precision={summary['test_precision']:.4f} | Recall={summary['test_recall']:.4f}"
    )
    return best_pt, summary


def export_fp32_and_int8_onnx(
    best_pt: Path,
    artifacts_dir: Path,
    imgsz: int,
    opset: int = 17,
) -> Tuple[Path, Path, Dict[str, object]]:
    """
    Exporta vitifield_wgisd.onnx (FP32) e gera vitifield_wgisd_int8.onnx (INT8 dinâmico)
    para inferência rápida na CPU ARM (Ampere A1) via ONNX Runtime (`ort` no vitifield-rs).
    """
    import numpy as np
    import onnxruntime as ort
    from onnxruntime.quantization import QuantType, quantize_dynamic
    from ultralytics import YOLO

    artifacts_dir.mkdir(parents=True, exist_ok=True)
    fp32_onnx = artifacts_dir / "vitifield_wgisd.onnx"
    int8_onnx = artifacts_dir / "vitifield_wgisd_int8.onnx"

    log(f"Exportando modelo FP32 ONNX (opset={opset}, imgsz={imgsz}, simplify=True)...")
    model = YOLO(str(best_pt))
    exported_path = Path(
        model.export(
            format="onnx",
            imgsz=imgsz,
            opset=opset,
            simplify=True,
            dynamic=False,
            half=False,
            nms=None,  # cabecalho classico [1, 4+C, 8400]; nms=False geraria [1, 300, 6], incompativel com o vitifield-rs
        )
    )
    shutil.copy2(exported_path, fp32_onnx)
    log(f"FP32 ONNX salvo em: {fp32_onnx} ({fp32_onnx.stat().st_size / (1024 * 1024):.2f} MB)")

    # Pré-processamento recomendado pelo ONNX Runtime antes da quantização dinâmica INT8
    prep_onnx = artifacts_dir / "_vitifield_wgisd_prep.onnx"
    quant_source = fp32_onnx
    try:
        from onnxruntime.quantization.shape_inference import quant_pre_process

        quant_pre_process(
            input_model_path=str(fp32_onnx),
            output_model_path=str(prep_onnx),
            skip_symbolic_shape=False,
        )
        quant_source = prep_onnx
        log("Pré-processamento de formas para quantização INT8 concluído.")
    except Exception as exc:
        log(f"Aviso: quant_pre_process indisponível ({exc}); quantizando diretamente o FP32 ONNX.")

    log("Gerando modelo quantizado dinâmico INT8 (QUInt8) para CPU ARM...")
    quantize_dynamic(
        model_input=str(quant_source),
        model_output=str(int8_onnx),
        weight_type=QuantType.QUInt8,
        per_channel=False,
    )
    if prep_onnx.exists():
        prep_onnx.unlink()

    log(f"INT8 ONNX salvo em: {int8_onnx} ({int8_onnx.stat().st_size / (1024 * 1024):.2f} MB)")

    # Verificação de tensor de entrada/saída e benchmark sintético em CPU
    bench_info: Dict[str, object] = {}
    dummy_input = np.random.rand(1, 3, imgsz, imgsz).astype(np.float32)

    for tag, onnx_path in (("fp32", fp32_onnx), ("int8", int8_onnx)):
        sess = ort.InferenceSession(str(onnx_path), providers=["CPUExecutionProvider"])
        inp = sess.get_inputs()[0]
        # Warm-up
        out = sess.run(None, {inp.name: dummy_input})
        t0 = time.perf_counter()
        runs = 10
        for _ in range(runs):
            out = sess.run(None, {inp.name: dummy_input})
        avg_ms = ((time.perf_counter() - t0) / runs) * 1000.0

        shape = list(out[0].shape)
        if len(shape) != 3 or (shape[1] == 300 and shape[2] == 6):
            raise RuntimeError(
                f"Saida ONNX {shape} e do cabecalho sem NMS do YOLO26; o vitifield-rs espera [1, 4+C, N]. "
                "Atualize o ultralytics (pip install -U 'ultralytics>=8.4') e exporte com nms=None."
            )

        bench_info[tag] = {
            "path": str(onnx_path),
            "size_mb": round(onnx_path.stat().st_size / (1024 * 1024), 2),
            "input_name": inp.name,
            "input_shape": list(inp.shape),
            "output_shape": list(out[0].shape),
            "cpu_avg_ms": round(avg_ms, 2),
        }
        log(
            f"Verificação ONNX [{tag.upper()}]: input={inp.name}{list(inp.shape)} -> "
            f"output={list(out[0].shape)} | CPU médio={avg_ms:.1f} ms | "
            f"tamanho={bench_info[tag]['size_mb']} MB"
        )

    return fp32_onnx, int8_onnx, bench_info


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="VitiField Pro — Treino YOLO26 no dataset público WGISD e exportação ONNX FP32/INT8"
    )
    parser.add_argument(
        "--model",
        default="yolo26n.pt",
        choices=["yolo26n.pt", "yolo26s.pt", "yolo26m.pt"],
        help="Arquitetura base YOLO26 (padrão: yolo26n.pt para CPU ARM; opções: yolo26s.pt, yolo26m.pt).",
    )
    parser.add_argument("--epochs", type=int, default=80, help="Número de épocas de treino (padrão: 80).")
    parser.add_argument("--imgsz", type=int, default=640, help="Resolução quadrada de treino/exportação (padrão: 640).")
    parser.add_argument("--batch", type=int, default=16, help="Batch size (padrão: 16 para GPU T4 16 GB).")
    parser.add_argument("--device", default="0", help="Dispositivo PyTorch: '0' (GPU T4) ou 'cpu'.")
    parser.add_argument("--workers", type=int, default=4, help="DataLoader workers (padrão: 4).")
    parser.add_argument("--val-ratio", type=float, default=0.15, help="Fração de validação retirada do train.txt.")
    parser.add_argument("--work-dir", type=Path, default=Path("./wgisd_work"), help="Diretório de trabalho.")
    parser.add_argument("--artifacts-dir", type=Path, default=Path("./artifacts"), help="Diretório de saída ONNX.")
    parser.add_argument("--wgisd-dir", type=Path, default=None, help="Opcional: caminho local já baixado do WGISD.")
    parser.add_argument("--install-deps", action="store_true", help="Instala dependências ausentes via pip.")
    parser.add_argument("--prepare-only", action="store_true", help="Apenas baixa e converte WGISD para YOLO.")
    return parser.parse_args()


def main() -> None:
    args = parse_args()
    ensure_dependencies(auto_install=args.install_deps)

    # Fallback automático para CPU caso CUDA não esteja disponível
    device = args.device
    if device != "cpu":
        try:
            import torch

            if not torch.cuda.is_available():
                log("CUDA não detectado; alternando automaticamente para device='cpu'.")
                device = "cpu"
        except Exception:
            device = "cpu"

    args.work_dir.mkdir(parents=True, exist_ok=True)
    wgisd_root = fetch_wgisd_dataset(args.work_dir, args.wgisd_dir)
    data_yaml, dataset_stats = prepare_yolo_dataset(
        wgisd_root=wgisd_root,
        yolo_dir=args.work_dir / "yolo_dataset",
        val_ratio=args.val_ratio,
    )

    if args.prepare_only:
        log(f"Modo --prepare-only finalizado. data.yaml em: {data_yaml}")
        return

    best_pt, metrics = train_and_evaluate(
        data_yaml=data_yaml,
        model_weights=args.model,
        epochs=args.epochs,
        imgsz=args.imgsz,
        batch=args.batch,
        device=device,
        project_dir=args.work_dir / "runs",
        workers=args.workers,
    )

    fp32_onnx, int8_onnx, bench = export_fp32_and_int8_onnx(
        best_pt=best_pt,
        artifacts_dir=args.artifacts_dir,
        imgsz=args.imgsz,
        opset=17,
    )

    report = {
        "dataset": "WGISD (Santos et al., 2020 — DOI 10.5281/zenodo.3361736)",
        "base_model": args.model,
        "epochs": args.epochs,
        "imgsz": args.imgsz,
        "dataset_stats": dataset_stats,
        "metrics": metrics,
        "onnx_exports": bench,
        "deploy_target": "vitifield-rs/models/vitifield_wgisd.onnx",
    }
    report_path = args.artifacts_dir / "metrics_summary.json"
    report_path.write_text(json.dumps(report, indent=2, ensure_ascii=False), encoding="utf-8")

    log("=" * 72)
    log("PIPELINE CONCLUÍDO COM SUCESSO!")
    log(f"  FP32 ONNX : {fp32_onnx}")
    log(f"  INT8 ONNX : {int8_onnx}")
    log(f"  Relatório : {report_path}")
    log("Próximo passo: copie vitifield_wgisd.onnx (ou a versão INT8 renomeada)")
    log("para vitifield-rs/models/vitifield_wgisd.onnx e reinicie o servidor Rust.")
    log("=" * 72)


if __name__ == "__main__":
    main()
