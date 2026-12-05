---
title: Operação e implantação
parent: Português
nav_order: 12
---

> English version: [Operations and deployment](../en/operations.md)

# Operação e implantação

## Binário único

O jeito mais simples é rodar o binário compilado (`cargo build --release`, saída em `target/release/vitifield-rs`). Ele serve a API, o MCP, o WebGIS e as métricas na mesma porta (8080 por padrão). Para usar com assistentes de IA locais, `vitifield-rs --mcp-stdio` fala MCP pela entrada e saída padrão. Ver [Instalação](instalacao.md).

## Docker Compose

`infra/docker-compose.yml` sobe três contêineres em menos de 2 GB de RAM:

| Serviço | Imagem | Papel |
|---|---|---|
| `vitifield-rs` | construída por `infra/Dockerfile` (Debian slim, usuário sem privilégios) | Servidor, limite de 256 MB |
| `db` | `postgis/postgis:16-3.4-alpine` | PostgreSQL com PostGIS |
| `caddy` | `caddy:2.8-alpine` | HTTPS automático e proxy reverso |

```bash
cd infra
VITIFIELD_JWT_SECRET=um_segredo_longo VITIFIELD_DOMAIN=app.seudominio.com.br docker compose up -d
```

O `Caddyfile` desliga o buffer em `/api/v1/events/stream` e `/mcp` para que eventos em tempo real cheguem na hora. O contêiner tem healthcheck em `/api/v1/health`.

## Nuvem ARM (Oracle Cloud Always Free)

- `infra/oci/terraform/`: cria rede, sub-rede pública, lista de segurança e uma VM `VM.Standard.A1.Flex` (2 OCPUs, 12 GB). Passos: `terraform init`, `plan`, `apply` (detalhes no README da pasta).
- `infra/oci/deploy_oci_arm.sh`: instala e sobe a pilha Docker numa VM Ubuntu 24.04 ARM64 já existente.

## Monitoramento

| Endereço | O que mostra |
|---|---|
| `GET /api/v1/health` | Versão, estado do ONNX, contagem de talhões e alertas |
| `GET /metrics` | Métricas Prometheus (lista em [Métricas](metricas.md)) |
| `GET /api/v1/ai/status` | Prontidão dos motores de IA e do Ollama |
| `GET /docs` | Documentação OpenAPI interativa |

Cada resposta traz o cabeçalho `X-Response-Time-Us` com o tempo de processamento em microssegundos.

## Logs

Os logs vão para a saída padrão. O nível é controlado por `RUST_LOG`, por exemplo `RUST_LOG=info,vitifield_rs=debug`. No Docker, use `docker compose logs -f vitifield-rs`.

## Rotina sugerida

| Frequência | Tarefa |
|---|---|
| Diária | `POST /api/v1/admin/backup` e cópia da pasta `backups/` para fora do servidor |
| Semanal | `GET /api/v1/admin/security-audit` e conferência de `chain_valid` |
| Por safra | Importar o CSV de safras e re-treinar os modelos (`POST /api/v1/ml/models/retrain`) |
| Quando trocar estações | Gerar chave nova por estação e revogar a antiga |

Ver também [Banco de dados](banco-de-dados.md) e [Segurança](seguranca.md).
