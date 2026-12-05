---
title: Configuração
parent: Português
nav_order: 2
---

> English version: [Configuration](../en/configuration.md)

# Configuração

Toda a configuração é feita por variáveis de ambiente, lidas uma vez na partida (`src/config.rs`). Nenhuma é obrigatória: sem elas o servidor sobe com os valores padrão abaixo, adequados para demonstração.

## Servidor e arquivos

| Variável | Padrão | Para que serve |
|---|---|---|
| `VITIFIELD_HOST` | `0.0.0.0` | Endereço de escuta. Use `127.0.0.1` para aceitar só a própria máquina (`start_mac.sh` já faz isso). |
| `VITIFIELD_PORT` | `8080` | Porta HTTP. |
| `VITIFIELD_DB_PATH` | `data/vitifield_rs.db` | Arquivo do banco SQLite (criado se não existir). |
| `VITIFIELD_FRONTEND_DIR` | `frontend/` | Pasta do WebGIS servida na raiz. |
| `VITIFIELD_MIGRATIONS_DIR` | `infra/migrations/` | Pasta com `postgis.sql`. |
| `RUST_LOG` | `info` | Nível de log (`warn`, `info`, `debug`). No modo `--mcp-stdio` os logs vão para a saída de erro. |

## Segurança

| Variável | Padrão | Para que serve |
|---|---|---|
| `VITIFIELD_JWT_SECRET` | valor de demonstração | Segredo que assina os tokens de login (HS256). **Troque em produção** (ex.: `openssl rand -hex 32`). |
| `VITIFIELD_IOT_API_KEY` | `vf_iot_demo_key_2026` | Chave global aceita das estações. Em produção prefira chaves por estação (ver [Segurança](seguranca.md)). |

## Banco PostgreSQL/PostGIS (opcional)

| Variável | Padrão | Para que serve |
|---|---|---|
| `VITIFIELD_STORAGE_BACKEND` | `sqlite` | `sqlite`, `postgis`, `postgres` ou `auto`. O SQLite continua sendo o armazenamento local; `postgis` ativa o adaptador PostgreSQL como alvo de sincronização e migração. |
| `DATABASE_URL` ou `VITIFIELD_DATABASE_URL` | vazio | Conexão `postgres://usuario:senha@host:5432/banco`. A senha é mascarada nos diagnósticos. |

## Localização padrão

| Variável | Padrão | Para que serve |
|---|---|---|
| `VITIFIELD_LAT` | `-28.514` | Latitude usada pelo clima quando nenhuma parcela é informada. |
| `VITIFIELD_LON` | `-50.882` | Longitude correspondente. |
| `VITIFIELD_ALTITUDE_M` | `970` | Altitude (m) para correção das horas de frio. |

## Inteligência artificial

| Variável | Padrão | Para que serve |
|---|---|---|
| `VITIFIELD_LLM_PROVIDER` | `auto` | `auto` (usa o Ollama se responder, senão o roteador local), `ollama`, `openai` ou `local_router`. |
| `OLLAMA_URL` | `http://127.0.0.1:11434` | Endereço do Ollama. |
| `OLLAMA_MODEL` | `qwen2.5:7b` | Modelo de linguagem usado pelo Copiloto. |
| `VITIFIELD_LLM_URL` | vazio | URL base de um servidor compatível com a API da OpenAI (por exemplo, um servidor local). |
| `VITIFIELD_LLM_API_KEY` | vazio | Chave desse servidor, se exigir. |
| `VITIFIELD_LLM_MODEL` | `gpt-4o-mini` | Nome do modelo nesse servidor. |

## Visão computacional (ONNX)

| Variável | Padrão | Para que serve |
|---|---|---|
| `VITIFIELD_ONNX_MODEL` | `models/vitifield_wgisd.onnx` | Arquivo do detector YOLOv8. |
| `ORT_DYLIB_PATH` ou `VITIFIELD_ORT_DYLIB_PATH` | vazio | Caminho da biblioteca do ONNX Runtime, quando não está no caminho padrão. |
| `VITIFIELD_ONNX_CONF` | `0.25` | Confiança mínima de uma detecção (0,01 a 0,99). |
| `VITIFIELD_ONNX_IOU` | `0.45` | Sobreposição a partir da qual caixas repetidas são suprimidas (0,05 a 0,95). |

## Serviços externos e alertas

| Variável | Padrão | Para que serve |
|---|---|---|
| `OPEN_METEO_URL` | API de previsão do Open-Meteo | Previsão ao vivo. |
| `OPEN_METEO_ARCHIVE_URL` | API de histórico do Open-Meteo | Horas de frio de safras passadas. |
| `COPERNICUS_STAC_URL` | STAC do Copernicus Data Space | Busca de cenas Sentinel-2. |
| `VITIFIELD_ALERT_WEBHOOK_URL` | vazio | Se definido, cada alerta novo é enviado por POST para essa URL. |

Sem internet, clima e frio usam dados sintéticos rotulados como tal, e a IA continua funcionando.

## Exemplo

```bash
export VITIFIELD_HOST=127.0.0.1
export VITIFIELD_JWT_SECRET="$(openssl rand -hex 32)"
export VITIFIELD_IOT_API_KEY="$(openssl rand -hex 24)"
export OLLAMA_MODEL=qwen2.5:7b
./target/release/vitifield-rs
```

No Windows (PowerShell): `$env:VITIFIELD_HOST = "127.0.0.1"` antes de rodar `.\target\release\vitifield-rs.exe`.
