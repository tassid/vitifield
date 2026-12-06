#!/usr/bin/env bash
# Abre a plataforma VitiField. Na primeira vez cria um ambiente Python e instala as dependências (alguns minutos).
set -e
cd "$(dirname "$0")/.."
if [ ! -x .venv/bin/python ]; then
  echo "Criando o ambiente Python em .venv ..."
  python3 -m venv .venv
  .venv/bin/python -m pip install --upgrade pip
  .venv/bin/python -m pip install -r requirements.txt -r plataforma/requirements.txt
fi
exec .venv/bin/python -m streamlit run plataforma/app.py
