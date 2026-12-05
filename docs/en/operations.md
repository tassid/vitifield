---
title: Operations and deployment
parent: English
nav_order: 12
---

> Versão em português: [Operação e implantação](../pt-br/operacao.md)

# Operations and deployment

## Single binary

The simplest way is to run the compiled binary (`cargo build --release`, output in `target/release/vitifield-rs`). It serves the API, MCP, the WebGIS and metrics on the same port (8080 by default). For local AI assistants, `vitifield-rs --mcp-stdio` speaks MCP over standard input and output. See [Installation](installation.md).

## Docker Compose

`infra/docker-compose.yml` starts three containers in under 2 GB of RAM:

| Service | Image | Role |
|---|---|---|
| `vitifield-rs` | built from `infra/Dockerfile` (Debian slim, unprivileged user) | Server, 256 MB limit |
| `db` | `postgis/postgis:16-3.4-alpine` | PostgreSQL with PostGIS |
| `caddy` | `caddy:2.8-alpine` | Automatic HTTPS and reverse proxy |

```bash
cd infra
VITIFIELD_JWT_SECRET=a_long_secret VITIFIELD_DOMAIN=app.yourdomain.com docker compose up -d
```

The `Caddyfile` turns off buffering on `/api/v1/events/stream` and `/mcp` so real-time events arrive immediately. The container has a healthcheck on `/api/v1/health`.

## ARM cloud (Oracle Cloud Always Free)

- `infra/oci/terraform/`: creates the network, public subnet, security list and a `VM.Standard.A1.Flex` VM (2 OCPUs, 12 GB). Steps: `terraform init`, `plan`, `apply` (details in that folder's README, in Portuguese).
- `infra/oci/deploy_oci_arm.sh`: installs and starts the Docker stack on an existing Ubuntu 24.04 ARM64 VM.

## Monitoring

| Address | What it shows |
|---|---|
| `GET /api/v1/health` | Version, ONNX state, parcel and alert counts |
| `GET /metrics` | Prometheus metrics (listed in [Metrics](metrics.md)) |
| `GET /api/v1/ai/status` | Readiness of the AI engines and Ollama |
| `GET /docs` | Interactive OpenAPI documentation |

Every response carries the `X-Response-Time-Us` header with the processing time in microseconds.

## Logs

Logs go to standard output. The level is set with `RUST_LOG`, for example `RUST_LOG=info,vitifield_rs=debug`. With Docker, use `docker compose logs -f vitifield-rs`.

## Suggested routine

| How often | Task |
|---|---|
| Daily | `POST /api/v1/admin/backup` and copy the `backups/` folder off the server |
| Weekly | `GET /api/v1/admin/security-audit` and check `chain_valid` |
| Each season | Import the harvest CSV and retrain the models (`POST /api/v1/ml/models/retrain`) |
| When stations change | Create a new key per station and revoke the old one |

See also [Database](database.md) and [Security](security.md).
