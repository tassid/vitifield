# Projeto final — IA aplicada ao agronegócio

**Tema:** previsão do rendimento municipal de **uva** na Serra Gaúcha (RS) com aprendizado de máquina e índices agroclimáticos por fase do ciclo.

Esta pasta contém os **três entregáveis obrigatórios** do enunciado, prontos para envio no Moodle (prazo: **10/12/2026**).

---

## 1. Antes de enviar: o que VOCÊ precisa preencher

| Onde | O que preencher |
|---|---|
| `A_relatorio/Relatorio_Tecnico.docx`, capa | Nome da instituição, nomes dos 2 a 4 integrantes, cidade |
| `C_apresentacao/Apresentacao.pptx`, slide 1 | Nomes dos integrantes |

Depois de editar o DOCX, gere o PDF de novo no Word (**Arquivo → Exportar → PDF**) para que os dois arquivos fiquem iguais. Se mudar algo no
texto, atualize o sumário clicando nele com o botão direito → **Atualizar campo → Atualizar o índice inteiro**.

---

## 2. Onde está cada item pedido pelo professor

| Item do enunciado | Onde está |
|---|---|
| **A. Relatório técnico** | `A_relatorio/Relatorio_Tecnico.docx` e `.pdf` |
| Título, introdução e contextualização | Relatório, capa e seção 1 |
| Objetivos | Relatório 1.2 |
| Fundamentação teórica | Relatório seção 2 |
| Materiais e métodos: fontes, preparação, algoritmos, procedimentos, métricas | Relatório 3.1 a 3.7 |
| Resultados e discussão | Relatório seção 4 |
| Conclusões | Relatório seção 5 |
| Referências bibliográficas | Relatório, após a seção 5 (25 referências reais) |
| **B. Scripts Python / notebooks** | `B_codigo/` |
| **C. Apresentação** | `C_apresentacao/Apresentacao.pptx` e `.pdf`, com **roteiro de fala nas anotações** de cada slide |

| Etapa do enunciado | Notebook | Seção do relatório |
|---|---|---|
| 1 Definição do problema (contexto, justificativa, objetivos, hipóteses) | `01_obtencao_e_compreensao_dos_dados.ipynb` | 1 |
| 2 Obtenção e compreensão dos dados (fontes, aquisição, variáveis, qualidade) | `01_obtencao_e_compreensao_dos_dados.ipynb` | 3.1–3.3 |
| 3 Análise exploratória e preparação (estatística, gráficos, ausentes, normalização, seleção) | `02_analise_exploratoria.ipynb` | 3.4 e 4.1 |
| 4 Técnicas de IA (algoritmos, implementação, parâmetros, treino) | `03_modelagem.ipynb` | 3.5–3.6 |
| 5 Avaliação e comparação (métricas, comparação, vantagens e limitações) | `04_avaliacao_e_comparacao.ipynb` | 3.7, 4.2–4.3 |
| 6 Interpretação e discussão (variáveis relevantes, aplicabilidade, limitações) | `05_interpretacao_e_discussao.ipynb` | 4.4–4.7 |

---

## 3. Estrutura da pasta

```
moodle/
├── LEIA-ME.md                      ← este guia
├── A_relatorio/
│   ├── Relatorio_Tecnico.docx      ← editável (preencha a capa)
│   └── Relatorio_Tecnico.pdf
├── B_codigo/
│   ├── notebooks/                  ← 01 a 05, JÁ EXECUTADOS (gráficos e tabelas visíveis sem rodar)
│   ├── src/
│   │   ├── coleta_dados.py         ← baixa IBGE, coordenadas e clima (reprodutível)
│   │   ├── atributos.py            ← calcula os 18 índices agroclimáticos
│   │   └── modelagem.py            ← pipelines, 8 modelos + 2 referências, métricas, bootstrap, Wilcoxon
│   ├── dados/brutos/               ← dados originais baixados (não precisa de internet)
│   ├── dados/processados/          ← tabela analítica final
│   ├── resultados/                 ← tabelas CSV e modelos treinados (.joblib)
│   ├── figuras/                    ← todas as figuras (PNG)
│   └── requirements.txt
└── C_apresentacao/
    ├── Apresentacao.pptx           ← 19 slides + roteiro nas anotações
    └── Apresentacao.pdf
```

