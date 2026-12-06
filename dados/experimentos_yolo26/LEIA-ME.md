# Experimento com os cinco tamanhos do YOLO26

Resultados do treino dos cinco tamanhos do YOLO26 (n, s, m, l e x) no WGISD, feito por Sandro Luis de Araujo Junior em
6 de dezembro de 2026, numa GPU NVIDIA RTX 4090, com Ultralytics 8.4.220 e PyTorch 2.7.1.

Protocolo:

1. Dataset no commit `6910edc5ae3aae8c20062941b1641821f0c30127` do repositório thsant/wgisd.
2. Teste: as 58 imagens oficiais (`test.txt`, 850 cachos).
3. Validação: 20% das 242 imagens de `train.txt`, sorteadas por cultivar e por grupo (fotos em sequência com o mesmo carimbo de
   hora ficam juntas, para não vazar entre treino e validação), semente 0. Ficaram 193 imagens de treino e 49 de validação.
4. 300 épocas sem parada antecipada, imagens de 640 px, lote 16, pesos pré-treinados no COCO e aumento de dados padrão do
   Ultralytics. O `best.pt` de cada tamanho é o de maior mAP@0,5:0,95 na validação.
5. Métricas no teste em porcentagem; tempos por imagem na GPU, em milissegundos.

Arquivos: `comparativo_teste.csv` (geral) e `comparativo_por_cultivar.csv` (CDY Chardonnay, CFR Cabernet Franc,
CSV Cabernet Sauvignon, SVB Sauvignon Blanc, SYH Syrah). As figuras saem de `src/comparar_tamanhos_yolo.py`.
