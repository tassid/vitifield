---
title: English
nav_order: 3
has_children: true
permalink: /en/
---

> Versão em português: [Documentação em português](../pt-br/index.md)

# VitiField Pro documentation

VitiField Pro is a single program written in Rust that brings together, for grape and apple growers:

- **Interactive map (WebGIS)** of the parcels, installable on a phone and usable offline.
- **Field sensors** (ESP32 over Wi-Fi or LoRaWAN) with automatic frost, downy mildew, apple scab and water-deficit alerts.
- **Weather and satellite**: live forecast, seasonal chill hours, Sentinel-2 scenes.
- **Operations**: field log with pre-harvest intervals, tank-mix plans and drift-free spraying windows, variable-rate prescriptions.
- **Local artificial intelligence**: yield prediction, 72 h disease risk, scenario simulator, faulty-sensor detection, cited search over the technical knowledge base, bunch detection from photos and a Copilot that answers questions (the built-in knowledge base and answers are in Portuguese).
- **Integration with AI assistants** through the MCP protocol (44 tools), including Claude Desktop.

Everything runs in a binary of about 16 MB, using around 17 MB of memory at rest, with a single-file SQLite database or PostgreSQL/PostGIS.

## Where to start

| I want to... | Go to |
|---|---|
| Install and run | [Installation](installation.md) |
| Set port, database, secrets and AI | [Configuration](configuration.md) |
| Understand how the pieces connect | [Architecture](architecture.md) |
| Learn how each AI model works | [Artificial intelligence](artificial-intelligence.md) |
| Use the Copilot chat or Ollama | [Copilot](copilot.md) |
| Integrate another system | [REST API](rest-api.md) and [MCP tools](mcp-tools.md) |
| Connect field stations | [IoT sensors and edge](iot-and-edge.md) |
| Use the map | [WebGIS](webgis.md) |
| See the database tables | [Database](database.md) |
| Secure the server | [Security](security.md) |
| Back up, deploy to the cloud, monitor | [Operations and deployment](operations.md) and [Metrics](metrics.md) |
| Run the tests and the benchmark | [Testing and quality](testing.md) |
| Fix an error | [Troubleshooting](troubleshooting.md) |
| Understand a technical term | [Glossary](glossary.md) |

## Version 7.0.0 figures

Measured live on the release binary (Windows x86, 16 logical cores):

- 108 automated tests passing (109 with the ONNX engine enabled), zero `clippy` warnings.
- Yield prediction: R² 0.9955 in 5-fold cross-validation, mean error 0.89 t/ha.
- Disease risk: macro ROC-AUC 0.9955.
- Faulty-sensor detector: 5 of 5 injected faults found, no false alarms.
- Knowledge-base search: the right document in the top 3 for 100% of 20 test questions.
- Load: 1,200 AI requests from 24 concurrent clients, zero errors, 2,251 requests per second.

For the full history of each stage, see `AI_ROADMAP_6H.md` at the repository root.
