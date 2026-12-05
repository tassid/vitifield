---
title: Troubleshooting
parent: English
nav_order: 15
---

> Versão em português: [Solução de problemas](../pt-br/problemas.md)

# Troubleshooting

### The server will not start: "address already in use"

Another program is using port 8080. Change it with `VITIFIELD_PORT=8090` or stop the other process.

### I cannot open the map from another computer or phone

The binary listens on `0.0.0.0` by default, but `start_mac.sh` uses `127.0.0.1` (this machine only). Set `VITIFIELD_HOST=0.0.0.0` and open the port in the firewall.

### I get `401`

The token is missing or expired (valid for 24 h). Log in again at `POST /api/v1/auth/login` and send `Authorization: Bearer <token>`. For stations, check the `X-API-Key` header and whether the key was revoked or expired.

### I get `403`

The role is not allowed. For example, backup and migration require `admin`. See [Security](security.md).

### I get `429`

Rate limit: 20 logins or 180 IoT readings per minute per IP. Wait a minute or use the MQTT bridge, which sends batches.

### The Copilot answers without a language model

Without a running Ollama, the Copilot uses the grounded local router. Check `GET /api/v1/ai/status` or ask "o Ollama está rodando?". On a Mac, run `scripts/setup_mac_ollama_ai.sh`. See [Copilot](copilot.md).

### Image analysis uses the "fallback engine"

The ONNX model was not found or the binary was not built with `--features onnx`. Check `VITIFIELD_ONNX_MODEL` and the `/api/v1/vision/onnx/status` route. See [Artificial intelligence](artificial-intelligence.md).

### Live alerts do not arrive behind a proxy

The proxy is buffering SSE. In Caddy use `flush_interval -1` (already in `infra/Caddyfile`); in Nginx, `proxy_buffering off`.

### PostGIS will not connect

Test with `POST /api/v1/admin/storage/postgis/check`, which shows the failing step (connection, version, extension). Check `VITIFIELD_DATABASE_URL` and that the `postgis` extension exists in the database.

### `.sh` scripts fail with `\r` on Mac or Linux

The file was saved with Windows line endings. The repository forces LF through `.gitattributes`; clone again or run `sed -i 's/\r$//' file.sh`.

### The audit chain shows as invalid

A row in `audit_logs` was changed outside the system. `GET /api/v1/admin/audit-logs` points to the first broken record; restore a backup from before that point.
