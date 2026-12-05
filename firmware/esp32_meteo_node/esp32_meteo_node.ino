/*
 * ============================================================================
 * VitiField Pro — Estação Meteorológica IoT Própria (ESP32 Firmware v2.0)
 * Plataforma independente para viticultura e fruticultura de clima temperado
 * ============================================================================
 *
 * Sensores integrados:
 *   1. DS18B20 (OneWire, GPIO 4)
 *      -> Temperatura precisa do ar (12-bit, ±0,5 °C) para Horas de Frio
 *         (<= 7,2 °C), modelo Utah e alerta de geada radiativa (<= 2 °C / <= 0 °C).
 *   2. BME280 (I2C, SDA=21, SCL=22, 0x76 ou 0x77)
 *      -> Umidade relativa (%), pressão atmosférica (hPa) e temperatura reserva.
 *   3. Sensor capacitivo de umidade do solo v1.2/v2.0 (ADC1, GPIO 34)
 *      -> Leitura analógica calibrável (SOIL_ADC_DRY .. SOIL_ADC_WET -> 0..100%).
 *   4. Sensor de molhamento foliar (ADC1 GPIO 35 + saída digital opcional GPIO 32)
 *      -> Acumula horas contínuas de molhamento em memória RTC (RTC_DATA_ATTR)
 *         entre ciclos de Deep Sleep para modelos de míldio (Regra 3-10) e
 *         sarna da macieira (Tabela de Mills).
 *   5. Pluviômetro basculante com reed switch (GPIO 27, interrupção IRAM_ATTR)
 *      -> 0,25 mm por báscula (configurável). Usa wakeup EXT0 durante o Deep Sleep
 *         para nunca perder pulsos de chuva enquanto economiza bateria 18650/solar.
 *
 * Envio HTTP(S) compatível com vitifield-rs:
 *   POST /api/v1/iot/readings
 *   Header: X-API-Key: <VITIFIELD_API_KEY>
 *   Body JSON:
 *     {
 *       "parcel_id": "p1",
 *       "temperature_c": 4.2,
 *       "relative_humidity_pct": 91.5,
 *       "soil_moisture_pct": 62.4,
 *       "leaf_wetness_hours": 5.25,
 *       "precipitation_mm": 0.75,
 *       "source": "esp32_meteo_node_vf01"
 *     }
 *
 * Licenciamento: Projeto independente VitiField Pro (MIT).
 * ============================================================================
 */

#include <Arduino.h>
#include <WiFi.h>
#include <WiFiClient.h>
#include <WiFiClientSecure.h>
#include <HTTPClient.h>
#include <Wire.h>
#include <OneWire.h>
#include <DallasTemperature.h>
#include <Adafruit_Sensor.h>
#include <Adafruit_BME280.h>
#include <esp_sleep.h>
#include <esp_wifi.h>

// ============================================================================
// 1. CONFIGURAÇÕES DE REDE, SERVIDOR E IDENTIDADE DA PARCELA
// ============================================================================
#define WIFI_SSID               "SEU_WIFI_PARREIRAL"
#define WIFI_PASSWORD           "SUA_SENHA_WIFI"
#define WIFI_CONNECT_TIMEOUT_MS 15000

// Ex.: "https://vitifield.seudominio.com.br/api/v1/iot/readings"
// Ou LAN local: "http://192.168.1.50:8080/api/v1/iot/readings"
#define VITIFIELD_ENDPOINT_URL  "http://192.168.1.50:8080/api/v1/iot/readings"
#define VITIFIELD_API_KEY       "vf_iot_demo_key_2026"
#define VITIFIELD_PARCEL_ID     "p1"
#define VITIFIELD_NODE_SOURCE   "esp32_meteo_node_vf01"

// Em produção com HTTPS, cole o certificado Root CA (ex.: ISRG Root X1 / Let's Encrypt)
// e defina USE_TLS_INSECURE = 0.
#define USE_TLS_INSECURE        1

