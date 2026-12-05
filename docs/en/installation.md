---
title: Installation
parent: English
nav_order: 1
---

> Versão em português: [Instalação](../pt-br/instalacao.md)

# Installation

Pick one of the paths below. They all end the same way: the server at `http://127.0.0.1:8080`, with the map (WebGIS) at the root, the API under `/api/v1`, interactive docs at `/docs` and the MCP server at `/mcp`.

## Prerequisites

- **Stable Rust** (install with `rustup`). On Windows, the Visual Studio C++ build tools. On a Mac, `xcode-select --install`.
- About 3 GB free for the build.
- Optional: **Ollama** so the Copilot can write answers with a local language model; **Python 3.10+** for benchmark scripts, the MQTT bridge and vision-model training; **Docker** for container deployment.

## 1. Build and run (Windows, Linux or Mac)

```bash
git clone https://github.com/tassid/vitifield.git
cd vitifield
cargo test            # optional: runs the 108 tests
cargo build --release
./target/release/vitifield-rs          # Windows: .\target\release\vitifield-rs.exe
```

Open `http://127.0.0.1:8080`. On first run the database `data/vitifield_rs.db` is created with sample data (parcels, harvests and observations) so everything works right away.

{: .warning }
When you run the binary directly, the server listens on `0.0.0.0` (all network interfaces). To accept local connections only, set `VITIFIELD_HOST=127.0.0.1`. See [Configuration](configuration.md).

### Demo accounts

| Role | E-mail | Password |
|---|---|---|
| Administrator | `admin@vitifield.local` | `vitifield2026` |
| Agronomist | `agronomo@vitifield.local` | `campo2026` |

Demo sensor key: `vf_iot_demo_key_2026`. Change secrets and passwords before exposing the server (see [Security](security.md)).

### Neural computer vision (optional)

```bash
cargo build --release --features onnx          # ONNX Runtime (Windows/Linux)
cargo build --release --features onnx-coreml   # Mac: GPU and Neural Engine through CoreML
```

The model `models/vitifield_wgisd.onnx` is not in the repository; generate it with `ml_training/train_wgisd_yolov8_onnx.py` (free GPU on Kaggle or Colab, see `ml_training/README.md`). Without the file, vision uses a Rust fallback engine and the diagnostic panel shows the pending step.

## 2. Mac with Apple Silicon (M1 to M4)

```bash
git clone https://github.com/tassid/vitifield.git ~/vitifield && cd ~/vitifield
scripts/setup_mac_ollama_ai.sh     # installs/starts Ollama and downloads the language model
./start_mac.sh                     # builds if needed, starts the server and opens the browser
```

`setup_mac_ollama_ai.sh` is idempotent (safe to rerun). It checks the chip and unified memory, installs Ollama with Homebrew (asks first; `--yes` skips the question), starts the service and downloads a model sized to the memory:

| Unified memory | Model chosen | Approximate size |
|---|---|---|
| 8 GB | `llama3.2:3b` | 2 GB |
| 16 GB | `qwen2.5:7b` | 4.7 GB |
| 32 GB or more | `qwen2.5:14b` | 9 GB |

For another model: `scripts/setup_mac_ollama_ai.sh --model name:tag` and export `OLLAMA_MODEL` with the same name. The `--onnx` option prepares ONNX Runtime through Homebrew.

`start_mac.sh` accepts `--coreml` (builds with `onnx-coreml`), `--port 9090` and `--mcp-stdio` (mode for Claude Desktop, with logs kept off standard output). It uses `127.0.0.1` as the default address and shows the AI readiness score on startup.

Detailed guide (Portuguese): [GUIA_APPLE_SILICON_IA_LOCAL.md](../GUIA_APPLE_SILICON_IA_LOCAL.md).

## 3. Docker (server + PostGIS + HTTPS)

```bash
cd infra
docker compose up -d
```

`infra/docker-compose.yml` starts three services: `vitifield-rs`, `db` (PostgreSQL 16 + PostGIS 3.4) and `caddy` (automatic HTTPS and an SSE-friendly proxy). Set secrets through environment variables or an `infra/.env` file (kept out of Git). Details and Oracle Cloud deployment in [Operations and deployment](operations.md).

## 4. Edge at the farm (optional)

To receive LoRaWAN or MQTT sensors even without internet at the farm office, use `tools/docker-compose.edge.yml` (Mosquitto + MQTT bridge with an offline queue). See [IoT sensors and edge](iot-and-edge.md).

## Check that everything works

```bash
curl http://127.0.0.1:8080/api/v1/health
curl "http://127.0.0.1:8080/api/v1/ai/status?probe=false"
```

The second command returns the AI readiness score (0 to 100) and what is left to configure.
