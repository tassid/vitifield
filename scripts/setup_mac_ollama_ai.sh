#!/usr/bin/env bash
# =============================================================================
# VitiField Pro — preparação da IA local no macOS Apple Silicon
#
# O que faz (idempotente; pode rodar de novo a qualquer momento):
#   1. Confere macOS + Apple Silicon e memória unificada.
#   2. Instala o Ollama via Homebrew (se o Homebrew existir) ou orienta o download oficial.
#   3. Inicia o serviço do Ollama e aguarda a API em 127.0.0.1:11434.
#   4. Baixa o modelo LLM adequado à memória (ou o definido em --model / OLLAMA_MODEL).
#   5. Testa uma geração curta em português e mede o tempo.
#   6. Opcional (--onnx): prepara ONNX Runtime para a visão YOLOv8 via CoreML.
#
# Uso:
#   scripts/setup_mac_ollama_ai.sh                 # escolhe o modelo pela memória
#   scripts/setup_mac_ollama_ai.sh --model qwen2.5:14b
#   scripts/setup_mac_ollama_ai.sh --onnx          # também prepara ONNX Runtime
#   scripts/setup_mac_ollama_ai.sh --yes           # não pergunta antes de instalar
# =============================================================================
set -euo pipefail

MODEL="${OLLAMA_MODEL:-}"
WITH_ONNX=0
ASSUME_YES=0
OLLAMA_URL="${OLLAMA_URL:-http://127.0.0.1:11434}"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --model) MODEL="${2:?informe o modelo}"; shift 2 ;;
    --onnx) WITH_ONNX=1; shift ;;
    --yes|-y) ASSUME_YES=1; shift ;;
    -h|--help) sed -n '2,19p' "$0"; exit 0 ;;
    *) echo "Opção desconhecida: $1" >&2; exit 2 ;;
  esac
done

say() { printf '\033[1;32m[ia-local]\033[0m %s\n' "$*"; }
warn() { printf '\033[1;33m[ia-local]\033[0m %s\n' "$*"; }
fail() { printf '\033[1;31m[ia-local]\033[0m %s\n' "$*" >&2; exit 1; }

confirm() {
  [[ $ASSUME_YES -eq 1 ]] && return 0
  read -r -p "$1 [s/N] " ans
  [[ "$ans" =~ ^[sSyY]$ ]]
}

# 1. Plataforma -------------------------------------------------------------
[[ "$(uname -s)" == "Darwin" ]] || fail "Este script é para macOS."
ARCH="$(uname -m)"
MEM_GB=$(( $(sysctl -n hw.memsize) / 1073741824 ))
CHIP="$(sysctl -n machdep.cpu.brand_string 2>/dev/null || echo 'desconhecido')"
say "Mac: $CHIP · $ARCH · ${MEM_GB} GB de memória unificada"
[[ "$ARCH" == "arm64" ]] || warn "Mac Intel: o Ollama roda, mas sem aceleração Metal equivalente ao Apple Silicon."

if [[ -z "$MODEL" ]]; then
  if (( MEM_GB >= 32 )); then
    MODEL="qwen2.5:14b"
  elif (( MEM_GB >= 16 )); then
    MODEL="qwen2.5:7b"
  else
    MODEL="llama3.2:3b"
  fi
  say "Modelo escolhido pela memória: $MODEL"
fi

# 2. Ollama -----------------------------------------------------------------
if ! command -v ollama >/dev/null 2>&1; then
  if command -v brew >/dev/null 2>&1; then
    confirm "Ollama não encontrado. Instalar com 'brew install ollama'?" || fail "Instalação cancelada."
    brew install ollama
  else
    warn "Homebrew não encontrado. Baixe o Ollama em https://ollama.com/download/mac,"
    warn "arraste para Aplicativos, abra uma vez e rode este script de novo."
    exit 1
  fi