// ============================================================================
// 2. MAPEAMENTO DE PINOS (ESP32 DevKitC / WROOM-32)
// ============================================================================
#define PIN_DS18B20             4   // OneWire (requer resistor pull-up 4,7 kOhm para 3.3V)
#define PIN_I2C_SDA             21  // BME280 SDA
#define PIN_I2C_SCL             22  // BME280 SCL
#define PIN_SOIL_ADC            34  // ADC1_CH6 (input-only, seguro com Wi-Fi ativo)
#define PIN_LEAF_WET_ADC        35  // ADC1_CH7 (input-only, tensão cai quando molhado)
#define PIN_LEAF_WET_DIG        32  // Opcional: saída digital D0 do módulo de folha (LOW = molhado)
#define PIN_RAIN_REED           27  // Pluviômetro basculante (RTC GPIO para EXT0 wakeup)
#define PIN_BATTERY_ADC         33  // Opcional: divisor resistivo 100k/100k da célula 18650
#define PIN_SENSOR_PWR_EN       25  // MOSFET/pino p/ alimentar sensores analógicos só na leitura

// ============================================================================
// 3. CONSTANTES AGRONÔMICAS E CALIBRAÇÃO DE SENSORES
// ============================================================================
// Ciclo de transmissão em Deep Sleep (15 min = 900 s — ideal para painel solar 5W + 18650)
static constexpr uint32_t TELEMETRY_INTERVAL_SEC = 15 * 60;
static constexpr uint64_t US_PER_SEC             = 1000000ULL;

// Pluviômetro basculante (padrão comercial 0,25 mm por pulso do reed switch)
static constexpr float    RAIN_MM_PER_TIP        = 0.25f;
static constexpr uint32_t RAIN_DEBOUNCE_MS       = 80;

// Calibração do sensor capacitivo de umidade do solo (ADC 12 bits: 0..4095)
// Meça o sensor seco ao ar livre (SOIL_ADC_DRY) e submerso em água até a marca (SOIL_ADC_WET).
static constexpr int      SOIL_ADC_DRY           = 3150;
static constexpr int      SOIL_ADC_WET           = 1320;

// Calibração do sensor de molhamento foliar (ADC 12 bits)
// Módulos resistivos/capacitivos comuns reduzem a leitura ADC quando há lâmina de água/orvalho.
static constexpr int      LEAF_WET_ADC_THRESHOLD = 2400; // <= 2400 indica superfície foliar molhada
static constexpr bool     USE_LEAF_DIGITAL_PIN   = false;

// Limiar de envio emergencial imediato se detectar risco iminente de geada
static constexpr float    FROST_ALERT_TEMP_C     = 2.0f;

// ============================================================================
// 4. MEMÓRIA RTC PERSISTENTE ENTRE CICLOS DE DEEP SLEEP
// ============================================================================
RTC_DATA_ATTR uint32_t rtc_boot_count            = 0;
RTC_DATA_ATTR uint32_t rtc_rain_tips_pending     = 0;   // Pulsos acumulados aguardando envio
RTC_DATA_ATTR float    rtc_leaf_wetness_hours    = 0.0f;// Horas contínuas de folha molhada
RTC_DATA_ATTR uint32_t rtc_elapsed_sleep_sec     = 0;   // Tempo decorrido desde último POST
RTC_DATA_ATTR uint32_t rtc_failed_posts          = 0;

// Contadores voláteis usados pela ISR durante janela ativa
volatile uint32_t g_isr_rain_tips                = 0;
volatile uint32_t g_isr_last_tip_ms              = 0;

// Objetos dos barramentos de sensores
OneWire oneWire(PIN_DS18B20);
DallasTemperature ds18b20(&oneWire);
Adafruit_BME280 bme280;

// ============================================================================
// 5. INTERRUPÇÃO DO PLUVIÔMETRO BASCULANTE (IRAM_ATTR)
// ============================================================================
void IRAM_ATTR onRainBucketTip() {
  const uint32_t now_ms = millis();
  if ((uint32_t)(now_ms - g_isr_last_tip_ms) >= RAIN_DEBOUNCE_MS) {
    g_isr_rain_tips++;
    g_isr_last_tip_ms = now_ms;
  }
}

