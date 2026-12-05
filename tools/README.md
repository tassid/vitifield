# VitiField Pro v6.0 — Ferramentas Edge de Fazenda (`tools/`)

Conjunto operacional para conectar **gateways LoRaWAN 915 MHz AU915** (ChirpStack v4, RAK7268, Milesight UG65 ou TTN v3) e **estações MQTT locais** ao motor nativo Rust (`vitifield-rs`), garantindo **zero perda de dados** mesmo quando a fazenda fica horas ou dias sem internet.

## Componentes

- `mqtt_bridge.py`: Daemon Python 3.10+ (funciona com zero dependências externas via cliente MQTT 3.1.1 nativo em biblioteca padrão, ou usa `paho-mqtt` automaticamente se instalado) com fila **SQLite WAL** (`bridge_spool.db`), idempotência por `event_id`, backoff exponencial com jitter, drenagem em lote para `POST /api/v1/iot/edge/batch` e servidor local de monitoramento em `:8091/health` e `:8091/metrics`.
- `docker-compose.edge.yml`: Sobe **Eclipse Mosquitto 2.0** + **VitiField MQTT Bridge** em menos de 160 MB de RAM (ideal para Raspberry Pi 4 na sede da propriedade), com perfil opcional `--profile local-server` para espelho air-gapped do `vitifield-rs`.
- `mosquitto.conf`: Configuração persistente do broker MQTT local (portas 1883 e 9001 WebSockets).

## Execução Rápida

```bash
# 1. Validação offline (codec 10B bit-a-bit + ChirpStack v4 + SQLite WAL)
python3 tools/mqtt_bridge.py --self-test

# 2. Teste ao vivo de rajada offline (3 pacotes AU915 enviados em lote)
python3 tools/mqtt_bridge.py --simulate-burst 3 --base-url http://127.0.0.1:8080 --api-key vf_iot_demo_key_2026

# 3. Subir gateway local completo em Docker na sede da fazenda
cd tools
VITIFIELD_BASE_URL="https://seu-servidor-vitifield.com.br" \
VITIFIELD_API_KEY="vf_sua_chave_iot_sha256" \
docker compose -f docker-compose.edge.yml up -d
```