fi
say "Ollama: $(ollama --version 2>/dev/null | head -n1)"

# 3. Serviço ----------------------------------------------------------------
if ! curl -fsS --max-time 2 "$OLLAMA_URL/api/tags" >/dev/null 2>&1; then
  if command -v brew >/dev/null 2>&1 && brew list ollama >/dev/null 2>&1; then
    say "Iniciando serviço com 'brew services start ollama'..."
    brew services start ollama >/dev/null || true
  fi
  if ! curl -fsS --max-time 2 "$OLLAMA_URL/api/tags" >/dev/null 2>&1; then
    say "Iniciando 'ollama serve' em segundo plano (log em ~/Library/Logs/vitifield-ollama.log)..."
    mkdir -p "$HOME/Library/Logs"
    nohup ollama serve >"$HOME/Library/Logs/vitifield-ollama.log" 2>&1 &
  fi
  for _ in $(seq 1 30); do
    curl -fsS --max-time 1 "$OLLAMA_URL/api/tags" >/dev/null 2>&1 && break
    sleep 1
  done
fi
curl -fsS --max-time 2 "$OLLAMA_URL/api/tags" >/dev/null 2>&1 || fail "API do Ollama não respondeu em $OLLAMA_URL."
say "API do Ollama ativa em $OLLAMA_URL"

# 4. Modelo -----------------------------------------------------------------
if ollama list 2>/dev/null | awk 'NR>1 {print $1}' | grep -qx "$MODEL"; then
  say "Modelo $MODEL já baixado."
else
  FREE_GB=$(( $(df -k "$HOME" | awk 'NR==2 {print $4}') / 1048576 ))
  (( FREE_GB >= 12 )) || warn "Pouco espaço livre em disco (${FREE_GB} GB). O download pode falhar."
  say "Baixando $MODEL (pode levar alguns minutos)..."
  ollama pull "$MODEL"
fi

# 5. Teste de geração ----------------------------------------------------------
say "Testando geração curta em português..."
T0=$(date +%s)
REPLY="$(curl -fsS --max-time 120 "$OLLAMA_URL/api/generate" \
  -H 'Content-Type: application/json' \
  -d "{\"model\":\"$MODEL\",\"prompt\":\"Em uma frase: por que a chuva favorece o míldio da videira?\",\"stream\":false}" \
  | sed -n 's/.*"response":"\([^"]*\)".*/\1/p' | head -c 300)"
T1=$(date +%s)
[[ -n "$REPLY" ]] && say "Resposta em $((T1 - T0)) s: $REPLY" || warn "Sem resposta no teste; verifique 'ollama run $MODEL'."

# 6. ONNX Runtime (opcional) -------------------------------------------------
if [[ $WITH_ONNX -eq 1 ]]; then
  if command -v brew >/dev/null 2>&1; then
    confirm "Instalar ONNX Runtime com 'brew install onnxruntime'?" && brew install onnxruntime || true
    ORT_LIB="$(brew --prefix onnxruntime 2>/dev/null)/lib/libonnxruntime.dylib"
    if [[ -f "$ORT_LIB" ]]; then
      say "ONNX Runtime em $ORT_LIB"
      say "Exporte antes de iniciar: export ORT_DYLIB_PATH=\"$ORT_LIB\""
    fi
  else
    warn "Sem Homebrew: compile com 'cargo build --release --features onnx-coreml' (o crate baixa o runtime)."
  fi
  [[ -f "models/vitifield_wgisd.onnx" ]] || warn "Modelo de visão ausente: gere com ml_training/train_wgisd_yolo26_onnx.py."
fi

cat <<EOF

Pronto. Para usar no VitiField Pro:
  export OLLAMA_MODEL="$MODEL"
  ./start_mac.sh            # ou ./start_mac.sh --coreml para visão no Neural Engine
Diagnóstico completo: http://127.0.0.1:8080/api/v1/ai/status
EOF
