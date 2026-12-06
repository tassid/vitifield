import sys
from pathlib import Path

import streamlit as st

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import nucleo as N  # noqa: E402

N.configurar("Sobre")
st.title("Sobre")

st.markdown("""
**VitiField** reúne os modelos do projeto final da disciplina TCA30 *Inteligência Artificial aplicada ao agronegócio*
(PPGTCA, UTFPR Medianeira, 2026), de Sandro Luis de Araujo Junior e Tassiane Barbara Perico Anzolin, sob orientação do
Prof. Ricardo Sobjak.

### Dados
| Fonte | O que entra | Período |
|---|---|---|
| IBGE, Produção Agrícola Municipal (tabela 1613) | rendimento, área e produção de uva por município | safras 2000 a 2025 |
| Reanálise ERA5 e ERA5-Land, via Open-Meteo | temperatura, chuva, evapotranspiração, radiação e umidade diárias | mai/1999 a nov/2026 |
| WGISD (Santos et al., 2020) | 300 fotos de vinhedo com os cachos anotados | conjunto público |

### Métodos
1. **Rendimento municipal:** 18 índices agroclimáticos por fase do ciclo (dormência, floração, maturação e colheita) e três
   atributos estruturais. Oito regressores comparados com duas referências, treino nas safras de 2001 a 2019, teste em 2020 a 2025 e
   validação cruzada agrupada por ano. O Lasso, escolhido pela validação, errou 14,2% menos que a média do município.
2. **Grupos e classes:** k-means dos municípios (k = 3) e classificação da safra em abaixo, normal ou acima (tercis da anomalia).
3. **Próximas safras:** o mesmo Lasso prevê a safra 2026 com o clima completo; um Lasso só com o clima até novembro antecipa a
   safra 2027 antes da maturação (erro de 3,88 t/ha no teste, contra 4,37 t/ha da média do município).
4. **Cachos:** YOLO26n ajustado ao WGISD; AP@0,5 de 0,87 no teste oficial e erro médio de 1,7 cacho por foto.

### Limitações
1. Parte do rendimento do IBGE é estimativa arredondada de informantes, o que impõe um piso ao erro de qualquer modelo.
2. A reanálise (9 a 25 km) não capta granizo nem geada de baixada; as fases têm datas fixas.
3. O simulador mostra o comportamento do modelo; atributos correlacionados não permitem ler os efeitos como causa e efeito.
4. O detector foi treinado com fotos de um vinhedo e de cinco cultivares viníferas; cachos atrás das folhas não aparecem.

### Código e instalação
Repositório: [github.com/tassid/vitifield](https://github.com/tassid/vitifield). Notebooks 01 a 07 com todas as etapas; testes em
`testes/`. Fotos de exemplo do WGISD sob licença CC BY-NC 4.0.

A versão on-line ([tassid.github.io/vitifield](https://tassid.github.io/vitifield/)) roda o Python dentro do navegador e conta cachos só nas fotos de exemplo.
Para analisar fotos próprias, baixe o repositório e dê dois cliques em `plataforma/rodar_plataforma.bat` (Windows) ou rode
`plataforma/rodar_plataforma.sh` (Linux e Mac).
""")
