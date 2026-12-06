@echo off
rem Abre a plataforma VitiField. Na primeira vez cria um ambiente Python e instala as dependências (alguns minutos).
cd /d "%~dp0\.."
if not exist ".venv\Scripts\python.exe" (
    echo Criando o ambiente Python em .venv ...
    py -3 -m venv .venv || python -m venv .venv
    ".venv\Scripts\python.exe" -m pip install --upgrade pip
    ".venv\Scripts\python.exe" -m pip install -r requirements.txt -r plataforma\requirements.txt
)
".venv\Scripts\python.exe" -m streamlit run plataforma\app.py
pause
