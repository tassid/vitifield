---
title: Testing and quality
parent: English
nav_order: 14
---

> Versão em português: [Testes e qualidade](../pt-br/testes.md)

# Testing and quality

## Running the tests

```bash
cargo test                      # 108 tests
cargo test --features onnx      # 109 (includes the ONNX engine test)
cargo clippy --all-targets -- -D warnings
cargo clippy --all-targets --features onnx -- -D warnings
```

Tests use temporary SQLite databases and need neither internet nor Ollama.

## What is tested

| File | Tests | Covers |
|---|---|---|
| `tests/integration_tests.rs` | 25 | REST routes, login, roles, 400/401/403/404 errors, IoT, alerts, MCP |
| `tests/ai_tests.rs` | 8 | Scientific suite: regression metrics against analytic values, trained-model accuracy, ROC-AUC/Brier/log-loss, anomaly recall and specificity, BM25 properties, YOLOv8 decoder, multi-tool Copilot and 24 concurrent requests |
| `tests/ai_lab_tests.rs` | 4 | ML lab and what-if |
| `tests/ai_anomaly_tests.rs` | 3 | Anomaly detection |
| `tests/ai_rag_tests.rs` | 3 | Cited search (RAG) |
| `tests/ai_status_tests.rs` | 3 | AI readiness panel |
| Unit tests in `src/` | 62 | Models, LoRaWAN codec, tank mix, security, PostGIS, vision, Copilot and more |

## Benchmark

`scripts/benchmark_ai_v7.py` measures the real running release binary:

```bash
python3 scripts/benchmark_ai_v7.py --requests 1200 --workers 24 --out result.json
```

The reference result is in `scripts/benchmark_ai_v7.json` and each version's numbers are in `AI_ROADMAP_6H.md`.

## Before each release

1. `cargo clippy` with no warnings in both profiles.
2. `cargo test` passing.
3. `cargo build --release`.
4. `node --check` on the `frontend/` files and a syntax check of the Python scripts.
5. Benchmark with the release binary.
