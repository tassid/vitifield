---
title: Início / Home
nav_order: 1
permalink: /
---

# VitiField Pro v7.0 AI

Plataforma própria e independente de fruticultura de precisão para uva e maçã, escrita em Rust, com inteligência artificial que roda no próprio computador.
{: .fs-5 }

Independent precision fruit-growing platform for grapes and apples, written in Rust, with artificial intelligence that runs on your own computer.
{: .fs-5 }

[Documentação em português](pt-br/index.md){: .btn .btn-primary .mr-2 }
[English documentation](en/index.md){: .btn }

---

```mermaid
flowchart LR
  E["Entra / Input<br/>sensores · clima · satélite<br/>fotos · histórico de safras"]
  V["VitiField Pro<br/>um único programa<br/>a single program"]
  F["Faz / Does<br/>mapa · alertas · previsão de safra<br/>pulverização · Copiloto IA"]
  U["Usa / Uses<br/>Rust · SQLite/PostGIS<br/>ML · RAG · YOLOv8 · Ollama · MCP"]
  E --> V --> F
  U -.-> V
```

## Português

- [Instalação](pt-br/instalacao.md) · [Configuração](pt-br/configuracao.md) · [Arquitetura](pt-br/arquitetura.md)
- [Inteligência artificial](pt-br/inteligencia-artificial.md) · [Copiloto](pt-br/copiloto.md)
- [API REST](pt-br/api-rest.md) · [Ferramentas MCP](pt-br/ferramentas-mcp.md)
- [Sensores IoT e edge](pt-br/iot-e-edge.md) · [WebGIS](pt-br/webgis.md) · [Banco de dados](pt-br/banco-de-dados.md)
- [Segurança](pt-br/seguranca.md) · [Operação e implantação](pt-br/operacao.md) · [Métricas](pt-br/metricas.md)
- [Testes e qualidade](pt-br/testes.md) · [Solução de problemas](pt-br/problemas.md) · [Glossário](pt-br/glossario.md)

## English

- [Installation](en/installation.md) · [Configuration](en/configuration.md) · [Architecture](en/architecture.md)
- [Artificial intelligence](en/artificial-intelligence.md) · [Copilot](en/copilot.md)
- [REST API](en/rest-api.md) · [MCP tools](en/mcp-tools.md)
- [IoT sensors and edge](en/iot-and-edge.md) · [WebGIS](en/webgis.md) · [Database](en/database.md)
- [Security](en/security.md) · [Operations and deployment](en/operations.md) · [Metrics](en/metrics.md)
- [Testing and quality](en/testing.md) · [Troubleshooting](en/troubleshooting.md) · [Glossary](en/glossary.md)
