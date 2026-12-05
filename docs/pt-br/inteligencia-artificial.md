---
title: Inteligência artificial
parent: Português
nav_order: 4
---

> English version: [Artificial intelligence](../en/artificial-intelligence.md)

# Inteligência artificial

Toda a IA do VitiField Pro roda dentro do próprio servidor, em Rust, sem bibliotecas externas de aprendizado de máquina e sem enviar dados para a nuvem. Os modelos treinam em poucos milissegundos a partir do banco local. Só dois componentes são opcionais e externos ao binário: o **Ollama** (modelo de linguagem, usado pelo [Copiloto](copiloto.md) para redigir respostas) e o **ONNX Runtime** (rede neural de visão).

| Motor | Arquivo | O que responde |
|---|---|---|
| Previsão de produtividade | `src/services/ml_yield.rs` | Quantas t/ha cada talhão deve colher, com intervalo de 90% |
| Risco de doenças e estresse | `src/services/ml_disease.rs` | Probabilidade de míldio, sarna e déficit hídrico nas próximas 72 h |
| Laboratório e what-if | `src/services/ml_lab.rs` | Qualidade de cada modelo e o que acontece num cenário climático |
| Anomalias de sensores | `src/services/ml_anomaly.rs` | Quais estações estão com defeito e quanto confiar em cada uma |
| Busca com citações (RAG) | `src/services/rag.rs`, `rag_kb.rs` | Trechos da base técnica e dos registros da fazenda que respondem a uma pergunta |
| Visão computacional | `src/services/vision.rs`, `onnx_engine.rs`, `vision_analytics.rs` | Cachos e lesões numa foto, produtividade estimada e severidade |
| Diagnóstico | `src/controllers/ai_status.rs` | Se a IA local está pronta e o que falta |

## Previsão de produtividade

**Como funciona.** Combina uma regressão Ridge (regressão linear com penalidade que evita exageros) com árvores de decisão rasas treinadas em sequência (gradient boosting). As variáveis incluem graus-dia de crescimento, horas de frio frente à exigência da cultivar, NDVI, umidade do solo, chuva e severidade de doenças. A validação cruzada em 5 dobras testa o modelo sempre em safras que ele não viu, e o intervalo de 90% é conformal (calibrado nos erros reais da validação). Fora da faixa dos dados de treino o resultado vem marcado como extrapolação.

**Dados.** Tabela `harvest_history`. Importe safras reais com `POST /api/v1/ml/import-history-csv` (separador `;` ou `,`, aceita vírgula decimal); o modelo é retreinado na hora.

**Uso.**

```bash
curl "http://127.0.0.1:8080/api/v1/ml/yield/predict?parcel_id=p1"
```

**Medido na v7.0.0:** R² 0,9955 e erro médio de 0,89 t/ha em 5 dobras, com as 30 safras de exemplo.

## Risco de doenças e estresse em 72 horas

**Como funciona.** Três regressões logísticas com penalidade L2, ajustadas por IRLS, uma para cada alvo (míldio da videira, sarna da macieira, déficit hídrico). As probabilidades são calibradas pelo método de Platt, para que um risco de 70% aconteça de fato em cerca de 7 de cada 10 casos parecidos. Cada previsão vem com a contribuição de cada variável (explicação aditiva).

**Dados.** Tabela `disease_observations` (90 observações de exemplo). Novas observações rotuladas entram por `POST /api/v1/ml/disease/observations` e disparam novo treino.

```bash
curl "http://127.0.0.1:8080/api/v1/ml/predict-disease?parcel_id=p3"
```

**Medido:** ROC-AUC macro 0,9955 (chance de o modelo dar nota maior a um caso positivo do que a um negativo).

## Laboratório de ML e simulador what-if

`GET /api/v1/ml/models` lista todos os modelos com métricas e nota de qualidade (A a D). `POST /api/v1/ml/models/retrain` retreina tudo (perfil admin ou agrônomo).

O simulador aplica variações de clima e manejo aos dados atuais dos talhões e devolve a mudança de produtividade, toneladas, receita e risco de doenças. Temperatura altera graus-dia e déficit de pressão de vapor de forma fisicamente acoplada. Cenários prontos: `baseline`, `onda_calor`, `primavera_chuvosa`, `seca_prolongada`, `inverno_ameno`, `geada_tardia`. Alavancas livres: `temperature_delta_c`, `humidity_delta_pct`, `rainfall_delta_pct`, `leaf_wetness_delta_h`, `soil_moisture_delta_pct`, `chilling_hours_delta`, `ndvi_delta`, `disease_severity_delta_pct`.

```bash
curl -X POST http://127.0.0.1:8080/api/v1/ml/what-if \
  -H 'Content-Type: application/json' \
  -d '{"preset":"onda_calor"}'
```

Sem `parcel_id`, simula a fazenda inteira. Exemplo medido na fazenda de demonstração: onda de calor −5,33% de produção; seca prolongada −13,24%.

## Anomalias de sensores

