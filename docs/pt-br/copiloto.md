---
title: Copiloto
parent: Português
nav_order: 5
---

> English version: [Copilot](../en/copilot.md)

# Copiloto agronômico

O Copiloto é um chat que entende perguntas em português, decide quais [ferramentas MCP](ferramentas-mcp.md) usar, executa uma após a outra e responde com os resultados, cartões de evidência e as fontes consultadas. Está na aba **Copiloto IA** do mapa e nas rotas `/api/v1/copilot/*`.

## Como ele pensa

1. **Plano (ReAct).** A pergunta é analisada por palavras-chave e contexto (talhão, cultura). Perguntas compostas, como "posso pulverizar a P3 amanhã considerando vento, carência e alertas?", viram uma cadeia de várias ferramentas.
2. **Execução.** Cada ferramenta roda no próprio servidor (clima, alertas, previsão de safra, risco de doenças, anomalias, busca na base, diagnóstico). Cada resultado vira um cartão de evidência.
3. **Fontes.** A pergunta é buscada na base técnica e nos registros da fazenda ([RAG](inteligencia-artificial.md#busca-com-citações-rag)). Trechos relevantes viram citações numeradas `[1]`, `[2]`... Só entram fontes com pontuação suficiente; perguntas sem relação com a base não recebem citação forçada.
4. **Redação.** Com o Ollama ativo e o modelo configurado baixado, o modelo de linguagem local escreve a resposta a partir das evidências e citações. Sem o Ollama, o **roteador local fundamentado** escreve a resposta a partir dos próprios resultados, sem inventar dados.
5. **Histórico.** Pergunta, resposta e rastro de ferramentas são gravados em `copilot_messages`, por sessão.

## Provedores

| `provider` | Uso |
|---|---|
| `auto` (padrão) | Usa o Ollama se responder, senão o roteador local |
| `ollama` | Ollama local (`OLLAMA_URL`, `OLLAMA_MODEL`) |
| `openai` | Servidor compatível com a API da OpenAI (`VITIFIELD_LLM_URL`, `VITIFIELD_LLM_API_KEY`, `VITIFIELD_LLM_MODEL`) |
| `local_router` | Sempre o roteador local, sem modelo de linguagem |

`GET /api/v1/ai/providers` mostra quais estão disponíveis; `GET /api/v1/ai/status` mostra o modo ativo (`llm_local_ollama` ou `roteador_local_fundamentado`).

## Usar pela API

```bash
curl -X POST http://127.0.0.1:8080/api/v1/copilot/chat -H 'Content-Type: application/json' -d '{
  "message": "Qual o risco de míldio na P3 e como controlar?",
  "parcel_id": "p3",
  "session_id": "minha-sessao"
}'
```

Campos do corpo: `message` (obrigatório), `session_id`, `parcel_id`, `provider`, `model`, `max_steps` (1 a 6, padrão 5) e `offline` (repassado às ferramentas que têm modo sem rede, como as janelas de pulverização).

A resposta traz `reply` (texto), `tools_executed`, `evidence_cards` e `citations`.

### Resposta em tempo real (SSE)

`POST /api/v1/copilot/stream` com o mesmo corpo devolve eventos Server-Sent Events, na ordem em que acontecem:

| Evento | Quando |
|---|---|
| `session_start` | Início da sessão |
| `chain_planned` | Plano de ferramentas definido |
| `thought` | Raciocínio antes de cada ferramenta |
| `tool_start` / `tool_result` | Início e resultado de cada ferramenta (com cartão de evidência) |
| `citations` | Fontes encontradas na base |
| `decision` | Veredito operacional (por exemplo, pode ou não pulverizar) |
| `token` | Pedaços da resposta conforme são escritos |
| `done` | Fim, com a resposta completa |
| `error` | Falha |

### Histórico

`GET /api/v1/copilot/history?session_id=minha-sessao` lista as mensagens; `DELETE` na mesma rota limpa a sessão.

## Usar com o Ollama no Mac

Rode `scripts/setup_mac_ollama_ai.sh` (ver [Instalação](instalacao.md#2-mac-com-apple-silicon-m1-a-m4)). Depois pergunte no próprio Copiloto "o Ollama está rodando?": a ferramenta `diagnosticar_ia_local` responde com o estado e o que falta.

## Exemplos de perguntas

- "Qual o risco de míldio na P3 nas próximas 72 horas?"
- "Posso pulverizar a P3 amanhã considerando vento, carência e alertas?"
- "Quanto a fazenda perde numa onda de calor?"
- "Os sensores da P2 estão confiáveis?"
- "Quantas horas de molhamento a sarna da macieira precisa?"
- "Qual a previsão de produtividade da P1 e o que mais pesa nela?"

## Desempenho medido

Uma pergunta composta sobre míldio, produtividade e sensores da P3 executou 5 ferramentas diferentes e trouxe 3 citações em cerca de 0,6 s; quase todo o tempo foi a consulta ao serviço de clima externo. As ferramentas locais respondem em poucos milissegundos.