// ============================================================================
// 6. UTILITÁRIOS DE LEITURA ANALÓGICA COM FILTRO (MÉDIA APARADA)
// ============================================================================
int readAdcTrimmedMean(uint8_t pin, uint8_t samples = 12) {
  int values[16];
  if (samples > 16) samples = 16;
  if (samples < 4) samples = 4;

  for (uint8_t i = 0; i < samples; i++) {
    values[i] = analogRead(pin);
    delay(4);
  }

  // Insertion sort simples para descartar os 2 maiores e 2 menores (ruído/spikes)
  for (uint8_t i = 1; i < samples; i++) {
    int key = values[i];
    int j = i - 1;
    while (j >= 0 && values[j] > key) {
      values[j + 1] = values[j];
      j--;
    }
    values[j + 1] = key;
  }

  long sum = 0;
  for (uint8_t i = 2; i < samples - 2; i++) {
    sum += values[i];
  }
  return (int)(sum / (samples - 4));
}

float readSoilMoisturePct() {
  const int raw = readAdcTrimmedMean(PIN_SOIL_ADC, 12);
  const float span = (float)(SOIL_ADC_DRY - SOIL_ADC_WET);
  if (span <= 10.0f) return 0.0f;

  float pct = ((float)(SOIL_ADC_DRY - raw) / span) * 100.0f;
  if (pct < 0.0f) pct = 0.0f;
  if (pct > 100.0f) pct = 100.0f;
  return pct;
}

bool isLeafWetNow(int &rawAdcOut) {
  rawAdcOut = readAdcTrimmedMean(PIN_LEAF_WET_ADC, 12);
  if (USE_LEAF_DIGITAL_PIN) {
    return digitalRead(PIN_LEAF_WET_DIG) == LOW;
  }
  return rawAdcOut <= LEAF_WET_ADC_THRESHOLD;
}

float readBatteryVolts() {
  // Divisor 100k / 100k -> fator 2.0; tensão referência 3.3V / 4095
  const int raw = readAdcTrimmedMean(PIN_BATTERY_ADC, 8);
  return ((float)raw / 4095.0f) * 3.3f * 2.0f;
}

// ============================================================================
// 7. LEITURA CONSOLIDADA DOS SENSORES
// ============================================================================
struct MeteoSnapshot {
  float temperature_c;
  float relative_humidity_pct;
  float pressure_hpa;
  float soil_moisture_pct;
  float leaf_wetness_hours;
  float precipitation_mm;
  float battery_v;
  bool  ds18b20_ok;
  bool  bme280_ok;
  bool  leaf_is_wet;
};