Antes de confiar num alerta, é preciso confiar no sensor. O detector, sem precisar de rótulos, procura:

| Tipo | Como detecta |
|---|---|
| `fora_faixa_plausivel` | Valor fisicamente impossível (ex.: umidade do solo de 97%) |
| `outlier_mad` | Desvio robusto pela mediana (MAD) numa janela móvel (Hampel), descontando o sinal comum das demais estações |
| `pico_irreal` | Sobe e desce rápido demais para ser real |
| `salto_degrau` | Mudança de patamar que não é chuva nem frente fria (comparada com as outras estações) |
| `sensor_congelado` | Leituras idênticas por tempo demais |
| `deriva` | Tendência lenta contra o consenso (inclinação de Theil-Sen + tau de Kendall, consistente nas duas metades) |
| `lacuna_transmissao` | Intervalo sem dados |

Cada estação recebe um escore de 0 a 100: `confiavel` (90 ou mais), `atencao` (70 a 89) ou `nao_confiavel`. Estações abaixo de confiável geram alerta, sem duplicar.

```bash
# varre o histórico gravado (admin ou agrônomo)
curl -X POST http://127.0.0.1:8080/api/v1/ml/anomalies/scan \
  -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' -d '{}'
```

Também aceita até 5.000 leituras no corpo (`"readings": [...]`, `"persist": false`) para checar dados antes de importar. **Medido:** 5 de 5 falhas injetadas encontradas, nenhum alarme falso nas estações limpas, 3,9 ms para 660 leituras.

## Busca com citações (RAG)

RAG (geração aumentada por recuperação) é buscar trechos relevantes antes de responder, para que a resposta tenha fontes. O índice junta três origens (`sources`):

- `base`: 32 textos técnicos próprios sobre doenças, clima, manejo, nutrição e sensores;
- `fazenda`: fichas de talhão, alertas, caderno de campo, safras e varreduras de sensores, sempre atualizados;
- `documento`: textos cadastrados pelo usuário (`POST /api/v1/rag/documents`, admin ou agrônomo).

A busca usa BM25 (fórmula clássica de relevância que valoriza termos raros) depois de retirar acentos e palavras vazias do português e reduzir as palavras ao radical. Os textos são divididos em trechos de até 90 palavras com sobreposição. Filtros: `crop` (`uva` ou `maca`), `parcel_id`, `top_k` (1 a 20).

```bash
curl -X POST http://127.0.0.1:8080/api/v1/rag/search -H 'Content-Type: application/json' \
  -d '{"query":"quantas horas de molhamento a sarna precisa","top_k":3}'
```

**Medido:** em 20 perguntas com gabarito, documento certo em 1º lugar em 90% e entre os 3 primeiros em 100%; 115 µs por busca.

## Visão computacional

`POST /api/v1/vision/analyze?parcel_id=p1` recebe os bytes de uma foto JPEG ou PNG (ou `use_sample=true` para uma imagem sintética) e devolve detecções, cachos ou frutos por planta, kg/planta, t/ha calibrado por cultivar e severidade foliar na escala Horsfall-Barratt (12 graus). `POST /api/v1/vision/annotate` devolve a foto com as caixas desenhadas.

Com `--features onnx` e o arquivo `models/vitifield_wgisd.onnx`, a detecção usa a rede YOLOv8 (no Mac, acelerada pelo CoreML). O decodificador aceita os layouts `[1, 4+C, N]` e `[1, N, 4+C]`, desfaz o letterbox (faixas acrescentadas para deixar a foto quadrada) e remove caixas repetidas por NMS. Sem o modelo, um motor de reserva em Rust mantém a rota funcionando e o resultado indica qual motor foi usado. **Medido:** erro de 0 pixel na reconstrução das caixas e 0,03 ms para decodificar 8.400 âncoras.

## Diagnóstico da IA local

`GET /api/v1/ai/status` mostra plataforma, Ollama e modelos baixados, ONNX/CoreML, métricas dos modelos, índice RAG, última varredura de sensores e número de ferramentas MCP, com uma nota de prontidão ponderada:

| Item | Peso |
|---|---|
| Servidor e banco | 10 |
| Modelos ML com nota A | 20 |
| Índice RAG | 15 |
| Ollama acessível | 20 |
| Modelo de linguagem baixado | 15 |
| Modelo de visão ONNX | 10 |
| Varredura de sensores feita | 10 |

90 ou mais = `pronto`, 60 ou mais = `parcial`, abaixo = `basico`. Cada item pendente traz a ação para resolvê-lo. Use `?probe=false` para não consultar o Ollama pela rede (resposta em menos de 1 ms). No mapa, o mesmo painel aparece na aba **IA & Modelos ML**.

## Limitações

- Os dados de exemplo (safras, observações, leituras) servem para demonstração; as métricas reais de cada fazenda aparecem depois de importar o histórico dela.
- A base técnica e as respostas do Copiloto estão em português.
- As medições acima foram feitas em Windows sem Ollama; o caminho com modelo de linguagem local não foi medido.
