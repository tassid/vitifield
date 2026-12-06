"""Cada página da plataforma abre sem erro; o simulador responde aos cenários."""
import importlib.util
import io

import pytest
from PIL import Image
from streamlit.testing.v1 import AppTest

from conftest import RAIZ

PAGINAS = sorted((RAIZ / "plataforma" / "paginas").glob("*.py"))
TEM_YOLO = importlib.util.find_spec("ultralytics") is not None


@pytest.mark.parametrize("pagina", PAGINAS, ids=lambda p: p.stem)
def test_pagina_abre_sem_erro(pagina):
    if "Contagem" in pagina.name and not TEM_YOLO:
        pytest.skip("ultralytics não instalado")
    at = AppTest.from_file(str(pagina), default_timeout=300).run()
    assert not at.exception, [e.value for e in at.exception]


def test_app_com_menu():
    at = AppTest.from_file(str(RAIZ / "plataforma" / "app.py"), default_timeout=120).run()
    assert not at.exception
    assert at.metric[0].value == "18"


def test_floracao_chuvosa_reduz_rendimento():
    at = AppTest.from_file(str(RAIZ / "plataforma" / "paginas" / "2_Simulador_de_safra.py"), default_timeout=300).run()
    real = float(at.metric[0].value.split()[0].replace(",", "."))
    at.selectbox[2].set_value("Floração chuvosa").run()
    chuvosa = float(at.metric[0].value.split()[0].replace(",", "."))
    assert chuvosa < real
    assert at.metric[2].value == "abaixo"


def test_gps_do_exif():
    import nucleo as N
    img = Image.new("RGB", (8, 8))
    ex = img.getexif()
    ex[0x8825] = {1: "S", 2: (29.0, 10.0, 12.0), 3: "W", 4: (51.0, 31.0, 5.0)}
    b = io.BytesIO(); img.save(b, "JPEG", exif=ex)
    lat, lon = N.gps_da_foto(Image.open(io.BytesIO(b.getvalue())))
    assert abs(lat + 29.17) < 1e-6 and abs(lon + 51.518056) < 1e-5
    assert N.gps_da_foto(Image.new("RGB", (8, 8))) is None


def test_previsoes_recentes_coerentes():
    import nucleo as N
    p = N.previsoes_recentes()
    assert len(p) == 18 and p.notna().all().all()
    # previsões dentro da faixa já observada no conjunto
    d = N.tabela()
    for c in ("safra 2026 prevista (t/ha)", "safra 2027 antecipada (t/ha)"):
        assert p[c].between(d.rend_t_ha.min(), d.rend_t_ha.max()).all()


def test_modelos_reconstruidos_iguais_ao_joblib():
    """A versão on-line reajusta os modelos em vez de ler o .joblib; as previsões precisam ser as mesmas."""
    import joblib
    import numpy as np
    import nucleo as N
    import modelagem as M
    salvos = joblib.load(N.RES / "modelos_uva.joblib")
    refeitos = N.reconstruir_modelos()
    _, _, Xte, _, _ = M.dividir(N.tabela(), M.CONJUNTOS["completo"])
    for nome in salvos:
        np.testing.assert_allclose(refeitos[nome].predict(Xte), salvos[nome].predict(Xte), atol=1e-6, err_msg=nome)


def test_deteccoes_das_fotos_de_exemplo_no_navegador(monkeypatch):
    import nucleo as N
    monkeypatch.setattr(N, "NO_NAVEGADOR", True)
    fotos = sorted((N.RAIZ / "plataforma" / "fotos_exemplo").glob("*.jpg"))
    contagens = [len(N.detectar(p.read_bytes(), 0.25)["conf"]) for p in fotos]
    assert contagens == [20, 13, 21, 7]
    assert N.detectar(b"foto nova", 0.25) is None


def test_site_estatico_monta():
    import subprocess
    import sys
    from pathlib import Path
    raiz = Path(__file__).resolve().parents[1]
    subprocess.run([sys.executable, str(raiz / "plataforma" / "web" / "montar_site.py")], check=True, cwd=raiz)
    html = (raiz / "_site" / "index.html").read_text(encoding="utf-8")
    assert "plataforma/app.py" in html and (raiz / "_site" / "resultados" / "resultados_uva.csv").exists()


def test_alerta_de_geada_sem_internet(monkeypatch):
    """A página de geada funciona com uma previsão simulada (o teste não depende da internet)."""
    import numpy as np
    import pandas as pd
    import nucleo as N
    datas = pd.date_range("2026-10-01", periods=7).strftime("%Y-%m-%d")
    monkeypatch.setattr(N, "previsao_minimas", lambda la, lo: pd.DataFrame(
        np.linspace(-1, 9, len(la) * 7).reshape(len(la), 7), columns=datas))
    at = AppTest.from_file(str(RAIZ / "plataforma" / "paginas" / "7_Alerta_de_geada.py"), default_timeout=120).run()
    assert not at.exception
    assert at.warning and "floração" in at.warning[0].value
