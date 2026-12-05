#!/usr/bin/env bash
# =============================================================================
# VitiField Pro — Provisionamento e Deploy Automático em OCI Always Free 2026
# Alvo: Ubuntu 24.04 LTS ARM64 (VM.Standard.A1.Flex — 2 OCPUs / 12 GB RAM)
# Stack: 3 containers (< 2,0 GB RAM): vitifield-rs + PostGIS 16 + Caddy 2.8
# =============================================================================
set -euo pipefail

APP_DIR="${APP_DIR:-/opt/vitifield-rs}"
DOMAIN="${VITIFIELD_DOMAIN:-:80}"
POSTGRES_PASSWORD="${POSTGRES_PASSWORD:-$(openssl rand -hex 20 2>/dev/null || echo 'vitifield_oci_2026_trocar')}"
JWT_SECRET="${VITIFIELD_JWT_SECRET:-$(openssl rand -hex 32 2>/dev/null || echo 'vitifield_jwt_prod_trocar_2026_secret')}"
IOT_API_KEY="${VITIFIELD_IOT_API_KEY:-vf_iot_$(openssl rand -hex 12 2>/dev/null || echo 'prod_key_2026')}"

log() {
  printf '[VitiField OCI ARM64] %s\n' "$1"
}

if [[ "$(uname -m)" != "aarch64" && "$(uname -m)" != "arm64" ]]; then
  log "Aviso: arquitetura detectada ($(uname -m)) diferente de ARM64/aarch64; prosseguindo com build local."
fi

log "1/6 Atualizando pacotes base do Ubuntu 24.04 ARM64..."
sudo apt-get update -y
sudo apt-get install -y --no-install-recommends \
  ca-certificates \
  curl \
  gnupg \
  lsb-release \
  ufw \
  iptables-persistent

log "2/6 Instalando Docker Engine e Docker Compose v2 (repositório oficial ARM64)..."
if ! command -v docker >/dev/null 2>&1; then
  sudo install -m 0755 -d /etc/apt/keyrings
  curl -fsSL https://download.docker.com/linux/ubuntu/gpg | sudo gpg --dearmor -o /etc/apt/keyrings/docker.gpg
  sudo chmod a+r /etc/apt/keyrings/docker.gpg
  echo \
    "deb [arch=$(dpkg --print-architecture) signed-by=/etc/apt/keyrings/docker.gpg] https://download.docker.com/linux/ubuntu \
    $(. /etc/os-release && echo "$VERSION_CODENAME") stable" | \
    sudo tee /etc/apt/sources.list.d/docker.list >/dev/null
  sudo apt-get update -y
  sudo apt-get install -y docker-ce docker-ce-cli containerd.io docker-buildx-plugin docker-compose-plugin
  sudo systemctl enable --now docker
  sudo usermod -aG docker "${USER}" || true
fi

log "3/6 Liberando portas 22, 80 e 443 (iptables padrão da imagem OCI + UFW)..."
sudo iptables -C INPUT -p tcp --dport 80 -j ACCEPT 2>/dev/null || sudo iptables -I INPUT 6 -m state --state NEW -p tcp --dport 80 -j ACCEPT
sudo iptables -C INPUT -p tcp --dport 443 -j ACCEPT 2>/dev/null || sudo iptables -I INPUT 6 -m state --state NEW -p tcp --dport 443 -j ACCEPT
sudo iptables -C INPUT -p udp --dport 443 -j ACCEPT 2>/dev/null || sudo iptables -I INPUT 6 -m state --state NEW -p udp --dport 443 -j ACCEPT
sudo netfilter-persistent save || true

sudo ufw allow 22/tcp >/dev/null 2>&1 || true
sudo ufw allow 80/tcp >/dev/null 2>&1 || true
sudo ufw allow 443/tcp >/dev/null 2>&1 || true
sudo ufw allow 443/udp >/dev/null 2>&1 || true

log "4/6 Preparando diretório da aplicação e variáveis de ambiente (${APP_DIR})..."
if [[ ! -d "${APP_DIR}" ]]; then
  sudo mkdir -p "${APP_DIR}"
  sudo chown -R "${USER}:${USER}" "${APP_DIR}"
fi

cd "${APP_DIR}"
if [[ ! -f "infra/docker-compose.yml" ]]; then
  log "Erro: copie o projeto vitifield-rs para ${APP_DIR} antes de executar este script."
  exit 1
fi

if [[ ! -f "infra/.env" ]]; then
  cat > infra/.env <<EOF
VITIFIELD_DOMAIN=${DOMAIN}
VITIFIELD_JWT_SECRET=${JWT_SECRET}
VITIFIELD_IOT_API_KEY=${IOT_API_KEY}
VITIFIELD_ONNX_MODEL=/app/models/vitifield_wgisd.onnx
VITIFIELD_ALERT_WEBHOOK_URL=
POSTGRES_DB=vitifield
POSTGRES_USER=vitifield
POSTGRES_PASSWORD=${POSTGRES_PASSWORD}
VITIFIELD_LAT=-28.514
VITIFIELD_LON=-50.882
VITIFIELD_ALTITUDE_M=970
RUST_LOG=info,vitifield_rs=info
EOF
  chmod 600 infra/.env
  log "Arquivo infra/.env criado com credenciais seguras."
fi

log "5/6 Compilando binário Rust ARM64 (--release) e subindo os 3 containers (< 2,0 GB RAM)..."
docker compose --env-file infra/.env -f infra/docker-compose.yml up -d --build

log "6/6 Validando saúde da API Rust e endpoint MCP JSON-RPC 2.0..."
sleep 4
curl -fsS http://127.0.0.1/api/v1/health && printf '\n'
curl -fsS -X POST http://127.0.0.1/mcp \
  -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}' | head -c 300
printf '\n'

log "Deploy concluído! Uso de memória dos containers:"
docker stats --no-stream --format "table {{.Name}}\t{{.MemUsage}}\t{{.MemPerc}}\t{{.CPUPerc}}"
