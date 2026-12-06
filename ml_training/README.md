# Pipeline MLOps Gratuito (GPU T4 -> ONNX CPU ARM) — VitiField Pro

Este diretório contém o pipeline reproduzível para treinar um detector de cachos de uva (**YOLO26n**, **YOLO26s** ou **YOLO26m**, Ultralytics ≥ 8.4) sobre o dataset público científico **WGISD** (*Wine Grape Instance Segmentation Dataset*) usando GPU gratuita na nuvem e exportar o modelo **ONNX** pronto para inferência nativa no servidor Rust (`vitifield-rs`) em CPU ARM (**Oracle Cloud Always Free Ampere A1**).

---

## 1. Referência Científica do Dataset

- **Dataset público:** WGISD — *Wine Grape Instance Segmentation Dataset* (300 imagens em campo, 5 cultivares viníferas: Chardonnay, Cabernet Franc, Cabernet Sauvignon, Sauvignon Blanc e Syrah, ~4.432 cachos anotados).
- **Artigo de referência:** Santos, T. T., de Souza, L. L., dos Santos, A. A., & Avila, S. (2020). *Grape detection, segmentation, and tracking using deep neural networks and three-dimensional association*. Computers and Electronics in Agriculture, 170, 105247.
- **Repositório / DOI:** `https://github.com/thsant/wgisd` · Zenodo `10.5281/zenodo.3361736`.

---

## 2. Como Treinar Gratuitamente no Kaggle (30 h/semana GPU T4)

