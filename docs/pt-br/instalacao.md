---
title: Instalação
parent: Português
nav_order: 1
---

> English version: [Installation](../en/installation.md)

# Instalação

Escolha um dos caminhos abaixo. Em todos eles o resultado é o mesmo: o servidor em `http://127.0.0.1:8080`, com o mapa (WebGIS) na raiz, a API em `/api/v1`, a documentação interativa em `/docs` e o servidor MCP em `/mcp`.

## Pré-requisitos

- **Rust estável** (instale com `rustup`). No Windows, as ferramentas de compilação do Visual Studio (C++). No Mac, `xcode-select --install`.
- Cerca de 3 GB livres para a compilação.
- Opcional: **Ollama** para o Copiloto escrever respostas com modelo de linguagem local; **Python 3.10+** para scripts de benchmark, ponte MQTT e treino do modelo de visão; **Docker** para implantação em contêiner.

## 1. Compilar e rodar (Windows, Linux ou Mac)

```bash
git clone https://github.com/tassid/vitifield.git
cd vitifield
cargo test            # opcional: roda os 108 testes
cargo build --release
./target/release/vitifield-rs          # Windows: .\target\release\vitifield-rs.exe
```

Abra `http://127.0.0.1:8080`. Na primeira execução o banco `data/vitifield_rs.db` é criado com dados de exemplo (parcelas, safras e observações) para que tudo funcione de imediato.

{: .warning }
Rodando o binário direto, o servidor escuta em `0.0.0.0` (todas as interfaces de rede). Para aceitar só conexões da própria máquina, defina `VITIFIELD_HOST=127.0.0.1`. Veja [Configuração](configuracao.md).

### Contas de demonstração

| Perfil | E-mail | Senha |
|---|---|---|
| Administrador | `admin@vitifield.local` | `vitifield2026` |
| Agrônomo | `agronomo@vitifield.local` | `campo2026` |

Chave de sensor de demonstração: `vf_iot_demo_key_2026`. Troque segredos e senhas antes de expor o servidor (ver [Segurança](seguranca.md)).

### Visão computacional neural (opcional)

```bash
cargo build --release --features onnx          # ONNX Runtime (Windows/Linux)
cargo build --release --features onnx-coreml   # Mac: GPU e Neural Engine via CoreML
```

O modelo `models/vitifield_wgisd.onnx` não vem no repositório; gere com `ml_training/train_wgisd_yolov8_onnx.py` (GPU gratuita no Kaggle ou Colab, ver `ml_training/README.md`). Sem o arquivo, a visão usa um motor de reserva em Rust e o diagnóstico indica o passo pendente.

## 2. Mac com Apple Silicon (M1 a M4)

```bash
git clone https://github.com/tassid/vitifield.git ~/vitifield && cd ~/vitifield
scripts/setup_mac_ollama_ai.sh     # instala/inicia o Ollama e baixa o modelo de linguagem
./start_mac.sh                     # compila se preciso, sobe o servidor e abre o navegador
```

O `setup_mac_ollama_ai.sh` é idempotente (pode rodar de novo). Ele confere o chip e a memória unificada, instala o Ollama pelo Homebrew (pede confirmação; `--yes` pula a pergunta), inicia o serviço e baixa o modelo conforme a memória:

| Memória unificada | Modelo escolhido | Tamanho aproximado |
|---|---|---|
| 8 GB | `llama3.2:3b` | 2 GB |
| 16 GB | `qwen2.5:7b` | 4,7 GB |
| 32 GB ou mais | `qwen2.5:14b` | 9 GB |

Para outro modelo: `scripts/setup_mac_ollama_ai.sh --model nome:tag` e exporte `OLLAMA_MODEL` com o mesmo nome. A opção `--onnx` prepara o ONNX Runtime pelo Homebrew.

O `start_mac.sh` aceita `--coreml` (compila com `onnx-coreml`), `--port 9090` e `--mcp-stdio` (modo para o Claude Desktop, com logs fora da saída padrão). Ele usa `127.0.0.1` como endereço padrão e mostra a nota de prontidão da IA ao subir.

Guia detalhado: [GUIA_APPLE_SILICON_IA_LOCAL.md](../GUIA_APPLE_SILICON_IA_LOCAL.md).

## 3. Docker (servidor + PostGIS + HTTPS)

```bash
cd infra
docker compose up -d
```

O `infra/docker-compose.yml` sobe três serviços: `vitifield-rs`, `db` (PostgreSQL 16 + PostGIS 3.4) e `caddy` (HTTPS automático e proxy para SSE). Defina os segredos por variáveis de ambiente ou arquivo `infra/.env` (fora do Git). Detalhes e implantação na Oracle Cloud em [Operação e implantação](operacao.md).

## 4. Edge na fazenda (opcional)

Para receber sensores LoRaWAN ou MQTT mesmo sem internet na sede, use `tools/docker-compose.edge.yml` (Mosquitto + ponte MQTT com fila offline). Veja [Sensores IoT e edge](iot-e-edge.md).

## Conferir se está tudo certo

```bash
curl http://127.0.0.1:8080/api/v1/health
curl "http://127.0.0.1:8080/api/v1/ai/status?probe=false"
```

O segundo comando devolve a nota de prontidão da IA (0 a 100) e o que falta configurar.
