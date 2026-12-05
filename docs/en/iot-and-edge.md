---
title: IoT sensors and edge
parent: English
nav_order: 8
---

> Versão em português: [Sensores IoT e edge](../pt-br/iot-e-edge.md)

# IoT sensors and edge

VitiField Pro receives data from your own field stations in three ways: direct HTTP (Wi-Fi), LoRaWAN through the network server (TTN or ChirpStack) and a local MQTT bridge with an offline queue.

## Stations (firmware)

### `firmware/esp32_meteo_node` — Wi-Fi

ESP32 that sends readings over HTTPS to `POST /api/v1/iot/readings` with the `X-API-Key` header. Sensors: DS18B20 (temperature), BME280 (relative humidity and pressure), capacitive soil-moisture sensor, leaf-wetness sensor and tipping-bucket rain gauge (0.25 mm per tip, counted even during deep sleep). Powered by a 6 V solar panel and an 18650 battery. Estimated cost about R$ 439 (bill of materials in the firmware README, in Portuguese).

### `firmware/esp32_lorawan_node` — LoRaWAN 915 MHz

ESP32 with an SX1276/RFM95W radio on the **AU915 plan, sub-band 2** (916.8 to 918.2 MHz), for parcels without Wi-Fi or 4G (typical range 4 to 10 km with a 5 dBi antenna). Sends a compact 10-byte packet. SF9 with ADR recommended. Estimated cost about R$ 589.

## 10-byte packet format

All fields big-endian:

| Bytes | Type | Scale | Field |
|---|---|---|---|
| 0–1 | `int16` | value × 100 | `temperature_c` (°C) |
| 2–3 | `uint16` | value × 100 | `relative_humidity_pct` (%) |
| 4–5 | `uint16` | value × 100 | `soil_moisture_pct` (%) |
| 6–7 | `uint16` | hours × 60 | `leaf_wetness_hours` (sent in minutes) |
| 8–9 | `uint16` | value × 100 | `precipitation_mm` (mm) |
| 10–11 (optional) | `uint16` | volts × 1000 | battery voltage |

Test vector: T = −0.65 °C, RH = 95.5%, soil = 20.5%, wetness = 8.5 h, rain = 11.25 mm → hex `FFBF254E080201FE0465`, Base64 `/78lTggCAf4EZQ==`. Check it with `POST /api/v1/iot/edge/codec` or in the **Hardware Edge** tab.

## Ingestion routes

| Route | Use | Access |
|---|---|---|
| `POST /api/v1/iot/readings` | JSON reading from one station | `X-API-Key` or JWT |
| `POST /api/v1/iot/lorawan` | TTN v3 or ChirpStack v4 webhook, or Base64/hex binary payload | `X-API-Key` or JWT |
| `POST /api/v1/iot/edge/batch` | Batch of 1 to 200 readings from the MQTT bridge | `X-API-Key` or JWT |
| `POST /api/v1/iot/edge/codec` | Encodes and decodes the 10-byte packet, with time on air (SF7 to SF12) and battery life | Public |
| `GET /api/v1/iot/edge/nodes` | Nodes and gateways with RSSI/SNR, battery, packets and offline replays | Public |
| `GET /api/v1/iot/edge/provision` | Provisioning kit: firmware defines, bridge `.env`, ChirpStack JS codec, Mosquitto command | Public |
| `GET /api/v1/iot/readings` / `export.csv` | History and CSV export | Public |

Reading example:

```bash
curl -X POST http://127.0.0.1:8080/api/v1/iot/readings \
  -H 'X-API-Key: vf_iot_demo_key_2026' -H 'Content-Type: application/json' -d '{
  "parcel_id": "p1", "temperature_c": 1.5, "relative_humidity_pct": 92,
  "soil_moisture_pct": 30, "leaf_wetness_hours": 4, "precipitation_mm": 0
}'
```

The limit is 180 readings per minute per IP (beyond that, `429`).

## Automatic alerts

Every reading goes through the rules below; the alert is stored, pushed to browsers over SSE and, if configured, sent to the webhook (`VITIFIELD_ALERT_WEBHOOK_URL`).

| Alert | Rule |
|---|---|
| Frost | Critical at temperature ≤ 0 °C; high at ≤ 2 °C |
| Downy mildew (grape, 3-10 rule) | Temperature ≥ 10 °C and (rain ≥ 10 mm, or wetness ≥ 6 h with RH ≥ 85%) |
| Apple scab (apple, Mills table) | Temperature ≥ 10 °C and wetness ≥ 9 h |
| Water deficit | Soil moisture ≤ 22% |

In addition, [anomaly detection](artificial-intelligence.md#sensor-anomalies) rates each station's reliability and raises an alert for suspicious sensors.

## MQTT bridge and farm edge (`tools/`)

- `tools/mqtt_bridge.py`: Python 3.10+ daemon with no mandatory dependencies (uses `paho-mqtt` if installed). Stores everything in a SQLite WAL queue (`bridge_spool.db`), deduplicates by `event_id`, retries with increasing back-off and sends batches to `/api/v1/iot/edge/batch`. Monitoring at `:8091/health` and `:8091/metrics`.
- `tools/docker-compose.edge.yml`: Mosquitto 2.0 + bridge in under 160 MB of RAM (fits a Raspberry Pi 4), with an optional `local-server` profile for an offline mirror server.
- `tools/mosquitto.conf`: local broker on ports 1883 and 9001 (WebSocket).

```bash
python3 tools/mqtt_bridge.py --self-test
python3 tools/mqtt_bridge.py --simulate-burst 3 --base-url http://127.0.0.1:8080 --api-key vf_iot_demo_key_2026
cd tools && VITIFIELD_BASE_URL=https://your-server VITIFIELD_API_KEY=your_key docker compose -f docker-compose.edge.yml up -d
```

## Per-station keys

In production, create one key per station (`POST /api/v1/admin/api-keys`, admin), optionally restricted to one parcel and with an expiry date. The server stores only the SHA-256 hash and shows the key once; revocation is immediate. See [Security](security.md).
