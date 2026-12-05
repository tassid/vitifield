---
title: Guia Apple Silicon
nav_exclude: true
---

# Guia Apple Silicon: VitiField Pro com IA 100% local

Este guia leva um Mac com chip M1, M2, M3 ou M4 do zero até o VitiField Pro rodando com Copiloto IA em LLM local, visão computacional acelerada e servidor MCP para clientes como o Claude Desktop. Nada sai da máquina: banco SQLite local, modelos de machine learning treinados em Rust no próprio processo, busca RAG em memória e LLM servido pelo Ollama.

## 1. O que roda onde

O servidor `vitifield-rs` é um único binário Rust (cerca de 16 MB) que serve a API REST, o WebGIS, o fluxo SSE e o protocolo MCP. Os modelos de produtividade (Ridge + GBDS) e de doenças (logística L2 + Platt) treinam dentro do servidor em poucos milissegundos. A detecção de anomalias dos sensores e o RAG BM25 também são Rust puro. O Ollama é um processo separado que usa a GPU via Metal; o servidor conversa com ele por HTTP em `127.0.0.1:11434`. A visão YOLOv8 usa ONNX Runtime e, com a feature `onnx-coreml`, delega a inferência ao Neural Engine e à GPU pelo CoreML.

## 2. Pré-requisitos

macOS 13 ou mais recente, ferramentas de linha de comando do Xcode (`xcode-select --install`), Rust estável (`curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`) e, de preferência, Homebrew. Reserve cerca de 3 GB de disco para a compilação e de 2 a 9 GB para o modelo LLM, conforme a escolha abaixo.

## 3. Instalação em três comandos

```bash
git clone https://github.com/tassid/vitifield.git ~/vitifield && cd ~/vitifield
scripts/setup_mac_ollama_ai.sh        # instala/inicia o Ollama e baixa o modelo adequado à memória
./start_mac.sh                        # compila em release, sobe o servidor e abre o WebGIS
```

O `setup_mac_ollama_ai.sh` é idempotente: confere o chip e a memória unificada, instala o Ollama pelo Homebrew (pedindo confirmação, ou sem perguntar com `--yes`), inicia o serviço, baixa o modelo e faz um teste de geração em português medindo o tempo. O `start_mac.sh` recompila apenas quando o código mudou, cria `data/` para o banco, exporta as variáveis de ambiente, verifica se o Ollama responde, sobe o servidor, mostra a pontuação de prontidão da IA e abre o navegador.

## 4. Qual modelo LLM escolher

Com 8 GB de memória unificada use `llama3.2:3b` (cerca de 2 GB), que responde rápido e chama as ferramentas MCP corretamente. Com 16 GB o padrão recomendado é `qwen2.5:7b` (cerca de 4,7 GB), com bom português técnico. Com 32 GB ou mais, `qwen2.5:14b` (cerca de 9 GB) produz sínteses mais longas e cuidadosas. O script escolhe automaticamente pela memória; para forçar outro modelo use `scripts/setup_mac_ollama_ai.sh --model nome:tag` e exporte `OLLAMA_MODEL` com o mesmo nome antes de iniciar. Se o Ollama estiver parado, o Copiloto continua funcionando no modo roteador local fundamentado: executa as ferramentas MCP, cruza os resultados e escreve a resposta com citações RAG, apenas sem a redação livre do LLM.

## 5. Visão computacional no Neural Engine

```bash
scripts/setup_mac_ollama_ai.sh --onnx          # prepara o ONNX Runtime (opcional)
./start_mac.sh --coreml                        # compila com --features onnx-coreml
```

O modelo de visão fica em `models/vitifield_wgisd.onnx` e não é versionado no Git; gere-o com `ml_training/train_wgisd_yolov8_onnx.py`. Sem o arquivo, a rota de visão usa o motor de fallback e o painel de diagnóstico indica o passo pendente.

## 6. Painel de diagnóstico

`GET /api/v1/ai/status` reúne em uma resposta a plataforma (se é Apple Silicon e quantos núcleos), o Ollama (se responde, modelos baixados e se o modelo configurado está entre eles), o ONNX Runtime e o CoreML, a acurácia dos modelos ML (R² validado em 5 dobras, ROC-AUC e notas A a D), o índice RAG (documentos, fragmentos e vocabulário), a última varredura de sensores e o número de ferramentas MCP. Também traz um checklist ponderado com pontuação de 0 a 100 (pronto a partir de 90, parcial a partir de 60) e os próximos passos para cada item pendente. Use `?probe=false` para não sondar o Ollama pela rede. No Copiloto, perguntas como "o Ollama está rodando?" acionam a ferramenta MCP `diagnosticar_ia_local`.

## 7. Claude Desktop e outros clientes MCP

Copie `infra/mcp_configs/macos_claude_desktop_config.json` para `~/Library/Application Support/Claude/claude_desktop_config.json` (ou mescle com o arquivo existente), troque `SEU_USUARIO` pelo seu usuário do macOS e reinicie o Claude Desktop. A entrada `vitifield-pro-mac-local` chama o binário diretamente com `--mcp-stdio`; a entrada `vitifield-pro-mac-script` usa o `start_mac.sh --mcp-stdio`, que compila se necessário e mantém os logs fora da saída padrão, como o protocolo exige. As 44 ferramentas ficam disponíveis, incluindo previsão de produtividade, risco de doenças, simulador what-if, anomalias de sensores, busca na base de conhecimento e diagnóstico da IA local.

## 8. Segurança e dados

Antes de expor o servidor fora do Mac, defina `VITIFIELD_JWT_SECRET` e `VITIFIELD_IOT_API_KEY` próprios; os valores padrão servem apenas para demonstração. O banco fica em `data/vitifield_rs.db` (ignorado pelo Git, assim como modelos `.onnx` e arquivos `.env`). Iniciado pelo `start_mac.sh`, o servidor escuta em `127.0.0.1` (o binário sozinho usa `0.0.0.0`); para acesso na rede local use `VITIFIELD_HOST=0.0.0.0` somente atrás de firewall.

## 9. Problemas comuns

Se aparecer "porta em uso", rode `./start_mac.sh --port 9090`. Se o Ollama não responder, verifique `brew services list` ou abra o aplicativo Ollama. Se o modelo configurado não estiver baixado, rode `ollama pull` com o nome exato mostrado em `/api/v1/ai/status`. Se a compilação com `onnx-coreml` falhar ao baixar o runtime, instale o ONNX Runtime pelo Homebrew e exporte `ORT_DYLIB_PATH` com o caminho que o script de preparação imprime.
