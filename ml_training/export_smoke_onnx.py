#!/usr/bin/env python3
"""
VitiField Pro — Gerador de Modelo ONNX Minimo de Smoke-Test YOLOv8 [1, 5, 8400]
================================================================================

Gera um arquivo `.onnx` valido (IR v8, Opset 17) com contrato de entrada/saida
identico ao YOLOv8 treinado no dataset WGISD:
  - Entrada : `images`  -> float32[1, 3, 640, 640] (tensor CHW normalizado [0,1] com letterbox)
  - Saida   : `output0` -> float32[1, 5, 8400]     (cx, cy, w, h, conf para 1 classe: grape_cluster)

Funciona em Python puro (biblioteca padrao) codificando o protobuf `onnx.ModelProto`
diretamente, sem exigir PyTorch ou Ultralytics. Se `onnxruntime` e `numpy` estiverem
instalados, a flag `--verify` executa uma inferencia real de validacao e mede a latencia.

Uso rapido:
  python ml_training/export_smoke_onnx.py --output models/vitifield_wgisd.onnx --verify
"""

from __future__ import annotations

import argparse
import hashlib
import json
import struct
import time
from pathlib import Path
from typing import Iterable, List, Sequence, Tuple

# Constantes do schema ONNX TensorProto.DataType
ONNX_FLOAT = 1
# Constantes do schema ONNX AttributeProto.AttributeType
ATTR_INT = 2
ATTR_INTS = 7


def _encode_varint(value: int) -> bytes:
    """Codifica inteiro sem sinal (ou complemento de dois 64-bit) em protobuf varint."""
    if value < 0:
        value = (1 << 64) + value
    out = bytearray()
    while True:
        byte = value & 0x7F
        value >>= 7
        if value:
            out.append(byte | 0x80)
        else:
            out.append(byte)
            break
    return bytes(out)


def _field_varint(field_num: int, value: int) -> bytes:
    return _encode_varint((field_num << 3) | 0) + _encode_varint(value)


def _field_bytes(field_num: int, payload: bytes) -> bytes:
    return _encode_varint((field_num << 3) | 2) + _encode_varint(len(payload)) + payload


def _field_str(field_num: int, text: str) -> bytes:
    return _field_bytes(field_num, text.encode("utf-8"))


def _make_tensor_shape(dims: Sequence[int]) -> bytes:
    # TensorShapeProto: repeated Dimension dim = 1; Dimension { int64 dim_value = 1; }
    out = bytearray()
    for d in dims:
        dim_msg = _field_varint(1, int(d))
        out.extend(_field_bytes(1, dim_msg))
    return bytes(out)


def _make_value_info(name: str, elem_type: int, dims: Sequence[int]) -> bytes:
    # ValueInfoProto: string name = 1; TypeProto type = 2;
    # TypeProto.Tensor: int32 elem_type = 1; TensorShapeProto shape = 2;
    tensor_type = _field_varint(1, elem_type) + _field_bytes(2, _make_tensor_shape(dims))
    type_proto = _field_bytes(1, tensor_type)
    return _field_str(1, name) + _field_bytes(2, type_proto)


def _make_float_tensor(name: str, dims: Sequence[int], values: Sequence[float]) -> bytes:
    # TensorProto:
    #   repeated int64 dims = 1;
    #   int32 data_type = 2;
    #   string name = 8;
    #   bytes raw_data = 9; (little-endian IEEE 754 float32)
    out = bytearray()
    for d in dims:
        out.extend(_field_varint(1, int(d)))
    out.extend(_field_varint(2, ONNX_FLOAT))
    out.extend(_field_str(8, name))
    raw = struct.pack(f"<{len(values)}f", *values)
    out.extend(_field_bytes(9, raw))
    return bytes(out)


def _make_attr_int(name: str, value: int) -> bytes:
    # AttributeProto: string name = 1; int64 i = 3; AttributeType type = 20;
    return _field_str(1, name) + _field_varint(3, value) + _field_varint(20, ATTR_INT)


def _make_attr_ints(name: str, values: Iterable[int]) -> bytes:
    # AttributeProto: string name = 1; repeated int64 ints = 7; AttributeType type = 20;
    out = bytearray()
    out.extend(_field_str(1, name))
    for v in values:
        out.extend(_field_varint(7, int(v)))
    out.extend(_field_varint(20, ATTR_INTS))
    return bytes(out)


def _make_node(
    op_type: str,
    inputs: Sequence[str],
    outputs: Sequence[str],
    name: str,
    attributes: Sequence[bytes] = (),
) -> bytes:
    # NodeProto:
    #   repeated string input = 1;
    #   repeated string output = 2;
    #   string name = 3;
    #   string op_type = 4;
    #   repeated AttributeProto attribute = 5;
    out = bytearray()
    for inp in inputs:
        out.extend(_field_str(1, inp))
    for o in outputs:
        out.extend(_field_str(2, o))
    out.extend(_field_str(3, name))
    out.extend(_field_str(4, op_type))
    for attr in attributes:
        out.extend(_field_bytes(5, attr))
    return bytes(out)


