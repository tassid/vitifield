# =============================================================================
# VitiField Pro v3.0.0 — Multi-stage Dockerfile para Oracle Cloud Always Free (ARM64)
# Binário único nativo em Rust (Axum/Tokio + WebGIS v3 PWA + SSE + OpenAPI + MCP)
# Alvo principal: linux/arm64 (Ampere A1 — 2 OCPUs / 12 GB RAM)
# =============================================================================

# --- Estágio 1: Compilação release com LTO e strip ---
FROM rust:1-slim-bookworm AS builder

WORKDIR /build

# Dependências de compilação C para rusqlite (bundled SQLite) e certificados
RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential \
    pkg-config \
    ca-certificates \
    && rm -rf /var/lib/apt/lists/*

# Cache eficiente de dependências Cargo
COPY Cargo.toml Cargo.lock* ./
RUN mkdir -p src && \
    echo 'fn main() { println!("dependency cache layer"); }' > src/main.rs && \
    cargo build --release && \
    rm -rf src target/release/vitifield-rs target/release/deps/vitifield_rs*

# Copia código-fonte real e migrações SQL (embutidas via include_str!) e compila o binário otimizado
COPY src ./src
COPY infra/migrations ./infra/migrations
RUN cargo build --release --locked 2>/dev/null || cargo build --release

# --- Estágio 2: Runtime mínimo Debian Bookworm Slim (não-root) ---
FROM debian:bookworm-slim AS runtime

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    curl \
    tzdata \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --create-home --home-dir /app --shell /usr/sbin/nologin vitifield

WORKDIR /app

COPY --from=builder /build/target/release/vitifield-rs /usr/local/bin/vitifield-rs
COPY frontend /app/frontend
COPY infra/migrations /app/infra/migrations

RUN mkdir -p /app/data /app/models && chown -R vitifield:vitifield /app

USER vitifield

ENV VITIFIELD_HOST=0.0.0.0 \
    VITIFIELD_PORT=8080 \
    VITIFIELD_DB_PATH=/app/data/vitifield_rs.db \
    VITIFIELD_STORAGE_BACKEND=sqlite \
    VITIFIELD_MIGRATIONS_DIR=/app/infra/migrations \
    VITIFIELD_FRONTEND_DIR=/app/frontend \
    VITIFIELD_ONNX_MODEL=/app/models/vitifield_wgisd.onnx \
    VITIFIELD_LAT=-28.514 \
    VITIFIELD_LON=-50.882 \
    VITIFIELD_ALTITUDE_M=970 \
    RUST_LOG=info,vitifield_rs=info

EXPOSE 8080

ENTRYPOINT ["/usr/local/bin/vitifield-rs"]
