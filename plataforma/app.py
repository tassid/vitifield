"""VitiField em Python. Rodar a partir da raiz do repositório:  streamlit run plataforma/app.py"""
import streamlit as st

paginas = [
    st.Page("pages/0_Inicio.py", title="Início", icon="🍇", default=True),
    st.Page("pages/1_Rendimento_por_municipio.py", title="Rendimento por município", icon="📈"),
    st.Page("pages/2_Simulador_de_safra.py", title="Simulador de safra", icon="🌦️"),
    st.Page("pages/5_Proximas_safras.py", title="Próximas safras", icon="🔮"),
    st.Page("pages/3_Contagem_de_cachos.py", title="Contagem de cachos", icon="📷"),
    st.Page("pages/4_Grupos_e_classes.py", title="Grupos e classes", icon="🧩"),
    st.Page("pages/6_Sobre.py", title="Sobre", icon="ℹ️"),
]
st.navigation(paginas).run()
