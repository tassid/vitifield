#!/usr/bin/env bash
# =============================================================================
# VitiField Pro — inicialização em um comando no macOS Apple Silicon (M1/M2/M3/M4)
#
#   ./start_mac.sh                 compila (se preciso) e sobe o servidor em http://127.0.0.1:8080
#   ./start_mac.sh --coreml        compila com ONNX Runtime + CoreML (visão YOLOv8 no Neural Engine/GPU)
#   ./start_mac.sh --rebuild       força nova compilação release
#   ./start_mac.sh --no-browser    não abre o navegador
#   ./start_mac.sh --port 9090     muda a porta
#   ./start_mac.sh --mcp-stdio     roda como servidor MCP stdio (para Claude Desktop e outros clientes)
#
# Variáveis opcionais: VITIFIELD_DB_PATH, OLLAMA_URL, OLLAMA_MODEL, VITIFIELD_LLM_PROVIDER,
# VITIFIELD_JWT_SECRET (defina um segredo próprio fora do ambiente de demonstração).
# =============================================================================
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"

PORT="${VITIFIELD_PORT:-8080}"
FEATURES=""
REBUILD=0
OPEN_BROWSER=1
MCP_STDIO=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --coreml) FEATURES="onnx-coreml"; shift ;;
    --onnx) FEATURES="onnx"; shift ;;
    --rebuild) REBUILD=1; shift ;;
    --no-browser) OPEN_BROWSER=0; shift ;;
    --port) PORT="${2:?informe a porta}"; shift 2 ;;
    --mcp-stdio) MCP_STDIO=1; OPEN_BROWSER=0; shift ;;
    -h|--help) sed -n '2,16p' "$0"; exit 0 ;;
    *) echo "Opção desconhecida: $1 (use --help)" >&2; exit 2 ;;
  esac
done

log() { [[ $MCP_STDIO -eq 1 ]] && echo "[vitifield] $*" >&2 || echo "[vitifield] $*"; }

OS="$(uname -s)"
ARCH="$(uname -m)"
if [[ "$OS" != "Darwin" ]]; then
  log "Aviso: este script foi feito para macOS; detectado $OS/$ARCH. Prosseguindo mesmo assim."
elif [[ "$ARCH" != "arm64" ]]; then
  log "Aviso: Mac Intel detectado ($ARCH). Funciona, mas CoreML/Metal só aceleram em Apple Silicon."
else
  CHIP="$(sysctl -n machdep.cpu.brand_string 2>/dev/null || echo 'Apple Silicon')"
  MEM_GB=$(( $(sysctl -n hw.memsize 2>/dev/null || echo 0) / 1073741824 ))
  log "Plataforma: $CHIP com ${MEM_GB} GB de memória unificada."
fi

if ! command -v cargo >/dev/null 2>&1; then
  if [[ -x "$HOME/.cargo/bin/cargo" ]]; then
    export PATH="$HOME/.cargo/bin:$PATH"
  else
    log "Rust não encontrado. Instale com:"
    log "  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
    exit 1
  fi
fi

BIN="$ROOT/target/release/vitifield-rs"
STAMP="$ROOT/target/release/.vitifield_features"
CURRENT_STAMP="features=${FEATURES:-default}"
NEEDS_BUILD=$REBUILD
[[ -x "$BIN" ]] || NEEDS_BUILD=1
[[ -f "$STAMP" && "$(cat "$STAMP")" == "$CURRENT_STAMP" ]] || NEEDS_BUILD=1
if [[ $NEEDS_BUILD -eq 0 ]] && [[ -n "$(find "$ROOT/src" "$ROOT/Cargo.toml" -newer "$BIN" -print -quit 2>/dev/null)" ]]; then
  NEEDS_BUILD=1
fi

if [[ $NEEDS_BUILD -eq 1 ]]; then
  log "Compilando release (${FEATURES:-padrão})... a primeira vez leva alguns minutos."
  if [[ -n "$FEATURES" ]]; then
    cargo build --release --features "$FEATURES" 1>&2
  else
    cargo build --release 1>&2
  fi
  echo "$CURRENT_STAMP" > "$STAMP"
fi

mkdir -p "$ROOT/data"
export VITIFIELD_HOST="${VITIFIELD_HOST:-127.0.0.1}"
export VITIFIELD_PORT="$PORT"
export VITIFIELD_DB_PATH="${VITIFIELD_DB_PATH:-$ROOT/data/vitifield_rs.db}"
export VITIFIELD_FRONTEND_DIR="${VITIFIELD_FRONTEND_DIR:-$ROOT/frontend}"
export VITIFIELD_MIGRATIONS_DIR="${VITIFIELD_MIGRATIONS_DIR:-$ROOT/infra/migrations}"
export OLLAMA_URL="${OLLAMA_URL:-http://127.0.0.1:11434}"
export OLLAMA_MODEL="${OLLAMA_MODEL:-qwen2.5:7b}"
export VITIFIELD_LLM_PROVIDER="${VITIFIELD_LLM_PROVIDER:-auto}"
export RUST_LOG="${RUST_LOG:-info}"

if [[ -f "$ROOT/models/vitifield_wgisd.onnx" ]]; then
  export VITIFIELD_ONNX_MODEL="${VITIFIELD_ONNX_MODEL:-$ROOT/models/vitifield_wgisd.onnx}"
fi

if [[ $MCP_STDIO -eq 1 ]]; then
  export RUST_LOG="${RUST_LOG_MCP:-warn}"
  exec "$BIN" --mcp-stdio
fi

if curl -fsS --max-time 1 "$OLLAMA_URL/api/tags" >/dev/null 2>&1; then
  log "Ollama ativo em $OLLAMA_URL (modelo $OLLAMA_MODEL). Copiloto usará LLM local."
else
  log "Ollama não respondeu em $OLLAMA_URL: o Copiloto usará o roteador local fundamentado."
  log "Para LLM local rode: scripts/setup_mac_ollama_ai.sh"
fi

if lsof -nP -iTCP:"$PORT" -sTCP:LISTEN >/dev/null 2>&1; then
  log "A porta $PORT já está em uso. Use --port <outra>."
  exit 1
fi

URL="http://$VITIFIELD_HOST:$PORT"
log "Iniciando VitiField Pro em $URL (banco: $VITIFIELD_DB_PATH)"
"$BIN" &
PID=$!
trap 'log "Encerrando..."; kill "$PID" 2>/dev/null || true; wait "$PID" 2>/dev/null || true' INT TERM EXIT

for _ in $(seq 1 50); do
  if curl -fsS --max-time 1 "$URL/api/v1/health" >/dev/null 2>&1; then
    break
  fi
  sleep 0.2
done

if curl -fsS --max-time 2 "$URL/api/v1/ai/status?probe=false" -o /tmp/vitifield_ai_status.json 2>/dev/null; then
  SCORE="$(sed -n 's/.*"score":\([0-9.]*\).*/\1/p' /tmp/vitifield_ai_status.json | head -n1)"
  log "Prontidão da IA local (sem sondar Ollama): ${SCORE:-?}/100 — detalhes em $URL/api/v1/ai/status"
fi

if [[ $OPEN_BROWSER -eq 1 ]] && command -v open >/dev/null 2>&1; then
  open "$URL"
fi
log "Pronto. Ctrl+C para parar."
wait "$PID"