---

## 4. Como rodar o código

**No computador (Jupyter ou VS Code):**
```bash
cd B_codigo
pip install -r requirements.txt
jupyter notebook notebooks/
```
Execute os notebooks **na ordem 01 → 05** (menu *Run → Run All Cells*). O processo todo leva poucos minutos.

**No Google Colab:** compacte a pasta `B_codigo`, envie para o Colab, descompacte (`!unzip B_codigo.zip`), entre em `B_codigo/notebooks`
(`%cd B_codigo/notebooks`) e abra os notebooks pela barra lateral.

**Reprodutibilidade:** os dados já estão na pasta e a semente aleatória é fixa (42). Rodar de novo produz **os mesmos números**. Para
baixar tudo de novo da internet, use `coleta_dados.main(forcar=True)` no notebook 01. O clima respeita o limite gratuito da API e pode levar
algumas horas.

---

## 5. O estudo em 1 minuto (para entender antes de apresentar)

1. **Problema:** o rendimento da uva varia muito de um ano para outro por causa do clima (frio no inverno, geada e chuva na floração,
   chuva e umidade na maturação). Dá para prever o rendimento de cada município com IA?
2. **Dados:** IBGE (rendimento por município, 2000–2025) + clima diário da reanálise ERA5 em 8 municípios
   produtores. Outros 10 municípios atendem ao critério de área, mas ficaram sem clima nesta versão (limite diário da API gratuita). Para incluí-los: `coleta_dados.main(baixar_clima=True)` e rodar os notebooks de novo (relatório, seção 3.2).
3. **Atributos:** 18 índices por fase (horas de frio, unidades Utah, graus-dia, dias de geada, chuva, umidade, radiação, balanço
   hídrico) + média do município + ano + rendimento do ano anterior.
4. **Modelos:** 8 algoritmos (regressão linear, Ridge, Lasso, k-NN, SVR, Random Forest, Gradient Boosting, rede neural) contra 2
   referências ingênuas.
5. **Teste honesto:** treino 2001–2019, teste 2020–2025 (anos nunca vistos), validação cruzada agrupada por ano, modelo escolhido sem
   olhar o teste.
6. **Resultado:** a validação escolheu a Rede neural (MLP): RMSE de 3,54 t/ha × 4,47 t/ha da
   referência → **20,8% menos erro** (p = 0,009; MAPE 17,6%). No teste, o melhor foi a Regressão linear (24,8%); as diferenças entre os primeiros ficam dentro da incerteza.
   6 dos 8 algoritmos foram significativamente melhores que a referência.
7. **Variáveis climáticas mais importantes:** chuva set–nov (mm), umidade relativa dez–fev (%), radiação set–nov (MJ/m²). A floração é a janela crítica: chuva prejudica, radiação favorece.
8. **Mensagem final:** o clima ajuda a antecipar a safra com dados públicos; o limite de precisão vem mais da qualidade do dado (valores
   arredondados pelo IBGE) do que do algoritmo.

---

## 6. Roteiro da apresentação (cerca de 15 min)

As anotações de cada slide (no PowerPoint: **Exibir → Anotações**) trazem o que falar e quanto tempo usar. Divisão sugerida:

| Slides | Assunto | Tempo |
|---|---|---|
| 1–3 | Problema, relevância, hipóteses | 2 min 30 s |
| 4–6 | Dados, qualidade, atributos | 3 min |
| 7–8 | Análise exploratória | 1 min 45 s |
| 9–10 | Metodologia e algoritmos | 2 min 15 s |
| 11–13 | Resultados e ablação | 3 min 15 s |
| 14–16 | Interpretação e hipóteses | 2 min 45 s |
| 17–19 | Limitações, conclusões, perguntas | 2 min |

---

## 7. Perguntas que o professor pode fazer (e como responder)

**"Por que não dividiram treino e teste aleatoriamente?"**
Porque o uso real é prever safras futuras. Com divisão aleatória, o modelo veria o clima de 2023 num município e "acertaria" 2023 em
outro: vazamento de informação. Por isso o teste usa 2020–2025, e a validação cruzada agrupa por ano (GroupKFold).

