"""VitiField em Python. Rodar a partir da raiz do repositório:  streamlit run plataforma/app.py"""
from pathlib import Path

import streamlit as st

P = Path(__file__).resolve().parent / "paginas"
paginas = [
    st.Page(P / "0_Inicio.py", title="Início", icon=":material/home:", default=True),
    st.Page(P / "1_Rendimento_por_municipio.py", title="Rendimento por município", icon=":material/show_chart:", url_path="rendimento"),
    st.Page(P / "2_Simulador_de_safra.py", title="Simulador de safra", icon=":material/tune:", url_path="simulador"),
    st.Page(P / "5_Proximas_safras.py", title="Próximas safras", icon=":material/event_upcoming:", url_path="proximas-safras"),
    st.Page(P / "7_Alerta_de_geada.py", title="Alerta de geada", icon=":material/ac_unit:", url_path="geada"),
    st.Page(P / "3_Contagem_de_cachos.py", title="Contagem de cachos", icon=":material/photo_camera:", url_path="cachos"),
    st.Page(P / "4_Grupos_e_classes.py", title="Grupos e classes", icon=":material/hub:", url_path="grupos"),
    st.Page(P / "6_Sobre.py", title="Sobre", icon=":material/info:", url_path="sobre"),
]
st.navigation(paginas).run()