1. Crie um novo Notebook em [kaggle.com](https://www.kaggle.com/) e ative **Accelerator → GPU T4 x2** (ou **GPU T4**) e **Internet → On**.
2. Envie o arquivo `train_wgisd_yolo26_onnx.py` para `/kaggle/working/` (ou cole em uma célula com `%%writefile train_wgisd_yolo26_onnx.py`).
3. Execute em uma célula:

```bash
pip install -q "ultralytics>=8.4" onnx onnxslim onnxruntime pyyaml
python train_wgisd_yolo26_onnx.py \
  --model yolo26n.pt \
  --epochs 80 \
  --imgsz 640 \
  --batch 16 \
  --device 0 \
  --work-dir /kaggle/working/wgisd_work \
  --artifacts-dir /kaggle/working/artifacts
```

4. Ao término (cerca de 15–20 minutos em GPU T4 para `yolo26n.pt`; o tempo varia com a GPU disponível), baixe da aba **Output** os artefatos gerados:
   - `artifacts/vitifield_wgisd.onnx` (FP32 simplificado, ~12 MB)
   - `artifacts/vitifield_wgisd_int8.onnx` (INT8 dinâmico via `onnxruntime.quantization`, ~3,3 MB)
   - `artifacts/metrics_summary.json` (`mAP50`, `mAP50-95`, precisão, recall e latência CPU)

---

## 3. Como Treinar no Google Colab (GPU T4 Gratuita)

**Jeito mais fácil:** abra o notebook pronto `ml_training/VitiField_YOLO26_Colab.ipynb` no Colab (**Arquivo → Fazer upload de notebook**), ative a GPU e rode as células na ordem. Ele instala o Ultralytics 8.4+, pede o upload do script, treina, mostra as métricas e baixa os artefatos em um `.zip`.

**Manualmente:**

1. Abra um novo notebook no [Google Colab](https://colab.research.google.com/) e selecione **Ambiente de execução → Alterar tipo de ambiente → GPU T4**.
2. Faça upload de `train_wgisd_yolo26_onnx.py` e execute:

```bash
pip install -q -U "ultralytics>=8.4" onnx onnxslim onnxruntime pyyaml
python train_wgisd_yolo26_onnx.py --model yolo26n.pt --epochs 80 --batch 16 --device 0
```

> Para maior acurácia em cenários com forte oclusão foliar, troque para `--model yolo26s.pt` (ou `yolo26m.pt`, mais pesado na CPU ARM).

> **Importante — formato de saída do YOLO26:** o YOLO26 pode exportar um cabeçalho "sem NMS" (`[1, 300, 6]`). O `vitifield-rs` lê o formato clássico `[1, 4 + classes, 8400]`, por isso o script exporta com `nms=None` e **para com erro** se a saída vier no formato sem NMS. Não use `nms=False` na exportação.

---

## 4. O que o Script Faz Automaticamente

1. **Download automático do WGISD** (GitHub ZIP oficial com fallback automático para a API do Zenodo `10.5281/zenodo.3361736`).
2. **Conversão para estrutura YOLO (`train/val/test`)**:
   - Mantém a divisão oficial `test.txt` intacta para avaliação justa.
   - Faz divisão estratificada por cultivar (85% `train` / 15% `val`) a partir de `train.txt`.
   - Normaliza todas as anotações para classe única `0: grape_cluster` e gera `data.yaml`.
3. **Treinamento com Data Augmentation de Campo**:
   - Variações HSV (sol forte / sombra de dossel), escala (`0.55`), rotação leve (`10°`), *mosaic*, *mixup* e *random erasing* simulando oclusão por folhas.
4. **Avaliação completa**: calcula e registra `mAP50`, `mAP50-95`, `precision` e `recall` em `val` e `test`.
5. **Exportação ONNX + Quantização INT8 + Verificação de Tensor**:
   - Exporta `vitifield_wgisd.onnx` (FP32, opset 17, entrada `[1, 3, 640, 640]`, saída `[1, 5, 8400]` — cabeçalho clássico do YOLO26, verificado automaticamente).
   - Gera `vitifield_wgisd_int8.onnx` com `onnxruntime.quantization.quantize_dynamic` (`QUInt8`).
   - Valida ambos os arquivos com `onnxruntime.InferenceSession` e mede a latência média em CPU.

---

## 5. Implantação no `vitifield-rs` (Oracle Cloud Always Free ARM)

1. Copie o modelo exportado para a pasta `models/` do backend Rust:
   ```bash
   mkdir -p vitifield-rs/models
   cp artifacts/vitifield_wgisd.onnx vitifield-rs/models/vitifield_wgisd.onnx
   # Ou, para menor uso de RAM e inferência mais rápida em CPU ARM:
   # cp artifacts/vitifield_wgisd_int8.onnx vitifield-rs/models/vitifield_wgisd.onnx
   ```
2. (Opcional) Defina a variável de ambiente `VITIFIELD_ONNX_MODEL=/opt/vitifield-rs/models/vitifield_wgisd.onnx`.
3. Inicie o `vitifield-rs` compilado com o motor neural ONNX Runtime (`src/services/onnx_engine.rs`):
   - **Linux / OCI ARM64 / Windows:** `cargo build --release --features onnx` (com `ORT_DYLIB_PATH` apontando para `libonnxruntime.so` / `onnxruntime.dll`).
   - **macOS Apple Silicon (Neural Engine via CoreML):** `cargo build --release --features onnx-coreml` (usa `libonnxruntime.dylib` do Homebrew e registra `CoreMLExecutionProvider` com fallback automático para CPU).
   - **Perfil padrão zero-dep (`cargo build --release`):** valida o cabeçalho protobuf do `.onnx` em `GET /api/v1/vision/onnx/status` e opera em fallback determinístico Rust sem falhas.

---

## 6. Smoke-Test Rápido sem GPU (`export_smoke_onnx.py`)

Para testar o motor neural ONNX Runtime e o decodificador do formato clássico `[1, 5, 8400]` (o mesmo do YOLO26 exportado com `nms=None`) localmente sem precisar treinar pesos em GPU:

```bash
python ml_training/export_smoke_onnx.py --output models/vitifield_wgisd.onnx --verify
```

O script gera um arquivo `.onnx` válido (`IR v8`, `Opset 17`, entrada `images: float32[1, 3, 640, 640]`, saída `output0: float32[1, 5, 8400]`) em Python puro e, com `--verify`, valida a inferência em `onnxruntime`.
