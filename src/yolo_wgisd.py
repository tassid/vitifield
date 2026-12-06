"""
yolo_wgisd.py: Parte 2: detecção de cachos de uva com YOLO26.

Treina e avalia um detector YOLO26 (Ultralytics >= 8.4) no WGISD (Embrapa Wine Grape
Instance Segmentation Dataset), um conjunto público de fotos de parreirais com cada
cacho anotado por caixa.

    Santos, T. T.; de Souza, L. L.; dos Santos, A. A.; Avila, S. (2020). Grape detection,
    segmentation, and tracking using deep neural networks and three-dimensional association.
    Computers and Electronics in Agriculture, 170, 105247.
    https://github.com/thsant/wgisd  (DOI 10.5281/zenodo.3361736)

Divisão dos dados:
  * TESTE = lista oficial test.txt do WGISD (58 imagens), nunca usada no treino;
  * TREINO e VALIDAÇÃO = train.txt oficial, com 15% separados para validação,
    estratificados pela cultivar (prefixo do nome do arquivo: CDY, CFR, CSV, SVB, SYH).

Uso (o treino precisa de GPU; no Google Colab gratuito, T4, leva cerca de 20 min):
    python src/yolo_wgisd.py --wgisd-dir caminho/para/wgisd            # prepara, treina e avalia
    python src/yolo_wgisd.py --wgisd-dir caminho/para/wgisd --so-avaliar modelos/yolo26n_wgisd_best.pt
"""
from __future__ import annotations

import argparse
import json
import random
import shutil
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[1]
SEMENTE = 42
EXTENSOES = (".jpg", ".jpeg", ".png")

# Hiperparâmetros usados no treino entregue (mesmos do experimento no Colab)
HIPERPARAMETROS = dict(
    epochs=80, imgsz=640, batch=16, optimizer="AdamW", lr0=0.002, lrf=0.01, cos_lr=True, patience=25,
    # aumento de dados pensado para o campo: variação de luz, oclusão por folhas, distância da câmera
    hsv_h=0.018, hsv_s=0.65, hsv_v=0.45, degrees=10.0, translate=0.12, scale=0.55, shear=2.0,
    fliplr=0.5, flipud=0.0, mosaic=1.0, mixup=0.15, erasing=0.25, close_mosaic=12, seed=SEMENTE,
)


def _ler_lista(arquivo: Path) -> list[str]:
    return [Path(l.strip()).stem for l in arquivo.read_text().splitlines() if l.strip() and not l.startswith("#")]


def _copiar_rotulos(origem: Path, destino: Path) -> int:
    """Copia as caixas do WGISD como classe única 0 (cacho) e descarta caixas degeneradas."""
    linhas = []
    for l in origem.read_text().splitlines() if origem.exists() else []:
        p = l.split()
        if len(p) < 5:
            continue
        xc, yc, w, h = (min(max(float(v), 0.0), 1.0) for v in p[1:5])
        if w > 1e-4 and h > 1e-4:
            linhas.append(f"0 {xc:.6f} {yc:.6f} {w:.6f} {h:.6f}")
    destino.write_text("\n".join(linhas) + ("\n" if linhas else ""))
    return len(linhas)


def preparar_dataset(wgisd: Path, saida: Path, frac_val: float = 0.15) -> tuple[Path, dict]:
    """Monta a estrutura de pastas do YOLO (images/ e labels/ para train, val e test) e o data.yaml."""
    import yaml

    if saida.exists():
        shutil.rmtree(saida)
    imagens = {p.stem: p for p in (wgisd / "data").glob("*") if p.suffix.lower() in EXTENSOES}
    treino_oficial = [s for s in _ler_lista(wgisd / "train.txt") if s in imagens]
    teste = [s for s in _ler_lista(wgisd / "test.txt") if s in imagens]

    por_cultivar: dict[str, list[str]] = {}
    for s in treino_oficial:
        por_cultivar.setdefault(s.split("_")[0], []).append(s)
    rng = random.Random(SEMENTE)
    treino, val = [], []
    for _, itens in sorted(por_cultivar.items()):
        itens = sorted(itens)
        rng.shuffle(itens)
        n_val = max(1, round(len(itens) * frac_val))
        val += itens[:n_val]
        treino += itens[n_val:]

    estat = {}
    for nome, lista in (("train", treino), ("val", val), ("test", teste)):
        (saida / "images" / nome).mkdir(parents=True)
        (saida / "labels" / nome).mkdir(parents=True)
        caixas = 0
        for s in lista:
            shutil.copy2(imagens[s], saida / "images" / nome / imagens[s].name)
            caixas += _copiar_rotulos(imagens[s].with_suffix(".txt"), saida / "labels" / nome / f"{s}.txt")
        estat[f"{nome}_imagens"], estat[f"{nome}_cachos"] = len(lista), caixas

    yaml_path = saida / "data.yaml"
    yaml_path.write_text(yaml.safe_dump({"path": str(saida.resolve()), "train": "images/train", "val": "images/val",
                                         "test": "images/test", "nc": 1, "names": {0: "cacho"}}, sort_keys=False))
    return yaml_path, estat


def treinar(data_yaml: Path, pesos_base: str = "yolo26n.pt", pasta: Path = RAIZ / "runs", device: str | None = None) -> Path:
    """Ajuste fino (transfer learning) do YOLO26 pré-treinado no COCO."""
    from ultralytics import YOLO

    resultado = YOLO(pesos_base).train(data=str(data_yaml), project=str(pasta), name="wgisd_yolo26n",
                                       exist_ok=True, pretrained=True, device=device, **HIPERPARAMETROS)
    return Path(resultado.save_dir) / "weights" / "best.pt"


def avaliar(pesos: Path, data_yaml: Path, split: str = "test", device: str | None = None) -> dict:
    """mAP@0,5, mAP@0,5:0,95, precisão e revocação no conjunto pedido."""
    from ultralytics import YOLO

    m = YOLO(str(pesos)).val(data=str(data_yaml), split=split, imgsz=HIPERPARAMETROS["imgsz"],
                             device=device, plots=False, verbose=False)
    return {"mAP50": float(m.box.map50), "mAP50_95": float(m.box.map),
            "precisao": float(m.box.mp), "revocacao": float(m.box.mr)}


def main() -> None:
    ap = argparse.ArgumentParser(description="Detecção de cachos de uva (WGISD) com YOLO26")
    ap.add_argument("--wgisd-dir", type=Path, required=True, help="pasta do WGISD (git clone https://github.com/thsant/wgisd)")
    ap.add_argument("--saida", type=Path, default=RAIZ / "dados" / "wgisd_yolo")
    ap.add_argument("--pesos-base", default="yolo26n.pt")
    ap.add_argument("--so-avaliar", type=Path, default=None, help="pula o treino e avalia estes pesos")
    ap.add_argument("--device", default=None, help="'0' para GPU, 'cpu' para CPU")
    args = ap.parse_args()

    data_yaml, estat = preparar_dataset(args.wgisd_dir, args.saida)
    print("Dataset:", estat)
    pesos = args.so_avaliar or treinar(data_yaml, args.pesos_base, device=args.device)
    metricas = {s: avaliar(pesos, data_yaml, s, args.device) for s in ("val", "test")}
    resumo = {"modelo": args.pesos_base, "pesos": str(pesos), "dataset": estat,
              "hiperparametros": HIPERPARAMETROS, "metricas": metricas}
    destino = RAIZ / "resultados" / "yolo26_metricas.json"
    destino.write_text(json.dumps(resumo, indent=2, ensure_ascii=False))
    print(json.dumps(metricas, indent=2))


if __name__ == "__main__":
    main()
