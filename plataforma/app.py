"""VitiField em Python. Rodar a partir da raiz do repositório:  streamlit run plataforma/app.py"""
from pathlib import Path

import streamlit as st

P = Path(__file__).resolve().parent / "paginas"
paginas = [
    st.Page(P / "0_Inicio.py", title="Início", icon="🍇", default=True),
    st.Page(P / "1_Rendimento_por_municipio.py", title="Rendimento por município", icon="📈", url_path="rendimento"),
    st.Page(P / "2_Simulador_de_safra.py", title="Simulador de safra", icon="🌦️", url_path="simulador"),
    st.Page(P / "5_Proximas_safras.py", title="Próximas safras", icon="🔮", url_path="proximas-safras"),
    st.Page(P / "3_Contagem_de_cachos.py", title="Contagem de cachos", icon="📷", url_path="cachos"),
    st.Page(P / "4_Grupos_e_classes.py", title="Grupos e classes", icon="🧩", url_path="grupos"),
    st.Page(P / "6_Sobre.py", title="Sobre", icon="ℹ️", url_path="sobre"),
]
st.navigation(paginas).run()
