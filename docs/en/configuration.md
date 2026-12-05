---
title: Configuration
parent: English
nav_order: 2
---

> Versão em português: [Configuração](../pt-br/configuracao.md)

# Configuration

All configuration is done through environment variables, read once at startup (`src/config.rs`). None is required: without them the server starts with the defaults below, which are fine for a demo.

## Server and files

| Variable | Default | Purpose |
|---|---|---|
| `VITIFIELD_HOST` | `0.0.0.0` | Listen address. Use `127.0.0.1` to accept local connections only (`start_mac.sh` already does). |
| `VITIFIELD_PORT` | `8080` | HTTP port. |
| `VITIFIELD_DB_PATH` | `data/vitifield_rs.db` | SQLite database file (created if missing). |
| `VITIFIELD_FRONTEND_DIR` | `frontend/` | WebGIS folder served at the root. |
| `VITIFIELD_MIGRATIONS_DIR` | `infra/migrations/` | Folder containing `postgis.sql`. |
| `RUST_LOG` | `info` | Log level (`warn`, `info`, `debug`). In `--mcp-stdio` mode logs go to standard error. |

## Security

| Variable | Default | Purpose |
|---|---|---|
| `VITIFIELD_JWT_SECRET` | demo value | Secret that signs login tokens (HS256). **Change it in production** (e.g. `openssl rand -hex 32`). |
| `VITIFIELD_IOT_API_KEY` | `vf_iot_demo_key_2026` | Global key accepted from stations. In production prefer per-station keys (see [Security](security.md)). |

## PostgreSQL/PostGIS database (optional)

| Variable | Default | Purpose |
|---|---|---|
| `VITIFIELD_STORAGE_BACKEND` | `sqlite` | `sqlite`, `postgis`, `postgres` or `auto`. SQLite remains the local store; `postgis` enables the PostgreSQL adapter as the sync and migration target. |
| `DATABASE_URL` or `VITIFIELD_DATABASE_URL` | empty | Connection `postgres://user:password@host:5432/db`. The password is masked in diagnostics. |

## Default location

| Variable | Default | Purpose |
|---|---|---|
| `VITIFIELD_LAT` | `-28.514` | Latitude used for weather when no parcel is given. |
| `VITIFIELD_LON` | `-50.882` | Matching longitude. |
| `VITIFIELD_ALTITUDE_M` | `970` | Altitude (m) used to correct chill hours. |

## Artificial intelligence

| Variable | Default | Purpose |
|---|---|---|
| `VITIFIELD_LLM_PROVIDER` | `auto` | `auto` (uses Ollama when it answers, otherwise the local router), `ollama`, `openai` or `local_router`. |
| `OLLAMA_URL` | `http://127.0.0.1:11434` | Ollama address. |
| `OLLAMA_MODEL` | `qwen2.5:7b` | Language model used by the Copilot. |
| `VITIFIELD_LLM_URL` | empty | Base URL of a server compatible with the OpenAI API (for example a local server). |
| `VITIFIELD_LLM_API_KEY` | empty | That server's key, if required. |
| `VITIFIELD_LLM_MODEL` | `gpt-4o-mini` | Model name on that server. |

## Computer vision (ONNX)

| Variable | Default | Purpose |
|---|---|---|
| `VITIFIELD_ONNX_MODEL` | `models/vitifield_wgisd.onnx` | YOLOv8 detector file. |
| `ORT_DYLIB_PATH` or `VITIFIELD_ORT_DYLIB_PATH` | empty | Path to the ONNX Runtime library when it is not on the default path. |
| `VITIFIELD_ONNX_CONF` | `0.25` | Minimum detection confidence (0.01 to 0.99). |
| `VITIFIELD_ONNX_IOU` | `0.45` | Overlap above which duplicate boxes are suppressed (0.05 to 0.95). |

## External services and alerts

| Variable | Default | Purpose |
|---|---|---|
| `OPEN_METEO_URL` | Open-Meteo forecast API | Live forecast. |
| `OPEN_METEO_ARCHIVE_URL` | Open-Meteo archive API | Chill hours of past seasons. |
| `COPERNICUS_STAC_URL` | Copernicus Data Space STAC | Sentinel-2 scene search. |
| `VITIFIELD_ALERT_WEBHOOK_URL` | empty | When set, each new alert is POSTed to this URL. |

Without internet, weather and chill use synthetic data labeled as such, and the AI keeps working.

## Example

```bash
export VITIFIELD_HOST=127.0.0.1
export VITIFIELD_JWT_SECRET="$(openssl rand -hex 32)"
export VITIFIELD_IOT_API_KEY="$(openssl rand -hex 24)"
export OLLAMA_MODEL=qwen2.5:7b
./target/release/vitifield-rs
```

On Windows (PowerShell): `$env:VITIFIELD_HOST = "127.0.0.1"` before running `.\target\release\vitifield-rs.exe`.
