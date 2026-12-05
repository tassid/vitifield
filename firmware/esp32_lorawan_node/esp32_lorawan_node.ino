/*
 * ============================================================================
 * VitiField Pro v6.0 — Nó Meteorológico LoRaWAN 915 MHz AU915 Brasil (ESP32)
 * Plataforma independente para viticultura e fruticultura de clima temperado
 * ============================================================================
 *
 * Hardware alvo:
 *   - ESP32 + Transceptor LoRa SX1276 915 MHz (TTGO LoRa32 V2.1, Heltec WiFi
 *     LoRa 32 V2 ou ESP32 DevKitC + módulo RFM95W 915 MHz + antena 5 dBi).
 *   - Plano de frequências: LoRaWAN AU915 (Brasil / ANATEL) — Sub-Band 2
 *     (canais 8 a 15: 916,8 / 917,0 / 917,2 / 917,4 / 917,6 / 917,8 / 918,0 / 918,2 MHz).
 *   - Biblioteca LoRaWAN: MCCI LoRaWAN LMIC library (definir CFG_au915=1 e CFG_sx1276_radio=1
 *     em project_config/lmic_project_config.h ou via build_flags no PlatformIO).
 *
 * Sensores integrados (mesmo conjunto do esp32_meteo_node Wi-Fi):
 *   1. DS18B20 (OneWire, GPIO 4)           -> temperature_c (±0,5 °C, 12 bits)
 *   2. BME280  (I2C, SDA=21, SCL=22)       -> relative_humidity_pct + backup temp
 *   3. Solo Capacitivo v2.0 (ADC1 GPIO 34) -> soil_moisture_pct (0..100%)
 *   4. Molhamento Foliar    (ADC1 GPIO 35) -> leaf_wetness_hours (acumulado em RTC)
 *   5. Pluviômetro Basculante (GPIO 13)    -> precipitation_mm (0,25 mm/pulso + EXT0)
 *   6. Divisor Bateria 18650 (ADC1 GPIO 33)-> battery_mv (extensão opcional bytes 10..11)
 *
 * Codificador binário compactado de 10 bytes (Big-Endian) compatível BIT-A-BIT
 * com src/services/lorawan.rs (VitiField Pro Rust) e tools/mqtt_bridge.py:
 *   Bytes [0..1] : int16_t  (big-endian) = round(temperature_c * 100)        [-327,68 .. +327,67 °C]
 *   Bytes [2..3] : uint16_t (big-endian) = round(relative_humidity_pct * 100)[0,00 .. 100,00 %]
 *   Bytes [4..5] : uint16_t (big-endian) = round(soil_moisture_pct * 100)    [0,00 .. 100,00 %]
 *   Bytes [6..7] : uint16_t (big-endian) = round(leaf_wetness_hours * 60)    [minutos contínuos]
 *   Bytes [8..9] : uint16_t (big-endian) = round(precipitation_mm * 100)     [0,00 .. 655,35 mm]
 *   Bytes [10..11] (opcional, se INCLUDE_BATTERY_EXT = 1):
 *                  uint16_t (big-endian) = battery_mv (ex.: 3940 = 3,94 V)
 *
 * Vetor canônico de verificação bit-a-bit (impresso no Monitor Serial ao ligar):
 *   Entrada : T = -0,65 °C, UR = 95,5%, Solo = 20,5%, Molhamento = 8,5 h, Chuva = 11,25 mm
 *   10B Hex : FF BF 25 4E 08 02 01 FE 04 65
 *   Base64  : /78lTggCAf4EZQ==
 *
 * Licenciamento: Projeto independente VitiField Pro (MIT).
 * ============================================================================
 */

#include <Arduino.h>
#include <SPI.h>
#include <Wire.h>
#include <OneWire.h>
#include <DallasTemperature.h>
#include <Adafruit_Sensor.h>
#include <Adafruit_BME280.h>
#include <lmic.h>
#include <hal/hal.h>
#include <esp_sleep.h>
#include <math.h>