def _make_opset_import(domain: str, version: int) -> bytes:
    # OperatorSetIdProto: string domain = 1; int64 version = 2;
    out = bytearray()
    if domain:
        out.extend(_field_str(1, domain))
    out.extend(_field_varint(2, version))
    return bytes(out)


def build_smoke_detections_tensor(
    num_classes: int = 1,
    num_anchors: int = 8400,
) -> Tuple[List[float], List[int]]:
    """
    Popula um tensor YOLOv8 [1, 4+C, N] com 3 cachos realistas na imagem sintetica 640x360
    (letterbox 640x640 -> scale=1.0, pad_x=0, pad_y=140), 1 duplicata sobreposta para exercitar
    o NMS IoU e 1 caixa de baixa confianca para exercitar o corte por limiar.
    """
    channels = 4 + num_classes
    data = [0.0] * (channels * num_anchors)

    def put_box(anchor: int, cx: float, cy: float, w: float, h: float, conf: float, cls_id: int = 0) -> None:
        data[0 * num_anchors + anchor] = cx
        data[1 * num_anchors + anchor] = cy
        data[2 * num_anchors + anchor] = w
        data[3 * num_anchors + anchor] = h
        data[(4 + cls_id) * num_anchors + anchor] = conf

    # 3 cachos correspondentes a amostra sintetica do VitiField (640x360 com pad_y=140)
    put_box(120, 150.0, 300.0, 66.0, 64.0, 0.93, 0)
    # Duplicata sobreposta ao Cacho 1 -> deve ser suprimida pelo NMS IoU
    put_box(121, 153.0, 302.0, 64.0, 62.0, 0.78, 0)
    # Cacho 2
    put_box(2048, 315.0, 310.0, 68.0, 64.0, 0.89, 0)
    # Cacho 3
    put_box(5120, 475.0, 320.0, 66.0, 66.0, 0.86, 0)
    # Falso positivo abaixo do limiar padrao 0.25 -> descartado antes do NMS
    put_box(7777, 50.0, 200.0, 30.0, 30.0, 0.11, 0)

    if num_classes >= 2:
        # Foco foliar na classe 1 em (458, 68) original -> cy_640 = 68 + 140 = 208
        put_box(6100, 458.0, 208.0, 56.0, 36.0, 0.84, 1)

    return data, [1, channels, num_anchors]


def build_smoke_yolov8_onnx_bytes(
    imgsz: int = 640,
    num_classes: int = 1,
    num_anchors: int = 8400,
    ir_version: int = 8,
    opset_version: int = 17,
) -> bytes:
    """
    Monta um ModelProto ONNX completo (opset 17) executavel em ONNX Runtime / CoreML:
      img_mean   = ReduceMean(images, axes=[0,1,2,3], keepdims=0)
      zero_term  = Mul(img_mean, zero_scalar)
      output0    = Add(base_yolo_tensor, zero_term)

    Assim `output0` depende de `images` no grafo computacional, preserva o shape exato
    [1, 4+C, N] e garante compatibilidade total com `ort` (Rust) e `onnxruntime` (Python).
    """
    base_data, out_dims = build_smoke_detections_tensor(
        num_classes=num_classes,
        num_anchors=num_anchors,
    )

    node_reduce = _make_node(
        op_type="ReduceMean",
        inputs=["images"],
        outputs=["img_mean"],
        name="vitifield_reduce_mean",
        attributes=[
            _make_attr_ints("axes", [0, 1, 2, 3]),
            _make_attr_int("keepdims", 0),
        ],
    )
    node_mul = _make_node(
        op_type="Mul",
        inputs=["img_mean", "zero_scalar"],
        outputs=["zero_term"],
        name="vitifield_zero_scale",
    )
    node_add = _make_node(
        op_type="Add",
        inputs=["base_yolo_tensor", "zero_term"],
        outputs=["output0"],
        name="vitifield_emit_yolov8",
    )

    init_zero = _make_float_tensor("zero_scalar", [1], [0.0])
    init_base = _make_float_tensor("base_yolo_tensor", out_dims, base_data)

    vi_input = _make_value_info("images", ONNX_FLOAT, [1, 3, imgsz, imgsz])
    vi_output = _make_value_info("output0", ONNX_FLOAT, out_dims)

    # GraphProto:
    #   repeated NodeProto node = 1;
    #   string name = 2;
    #   repeated TensorProto initializer = 5;
    #   repeated ValueInfoProto input = 11;
    #   repeated ValueInfoProto output = 12;
    graph = bytearray()
    graph.extend(_field_bytes(1, node_reduce))
    graph.extend(_field_bytes(1, node_mul))
    graph.extend(_field_bytes(1, node_add))
    graph.extend(_field_str(2, "vitifield_yolov8_wgisd_smoke"))
    graph.extend(_field_bytes(5, init_zero))
    graph.extend(_field_bytes(5, init_base))
    graph.extend(_field_bytes(11, vi_input))
    graph.extend(_field_bytes(12, vi_output))

    # ModelProto:
    #   int64 ir_version = 1;
    #   string producer_name = 2;
    #   string producer_version = 3;
    #   string domain = 4;
    #   int64 model_version = 5;
    #   string doc_string = 6;
    #   GraphProto graph = 7;
    #   repeated OperatorSetIdProto opset_import = 8;
    model = bytearray()
    model.extend(_field_varint(1, ir_version))
    model.extend(_field_str(2, "VitiFieldPro-YOLOv8-Smoke"))
    model.extend(_field_str(3, "6.3.0"))
    model.extend(_field_str(4, "ai.vitifield.vision"))
    model.extend(_field_varint(5, 1))
    model.extend(
        _field_str(
            6,
            "Modelo ONNX minimo de validacao ponta-a-ponta do motor neural YOLOv8 [1,5,8400] do VitiField Pro.",
        )
    )
    model.extend(_field_bytes(7, bytes(graph)))
    model.extend(_field_bytes(8, _make_opset_import("", opset_version)))
    return bytes(model)


