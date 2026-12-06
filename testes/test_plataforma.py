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
