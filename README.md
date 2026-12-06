# IA na estimativa da safra de uva

Projeto final da disciplina **TCA30 Inteligência Artificial aplicada ao agronegócio** (PPGTCA, UTFPR Medianeira, 2026/3), sob orientação do
Prof. Ricardo Sobjak. Autores: Sandro Luis de Araujo Junior e Tassiane Barbara Perico Anzolin.

O projeto usa aprendizado de máquina para estimar a safra de uva em duas escalas, só com dados públicos e Python. A Parte 1 usa
regressão e é complementada por agrupamento (k-means) e classificação (safra abaixo, normal ou acima) no notebook 07.

| Parte | Pergunta | Dados | Técnica | Resultado no teste |
|---|---|---|---|---|
| 1. Município | Quanto cada município vai colher (t/ha)? | IBGE PAM 2000 a 2025 + clima ERA5, 18 municípios do RS | 8 regressores (scikit-learn) contra 2 referências | Lasso: RMSE 3,75 t/ha, 14,2% menor que a média do município |
| 2. Parreiral | Quantos cachos há na foto? | WGISD (Embrapa), 300 fotos, 5 cultivares | YOLO26n (Ultralytics) | AP@0,5 = 0,87; erro de contagem de 1,7 cacho por foto |

## Estrutura

```
notebooks/
  01_obtencao_e_compreensao_dos_dados.ipynb   Parte 1, etapas 1 e 2
  02_analise_exploratoria.ipynb                Parte 1, etapa 3
  03_modelagem.ipynb                           Parte 1, etapa 4
  04_avaliacao_e_comparacao.ipynb              Parte 1, etapa 5
  05_interpretacao_e_discussao.ipynb           Parte 1, etapa 6
  06_deteccao_cachos_yolo26.ipynb              Parte 2, etapas 1 a 6
  07_agrupamento_e_classificacao.ipynb         Parte 1, complemento: k-means e classificação da safra
  08_fontes_complementares.ipynb               Parte 1, conferência com Cadastro Vitícola, SISDEVIN e INMET
  09_ligacao_bagas_por_cacho.ipynb             ligação entre as partes: bagas por cacho a partir das caixas do YOLO26n
src/
  coleta_dados.py     baixa IBGE, coordenadas e clima (Open-Meteo)
  atributos.py        calcula os 18 índices agroclimáticos por fase do ciclo
  modelagem.py        pipelines, modelos, métricas e testes estatísticos
  yolo_wgisd.py       prepara o WGISD, treina e avalia o YOLO26
  comparar_tamanhos_yolo.py  compara os cinco tamanhos do YOLO26 (tabelas e figuras)
  fontes_complementares.py   confere alvo, clima e modelo com Cadastro Vitícola, SISDEVIN e INMET
  bagas_por_cacho.py         estima as bagas por cacho a partir das caixas (ligação entre as partes)
dados/                dados brutos e tabela analítica (Parte 1); experimentos_yolo26/ com os cinco tamanhos
modelos/              pesos do YOLO26n treinado no WGISD
resultados/           tabelas CSV, métricas e modelos treinados
figuras/              figuras usadas no relatório e na apresentação
plataforma/           aplicativo em Streamlit (VitiField em Python)
```

O relatório técnico e a apresentação estão no Google Drive do grupo.

## Plataforma

A pasta `plataforma/` tem um aplicativo em Streamlit que junta os modelos do projeto: mapa e previsão por município,
simulador de safra, contagem de cachos em fotos e grupos e classes. Veja `plataforma/README.md`.

