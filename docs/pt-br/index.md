---
title: Português
nav_order: 2
has_children: true
permalink: /pt-br/
---

> English version: [English documentation](../en/index.md)

# Documentação do VitiField Pro

O VitiField Pro é um único programa escrito em Rust que reúne, para quem cultiva uva e maçã:

- **Mapa interativo (WebGIS)** dos talhões, instalável no celular e utilizável sem internet.
- **Sensores de campo** (ESP32 por Wi-Fi ou LoRaWAN) com alertas automáticos de geada, míldio, sarna e déficit hídrico.
- **Clima e satélite**: previsão ao vivo, horas de frio da estação, cenas Sentinel-2.
- **Operação**: caderno de campo com carência, plano de calda e janelas de pulverização sem deriva, prescrição em taxa variável.
- **Inteligência artificial local**: previsão de safra, risco de doenças em 72 h, simulador de cenários, detecção de sensores com defeito, busca com citações na base técnica, visão computacional de cachos e um Copiloto que responde perguntas em português.
- **Integração com assistentes de IA** pelo protocolo MCP (44 ferramentas), incluindo o Claude Desktop.

Tudo roda em um binário de cerca de 16 MB, usando por volta de 17 MB de memória em repouso, com banco SQLite em arquivo único ou PostgreSQL/PostGIS.

## Por onde começar

| Quero... | Vá para |
|---|---|
| Instalar e rodar | [Instalação](instalacao.md) |
| Ajustar porta, banco, segredos e IA | [Configuração](configuracao.md) |
| Entender como as peças se ligam | [Arquitetura](arquitetura.md) |
| Saber como funciona cada modelo de IA | [Inteligência artificial](inteligencia-artificial.md) |
| Usar o chat do Copiloto ou o Ollama | [Copiloto](copiloto.md) |
| Integrar outro sistema | [API REST](api-rest.md) e [Ferramentas MCP](ferramentas-mcp.md) |
| Ligar estações de campo | [Sensores IoT e edge](iot-e-edge.md) |
| Usar o mapa | [WebGIS](webgis.md) |
| Ver as tabelas do banco | [Banco de dados](banco-de-dados.md) |
| Proteger o servidor | [Segurança](seguranca.md) |
| Fazer backup, publicar na nuvem, monitorar | [Operação e implantação](operacao.md) e [Métricas](metricas.md) |
| Rodar os testes e o benchmark | [Testes e qualidade](testes.md) |
| Resolver um erro | [Solução de problemas](problemas.md) |
| Entender um termo técnico | [Glossário](glossario.md) |

## Números da versão 7.0.0

Medidos ao vivo no binário release (Windows x86, 16 núcleos lógicos):

- 108 testes automáticos passando (109 com o motor ONNX ativado), zero avisos do verificador `clippy`.
- Previsão de safra: R² 0,9955 em validação cruzada de 5 dobras, erro médio 0,89 t/ha.
- Risco de doenças: ROC-AUC macro 0,9955.
- Detector de sensores com defeito: 5 de 5 falhas injetadas encontradas, nenhum alarme falso.
- Busca na base técnica: documento certo entre os 3 primeiros em 100% das 20 perguntas de teste.
- Carga: 1.200 requisições de IA com 24 clientes simultâneos, zero erros, 2.251 requisições por segundo.

Para o histórico completo de cada etapa, veja `AI_ROADMAP_6H.md` na raiz do repositório.