MeteoSnapshot readAllSensors(uint32_t dt_seconds) {
  MeteoSnapshot snap{};

  // Liga alimentação chaveada dos sensores analógicos (reduz corrosão e consumo)
  pinMode(PIN_SENSOR_PWR_EN, OUTPUT);
  digitalWrite(PIN_SENSOR_PWR_EN, HIGH);
  delay(120); // Tempo de estabilização dos sensores capacitivos e BME280

  // --- A) DS18B20 (Temperatura primária para Horas de Frio / Geada) ---
  ds18b20.begin();
  ds18b20.setResolution(12);
  ds18b20.requestTemperatures();
  const float t_ds = ds18b20.getTempCByIndex(0);
  if (t_ds != DEVICE_DISCONNECTED_C && t_ds > -40.0f && t_ds < 80.0f) {
    snap.ds18b20_ok = true;
    snap.temperature_c = t_ds;
  } else {
    snap.ds18b20_ok = false;
  }

  // --- B) BME280 (Umidade Relativa, Pressão e Temperatura de fallback) ---
  Wire.begin(PIN_I2C_SDA, PIN_I2C_SCL);
  snap.bme280_ok = bme280.begin(0x76) || bme280.begin(0x77);
  if (snap.bme280_ok) {
    // Modo FORCED recomendado pela Bosch para estações em Deep Sleep (menor autoaquecimento)
    bme280.setSampling(
      Adafruit_BME280::MODE_FORCED,
      Adafruit_BME280::SAMPLING_X2,   // temperatura
      Adafruit_BME280::SAMPLING_X2,   // pressão
      Adafruit_BME280::SAMPLING_X2,   // umidade
      Adafruit_BME280::FILTER_OFF
    );
    bme280.takeForcedMeasurement();

    const float rh = bme280.readHumidity();
    snap.relative_humidity_pct = isnan(rh) ? 75.0f : constrain(rh, 0.0f, 100.0f);
    snap.pressure_hpa = bme280.readPressure() / 100.0f;

    if (!snap.ds18b20_ok) {
      const float t_bme = bme280.readTemperature();
      snap.temperature_c = isnan(t_bme) ? 15.0f : t_bme;
    }
  } else {
    snap.relative_humidity_pct = 75.0f;
    snap.pressure_hpa = 1013.25f;
    if (!snap.ds18b20_ok) {
      snap.temperature_c = 15.0f;
    }
  }

  // --- C) Sensor capacitivo de umidade do solo ---
  snap.soil_moisture_pct = readSoilMoisturePct();

  // --- D) Sensor de molhamento foliar + acumulação contínua em RTC ---
  int leafRaw = 4095;
  snap.leaf_is_wet = isLeafWetNow(leafRaw);
  // Estima molhamento também quando UR >= 92% e orvalho é provável
  if (snap.leaf_is_wet || snap.relative_humidity_pct >= 93.0f) {
    const float dt_hours = (float)dt_seconds / 3600.0f;
    rtc_leaf_wetness_hours += (dt_hours > 0.0f ? dt_hours : 0.25f);
    if (rtc_leaf_wetness_hours > 72.0f) rtc_leaf_wetness_hours = 72.0f;
  } else {
    // Folha secou: reinicia contador de duração contínua de molhamento
    rtc_leaf_wetness_hours = 0.0f;
  }
  snap.leaf_wetness_hours = rtc_leaf_wetness_hours;

  // --- E) Pluviômetro basculante (consolida pulsos da ISR + RTC) ---
  noInterrupts();
  const uint32_t active_tips = g_isr_rain_tips;
  g_isr_rain_tips = 0;
  interrupts();

  rtc_rain_tips_pending += active_tips;
  snap.precipitation_mm = (float)rtc_rain_tips_pending * RAIN_MM_PER_TIP;

  // --- F) Tensão da bateria 18650 (diagnóstico serial) ---
  snap.battery_v = readBatteryVolts();

  // Desliga alimentação chaveada dos sensores analógicos
  digitalWrite(PIN_SENSOR_PWR_EN, LOW);

  Serial.printf(
    "[SENSOR] T=%.2fC (DS=%d) | UR=%.1f%% | P=%.1fhPa (BME=%d) | Solo=%.1f%% | Folha=%s(raw=%d, %.2fh) | Chuva=%.2fmm (%u pulsos) | Bat=%.2fV\n",
    snap.temperature_c, snap.ds18b20_ok,
    snap.relative_humidity_pct, snap.pressure_hpa, snap.bme280_ok,
    snap.soil_moisture_pct,
    snap.leaf_is_wet ? "MOLHADA" : "SECA", leafRaw, snap.leaf_wetness_hours,
    snap.precipitation_mm, rtc_rain_tips_pending,
    snap.battery_v
  );

  return snap;
}

