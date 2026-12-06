"""Monta a versão on-line da plataforma (GitHub Pages) em _site/.

O Streamlit roda dentro do navegador com o stlite (Python compilado para WebAssembly, via Pyodide), então o site é só
arquivos estáticos: index.html, o código Python e os dados que as páginas leem. Rodar da raiz do repositório:

    python plataforma/web/montar_site.py
"""
from __future__ import annotations

import json
import shutil
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[2]
SAIDA = RAIZ / "_site"
STLITE = "1.13.0"
BASE = "/vitifield/"   # endereço do site no GitHub Pages (tassid.github.io/vitifield)

ARQUIVOS = [
    "src/atributos.py", "src/modelagem.py",
    "plataforma/app.py", "plataforma/nucleo.py", "plataforma/paginas/*.py",
    "plataforma/fotos_exemplo/*.jpg", "plataforma/web/deteccoes_exemplo.json",
    "dados/processados/tabela_analitica.csv", "dados/processados/indices_safras_recentes.json",
    "dados/brutos/municipios_selecionados.csv",
    "resultados/*.csv", "resultados/*.json",
    "figuras/07_classificacao.png", "figuras/07_arvore_decisao.png",
]
# pacotes do Pyodide (scikit-learn, scipy, pandas, Pillow) e do PyPI (plotly)
REQUISITOS = ["plotly", "scikit-learn", "scipy", "pandas", "Pillow"]
TEMA = {"theme.primaryColor": "#7b2d8b", "theme.backgroundColor": "#ffffff", "theme.secondaryBackgroundColor": "#f4eef6",
        "theme.textColor": "#1f2430", "theme.font": "sans serif", "client.toolbarMode": "minimal"}

PAGINA = """<!doctype html>
<html lang="pt-BR">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1, shrink-to-fit=no">
  <title>VitiField | Previsão da safra de uva</title>
  <link rel="stylesheet" href="https://cdn.jsdelivr.net/npm/@stlite/browser@{versao}/build/stlite.css">
  <style>
    #aviso {{ font-family: sans-serif; color: #1f2430; max-width: 34rem; margin: 18vh auto 0; text-align: center; line-height: 1.5; }}
    #aviso strong {{ color: #7b2d8b; font-size: 1.4rem; }}
  </style>
</head>
<body>
  <div id="aviso"><strong>VitiField</strong><br>Carregando o Python no navegador. Na primeira visita leva cerca de um minuto;
    depois o navegador guarda os pacotes e abre mais rápido.</div>
  <div id="root"></div>
  <script type="module">
    import {{ mount }} from "https://cdn.jsdelivr.net/npm/@stlite/browser@{versao}/build/stlite.js";
    const arquivos = {arquivos};
    const base = new URL("{base}", location.origin).href;
    const files = Object.fromEntries(arquivos.map((p) => [p, {{ url: base + p }}]));
    mount({{
      requirements: {requisitos},
      entrypoint: "plataforma/app.py",
      files,
      streamlitConfig: {tema},
    }}, document.getElementById("root"));
    new MutationObserver((_, obs) => {{
      if (document.querySelector("#root .stApp, #root [data-testid='stApp']")) {{ document.getElementById("aviso").remove(); obs.disconnect(); }}
    }}).observe(document.getElementById("root"), {{ childList: true, subtree: true }});
  </script>
</body>
</html>
"""


def main() -> None:
    shutil.rmtree(SAIDA, ignore_errors=True)
    lista = []
    for padrao in ARQUIVOS:
        achados = sorted(RAIZ.glob(padrao))
        if not achados:
            raise SystemExit(f"nenhum arquivo para {padrao}")
        for p in achados:
            rel = p.relative_to(RAIZ).as_posix()
            destino = SAIDA / rel
            destino.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(p, destino)
            lista.append(rel)
    (SAIDA / "index.html").write_text(PAGINA.format(versao=STLITE, base=BASE, arquivos=json.dumps(lista, ensure_ascii=False),
                                                    requisitos=json.dumps(REQUISITOS), tema=json.dumps(TEMA)), encoding="utf-8")
    # recarregar uma página interna (ex.: /vitifield/cachos) cai no 404 do GitHub Pages; o 404 abre o mesmo aplicativo
    shutil.copy2(SAIDA / "index.html", SAIDA / "404.html")
    (SAIDA / ".nojekyll").write_text("")
    tamanho = sum(f.stat().st_size for f in SAIDA.rglob("*") if f.is_file()) / 1e6
    print(f"{len(lista)} arquivos, {tamanho:.1f} MB em {SAIDA}")


if __name__ == "__main__":
    main()
