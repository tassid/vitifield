# Nó Meteorológico LoRaWAN 915 MHz AU915 Brasil — VitiField Pro (`esp32_lorawan_node`)

Firmware C++/Arduino independente para **ESP32 + rádio LoRa SX1276/RFM95W (915 MHz)** configurado para o plano de canais **AU915 Brasil (ANATEL, Sub-Band 2: 916,8 a 918,2 MHz)**, projetado para vinhedos e pomares remotos sem cobertura Wi-Fi ou 4G (alcance típico de 4 a 10 km em campo aberto com antena 5 dBi).

O codificador binário de **10 bytes Big-Endian** é compatível **bit-a-bit** com:
- O backend nativo Rust (`src/services/lorawan.rs` e `POST /api/v1/iot/lorawan`, `POST /api/v1/iot/edge/codec`, `POST /api/v1/iot/edge/batch`);
- A ponte local de fazenda (`tools/mqtt_bridge.py` + `tools/docker-compose.edge.yml`);
- Gateways **ChirpStack v4** (local na sede da fazenda) e **The Things Network (TTN v3)**.

---

## 1. Plano de Frequências AU915 Brasil (Sub-Band 2 · ANATEL)

No Brasil, a regulamentação ANATEL para a faixa ISM 902–928 MHz adota o plano **AU915** com **Sub-Band 2** como padrão de interoperabilidade para ChirpStack e TTN:

- **Canais habilitados (8 canais de 125 kHz):**
  - Canal 8: `916,8 MHz` | Canal 9: `917,0 MHz` | Canal 10: `917,2 MHz` | Canal 11: `917,4 MHz`
  - Canal 12: `917,6 MHz` | Canal 13: `917,8 MHz` | Canal 14: `918,0 MHz` | Canal 15: `918,2 MHz`
  - Canal 65 (uplink 500 kHz): `917,5 MHz`
- **Spreading Factor recomendado:** `SF9` (DR3, ~206 ms Time-on-Air para 10 bytes + 13B MAC) com ADR habilitado e potência TX `+20 dBm` (máximo regulatório EIRP `+30 dBm`).
- **Autonomia estimada (célula Li-Ion 18650 3000 mAh sem solar, envio a cada 15 min em SF9):** > 220 dias teóricos (~150–180 dias reais em inverno serrano) e operação contínua indefinida com painel solar 6 V 5 W.

---

## 2. Especificação Binária de 10 Bytes (Big-Endian)

| Bytes | Tipo | Escala | Variável no VitiField Pro | Faixa Útil |
| :--- | :--- | :--- | :--- | :--- |
| `[0..1]` | `int16_t` BE | `valor × 100` | `temperature_c` (°C) | `-40,00` a `+80,00 °C` |
| `[2..3]` | `uint16_t` BE | `valor × 100` | `relative_humidity_pct` (%) | `0,00` a `100,00 %` |
| `[4..5]` | `uint16_t` BE | `valor × 100` | `soil_moisture_pct` (%) | `0,00` a `100,00 %` |
| `[6..7]` | `uint16_t` BE | `horas × 60` | `leaf_wetness_hours` (em minutos) | `0` a `65.535 min` |
| `[8..9]` | `uint16_t` BE | `valor × 100` | `precipitation_mm` (mm) | `0,00` a `655,35 mm` |
| `[10..11]` *(opcional)* | `uint16_t` BE | `volts × 1000` | `battery_v` (mV, se `INCLUDE_BATTERY_EXT=1`) | `2,50` a `5,50 V` |

### Vetor Canônico de Verificação Bit-a-Bit

Ao ligar, o firmware executa `runCodecSelfTest()` e valida no Monitor Serial (`115200 bps`):
- **Entrada:** `T = -0,65 °C`, `UR = 95,5%`, `Solo = 20,5%`, `Molhamento = 8,5 h`, `Chuva = 11,25 mm`
- **Hex (10 bytes):** `FFBF254E080201FE0465`
- **Base64 (`frm_payload`):** `/78lTggCAf4EZQ==`

Você pode confirmar a mesma conversão na API REST `POST /api/v1/iot/edge/codec` ou na aba **Hardware Edge** do WebGIS.

---

## 3. Lista de Materiais (BOM Estimada — Nó Solar AU915)