// ============================================================================
// 8. CONEXÃO WI-FI E ENVIO HTTP(S) PARA VITIFIELD-RS
// ============================================================================
bool connectWiFi() {
  WiFi.mode(WIFI_STA);
  WiFi.setSleep(false);
  WiFi.begin(WIFI_SSID, WIFI_PASSWORD);

  const uint32_t t0 = millis();
  while (WiFi.status() != WL_CONNECTED && (millis() - t0) < WIFI_CONNECT_TIMEOUT_MS) {
    delay(250);
    Serial.print(".");
  }
  Serial.println();

  if (WiFi.status() == WL_CONNECTED) {
    Serial.printf("[WIFI] Conectado: IP=%s | RSSI=%d dBm\n",
                  WiFi.localIP().toString().c_str(), WiFi.RSSI());
    return true;
  }
  Serial.println("[WIFI] Falha/timeout na conexao.");
  return false;
}

bool postReadingToVitiField(const MeteoSnapshot &snap) {
  // Monta payload JSON exato esperado por POST /api/v1/iot/readings (IoTReadingIn)
  char payload[384];
  snprintf(
    payload,
    sizeof(payload),
    "{\"parcel_id\":\"%s\",\"temperature_c\":%.2f,\"relative_humidity_pct\":%.1f,"
    "\"soil_moisture_pct\":%.1f,\"leaf_wetness_hours\":%.2f,\"precipitation_mm\":%.2f,"
    "\"source\":\"%s\"}",
    VITIFIELD_PARCEL_ID,
    snap.temperature_c,
    snap.relative_humidity_pct,
    snap.soil_moisture_pct,
    snap.leaf_wetness_hours,
    snap.precipitation_mm,
    VITIFIELD_NODE_SOURCE
  );

  Serial.printf("[HTTP] POST %s\n[HTTP] Payload: %s\n", VITIFIELD_ENDPOINT_URL, payload);

  const bool isHttps = String(VITIFIELD_ENDPOINT_URL).startsWith("https://");

  for (uint8_t attempt = 1; attempt <= 3; attempt++) {
    HTTPClient http;
    WiFiClient plainClient;
    WiFiClientSecure secureClient;
    bool began = false;

    if (isHttps) {
      if (USE_TLS_INSECURE) {
        secureClient.setInsecure();
      }
      began = http.begin(secureClient, VITIFIELD_ENDPOINT_URL);
    } else {
      began = http.begin(plainClient, VITIFIELD_ENDPOINT_URL);
    }

    if (!began) {
      Serial.printf("[HTTP] Tentativa %u: falha em http.begin()\n", attempt);
      delay(600 * attempt);
      continue;
    }

    http.setConnectTimeout(8000);
    http.setTimeout(10000);
    http.addHeader("Content-Type", "application/json");
    http.addHeader("X-API-Key", VITIFIELD_API_KEY);

    const int statusCode = http.POST((uint8_t *)payload, strlen(payload));
    const String body = http.getString();
    http.end();

    Serial.printf("[HTTP] Tentativa %u -> HTTP %d | Resp: %s\n",
                  attempt, statusCode, body.c_str());

    if (statusCode >= 200 && statusCode < 300) {
      // Sucesso: zera pulsos de chuva já entregues ao servidor
      rtc_rain_tips_pending = 0;
      rtc_failed_posts = 0;
      return true;
    }

    delay(1000 * attempt);
  }

  rtc_failed_posts++;
  return false;
}

// ============================================================================
// 9. ENTRADA EM DEEP SLEEP COM WAKEUP POR TIMER + PLUVIÔMETRO (EXT0)
// ============================================================================
void enterDeepSleep(uint32_t sleepSeconds) {
  if (sleepSeconds < 5) sleepSeconds = 5;

  WiFi.disconnect(true);
  WiFi.mode(WIFI_OFF);
  esp_wifi_stop();

  // Garante pull-up interno no reed switch e acorda se houver báscula (nível LOW)
  pinMode(PIN_RAIN_REED, INPUT_PULLUP);
  esp_sleep_enable_ext0_wakeup((gpio_num_t)PIN_RAIN_REED, 0);
  esp_sleep_enable_timer_wakeup((uint64_t)sleepSeconds * US_PER_SEC);

  Serial.printf("[SLEEP] Entrando em Deep Sleep por %u s (EXT0 chuva ativo no GPIO %d)\n",
                sleepSeconds, PIN_RAIN_REED);
  Serial.flush();
  esp_deep_sleep_start();
}