// ============================================================================
// 1. IDENTIDADE LORAWAN AU915 (OTAA — PADRÃO CHIRPSTACK v4 / TTN v3)
// ============================================================================
// Altere para as credenciais do seu dispositivo no ChirpStack local da fazenda ou TTN v3.
// ATENÇÃO à ordem de bytes exigida pela biblioteca MCCI LMIC:
//   - APPEUI / DEVEUI: LSB first (ordem reversa do hex exibido no console)
//   - APPKEY:          MSB first (ordem direta do hex exibido no console)
#define USE_ABP_FALLBACK          0   // 0 = OTAA (recomendado), 1 = ABP (gateways sem join)
#define LORAWAN_AU915_SUBBAND     2   // Sub-Band 2 Brasil/ANATEL: canais 8..15 (916,8–918,2 MHz)
#define LORAWAN_TX_FPORT          1   // FPort 1 = telemetria agrometeorológica 10B/12B
#define INCLUDE_BATTERY_EXT       1   // 1 = envia 12 bytes (10B padrão + 2B bateria mV)

#define VITIFIELD_PARCEL_ID       "p1"
#define VITIFIELD_DEVICE_ID       "lora-au915-p1-chardonnay"

static const u1_t PROGMEM APPEUI[8] = { 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00 };
static const u1_t PROGMEM DEVEUI[8] = { 0x01, 0x00, 0x06, 0xD0, 0x7E, 0xD5, 0xB3, 0x70 };
static const u1_t PROGMEM APPKEY[16] = {
  0x56, 0x49, 0x54, 0x49, 0x46, 0x49, 0x45, 0x4C,
  0x44, 0x32, 0x30, 0x32, 0x36, 0x41, 0x55, 0x39
};

#if USE_ABP_FALLBACK
static const u4_t DEVADDR = 0x260C1001;
static const u1_t PROGMEM NWKSKEY[16] = {
  0x2B, 0x7E, 0x15, 0x16, 0x28, 0xAE, 0xD2, 0xA6,
  0xAB, 0xF7, 0x15, 0x88, 0x09, 0xCF, 0x4F, 0x3C
};
static const u1_t PROGMEM APPSKEY[16] = {
  0x2B, 0x7E, 0x15, 0x16, 0x28, 0xAE, 0xD2, 0xA6,
  0xAB, 0xF7, 0x15, 0x88, 0x09, 0xCF, 0x4F, 0x3D
};
#endif

void os_getArtEui(u1_t *buf) { memcpy_P(buf, APPEUI, 8); }
void os_getDevEui(u1_t *buf) { memcpy_P(buf, DEVEUI, 8); }
void os_getDevKey(u1_t *buf) { memcpy_P(buf, APPKEY, 16); }

// ============================================================================
// 2. MAPEAMENTO DE PINOS — ESP32 + SX1276 (TTGO LoRa32 V2.1 / RFM95W)
// ============================================================================
// Barramento SPI do rádio LoRa SX1276 915 MHz
#define PIN_LORA_SCK              5
#define PIN_LORA_MISO             19
#define PIN_LORA_MOSI             27
#define PIN_LORA_CS               18
#define PIN_LORA_RST              23   // Use 14 em Heltec WiFi LoRa 32 V2
#define PIN_LORA_DIO0             26
#define PIN_LORA_DIO1             33   // Em RFM95W externo, ligue DIO1 a GPIO 32 ou 33
#define PIN_LORA_DIO2             LMIC_UNUSED_PIN

// Sensores de campo (evitando conflitos com SPI do rádio LoRa)
#define PIN_DS18B20               4    // OneWire (pull-up 4,7 kOhm para 3.3V)
#define PIN_I2C_SDA               21   // BME280 SDA
#define PIN_I2C_SCL               22   // BME280 SCL
#define PIN_SOIL_ADC              34   // ADC1_CH6 (input-only)
#define PIN_LEAF_WET_ADC          35   // ADC1_CH7 (input-only)
#define PIN_BATTERY_ADC           36   // ADC1_CH0 (VP — divisor 100k/100k da célula 18650)
#define PIN_RAIN_REED             13   // RTC GPIO para interrupção e wakeup EXT0 do pluviômetro
#define PIN_SENSOR_PWR_EN         25   // MOSFET para alimentação chaveada dos sensores analógicos

