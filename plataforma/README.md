# VitiField em Python

Plataforma do projeto final, feita em Python com Streamlit. Ela junta os modelos do projeto num aplicativo que roda no navegador.

| Página | O que faz |
|---|---|
| Início | Resumo dos resultados e mapa dos 18 municípios |
| Rendimento por município | Série observada no IBGE, previsão de cada modelo no teste (2020 a 2025) e o clima de cada safra |
| Simulador de safra | Cenários prontos (floração chuvosa, geada tardia etc.) ou ajuste fino do clima; rendimento previsto pelo Lasso, chance de safra abaixo, normal ou acima e o efeito de cada índice |
| Próximas safras | Previsão da safra 2026 (clima completo, ainda sem dado do IBGE) e da safra 2027 com o clima mais recente, por município, com mapa, faixa de erro e CSV. O clima é atualizado todo dia 6 pelo GitHub Actions (`atualizar_previsao.yml`) |
| Alerta de geada | Mínima prevista para os próximos 7 dias em cada município (Open-Meteo), com risco de geada destacado na brotação e na floração |
| Contagem de cachos | Envie fotos da fileira; o YOLO26n devolve cachos, tamanho médio e carga estimada por foto e por talhão, mapa das fotos com GPS, planilha CSV e fotos anotadas em ZIP |
| Grupos e classes | Grupos de municípios (k-means) e classificação da safra em abaixo, normal ou acima |
| Sobre | Dados, métodos, limitações e link do código |

![Simulador de safra](capturas/simulador.png)

![Contagem de cachos](capturas/contagem.png)

## Versão on-line

Aberta em [https://tassid.github.io/vitifield/](https://tassid.github.io/vitifield/), sem instalar nada. O Python roda dentro do navegador com o
[stlite](https://github.com/whitphx/stlite) (Streamlit sobre Pyodide), e o GitHub Actions publica o site a cada push na `main`
(`.github/workflows/pages.yml`, que roda `plataforma/web/montar_site.py`). A primeira visita leva cerca de um minuto para baixar
os pacotes.

Diferenças em relação à versão instalada:

1. Os modelos são reajustados ao abrir (cerca de 1 segundo), com os hiperparâmetros de `resultados/resultados_uva.csv`, em vez de
   lidos do `.joblib`. Um teste confere que as previsões são iguais.
2. A contagem de cachos usa só as 4 fotos de exemplo, com as detecções do YOLO26n já feitas no computador
   (`plataforma/web/deteccoes_exemplo.json`, rigor 0,05, filtradas no navegador pelo controle de rigor). O PyTorch não roda no
   navegador, então fotos novas precisam da versão instalada.

## Como rodar no computador

No Windows, dê dois cliques em `plataforma/rodar_plataforma.bat` (no Linux ou Mac, `plataforma/rodar_plataforma.sh`). Na primeira
vez ele cria um ambiente Python em `.venv` e instala tudo; depois só abre a plataforma.

Ou, na raiz do repositório:

```bash
pip install -r requirements.txt -r plataforma/requirements.txt
streamlit run plataforma/app.py
```

O navegador abre em `http://localhost:8501`. A plataforma usa o que os notebooks já geraram (`dados/`, `resultados/`, `figuras/` e
`modelos/`), então não precisa rodar os notebooks antes. A contagem de cachos roda na CPU, cerca de 1 segundo por foto. O mapa
precisa de internet para carregar o fundo do OpenStreetMap.

## Observações

As previsões das próximas safras usam `dados/processados/indices_safras_recentes.json`: clima ERA5 de maio de 2025 a novembro de
2026, com os 18 índices calculados pelas mesmas fórmulas de `src/atributos.py` (conferidas sem diferença contra as safras 2024 e 2025).
A safra 2027 usa um Lasso só com o clima de dormência e floração, que errou 3,88 t/ha no teste, contra 4,37 t/ha da média do município.


O simulador usa o Lasso com o alpha escolhido na validação, reajustado com todas as safras de 2001 a 2025. A página de rendimento usa
os modelos treinados até 2019, os mesmos avaliados no relatório. As fotos de exemplo em `fotos_exemplo/` são do WGISD
(Santos et al., 2020), licença CC BY-NC 4.0.

A plataforma em Rust que existia antes (WebGIS, sensores LoRaWAN, firmware ESP32, RAG com Ollama) não foi reescrita: esta versão
cobre as partes de IA do projeto. O código antigo continua no histórico do Git.

## Testes

```bash
pip install pytest
python -m pytest
```

Os testes cobrem os cálculos agroclimáticos, as regras que evitam vazamento de informação na modelagem e as páginas da plataforma.
Rodam sozinhos no GitHub Actions a cada push.