**"Por que escolheram um modelo que não foi o melhor no teste?"**
O teste só pode ser usado uma vez, no final. Escolher olhando o teste seria trapaça metodológica e daria um resultado otimista. As
diferenças entre os primeiros colocados são menores que os intervalos de confiança. Registramos a divergência como resultado.

**"Por que o R² ficou baixo ou negativo?"**
O R² compara com a média do próprio período de teste, que ninguém conhece antes da safra. Com só 6 anos de teste ele oscila muito. A
comparação justa é o RMSE contra a referência (média do município), com intervalo de confiança e teste de Wilcoxon.

**"E a mudança de unidade do IBGE em 2001?"**
Até 2000 o IBGE registrava várias frutas (maçã, laranja, banana) em "mil frutos"; a partir de 2001, em toneladas. Conferimos que a uva já
era registrada em toneladas e que a série é contínua (figura no notebook 01 e relatório 3.3). Por isso a safra 2000 foi mantida; ela serve
de "ano anterior" para 2001.

**"Por que só 8 municípios?"**
18 municípios atendem ao critério de área, mas a API gratuita de clima tem limite diário e cada série de 26 anos
consome grande parte dele. Os que ficaram sem clima estão listados em `dados/brutos/municipios_sem_clima.csv`; basta completar a coleta e
rodar os notebooks de novo.

**"Como calcularam horas de frio sem dados horários?"**
Estimamos as 24 horas de cada dia por uma curva cossenoidal entre a mínima (6 h) e a máxima (15 h), uma aproximação clássica (Linvill,
1990). A série horária de 26 anos excederia o limite gratuito da API. Está nas limitações.

**"A média do município não é vazamento?"**
Não, porque ela é calculada **só com os anos de treino**, dentro do pipeline (classe `MediaMunicipal` em `src/modelagem.py`). No teste usa-se
a média do treino.

**"A rede neural venceu. Então modelos complexos são melhores?"**
Não necessariamente. Com poucas centenas de linhas, a validação escolheu uma rede pequena e com regularização forte, que se comporta quase
como uma regressão linear. No teste, a regressão linear e o Ridge ficaram no mesmo patamar. A qualidade dos dados pesou mais que o algoritmo.

**"Correlação não é causa. Como interpretam a importância das variáveis?"**
A importância por permutação e a dependência parcial descrevem o **modelo**. Usamos o conhecimento agronômico (desavinho, míldio,
frio de dormência) para avaliar se o padrão faz sentido (hipótese H3), sem afirmar causalidade.

**"Qual a aplicação prática?"**
Previsão regional de safra em novembro (preliminar) e em fevereiro para cooperativas, vinícolas e seguradoras; os modelos treinam em
segundos e podem rodar dentro de plataformas de apoio à decisão.

---

## 8. Glossário rápido

| Termo | Significado |
|---|---|
| RMSE | Erro típico da previsão em t/ha (penaliza erros grandes) |
| MAE / MAPE | Erro absoluto médio em t/ha / em % |
| R² | Fração da variação explicada (1 = perfeito) |
| Validação cruzada | Testar o modelo várias vezes em partes do treino para ajustar parâmetros |
| GroupKFold | Validação cruzada em que cada grupo (aqui, cada ano) fica inteiro de um lado |
| Bootstrap | Reamostrar os dados milhares de vezes para medir a incerteza |
| Wilcoxon | Teste estatístico que compara os erros de dois modelos nas mesmas observações |
| Benjamini–Hochberg | Correção para quando se fazem muitos testes ao mesmo tempo |
| Ablação | Tirar um grupo de variáveis para ver quanto ele contribuía |
| Horas de frio | Horas abaixo de 7,2 °C no inverno, necessárias para sair da dormência |
| Unidades Utah | Medida de frio que desconta horas quentes |
| Graus-dia | Soma do calor acima de 10 °C; regula a velocidade do ciclo |
| ET0 | Evapotranspiração de referência: quanta água a atmosfera "puxa" |
| ERA5 | Reanálise climática global do centro europeu (ECMWF) |
| Desavinho | Queda de flores e frutinhos da videira por chuva ou frio na floração |
| Míldio | Doença fúngica da videira favorecida por chuva e umidade |