const lmic_pinmap lmic_pins = {
  .nss  = PIN_LORA_CS,
  .rxtx = LMIC_UNUSED_PIN,
  .rst  = PIN_LORA_RST,
  .dio  = { PIN_LORA_DIO0, PIN_LORA_DIO1, PIN_LORA_DIO2 },
};

// ============================================================================
// 3. CONSTANTES AGRONÔMICAS E CALIBRAÇÃO DE SENSORES
// ============================================================================
static constexpr uint32_t TELEMETRY_INTERVAL_SEC  = 15 * 60; // 15 min normal
static constexpr uint32_t FROST_INTERVAL_SEC      = 5 * 60;  // 5 min sob risco de geada (<= 2 C)
static constexpr uint64_t US_PER_SEC              = 1000000ULL;

static constexpr float    RAIN_MM_PER_TIP         = 0.25f;
static constexpr uint32_t RAIN_DEBOUNCE_MS        = 80;
static constexpr int      SOIL_ADC_DRY            = 3150;
static constexpr int      SOIL_ADC_WET            = 1320;
static constexpr int      LEAF_WET_ADC_THRESHOLD  = 2400;
static constexpr float    FROST_ALERT_TEMP_C      = 2.0f;
static constexpr uint32_t TX_COMPLETE_TIMEOUT_MS  = 35000;

// ============================================================================
// 4. ESTADO PERSISTENTE EM RTC (SOBREVIVE AO DEEP SLEEP)
// ============================================================================
RTC_DATA_ATTR uint32_t rtc_boot_count             = 0;
RTC_DATA_ATTR uint32_t rtc_rain_tips_pending      = 0;
RTC_DATA_ATTR float    rtc_leaf_wetness_hours     = 0.0f;
RTC_DATA_ATTR uint32_t rtc_elapsed_sleep_sec      = 0;

// Sessão LoRaWAN salva em RTC para evitar novo OTAA Join a cada ciclo de Deep Sleep
RTC_DATA_ATTR bool     rtc_lmic_joined            = false;
RTC_DATA_ATTR u4_t     rtc_lmic_netid             = 0;
RTC_DATA_ATTR devaddr_t rtc_lmic_devaddr          = 0;
RTC_DATA_ATTR u1_t     rtc_lmic_nwkSKey[16]       = {0};
RTC_DATA_ATTR u1_t     rtc_lmic_artSKey[16]       = {0};
RTC_DATA_ATTR u4_t     rtc_lmic_seqnoUp           = 0;
RTC_DATA_ATTR u4_t     rtc_lmic_seqnoDn           = 0;

volatile uint32_t g_isr_rain_tips                 = 0;
volatile uint32_t g_isr_last_tip_ms               = 0;
volatile bool     g_tx_done                       = false;
volatile bool     g_tx_ok                         = false;

OneWire oneWire(PIN_DS18B20);
DallasTemperature ds18b20(&oneWire);
Adafruit_BME280 bme280;

struct MeteoSnapshot {
  float temperature_c;
  float relative_humidity_pct;
  float soil_moisture_pct;
  float leaf_wetness_hours;
  float precipitation_mm;
  float battery_v;
  bool  ds18b20_ok;
  bool  bme280_ok;
};

// ============================================================================
// 5. CODIFICADOR BINÁRIO COMPACTADO DE 10 BYTES (BIT-EXATO COM RUST / PYTHON)
// ============================================================================
static inline int16_t clampInt16(long v) {
  if (v < -32768L) return -32768;
  if (v >  32767L) return  32767;
  return (int16_t)v;
}

static inline uint16_t clampUint16(long v) {
  if (v < 0L)     return 0;
  if (v > 65535L) return 65535;
  return (uint16_t)v;
}

/**
 * Codifica 5 variáveis agrometeorológicas em exatamente 10 bytes Big-Endian.
 * Compatível bit-a-bit com `encode_compact_10b_bytes` / `decode_compact_10b_bytes`
 * em `src/services/lorawan.rs` e `tools/mqtt_bridge.py`.
 */
