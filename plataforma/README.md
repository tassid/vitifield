# VitiField em Python

Plataforma do projeto final, feita em Python com Streamlit. Ela junta os modelos do projeto num aplicativo que roda no navegador.

| Página | O que faz |
|---|---|
| Início | Resumo dos resultados e mapa dos 18 municípios |
| Rendimento por município | Série observada no IBGE, previsão de cada modelo no teste (2020 a 2025) e o clima de cada safra |
| Simulador de safra | Mude o clima de uma safra e veja o rendimento previsto pelo Lasso e o efeito de cada índice |
| Contagem de cachos | Envie fotos da fileira; o YOLO26n devolve cachos, tamanho médio e, com o peso médio do cacho, a carga estimada por foto (planilha CSV) |
| Grupos e classes | Grupos de municípios (k-means) e classificação da safra em abaixo, normal ou acima |

## Como rodar

Na raiz do repositório:

```bash
pip install -r requirements.txt -r plataforma/requirements.txt
streamlit run plataforma/app.py
```

O navegador abre em `http://localhost:8501`. A plataforma usa o que os notebooks já geraram (`dados/`, `resultados/`, `figuras/` e
`modelos/`), então não precisa rodar os notebooks antes. A contagem de cachos roda na CPU, cerca de 1 segundo por foto. O mapa
precisa de internet para carregar o fundo do OpenStreetMap.

## Observações

O simulador usa o Lasso com o alpha escolhido na validação, reajustado com todas as safras de 2001 a 2025. A página de rendimento usa
os modelos treinados até 2019, os mesmos avaliados no relatório. As fotos de exemplo em `fotos_exemplo/` são do WGISD
(Santos et al., 2020), licença CC BY-NC 4.0.

A plataforma em Rust que existia antes (WebGIS, sensores LoRaWAN, firmware ESP32, RAG com Ollama) não foi reescrita: esta versão
cobre as partes de IA do projeto. O código antigo continua no histórico do Git.