// ============================================================================
// 10. SETUP (EM DEEP SLEEP, TODO O CICLO RODA NO SETUP)
// ============================================================================
void setup() {
  Serial.begin(115200);
  delay(120);

  rtc_boot_count++;
  analogReadResolution(12);
  analogSetAttenuation(ADC_11db); // Faixa aproximada 0..3.1V no ESP32

  pinMode(PIN_RAIN_REED, INPUT_PULLUP);
  pinMode(PIN_LEAF_WET_DIG, INPUT);
  attachInterrupt(digitalPinToInterrupt(PIN_RAIN_REED), onRainBucketTip, FALLING);

  const esp_sleep_wakeup_cause_t wakeup_reason = esp_sleep_get_wakeup_cause();
  Serial.printf("\n=== VitiField Pro ESP32 Meteo Node | Boot #%u | Wakeup=%d ===\n",
                rtc_boot_count, (int)wakeup_reason);

  // Caso 1: Acordou exclusivamente por báscula do pluviômetro (EXT0) durante o sono.
  // Contabiliza 1 pulso e volta a dormir rapidamente para poupar bateria, a menos que
  // já tenha atingido um limiar de chuva forte (>= 4 pulsos = 1,0 mm) para reporte rápido.
  if (wakeup_reason == ESP_SLEEP_WAKEUP_EXT0) {
    delay(RAIN_DEBOUNCE_MS);
    rtc_rain_tips_pending++;
    Serial.printf("[RAIN-EXT0] Pulso de chuva registrado! Pendentes: %u (%.2f mm)\n",
                  rtc_rain_tips_pending, rtc_rain_tips_pending * RAIN_MM_PER_TIP);

    // Espera o reed switch abrir novamente para evitar loop imediato de EXT0
    uint32_t waitStart = millis();
    while (digitalRead(PIN_RAIN_REED) == LOW && (millis() - waitStart) < 500) {
      delay(10);
    }

    if (rtc_rain_tips_pending < 4) {
      // Dorme pelo tempo restante aproximado (simples: 60s de passo até fechar o intervalo)
      rtc_elapsed_sleep_sec += 60;
      if (rtc_elapsed_sleep_sec < TELEMETRY_INTERVAL_SEC) {
        enterDeepSleep(TELEMETRY_INTERVAL_SEC - rtc_elapsed_sleep_sec);
      }
    }
  }

  // Caso 2: Boot inicial, wakeup por timer (15 min) ou chuva acumulada >= 1,0 mm
  const uint32_t dt_sec = (rtc_boot_count == 1) ? 0 : TELEMETRY_INTERVAL_SEC;
  const MeteoSnapshot snap = readAllSensors(dt_sec);

  if (snap.temperature_c <= FROST_ALERT_TEMP_C) {
    Serial.printf("[ALERTA LOCAL] Temperatura <= %.1f C (%.2f C) — prioridade maxima de envio!\n",
                  FROST_ALERT_TEMP_C, snap.temperature_c);
  }

  if (connectWiFi()) {
    const bool sent = postReadingToVitiField(snap);
    if (sent) {
      rtc_elapsed_sleep_sec = 0;
    } else {
      Serial.println("[HTTP] Falha no envio; chuva pendente preservada em RTC para proximo ciclo.");
    }
  } else {
    Serial.println("[WIFI] Offline; chuva pendente preservada em RTC para proximo ciclo.");
  }

  // Em risco de geada (<= 2 C), reduz intervalo para 5 min para monitoramento intensivo
  const uint32_t next_sleep = (snap.temperature_c <= FROST_ALERT_TEMP_C) ? 300 : TELEMETRY_INTERVAL_SEC;
  enterDeepSleep(next_sleep);
}

void loop() {
  // Não utilizado: toda execução ocorre em setup() seguida de esp_deep_sleep_start().
}