size_t encodeCompact10B(
  uint8_t *out,
  float temp_c,
  float rh_pct,
  float soil_pct,
  float leaf_wet_hours,
  float rain_mm,
  float battery_v,
  bool include_battery_ext
) {
  const int16_t  t_raw    = clampInt16(lroundf(temp_c * 100.0f));
  const uint16_t rh_raw   = clampUint16(lroundf(rh_pct * 100.0f));
  const uint16_t soil_raw = clampUint16(lroundf(soil_pct * 100.0f));
  const uint16_t lw_min   = clampUint16(lroundf(leaf_wet_hours * 60.0f));
  const uint16_t rain_raw = clampUint16(lroundf(rain_mm * 100.0f));

  const uint16_t t_bits = (uint16_t)t_raw;
  out[0] = (uint8_t)((t_bits   >> 8) & 0xFF);
  out[1] = (uint8_t)( t_bits         & 0xFF);
  out[2] = (uint8_t)((rh_raw   >> 8) & 0xFF);
  out[3] = (uint8_t)( rh_raw         & 0xFF);
  out[4] = (uint8_t)((soil_raw >> 8) & 0xFF);
  out[5] = (uint8_t)( soil_raw       & 0xFF);
  out[6] = (uint8_t)((lw_min   >> 8) & 0xFF);
  out[7] = (uint8_t)( lw_min         & 0xFF);
  out[8] = (uint8_t)((rain_raw >> 8) & 0xFF);
  out[9] = (uint8_t)( rain_raw       & 0xFF);

  if (include_battery_ext) {
    const uint16_t batt_mv = clampUint16(lroundf(battery_v * 1000.0f));
    out[10] = (uint8_t)((batt_mv >> 8) & 0xFF);
    out[11] = (uint8_t)( batt_mv       & 0xFF);
    return 12;
  }
  return 10;
}

void printHexFrame(const char *label, const uint8_t *buf, size_t len) {
  Serial.printf("%s (%uB): ", label, (unsigned)len);
  for (size_t i = 0; i < len; i++) {
    Serial.printf("%02X", buf[i]);
  }
  Serial.println();
}

void runCodecSelfTest() {
  uint8_t vec[10];
  encodeCompact10B(vec, -0.65f, 95.5f, 20.5f, 8.5f, 11.25f, 3.94f, false);
  // Esperado: FFBF254E080201FE0465 (Base64: /78lTggCAf4EZQ==)
  const uint8_t expected[10] = { 0xFF, 0xBF, 0x25, 0x4E, 0x08, 0x02, 0x01, 0xFE, 0x04, 0x65 };
  bool match = (memcmp(vec, expected, 10) == 0);
  printHexFrame("[SELF-TEST 10B]", vec, 10);
  Serial.printf("[SELF-TEST] Paridade bit-a-bit com vitifield-rs: %s\n", match ? "OK" : "FALHA");
}

// ============================================================================
// 6. INTERRUPÇÃO PLUVIÔMETRO + LEITURA DOS SENSORES
// ============================================================================
void IRAM_ATTR onRainBucketTip() {
  const uint32_t now_ms = millis();
  if ((uint32_t)(now_ms - g_isr_last_tip_ms) >= RAIN_DEBOUNCE_MS) {
    g_isr_rain_tips++;
    g_isr_last_tip_ms = now_ms;
  }
}

