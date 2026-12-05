# Estação Meteorológica IoT Própria — VitiField Pro (`esp32_meteo_node`)

Firmware C++/Arduino independente para **ESP32** projetado para operação contínua em vinhedos e pomares de clima temperado (painel solar + bateria 18650), enviando telemetria agrometeorológica diretamente para o motor nativo Rust (`POST /api/v1/iot/readings`) com autenticação por chave `X-API-Key`.

---

## 1. Sensores e Propósito Agronômico

| Sensor | Interface | Variável | Aplicação no VitiField Pro |
| :--- | :--- | :--- | :--- |
| **DS18B20** (sonda à prova d'água) | OneWire (GPIO 4) | `temperature_c` (±0,5 °C, 12-bit) | Acúmulo preciso de Horas de Frio (`<= 7,2 °C`), unidades Utah e alerta imediato de geada radiativa (`<= 2 °C` / `<= 0 °C`) |
| **BME280** (3,3 V) | I2C (SDA=21, SCL=22) | `relative_humidity_pct`, pressão (hPa) e temperatura de backup | Cálculo de risco de míldio, sarna, ET₀ e diagnóstico microclimático |
| **Sensor Capacitivo de Solo v2.0** | ADC1 (GPIO 34) | `soil_moisture_pct` (0–100%) | Monitoramento de estresse hídrico sem corrosão galvânica (alimentação chaveada) |
| **Sensor de Molhamento Foliar** | ADC1 (GPIO 35) + D0 (GPIO 32) | `leaf_wetness_hours` (acumulado em `RTC_DATA_ATTR`) | Modelos fitossanitários: Regra 3-10 do míldio da videira e Tabela de Mills da sarna da macieira |
| **Pluviômetro Basculante** (reed switch) | Interrupção `IRAM_ATTR` + EXT0 (GPIO 27) | `precipitation_mm` (`0,25 mm/pulso`) | Acumulação precisa de chuva inclusive durante o Deep Sleep |

---

## 2. Lista de Materiais (BOM Estimada)

| Qtd | Componente | Especificação Recomendada | Custo Est. (BRL) |
| :---: | :--- | :--- | ---: |
| 1 | Placa ESP32 DevKitC (WROOM-32) | Wi-Fi 2,4 GHz, 4 MB Flash, regulador LDO baixo consumo | R$ 45,00 |
| 1 | Sonda DS18B20 à prova d'água | Cabo 1 m + resistor pull-up **4,7 kΩ** | R$ 18,00 |
| 1 | Módulo BME280 (3,3 V, I2C) | Chip Bosch BME280 (evitar BMP280, que não mede UR) | R$ 25,00 |
| 1 | Sensor Capacitivo de Umidade do Solo v2.0 | Revestimento anticorrosivo (vedar circuito superior com resina/silicone) | R$ 15,00 |
| 1 | Sensor de Molhamento Foliar (Rain/Leaf Pad) | Placa de detecção com comparador LM393 (montar inclinado a 30°–45°) | R$ 16,00 |
| 1 | Pluviômetro Basculante (Reed Switch) | Resolução 0,25 mm/pulso (ou 0,20 mm ajustando `RAIN_MM_PER_TIP`) | R$ 140,00 |
| 1 | Painel Solar 6 V 5 W + Controlador CN3791/TP4056 | Carregamento MPPT/solar para célula Li-Ion 3,7 V | R$ 75,00 |
| 1 | Bateria 18650 (3000–3500 mAh) + suporte | Célula de boa procedência + proteção BMS | R$ 35,00 |
| 1 | Transistor MOSFET Canal P ou N (ex.: AO3400/2N7000) | Chaveamento da alimentação dos sensores analógicos no GPIO 25 | R$ 5,00 |
| 1 | Caixa hermética IP65 + abrigo meteorológico ventilado | Proteção contra radiação solar direta (evita superestimar temperatura) | R$ 65,00 |
| **Total** | **Estação completa autônoma (solar)** | | **~ R$ 439,00** |

---

## 3. Esquema de Pinos do ESP32

```text
                       +-----------------------+
                       |     ESP32 WROOM-32    |
                       |                       |
   DS18B20 DQ (4.7k↑)--| GPIO 4        GPIO 21 |-- BME280 SDA
                       |               GPIO 22 |-- BME280 SCL
  Chave Sensores PWR --| GPIO 25               |
 Pluviômetro (Reed)  --| GPIO 27 (EXT0)        |
  Molhamento D0 (opt)--| GPIO 32       GPIO 34 |-- Solo Capacitivo (AOUT)
  Divisor Bat. 18650 --| GPIO 33       GPIO 35 |-- Molhamento Foliar (AOUT)
                       |                       |
                 3.3V--| 3V3               GND |-- GND Comum
                       +-----------------------+
```

> **Boas práticas elétricas:**
> - Utilize **sempre canais ADC1** (`GPIO 32–39`) para leituras analógicas no ESP32, pois o **ADC2** fica indisponível quando o rádio Wi-Fi está ativo.
> - Instale um **resistor pull-up de 4,7 kΩ** entre `GPIO 4` (DQ do DS18B20) e `3V3`.
> - Conecte o reed switch do pluviômetro entre `GPIO 27` e `GND`; o firmware habilita `INPUT_PULLUP` interno e wakeup `EXT0` em nível `LOW`.
> - Para medir a bateria 18650 (máx. 4,2 V), use um divisor resistivo `100 kΩ + 100 kΩ` para manter a entrada em `GPIO 33` abaixo de `2,1 V`.

---

## 4. Calibração Antes de Ir a Campo

1. **Solo capacitivo (`SOIL_ADC_DRY` / `SOIL_ADC_WET`):**
   - Com o sensor completamente seco ao ar, anote o valor ADC no Monitor Serial (`115200 bps`) e atualize `SOIL_ADC_DRY` (tipicamente `3000–3300`).
   - Mergulhe a parte sensível até a linha limite em um copo com água e atualize `SOIL_ADC_WET` (tipicamente `1200–1450`).
2. **Molhamento foliar (`LEAF_WET_ADC_THRESHOLD`):**
   - Borrife água sobre a placa do sensor e ajuste o limiar conforme a queda observada no ADC (`raw` exibido no log `[SENSOR]`).
3. **Pluviômetro (`RAIN_MM_PER_TIP`):**
   - Despeje um volume conhecido de água (ex.: 50 mL) na boca de captação de área conhecida e confira quantas básculas ocorreram para ajustar `RAIN_MM_PER_TIP` (padrão `0.25f`).
4. **Credenciais e endpoint:**
   - Edite `WIFI_SSID`, `WIFI_PASSWORD`, `VITIFIELD_ENDPOINT_URL`, `VITIFIELD_API_KEY` (padrão local: `vf_iot_demo_key_2026`) e `VITIFIELD_PARCEL_ID` (`p1`..`p5` ou parcela recém-cadastrada).

---

## 5. Instruções de Gravação

### Opção A — Arduino IDE 2.x

1. Em **Arquivo → Preferências → URLs Adicionais para Gerenciadores de Placas**, adicione:
   ```text
   https://raw.githubusercontent.com/espressif/arduino-esp32/gh-pages/package_esp32_index.json
   ```
2. Em **Ferramentas → Placa → Gerenciador de Placas**, instale **esp32 by Espressif Systems**.
3. Em **Gerenciador de Bibliotecas**, instale:
   - `OneWire` (Paul Stoffregen)
   - `DallasTemperature` (Miles Burton)
   - `Adafruit Unified Sensor`
   - `Adafruit BME280 Library`
4. Selecione a placa **ESP32 Dev Module**, velocidade de upload **921600** (ou **115200**) e porta COM correta.
5. Abra `esp32_meteo_node.ino` e clique em **Carregar (Upload)**.

### Opção B — PlatformIO (`platformio.ini`)

Crie um arquivo `platformio.ini` na pasta do projeto e copie `esp32_meteo_node.ino` para `src/main.cpp`:

```ini
[env:esp32dev]
platform = espressif32
board = esp32dev
framework = arduino
monitor_speed = 115200
lib_deps =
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

## 6. Teste Rápido de Integração com o Backend Rust

Com o `vitifield-rs` em execução, valide o mesmo contrato JSON enviado pelo ESP32:

```bash
curl -X POST "http://127.0.0.1:8080/api/v1/iot/readings" \
  -H "Content-Type: application/json" \
  -H "X-API-Key: vf_iot_demo_key_2026" \
  -d '{
    "parcel_id": "p1",
    "temperature_c": 1.4,
    "relative_humidity_pct": 94.0,
    "soil_moisture_pct": 63.5,
    "leaf_wetness_hours": 11.5,
    "precipitation_mm": 3.25,
    "source": "esp32_meteo_node_vf01"
  }'
```

Se a temperatura for `<= 2,0 °C` ou o molhamento foliar atingir limiares críticos, o motor Rust dispara automaticamente alertas consultáveis em `GET /api/v1/alerts` e visíveis na Central de Alertas do WebGIS.
