---
title: Copilot
parent: English
nav_order: 5
---

> Versão em português: [Copiloto](../pt-br/copiloto.md)

# Agronomic Copilot

The Copilot is a chat that understands questions, decides which [MCP tools](mcp-tools.md) to use, runs them one after another and answers with the results, evidence cards and the sources it consulted. It lives in the **Copiloto IA** tab of the map and in the `/api/v1/copilot/*` routes. Its routing keywords, knowledge base and answers are in Portuguese.

## How it thinks

1. **Plan (ReAct).** The question is analyzed by keywords and context (parcel, crop). Compound questions, such as "can I spray P3 tomorrow considering wind, pre-harvest interval and alerts?", become a chain of several tools.
2. **Execution.** Each tool runs inside the server (weather, alerts, yield prediction, disease risk, anomalies, knowledge search, diagnostic). Each result becomes an evidence card.
3. **Sources.** The question is searched in the knowledge base and the farm records ([RAG](artificial-intelligence.md#cited-search-rag)). Relevant passages become numbered citations `[1]`, `[2]`... Only sources with a high enough score are kept; questions unrelated to the base get no forced citation.
4. **Writing.** With Ollama running and the configured model downloaded, the local language model writes the answer from the evidence and citations. Without Ollama, the **grounded local router** writes the answer from the tool results themselves, without making up data.
5. **History.** Question, answer and tool trace are stored in `copilot_messages`, per session.

## Providers

| `provider` | Use |
|---|---|
| `auto` (default) | Uses Ollama when it answers, otherwise the local router |
| `ollama` | Local Ollama (`OLLAMA_URL`, `OLLAMA_MODEL`) |
| `openai` | Server compatible with the OpenAI API (`VITIFIELD_LLM_URL`, `VITIFIELD_LLM_API_KEY`, `VITIFIELD_LLM_MODEL`) |
| `local_router` | Always the local router, no language model |

`GET /api/v1/ai/providers` shows which are available; `GET /api/v1/ai/status` shows the active mode (`llm_local_ollama` or `roteador_local_fundamentado`, the grounded router).

## Using the API

```bash
curl -X POST http://127.0.0.1:8080/api/v1/copilot/chat -H 'Content-Type: application/json' -d '{
  "message": "Qual o risco de míldio na P3 e como controlar?",
  "parcel_id": "p3",
  "session_id": "my-session"
}'
```

Body fields: `message` (required), `session_id`, `parcel_id`, `provider`, `model`, `max_steps` (1 to 6, default 5) and `offline` (passed to tools that have a no-network mode, such as spraying windows).

The response contains `reply` (text), `tools_executed`, `evidence_cards` and `citations`.

### Real-time answer (SSE)

`POST /api/v1/copilot/stream` with the same body returns Server-Sent Events in the order they happen:

| Event | When |
|---|---|
| `session_start` | Session starts |
| `chain_planned` | Tool plan defined |
| `thought` | Reasoning before each tool |
| `tool_start` / `tool_result` | Start and result of each tool (with evidence card) |
| `citations` | Sources found in the base |
| `decision` | Operational verdict (for example, spray or not) |
| `token` | Pieces of the answer as they are written |
| `done` | End, with the full answer |
| `error` | Failure |

### History

`GET /api/v1/copilot/history?session_id=my-session` lists the messages; `DELETE` on the same route clears the session.

## Using it with Ollama on a Mac

Run `scripts/setup_mac_ollama_ai.sh` (see [Installation](installation.md#2-mac-with-apple-silicon-m1-to-m4)). Then ask the Copilot "o Ollama está rodando?" (is Ollama running?): the `diagnosticar_ia_local` tool answers with the state and what is missing.

## Example questions (in Portuguese, with translation)

- "Qual o risco de míldio na P3 nas próximas 72 horas?" — downy mildew risk on P3 in the next 72 hours.
- "Posso pulverizar a P3 amanhã considerando vento, carência e alertas?" — can I spray P3 tomorrow given wind, pre-harvest interval and alerts?
- "Quanto a fazenda perde numa onda de calor?" — how much does the farm lose in a heat wave?
- "Os sensores da P2 estão confiáveis?" — are P2's sensors reliable?
- "Quantas horas de molhamento a sarna da macieira precisa?" — how many leaf-wetness hours does apple scab need?
- "Qual a previsão de produtividade da P1 e o que mais pesa nela?" — P1 yield forecast and its main drivers.

## Measured performance

A compound question about downy mildew, yield and sensors on P3 ran 5 different tools and returned 3 citations in about 0.6 s; nearly all of that time was the call to the external weather service. Local tools answer in a few milliseconds.
