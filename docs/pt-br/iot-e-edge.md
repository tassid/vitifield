---
title: Sensores IoT e edge
parent: Português
nav_order: 8
---

> English version: [IoT sensors and edge](../en/iot-and-edge.md)

# Sensores IoT e edge

O VitiField Pro recebe dados de estações de campo próprias por três caminhos: HTTP direto (Wi-Fi), LoRaWAN pelo servidor de rede (TTN ou ChirpStack) e uma ponte MQTT local com fila offline.

## Estações (firmware)

### `firmware/esp32_meteo_node` — Wi-Fi

ESP32 que envia leituras por HTTPS para `POST /api/v1/iot/readings` com o cabeçalho `X-API-Key`. Sensores: DS18B20 (temperatura), BME280 (umidade relativa e pressão), sensor capacitivo de umidade do solo, sensor de molhamento foliar e pluviômetro basculante (0,25 mm por pulso, contado inclusive em sono profundo). Alimentação por painel solar 6 V e bateria 18650. Custo estimado de cerca de R$ 439 (lista de materiais no README do firmware).

### `firmware/esp32_lorawan_node` — LoRaWAN 915 MHz

ESP32 com rádio SX1276/RFM95W no plano **AU915, sub-banda 2** (916,8 a 918,2 MHz), para talhões sem Wi-Fi ou 4G (alcance típico de 4 a 10 km com antena de 5 dBi). Envia um pacote compacto de 10 bytes. Recomendado SF9 com ADR. Custo estimado de cerca de R$ 589.

## Formato do pacote de 10 bytes

Todos os campos em big-endian:

| Bytes | Tipo | Escala | Campo |
|---|---|---|---|
| 0–1 | `int16` | valor × 100 | `temperature_c` (°C) |
| 2–3 | `uint16` | valor × 100 | `relative_humidity_pct` (%) |
| 4–5 | `uint16` | valor × 100 | `soil_moisture_pct` (%) |
| 6–7 | `uint16` | horas × 60 | `leaf_wetness_hours` (enviado em minutos) |
| 8–9 | `uint16` | valor × 100 | `precipitation_mm` (mm) |
| 10–11 (opcional) | `uint16` | volts × 1000 | tensão da bateria |

Vetor de verificação: T = −0,65 °C, UR = 95,5%, solo = 20,5%, molhamento = 8,5 h, chuva = 11,25 mm → hex `FFBF254E080201FE0465`, Base64 `/78lTggCAf4EZQ==`. Confira com `POST /api/v1/iot/edge/codec` ou na aba **Hardware Edge**.

## Rotas de ingestão

| Rota | Uso | Acesso |
|---|---|---|
| `POST /api/v1/iot/readings` | Leitura JSON de uma estação | `X-API-Key` ou JWT |
| `POST /api/v1/iot/lorawan` | Webhook do TTN v3 ou ChirpStack v4, ou payload binário em Base64/hex | `X-API-Key` ou JWT |
| `POST /api/v1/iot/edge/batch` | Lote de 1 a 200 leituras vindo da ponte MQTT | `X-API-Key` ou JWT |
| `POST /api/v1/iot/edge/codec` | Codifica e decodifica o pacote de 10 bytes, com tempo no ar (SF7 a SF12) e autonomia de bateria | Pública |
| `GET /api/v1/iot/edge/nodes` | Nós e gateways com RSSI/SNR, bateria, pacotes e reenvios offline | Pública |
| `GET /api/v1/iot/edge/provision` | Kit de provisionamento: defines do firmware, `.env` da ponte, codec JS do ChirpStack, comando do Mosquitto | Pública |
| `GET /api/v1/iot/readings` / `export.csv` | Histórico e exportação CSV | Pública |

Exemplo de leitura:

```bash
curl -X POST http://127.0.0.1:8080/api/v1/iot/readings \
  -H 'X-API-Key: vf_iot_demo_key_2026' -H 'Content-Type: application/json' -d '{
  "parcel_id": "p1", "temperature_c": 1.5, "relative_humidity_pct": 92,
  "soil_moisture_pct": 30, "leaf_wetness_hours": 4, "precipitation_mm": 0
}'
```

O limite é de 180 leituras por minuto por IP (acima disso, `429`).

## Alertas automáticos

Cada leitura passa pelas regras abaixo; o alerta é gravado, enviado aos navegadores por SSE e, se configurado, ao webhook (`VITIFIELD_ALERT_WEBHOOK_URL`).

| Alerta | Regra |
|---|---|
| Geada | Crítico com temperatura ≤ 0 °C; alto com ≤ 2 °C |
| Míldio (uva, regra 3-10) | Temperatura ≥ 10 °C e (chuva ≥ 10 mm, ou molhamento ≥ 6 h com UR ≥ 85%) |
| Sarna (maçã, tabela de Mills) | Temperatura ≥ 10 °C e molhamento ≥ 9 h |
| Déficit hídrico | Umidade do solo ≤ 22% |

Além disso, a [detecção de anomalias](inteligencia-artificial.md#anomalias-de-sensores) avalia a confiabilidade de cada estação e gera alerta para sensores suspeitos.

## Ponte MQTT e edge na fazenda (`tools/`)

- `tools/mqtt_bridge.py`: daemon Python 3.10+ sem dependências obrigatórias (usa `paho-mqtt` se estiver instalado). Guarda tudo numa fila SQLite WAL (`bridge_spool.db`), evita duplicados por `event_id`, tenta de novo com espera crescente e envia em lote para `/api/v1/iot/edge/batch`. Monitoramento em `:8091/health` e `:8091/metrics`.
- `tools/docker-compose.edge.yml`: Mosquitto 2.0 + ponte em menos de 160 MB de RAM (cabe num Raspberry Pi 4), com perfil opcional `local-server` para um servidor espelho sem internet.
- `tools/mosquitto.conf`: broker local nas portas 1883 e 9001 (WebSocket).

```bash
python3 tools/mqtt_bridge.py --self-test
python3 tools/mqtt_bridge.py --simulate-burst 3 --base-url http://127.0.0.1:8080 --api-key vf_iot_demo_key_2026
cd tools && VITIFIELD_BASE_URL=https://seu-servidor VITIFIELD_API_KEY=sua_chave docker compose -f docker-compose.edge.yml up -d
```

## Chaves por estação

Em produção, crie uma chave para cada estação (`POST /api/v1/admin/api-keys`, admin), opcionalmente restrita a um talhão e com validade. O servidor guarda apenas o hash SHA-256 e mostra a chave uma única vez; a revogação é imediata. Ver [Segurança](seguranca.md).