Versão on-line, sem instalar nada: [tassid.github.io/vitifield](https://tassid.github.io/vitifield/).

```bash
pip install -r requirements.txt -r plataforma/requirements.txt
streamlit run plataforma/app.py
```

## Como rodar

```bash
pip install -r requirements.txt
jupyter notebook notebooks/
```

Rode os notebooks na ordem. Os dados da Parte 1 já estão em `dados/`, então nada é baixado de novo. O notebook 06 clona o WGISD
(cerca de 2,7 GB) em `dados/wgisd` na primeira execução e usa os pesos de `modelos/`; para treinar o YOLO26 de novo, mude `TREINAR = True`
(precisa de GPU; no Google Colab gratuito leva cerca de 20 minutos). A semente aleatória é fixa (42).

## Como as duas partes se ligam

A Parte 1 mostra que a chuva na floração é o fator climático que mais derruba o rendimento; o mecanismo é o desavinho, cachos
com menos bagas. O notebook 09 testa se a câmera da Parte 2 mede essa variável, com as bagas marcadas uma a uma no WGISD: o
tamanho da caixa prevê as bagas visíveis no cacho (r = 0,78 no teste) e, partindo só das caixas do YOLO26n, as bagas
estimadas por foto têm correlação de 0,75 com as marcadas. Transformar bagas em quilos exige pesagem da colheita e fica
como trabalho futuro.

## Fontes complementares

O rendimento do IBGE, o clima da ERA5 e o modelo foram conferidos com três fontes independentes (notebook 08):

1. **Cadastro Vitícola do RS** (Embrapa Uva e Vinho, 2008 a 2015), em `dados/brutos/cadastro_viticola_2008_2015.csv`. Área e
   produção coincidem com o IBGE, mas a variação anual de cada município concorda pouco (r = 0,54), e o IBGE repete o valor do
   ano anterior em 22% dos casos. O Lasso, treinado com o IBGE, explica melhor as anomalias do Cadastro (r = 0,67) que as do
   próprio IBGE (r = 0,37).
2. **SISDEVIN** (SEAPI-RS), uva recebida pelas vinícolas, só em total estadual, em `dados/brutos/sisdevin_rs.csv`. Acompanha a
   produção do IBGE (r = 0,91) e o rendimento previsto pelo Lasso (r = 0,67). A série muda de fonte em 2015, mas a correlação
   com o IBGE se mantém em cada fase (0,90 de 2009 a 2014 e 0,93 de 2015 em diante).
3. **INMET**, estações A840 (Bento Gonçalves) e A804 (Santana do Livramento), em `dados/brutos/inmet_indices_safra.csv`. A
   ERA5 acompanha as estações (r mediano de 0,88), exceto nos dias de geada.

## Validação deixando um município de fora

A validação principal separa anos, mas usa os 18 municípios no treino. `python src/validacao_espacial.py` tira cada
município do ajuste, uma vez por vez, e o avalia nas safras de 2020 a 2025 (figura `10_validacao_espacial.png`). Com a média
histórica do município conhecida, o RMSE do Lasso fica em 3,77 t/ha (3,75 na validação principal) e ele ganha da média do
município em 14 dos 18. Sem histórico nenhum, o erro sobe para 4,75 t/ha: o modelo transfere a resposta ao clima, mas precisa
da série do município para acertar o nível.

## Conferência automática

O workflow `conferir_fontes.yml` baixa de novo os dados do INMET (`src/inmet.py`) e do Cadastro Vitícola e confere que
batem com os CSVs salvos em `dados/brutos`. O mesmo workflow roda `src/validar_alerta_geada.py`, que compara as previsões
de mínima que o Open-Meteo emitiu de 2022 a 2025 com a mínima medida nas estações, no limiar de 2 °C usado pela plataforma. De abril a novembro, o alerta avisou 36 das 57 geadas medidas (63%), e 35% dos
alertas foram falsos; a previsão sai mais fria que o medido em Bento Gonçalves e mais quente em Santana do Livramento. O
resumo está em `resultados/alerta_geada_validacao.json`. O workflow `atualizar_previsao.yml` atualiza todo dia 6 o clima das safras
recentes, e a plataforma refaz a previsão da próxima safra.

## Tamanhos do YOLO26

Os cinco tamanhos do YOLO26 (n, s, m, l e x) foram treinados por Sandro Luis de Araujo Junior numa RTX 4090, com 300 épocas,
hiperparâmetros padrão e validação separada por cultivar e por grupo de fotos em sequência. O protocolo e os resultados estão em
`dados/experimentos_yolo26/`; `python src/comparar_tamanhos_yolo.py` gera `resultados/yolo26_tamanhos*.csv` e as figuras
`06_tamanhos_*.png`. No teste, o AP@0,5 foi de 0,85 a 0,88 entre os tamanhos (o YOLO26m foi o maior), e o YOLO26n ajustado deste
trabalho chegou a 0,87 com 80 épocas. As redes maiores ajustam melhor a caixa (mAP@0,5:0,95 de 0,54 no n para 0,58 no x), mas para
contar cachos o ganho é pequeno, por isso a plataforma usa o n. Reamostrando as 58 fotos do teste
(`src/incerteza_ap_yolo.py`), o AP@0,5 do n tem intervalo de 0,84 a 0,89: diferenças de até 2,5 pontos entre tamanhos cabem no
ruído da escolha das fotos.

## Fontes

IBGE, Produção Agrícola Municipal, tabela SIDRA 1613 · Reanálise ERA5 e ERA5-Land (ECMWF) via Open-Meteo ·
Santos, T. T. et al. (2020). Grape detection, segmentation, and tracking using deep neural networks and three-dimensional association.
*Computers and Electronics in Agriculture*, 170, 105247 (WGISD, https://github.com/thsant/wgisd) · Ultralytics YOLO26.