int readAdcTrimmedMean(uint8_t pin, uint8_t samples = 12) {
  int values[16];
  if (samples > 16) samples = 16;
  if (samples < 6)  samples = 6;
  for (uint8_t i = 0; i < samples; i++) {
    values[i] = analogRead(pin);
    delay(3);
  }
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

MeteoSnapshot readAllSensors(uint32_t dt_seconds) {
  MeteoSnapshot snap{};
  pinMode(PIN_SENSOR_PWR_EN, OUTPUT);
  digitalWrite(PIN_SENSOR_PWR_EN, HIGH);
  delay(120);

  // 1. DS18B20 (OneWire 12-bit)
  ds18b20.begin();
  ds18b20.setResolution(12);
  ds18b20.requestTemperatures();
  const float t_ds = ds18b20.getTempCByIndex(0);
  if (t_ds != DEVICE_DISCONNECTED_C && t_ds > -40.0f && t_ds < 80.0f) {
    snap.ds18b20_ok = true;
    snap.temperature_c = t_ds;
  }

  // 2. BME280 (I2C, MODE_FORCED)
  Wire.begin(PIN_I2C_SDA, PIN_I2C_SCL);
  snap.bme280_ok = bme280.begin(0x76) || bme280.begin(0x77);
  if (snap.bme280_ok) {
    bme280.setSampling(
      Adafruit_BME280::MODE_FORCED,
      Adafruit_BME280::SAMPLING_X2,
      Adafruit_BME280::SAMPLING_X2,
      Adafruit_BME280::SAMPLING_X2,
      Adafruit_BME280::FILTER_OFF
    );
    bme280.takeForcedMeasurement();
    const float rh = bme280.readHumidity();
    snap.relative_humidity_pct = isnan(rh) ? 75.0f : constrain(rh, 0.0f, 100.0f);
    if (!snap.ds18b20_ok) {
      const float t_bme = bme280.readTemperature();
      snap.temperature_c = isnan(t_bme) ? 15.0f : t_bme;
    }
  } else {
    snap.relative_humidity_pct = 75.0f;
    if (!snap.ds18b20_ok) snap.temperature_c = 15.0f;
  }

  // 3. Umidade capacitiva do solo
  const int soilRaw = readAdcTrimmedMean(PIN_SOIL_ADC, 12);
  const float span = (float)(SOIL_ADC_DRY - SOIL_ADC_WET);
  float soilPct = (span > 10.0f) ? ((float)(SOIL_ADC_DRY - soilRaw) / span) * 100.0f : 0.0f;
  snap.soil_moisture_pct = constrain(soilPct, 0.0f, 100.0f);

  // 4. Molhamento foliar acumulado em RTC
  const int leafRaw = readAdcTrimmedMean(PIN_LEAF_WET_ADC, 12);
  if (leafRaw <= LEAF_WET_ADC_THRESHOLD || snap.relative_humidity_pct >= 93.0f) {
    const float dt_h = (dt_seconds > 0) ? ((float)dt_seconds / 3600.0f) : 0.25f;
    rtc_leaf_wetness_hours = min(72.0f, rtc_leaf_wetness_hours + dt_h);
  } else {
    rtc_leaf_wetness_hours = 0.0f;
  }
  snap.leaf_wetness_hours = rtc_leaf_wetness_hours;

  // 5. Pluviômetro basculante (ISR + RTC)
  noInterrupts();
  const uint32_t tips = g_isr_rain_tips;
  g_isr_rain_tips = 0;
  interrupts();
  rtc_rain_tips_pending += tips;
  snap.precipitation_mm = (float)rtc_rain_tips_pending * RAIN_MM_PER_TIP;

  // 6. Tensão da célula 18650 (divisor 100k/100k)
  const int battRaw = readAdcTrimmedMean(PIN_BATTERY_ADC, 8);
  snap.battery_v = ((float)battRaw / 4095.0f) * 3.3f * 2.0f;

  digitalWrite(PIN_SENSOR_PWR_EN, LOW);

  Serial.printf(
    "[SENSOR] %s (%s) | T=%.2fC | UR=%.1f%% | Solo=%.1f%% | Folha=%.2fh | Chuva=%.2fmm | Bat=%.2fV\n",
    VITIFIELD_DEVICE_ID, VITIFIELD_PARCEL_ID,
    snap.temperature_c, snap.relative_humidity_pct, snap.soil_moisture_pct,
    snap.leaf_wetness_hours, snap.precipitation_mm, snap.battery_v
  );
  return snap;
}

// ============================================================================
// 7. CONFIGURAÇÃO LORAWAN AU915 SUB-BAND 2 (BRASIL / ANATEL) & EVENTOS LMIC
// ============================================================================
void configureAu915SubBand2() {
  // MCCI LMIC usa índice 0-based para sub-bandas: Sub-Band 2 = índice 1 (canais 8..15: 916,8–918,2 MHz)
  LMIC_selectSubBand(LORAWAN_AU915_SUBBAND - 1);
  // Desabilita canais extras fora da Sub-Band 2 (mantém canais 8..15 + canal 65 de 500 kHz)
  for (int ch = 0; ch < 72; ch++) {
    if ((ch < 8 || ch > 15) && ch != 65) {
      LMIC_disableChannel(ch);
    }
  }
  // Habilita ADR e define taxa inicial equilibrada SF9 (DR3 em AU915) com +20 dBm
  LMIC_setAdrMode(1);
  LMIC_setLinkCheckMode(0);
  LMIC_setDrTxpow(DR_SF9, 20);
  // Tolerância de clock de 5% para janelas RX1/RX2 em osciladores de baixo custo
  LMIC_setClockError(MAX_CLOCK_ERROR * 5 / 100);
}

void saveLmicSessionToRtc() {
  rtc_lmic_joined  = true;
  rtc_lmic_netid   = LMIC.netid;
  rtc_lmic_devaddr = LMIC.devaddr;
  memcpy(rtc_lmic_nwkSKey, LMIC.nwkKey, 16);
  memcpy(rtc_lmic_artSKey, LMIC.artKey, 16);
  rtc_lmic_seqnoUp = LMIC.seqnoUp;
  rtc_lmic_seqnoDn = LMIC.seqnoDn;
}

void restoreLmicSessionFromRtc() {
  LMIC_setSession(rtc_lmic_netid, rtc_lmic_devaddr, rtc_lmic_nwkSKey, rtc_lmic_artSKey);
  LMIC.seqnoUp = rtc_lmic_seqnoUp;
  LMIC.seqnoDn = rtc_lmic_seqnoDn;
  configureAu915SubBand2();
  Serial.printf("[LORA] Sessao OTAA restaurada da RTC (DevAddr=0x%08lX, FCntUp=%lu)\n",
                (unsigned long)rtc_lmic_devaddr, (unsigned long)rtc_lmic_seqnoUp);
}

void onEvent(ev_t ev) {
  switch (ev) {
    case EV_JOINING:
      Serial.println("[LORA] EV_JOINING (OTAA AU915 Sub-Band 2)...");
      break;
    case EV_JOINED:
      Serial.println("[LORA] EV_JOINED com sucesso!");
      LMIC_setLinkCheckMode(0);
      saveLmicSessionToRtc();
      break;
    case EV_JOIN_FAILED:
      Serial.println("[LORA] EV_JOIN_FAILED — verifique gateway AU915 / DevEUI / AppKey.");
      g_tx_done = true;
      g_tx_ok = false;
      break;
    case EV_TXCOMPLETE:
      Serial.println("[LORA] EV_TXCOMPLETE — uplink AU915 transmitido.");
      saveLmicSessionToRtc();
      g_tx_done = true;
      g_tx_ok = true;
      break;
    case EV_TXCANCELED:
    case EV_RESET:
      Serial.println("[LORA] Transmissao cancelada/resetada.");
      g_tx_done = true;
      g_tx_ok = false;
      break;
    default:
      break;
  }
}

bool sendLoRaWanPayload(const uint8_t *payload, size_t len) {
  SPI.begin(PIN_LORA_SCK, PIN_LORA_MISO, PIN_LORA_MOSI, PIN_LORA_CS);
  os_init();
  LMIC_reset();
  configureAu915SubBand2();

#if USE_ABP_FALLBACK
  uint8_t nwkskey[16], appskey[16];
  memcpy_P(nwkskey, NWKSKEY, 16);
  memcpy_P(appskey, APPSKEY, 16);
  LMIC_setSession(0x13, DEVADDR, nwkskey, appskey);
  LMIC.seqnoUp = rtc_lmic_seqnoUp;
  configureAu915SubBand2();
#else
  if (rtc_lmic_joined && rtc_lmic_devaddr != 0) {
    restoreLmicSessionFromRtc();
  }
#endif

  g_tx_done = false;
  g_tx_ok = false;
  printHexFrame("[LORA TX AU915]", payload, len);

  // Confirmed=0 (unconfirmed uplink) reduz tempo de ar e consumo em fazendas remotas
  LMIC_setTxData2(LORAWAN_TX_FPORT, (xref2u1_t)payload, (u1_t)len, 0);

  const uint32_t t0 = millis();
  while (!g_tx_done && (millis() - t0) < TX_COMPLETE_TIMEOUT_MS) {
    os_runloop_once();
    delay(2);
  }

  if (g_tx_ok) {
    rtc_rain_tips_pending = 0; // Limpa chuva já transmitida ao gateway
    return true;
  }
  Serial.println("[LORA] Timeout aguardando EV_TXCOMPLETE; chuva preservada em RTC.");
  return false;
}

// ============================================================================
// 8. DEEP SLEEP ULTRA-BAIXO CONSUMO + WAKEUP POR CHUVA (EXT0)
// ============================================================================
void enterDeepSleep(uint32_t sleepSeconds) {
  if (sleepSeconds < 5) sleepSeconds = 5;
  pinMode(PIN_RAIN_REED, INPUT_PULLUP);
  esp_sleep_enable_ext0_wakeup((gpio_num_t)PIN_RAIN_REED, 0);
  esp_sleep_enable_timer_wakeup((uint64_t)sleepSeconds * US_PER_SEC);
  Serial.printf("[SLEEP] Deep Sleep %u s (EXT0 pluviometro GPIO %d)\n", sleepSeconds, PIN_RAIN_REED);
  Serial.flush();
  esp_deep_sleep_start();
}

// ============================================================================
// 9. SETUP (CICLO COMPLETO ORIENTADO A DEEP SLEEP)
// ============================================================================
void setup() {
  Serial.begin(115200);
  delay(120);

  rtc_boot_count++;
  analogReadResolution(12);
  analogSetAttenuation(ADC_11db);

  pinMode(PIN_RAIN_REED, INPUT_PULLUP);
  attachInterrupt(digitalPinToInterrupt(PIN_RAIN_REED), onRainBucketTip, FALLING);

  const esp_sleep_wakeup_cause_t wakeup_reason = esp_sleep_get_wakeup_cause();
  Serial.printf("\n=== VitiField Pro LoRaWAN AU915 Node | Boot #%u | Wakeup=%d ===\n",
                rtc_boot_count, (int)wakeup_reason);

  if (rtc_boot_count == 1) {
    runCodecSelfTest();
  }

  // Wakeup rápido exclusivo para registrar pulso de chuva durante o sono
  if (wakeup_reason == ESP_SLEEP_WAKEUP_EXT0) {
    delay(RAIN_DEBOUNCE_MS);
    rtc_rain_tips_pending++;
    uint32_t w0 = millis();
    while (digitalRead(PIN_RAIN_REED) == LOW && (millis() - w0) < 400) {
      delay(10);
    }
    if (rtc_rain_tips_pending < 4) {
      rtc_elapsed_sleep_sec += 60;
      if (rtc_elapsed_sleep_sec < TELEMETRY_INTERVAL_SEC) {
        enterDeepSleep(TELEMETRY_INTERVAL_SEC - rtc_elapsed_sleep_sec);
      }
    }
  }

  const uint32_t dt_sec = (rtc_boot_count == 1) ? 0 : TELEMETRY_INTERVAL_SEC;
  const MeteoSnapshot snap = readAllSensors(dt_sec);

  uint8_t frame[12];
  const size_t frame_len = encodeCompact10B(
    frame,
    snap.temperature_c,
    snap.relative_humidity_pct,
    snap.soil_moisture_pct,
    snap.leaf_wetness_hours,
    snap.precipitation_mm,
    snap.battery_v,
    INCLUDE_BATTERY_EXT != 0
  );

  if (sendLoRaWanPayload(frame, frame_len)) {
    rtc_elapsed_sleep_sec = 0;
  }

  const uint32_t next_sleep = (snap.temperature_c <= FROST_ALERT_TEMP_C)
    ? FROST_INTERVAL_SEC
    : TELEMETRY_INTERVAL_SEC;
  enterDeepSleep(next_sleep);
}

void loop() {
  // Não utilizado: execução completa em setup() seguida de Deep Sleep.
}
