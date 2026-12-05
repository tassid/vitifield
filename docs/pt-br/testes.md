---
title: Testes e qualidade
parent: Português
nav_order: 14
---

> English version: [Testing and quality](../en/testing.md)

# Testes e qualidade

## Rodar os testes

```bash
cargo test                      # 108 testes
cargo test --features onnx      # 109 (inclui o teste do motor ONNX)
cargo clippy --all-targets -- -D warnings
cargo clippy --all-targets --features onnx -- -D warnings
```

Os testes usam bancos SQLite temporários e não precisam de internet nem de Ollama.

## O que é testado

| Arquivo | Testes | Cobre |
|---|---|---|
| `tests/integration_tests.rs` | 25 | Rotas REST, login, perfis, erros 400/401/403/404, IoT, alertas, MCP |
| `tests/ai_tests.rs` | 8 | Suíte científica: métricas de regressão contra valores analíticos, acurácia dos modelos treinados, ROC-AUC/Brier/log-loss, recall e especificidade das anomalias, propriedades do BM25, decodificador YOLOv8, Copiloto com várias ferramentas e 24 requisições simultâneas |
| `tests/ai_lab_tests.rs` | 4 | Laboratório de ML e what-if |
| `tests/ai_anomaly_tests.rs` | 3 | Detecção de anomalias |
| `tests/ai_rag_tests.rs` | 3 | Busca citada (RAG) |
| `tests/ai_status_tests.rs` | 3 | Painel de prontidão da IA |
| Testes de unidade em `src/` | 62 | Modelos, codec LoRaWAN, calda, segurança, PostGIS, visão, Copiloto e outros |

## Benchmark

`scripts/benchmark_ai_v7.py` mede o binário de release rodando de verdade:

```bash
python3 scripts/benchmark_ai_v7.py --requests 1200 --workers 24 --out resultado.json
```

O resultado de referência está em `scripts/benchmark_ai_v7.json` e os números de cada versão estão no `AI_ROADMAP_6H.md`.

## Antes de cada versão

1. `cargo clippy` sem avisos nos dois perfis.
2. `cargo test` passando.
3. `cargo build --release`.
4. `node --check` nos arquivos do `frontend/` e verificação de sintaxe dos scripts Python.
5. Benchmark com o binário de release.