def verify_with_onnxruntime(model_path: Path, imgsz: int, expected_shape: List[int]) -> dict:
    """Carrega o arquivo .onnx em onnxruntime.InferenceSession e executa inferencia real."""
    try:
        import numpy as np
        import onnxruntime as ort
    except ImportError as exc:
        return {
            "verified_with_onnxruntime": False,
            "note": f"onnxruntime/numpy indisponivel neste ambiente Python ({exc}).",
        }

    sess = ort.InferenceSession(str(model_path), providers=["CPUExecutionProvider"])
    inp = sess.get_inputs()[0]
    dummy = np.full((1, 3, imgsz, imgsz), 0.25, dtype=np.float32)

    # Warm-up + 5 execucoes
    out = sess.run(None, {inp.name: dummy})[0]
    t0 = time.perf_counter()
    runs = 5
    for _ in range(runs):
        out = sess.run(None, {inp.name: dummy})[0]
    avg_ms = ((time.perf_counter() - t0) / runs) * 1000.0

    actual_shape = list(out.shape)
    if actual_shape != expected_shape:
        raise RuntimeError(
            f"Shape de saida divergente: esperado {expected_shape}, obtido {actual_shape}."
        )

    above_025 = int((out[0, 4:, :] >= 0.25).sum())
    max_conf = float(out[0, 4:, :].max())
    return {
        "verified_with_onnxruntime": True,
        "onnxruntime_version": ort.__version__,
        "providers": sess.get_providers(),
        "input_name": inp.name,
        "input_shape": list(inp.shape),
        "output_shape": actual_shape,
        "candidates_ge_025": above_025,
        "max_confidence": round(max_conf, 4),
        "cpu_avg_ms": round(avg_ms, 3),
    }


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="VitiField Pro — Exportador de modelo ONNX YOLOv8 [1,5,8400] minimo para smoke-test."
    )
    parser.add_argument(
        "--output",
        type=Path,
        default=Path("models/vitifield_wgisd_smoke.onnx"),
        help="Caminho de saida do arquivo .onnx (padrao: models/vitifield_wgisd_smoke.onnx).",
    )
    parser.add_argument("--imgsz", type=int, default=640, help="Resolucao quadrada de entrada (padrao: 640).")
    parser.add_argument("--num-classes", type=int, default=1, help="Numero de classes (1 = WGISD [1,5,8400]).")
    parser.add_argument("--num-anchors", type=int, default=8400, help="Numero de ancoras YOLOv8 (padrao: 8400).")
    parser.add_argument("--verify", action="store_true", help="Valida inferencia real via onnxruntime apos gerar.")
    return parser.parse_args()


def main() -> None:
    args = parse_args()
    onnx_bytes = build_smoke_yolov8_onnx_bytes(
        imgsz=args.imgsz,
        num_classes=args.num_classes,
        num_anchors=args.num_anchors,
    )
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_bytes(onnx_bytes)

    sha256_hex = hashlib.sha256(onnx_bytes).hexdigest()
    expected_shape = [1, 4 + args.num_classes, args.num_anchors]
    summary = {
        "output_path": str(args.output),
        "size_bytes": len(onnx_bytes),
        "size_kb": round(len(onnx_bytes) / 1024.0, 2),
        "sha256_prefix": sha256_hex[:16],
        "input_shape": [1, 3, args.imgsz, args.imgsz],
        "output_shape": expected_shape,
        "ir_version": 8,
        "opset_version": 17,
    }
    if args.verify:
        summary["runtime_verification"] = verify_with_onnxruntime(
            args.output, args.imgsz, expected_shape
        )

    print(json.dumps(summary, indent=2, ensure_ascii=False))


if __name__ == "__main__":
    main()