| Qtd | Componente | Especificação Recomendada | Custo Est. (BRL) |
| :---: | :--- | :--- | ---: |
| 1 | Placa TTGO LoRa32 V2.1 (915 MHz) ou Heltec LoRa 32 V2 | ESP32 + SX1276 915 MHz + carregador Li-Ion integrado | R$ 135,00 |
| 1 | Antena externa 915 MHz 5 dBi + pigtail IPEX→SMA | Fibra de vidro omnidirecional para longo alcance | R$ 65,00 |
| 1 | Sonda DS18B20 à prova d'água + pull-up 4,7 kΩ | Temperatura do ar 12 bits (Horas de Frio / Geada) | R$ 18,00 |
| 1 | Módulo BME280 (3,3 V, I2C) | Umidade relativa e pressão atmosférica | R$ 25,00 |
| 1 | Sensor Capacitivo de Umidade do Solo v2.0 | ADC1 GPIO 34 com alimentação chaveada | R$ 15,00 |
| 1 | Sensor de Molhamento Foliar | ADC1 GPIO 35 (Míldio 3-10 e Tabela de Mills) | R$ 16,00 |
| 1 | Pluviômetro Basculante (Reed Switch 0,25 mm/pulso) | GPIO 13 com wakeup `EXT0` em Deep Sleep | R$ 140,00 |
| 1 | Painel Solar 6 V 5 W + MPPT CN3791 + Célula 18650 3000 mAh | Autonomia contínua em talhões sem rede elétrica | R$ 110,00 |
| 1 | Caixa hermética IP65 + abrigo meteorológico ventilado | Proteção contra radiação direta e chuva | R$ 65,00 |
| **Total** | **Estação LoRaWAN AU915 autônoma (solar)** | | **~ R$ 589,00** |

---

## 4. Esquema de Pinos (TTGO LoRa32 V2.1 — SX1276)

```text
                       +---------------------------+
                       |   ESP32 + SX1276 (915MHz) |
                       |                           |
   LoRa SPI (interno)--| SCK=5 MISO=19 MOSI=27     |
   LoRa Ctrl(interno)--| CS=18 RST=23 DIO0=26      |
                       | DIO1=33                   |
   DS18B20 DQ (4.7k↑)--| GPIO 4            GPIO 21 |-- BME280 SDA
   Pluviômetro (EXT0)--| GPIO 13           GPIO 22 |-- BME280 SCL
   Chave Sensores PWR--| GPIO 25           GPIO 34 |-- Solo Capacitivo (ADC1)
   Divisor Bat. 18650--| GPIO 36 (VP)      GPIO 35 |-- Molhamento Foliar (ADC1)
                       +---------------------------+
```

> **Nota para Heltec WiFi LoRa 32 V2:** altere `#define PIN_LORA_RST 14` e `#define PIN_LORA_DIO1 35` (movendo o sensor foliar para `GPIO 32` ou `GPIO 39`).

---

## 5. Compilação via PlatformIO (`platformio.ini`)

```ini
[env:ttgo-lora32-v21]
platform = espressif32
board = ttgo-lora32-v21
framework = arduino
monitor_speed = 115200
build_flags =
  -D ARDUINO_LMIC_PROJECT_CONFIG_H_SUPPRESS
  -D CFG_au915=1
  -D CFG_sx1276_radio=1
  -D LMIC_USE_INTERRUPTS=0
lib_deps =
  mcci-catena/MCCI LoRaWAN LMIC library@^4.1.1
  paulstoffregen/OneWire@^2.3.8
  milesburton/DallasTemperature@^3.11.0
  adafruit/Adafruit Unified Sensor@^1.1.14
  adafruit/Adafruit BME280 Library@^2.2.4
```

Compile e grave com:

```bash
pio run -t upload
pio device monitor -b 115200
```

---

## 6. Payload Formatter JS (ChirpStack v4 / TTN v3)

Caso deseje também visualizar os campos decodificados no painel do ChirpStack v4 ou TTN v3 (além da decodificação nativa no `vitifield-rs`):

```javascript
function decodeUplink(input) {
  var b = input.bytes;
  if (!b || b.length < 10) return { errors: ["Esperado payload >= 10 bytes"] };
  var tRaw = (b[0] << 8) | b[1];
  if (tRaw & 0x8000) tRaw -= 0x10000;
  var data = {
    temperature_c: Number((tRaw / 100.0).toFixed(2)),
    relative_humidity_pct: Number((((b[2] << 8) | b[3]) / 100.0).toFixed(2)),
    soil_moisture_pct: Number((((b[4] << 8) | b[5]) / 100.0).toFixed(2)),
    leaf_wetness_hours: Number((((b[6] << 8) | b[7]) / 60.0).toFixed(2)),
    precipitation_mm: Number((((b[8] << 8) | b[9]) / 100.0).toFixed(2))
  };
  if (b.length >= 12) {
    data.battery_v = Number((((b[10] << 8) | b[11]) / 1000.0).toFixed(2));
  }
  return { data: data };
}
```
