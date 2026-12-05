---
title: WebGIS
parent: Português
nav_order: 9
---

> English version: [WebGIS](../en/webgis.md)

# WebGIS (o mapa)

O WebGIS é a interface do produtor e do agrônomo. Fica na raiz do servidor (`http://127.0.0.1:8080/`), é servido pelo próprio binário a partir de `frontend/` e funciona como aplicativo instalável (PWA): no celular, use "Adicionar à tela inicial".

## Áreas fixas

- **Mapa dos talhões**, com geometria, vigor (NDVI/NDRE) e alertas por talhão; filtro por propriedade.
- **Estúdio espacial**: importar talhões de GeoJSON (incluindo arquivos do CAR), KML (Google Earth) ou WKT, com área e perímetro calculados.
- **Cadastro de parcela** (exige login).
- **Alertas ao vivo** recebidos por SSE, sem recarregar a página.
- **Login** com os perfis admin, agrônomo ou produtor.

## As 12 abas

| Aba | O que tem |
|---|---|
| Clima & Alertas | Clima ao vivo com horas de frio, Utah, graus-dia, geada, míldio e sarna; central de alertas; série de temperatura e chuva; rastreador sazonal de horas de frio e dormência por cultivar; importação de CSV da estação própria |
| Copiloto IA | Chat com respostas em tempo real, ferramentas executadas, cartões de evidência e fontes (ver [Copiloto](copiloto.md)) |
| Satélite STAC | Cenas Sentinel-2 sem nuvens do Copernicus Data Space e script auxiliar para o Google Earth Engine |
| Visão IA | Análise de foto (ONNX/CoreML ou motor de reserva), produtividade calibrada por cultivar, severidade Horsfall-Barratt, histórico comparativo entre parcelas e caixas detectadas |
| ML Preditivo | Comparação dos modelos de produtividade em validação cruzada, previsão por talhão com intervalo de 90% e explicação; classificador de doenças 72 h com métricas por alvo e fatores de cada previsão |
| IA & Modelos ML | Catálogo de modelos e re-treino; envio de CSV de safras; simulador what-if; anomalias e confiabilidade das estações; base de conhecimento (busca e documentos); diagnóstico da IA local |
| Otimizador | Cronograma de operações por equipe (First Fit + busca local) |
| Calda & Deriva | Janelas de pulverização das próximas 72 h em verde, amarelo e vermelho; calculadora de calda, tanques e ordem de mistura; planos salvos |
| Hardware Edge | Nós LoRaWAN e gateways com sinal e bateria; codec do pacote de 10 bytes com calculadora de rádio e bateria; kit de provisionamento |
| MCP JSON-RPC | Playground para chamar as 44 ferramentas MCP e ver a resposta |
| Caderno & ROI | Caderno de campo com controle de carência; simulador econômico e retorno do investimento |
| Admin & Gov | Propriedades, chaves IoT por estação, trilha de auditoria, armazenamento SQLite/PostGIS e exportação JSON, auditoria de segurança |

## Funcionamento offline

O `sw.js` guarda o aplicativo e os últimos dados (propriedades, parcelas, frio sazonal, janelas de 72 h, nós edge) no cache do navegador. Sem rede, o mapa abre com os dados mais recentes; ações que gravam dados precisam de conexão.

## Temas

Tema cartográfico escuro e tema claro em tom de pedra, com troca na interface.

## Arquivos

| Arquivo | Papel |
|---|---|
| `index.html` | Estrutura das abas e painéis |
| `styles.css` | Estilos e temas |
| `app.js` | Mapa, abas, chamadas à API, SSE e a ponte `window.VitiFieldCore` usada pelos módulos |
| `ai_lab.js` | Laboratório de ML e what-if |
| `ai_anomaly.js` | Confiabilidade das estações |
| `ai_rag.js` | Busca na base de conhecimento e documentos |
| `ai_status.js` | Diagnóstico da IA local |
| `sw.js` | Cache offline |
| `manifest.json`, `icon.svg` | Instalação como aplicativo |
