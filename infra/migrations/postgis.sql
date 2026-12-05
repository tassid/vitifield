-- =============================================================================
-- VitiField Pro v6.5.0 — Schema Espacial PostgreSQL 16 + PostGIS 3.4
-- Plataforma 100% própria e independente para fruticultura de clima temperado
-- (uva e maçã) — compatível com o modelo SQLite v6.5 + índices PostGIS/B-tree,
-- controle idempotente de migrações (schema_migrations), Copiloto IA, Visão Avançada
-- (Horsfall-Barratt) e Histórico de Safras para ML Preditivo (harvest_history)
-- =============================================================================

CREATE EXTENSION IF NOT EXISTS postgis;
CREATE EXTENSION IF NOT EXISTS pgcrypto;

-- 0. Usuários e Controle de Acesso RBAC (JWT HS256: admin, agronomo, produtor)
CREATE TABLE IF NOT EXISTS users (
    id              BIGSERIAL PRIMARY KEY,
    email           TEXT NOT NULL UNIQUE,
    name            TEXT NOT NULL,
    role            TEXT NOT NULL CHECK (role IN ('admin', 'agronomo', 'produtor')),
    password_salt   TEXT NOT NULL,
    password_hash   TEXT NOT NULL,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_users_role ON users (role);

-- 1. Propriedades rurais (vinícolas, pomares e cooperativas independentes)
CREATE TABLE IF NOT EXISTS properties (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    code            TEXT NOT NULL UNIQUE DEFAULT 'PROP-RS-01',
    name            TEXT NOT NULL,
    region          TEXT NOT NULL,
    municipality    TEXT NOT NULL,
    state_code      CHAR(2) NOT NULL DEFAULT 'RS',
    altitude_avg_m  INTEGER NOT NULL DEFAULT 970,
    total_area_ha   DOUBLE PRECISION NOT NULL DEFAULT 25.6 CHECK (total_area_ha > 0),
    owner_name      TEXT NOT NULL DEFAULT 'Produtor Independente',
    car_code        TEXT NOT NULL DEFAULT '',
    centroid        GEOMETRY(Point, 4326) NOT NULL,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_properties_centroid ON properties USING GIST (centroid);

-- 2. Parcelas / Talhões produtivos (polígonos WGS84 SRID 4326)
CREATE TABLE IF NOT EXISTS parcels (
    id                    TEXT PRIMARY KEY,
    property_id           UUID REFERENCES properties(id) ON DELETE CASCADE,
    code                  TEXT NOT NULL UNIQUE,
    name                  TEXT NOT NULL,
    crop_type             TEXT NOT NULL CHECK (crop_type IN ('uva', 'maca')),
    cultivar              TEXT NOT NULL,
    area_ha               DOUBLE PRECISION NOT NULL CHECK (area_ha > 0),
    altitude_m            INTEGER NOT NULL,
    training_system       TEXT NOT NULL,
    chilling_hours_req    INTEGER NOT NULL,
    ndvi_current          DOUBLE PRECISION NOT NULL DEFAULT 0.72,
    ndre_current          DOUBLE PRECISION NOT NULL DEFAULT 0.44,
    disease_pct           DOUBLE PRECISION NOT NULL DEFAULT 0.0,
    clusters_3d_est       BIGINT NOT NULL DEFAULT 0,
    estimated_yield_t_ha  DOUBLE PRECISION NOT NULL DEFAULT 0.0,
    maturity_stage        INTEGER NOT NULL DEFAULT 1,
    maturity_total_stages INTEGER NOT NULL DEFAULT 5,
    recommended_action    TEXT NOT NULL DEFAULT 'Monitoramento de rotina',
    geom                  GEOMETRY(Polygon, 4326) NOT NULL,
    updated_at            TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_parcels_geom ON parcels USING GIST (geom);
CREATE INDEX IF NOT EXISTS idx_parcels_crop ON parcels (crop_type);

-- 3. Estações meteorológicas próprias do produtor (CSV / HTTP / MQTT ESP32)
CREATE TABLE IF NOT EXISTS weather_stations (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    property_id     UUID REFERENCES properties(id) ON DELETE CASCADE,
    station_code    TEXT NOT NULL UNIQUE,
    label           TEXT NOT NULL,
    protocol        TEXT NOT NULL CHECK (protocol IN ('csv', 'http_webhook', 'mqtt_esp32', 'open_meteo')),
    altitude_m      INTEGER NOT NULL DEFAULT 970,
    location        GEOMETRY(Point, 4326) NOT NULL,
    active          BOOLEAN NOT NULL DEFAULT TRUE,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_weather_stations_loc ON weather_stations USING GIST (location);

-- 4. Telemetria IoT de campo (ESP32 / estações locais — paridade direta com SQLite v2/v3)
CREATE TABLE IF NOT EXISTS iot_readings (
    id                    BIGSERIAL PRIMARY KEY,
    parcel_id             TEXT NOT NULL REFERENCES parcels(id) ON DELETE CASCADE,
    recorded_at           TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    temperature_c         DOUBLE PRECISION NOT NULL,
    relative_humidity_pct DOUBLE PRECISION NOT NULL,
    soil_moisture_pct     DOUBLE PRECISION NOT NULL,
    leaf_wetness_hours    DOUBLE PRECISION NOT NULL DEFAULT 0.0,
    precipitation_mm      DOUBLE PRECISION NOT NULL DEFAULT 0.0,
    source                TEXT NOT NULL DEFAULT 'estacao_propria_esp32'
);

CREATE INDEX IF NOT EXISTS idx_iot_readings_parcel_time
    ON iot_readings (parcel_id, recorded_at DESC);

-- 5. Central de Alertas Agronômicos Automáticos (Geada, Míldio, Sarna, Sanidade)
CREATE TABLE IF NOT EXISTS alerts (
    id          BIGSERIAL PRIMARY KEY,
    parcel_id   TEXT NOT NULL REFERENCES parcels(id) ON DELETE CASCADE,
    category    TEXT NOT NULL,
    severity    TEXT NOT NULL CHECK (severity IN ('baixo', 'moderado', 'alto', 'critico')),
    title       TEXT NOT NULL,
    message     TEXT NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    resolved    BOOLEAN NOT NULL DEFAULT FALSE
);

CREATE INDEX IF NOT EXISTS idx_alerts_resolved_created
    ON alerts (resolved, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_alerts_parcel_id
    ON alerts (parcel_id);

-- 6. Leituras meteorológicas horárias consolidadas (estação própria + Open-Meteo)
CREATE TABLE IF NOT EXISTS meteo_readings (
    id                    BIGSERIAL PRIMARY KEY,
    parcel_id             TEXT REFERENCES parcels(id) ON DELETE CASCADE,
    station_id            UUID REFERENCES weather_stations(id) ON DELETE SET NULL,
    recorded_at           TIMESTAMPTZ NOT NULL,
    temperature_c         DOUBLE PRECISION NOT NULL,
    relative_humidity_pct DOUBLE PRECISION NOT NULL,
    soil_moisture_pct     DOUBLE PRECISION,
    leaf_wetness_hours    DOUBLE PRECISION NOT NULL DEFAULT 0.0,
    precipitation_mm      DOUBLE PRECISION NOT NULL DEFAULT 0.0,
    wind_speed_kmh        DOUBLE PRECISION NOT NULL DEFAULT 0.0,
    source                TEXT NOT NULL DEFAULT 'estacao_propria_iot',
    created_at            TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_meteo_parcel_time ON meteo_readings (parcel_id, recorded_at DESC);

-- 7. Cenas de satélite Sentinel-2 L2A (Copernicus Data Space STAC)
CREATE TABLE IF NOT EXISTS satellite_scenes (
    id                  BIGSERIAL PRIMARY KEY,
    parcel_id           TEXT NOT NULL REFERENCES parcels(id) ON DELETE CASCADE,
    scene_id            TEXT NOT NULL,
    acquired_at         TIMESTAMPTZ NOT NULL,
    cloud_cover_pct     DOUBLE PRECISION NOT NULL,
    ndvi_mean           DOUBLE PRECISION,
    ndre_mean           DOUBLE PRECISION,
    ndwi_mean           DOUBLE PRECISION,
    stac_item_url       TEXT,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (parcel_id, scene_id)
);

CREATE INDEX IF NOT EXISTS idx_sat_parcel_date ON satellite_scenes (parcel_id, acquired_at DESC);

-- 8. Inspeções de visão computacional (motor Rust / ONNX Runtime + Produtividade & Horsfall-Barratt v6.4.0)
CREATE TABLE IF NOT EXISTS vision_inspections (
    id                      BIGSERIAL PRIMARY KEY,
    parcel_id               TEXT NOT NULL REFERENCES parcels(id) ON DELETE CASCADE,
    model_name              TEXT NOT NULL DEFAULT 'vitifield-rust-cv-v6.4',
    execution_provider      TEXT NOT NULL DEFAULT 'rust_native_image_cc_fallback',
    inference_ms            DOUBLE PRECISION NOT NULL,
    detections_count        INTEGER NOT NULL DEFAULT 0,
    lesion_spots_detected   INTEGER NOT NULL DEFAULT 0,
    disease_severity_pct    DOUBLE PRECISION NOT NULL DEFAULT 0.0,
    canopy_coverage_pct     DOUBLE PRECISION NOT NULL DEFAULT 0.0,
    canopy_severity_pct     DOUBLE PRECISION NOT NULL DEFAULT 0.0,
    horsfall_barratt_grade  SMALLINT NOT NULL DEFAULT 1 CHECK (horsfall_barratt_grade BETWEEN 1 AND 12),
    horsfall_barratt_label  TEXT NOT NULL DEFAULT '0% (Sadio)',
    severity_class          TEXT NOT NULL DEFAULT 'sadio',
    cultivar                TEXT NOT NULL DEFAULT '',
    plants_in_frame         DOUBLE PRECISION NOT NULL DEFAULT 1.0,
    clusters_per_plant      DOUBLE PRECISION NOT NULL DEFAULT 0.0,
    kg_per_plant            DOUBLE PRECISION NOT NULL DEFAULT 0.0,
    estimated_yield_t_ha    DOUBLE PRECISION NOT NULL DEFAULT 0.0,
    detections_json         JSONB NOT NULL DEFAULT '[]'::jsonb,
    analytics_json          JSONB NOT NULL DEFAULT '{}'::jsonb,
    inspected_at            TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

ALTER TABLE vision_inspections
    ADD COLUMN IF NOT EXISTS execution_provider TEXT NOT NULL DEFAULT 'rust_native_image_cc_fallback';
ALTER TABLE vision_inspections
    ADD COLUMN IF NOT EXISTS lesion_spots_detected INTEGER NOT NULL DEFAULT 0;
ALTER TABLE vision_inspections
    ADD COLUMN IF NOT EXISTS canopy_coverage_pct DOUBLE PRECISION NOT NULL DEFAULT 0.0;
ALTER TABLE vision_inspections
    ADD COLUMN IF NOT EXISTS canopy_severity_pct DOUBLE PRECISION NOT NULL DEFAULT 0.0;
ALTER TABLE vision_inspections
    ADD COLUMN IF NOT EXISTS horsfall_barratt_grade SMALLINT NOT NULL DEFAULT 1;
ALTER TABLE vision_inspections
    ADD COLUMN IF NOT EXISTS horsfall_barratt_label TEXT NOT NULL DEFAULT '0% (Sadio)';
ALTER TABLE vision_inspections
    ADD COLUMN IF NOT EXISTS severity_class TEXT NOT NULL DEFAULT 'sadio';
ALTER TABLE vision_inspections
    ADD COLUMN IF NOT EXISTS cultivar TEXT NOT NULL DEFAULT '';
ALTER TABLE vision_inspections
    ADD COLUMN IF NOT EXISTS plants_in_frame DOUBLE PRECISION NOT NULL DEFAULT 1.0;
ALTER TABLE vision_inspections
    ADD COLUMN IF NOT EXISTS clusters_per_plant DOUBLE PRECISION NOT NULL DEFAULT 0.0;
ALTER TABLE vision_inspections
    ADD COLUMN IF NOT EXISTS kg_per_plant DOUBLE PRECISION NOT NULL DEFAULT 0.0;
ALTER TABLE vision_inspections
    ADD COLUMN IF NOT EXISTS estimated_yield_t_ha DOUBLE PRECISION NOT NULL DEFAULT 0.0;
ALTER TABLE vision_inspections
    ADD COLUMN IF NOT EXISTS analytics_json JSONB NOT NULL DEFAULT '{}'::jsonb;

CREATE INDEX IF NOT EXISTS idx_vision_parcel_time ON vision_inspections (parcel_id, inspected_at DESC);
CREATE INDEX IF NOT EXISTS idx_vision_hb_grade ON vision_inspections (horsfall_barratt_grade DESC, inspected_at DESC);

-- 9. Cronogramas otimizados VitiGEOSS e prescrições VRA (GeoJSON / KML)
CREATE TABLE IF NOT EXISTS vra_prescriptions (
    id                   UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    parcel_id            TEXT NOT NULL REFERENCES parcels(id) ON DELETE CASCADE,
    priority_mode        TEXT NOT NULL CHECK (priority_mode IN ('balanced', 'time', 'environment')),
    optimizer_elapsed_us BIGINT NOT NULL,
    prescription_geojson JSONB NOT NULL,
    created_at           TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- 10. Caderno de Campo Digital & Período de Carência (PHI / Rastreabilidade)
CREATE TABLE IF NOT EXISTS field_logs (
    id                 BIGSERIAL PRIMARY KEY,
    parcel_id          TEXT NOT NULL REFERENCES parcels(id) ON DELETE CASCADE,
    operation_type     TEXT NOT NULL,
    product_name       TEXT NOT NULL,
    dose_per_ha        DOUBLE PRECISION NOT NULL DEFAULT 0.0,
    unit               TEXT NOT NULL DEFAULT 'L/ha',
    cost_brl_ha        DOUBLE PRECISION NOT NULL DEFAULT 0.0 CHECK (cost_brl_ha >= 0),
    phi_days           INTEGER NOT NULL DEFAULT 0 CHECK (phi_days >= 0),
    operator_email     TEXT NOT NULL DEFAULT 'admin@vitifield.local',
    notes              TEXT NOT NULL DEFAULT '',
    performed_at       TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    harvest_safe_after TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_field_logs_parcel_time
    ON field_logs (parcel_id, performed_at DESC);

-- 11. Cache Sazonal de Horas de Frio & Dormência (Maio–Setembro · Open-Meteo Archive / Estação)
CREATE TABLE IF NOT EXISTS season_chill_cache (
    cache_key    TEXT PRIMARY KEY,
    season_year  INTEGER NOT NULL CHECK (season_year BETWEEN 1980 AND 2100),
    lat          DOUBLE PRECISION NOT NULL,
    lon          DOUBLE PRECISION NOT NULL,
    start_date   DATE NOT NULL,
    end_date     DATE NOT NULL,
    data_origin  TEXT NOT NULL,
    source_label TEXT NOT NULL,
    is_synthetic BOOLEAN NOT NULL DEFAULT FALSE,
    hours_count  INTEGER NOT NULL CHECK (hours_count > 0),
    series_json  JSONB NOT NULL,
    cached_at    TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_season_chill_year_coords
    ON season_chill_cache (season_year, lat, lon);

-- 12. Gestão de Chaves IoT por Estação (Hash SHA-256 — sem armazenamento em texto claro)
CREATE TABLE IF NOT EXISTS api_keys (
    id           BIGSERIAL PRIMARY KEY,
    name         TEXT NOT NULL,
    station_id   TEXT NOT NULL,
    property_id  UUID NOT NULL REFERENCES properties(id) ON DELETE CASCADE,
    parcel_id    TEXT REFERENCES parcels(id) ON DELETE SET NULL,
    key_prefix   TEXT NOT NULL,
    key_hash     CHAR(64) NOT NULL UNIQUE,
    scopes       TEXT NOT NULL DEFAULT 'iot:write,lorawan:write',
    created_by   TEXT NOT NULL,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    last_used_at TIMESTAMPTZ,
    usage_count  BIGINT NOT NULL DEFAULT 0,
    expires_at   TIMESTAMPTZ,
    revoked      BOOLEAN NOT NULL DEFAULT FALSE,
    revoked_at   TIMESTAMPTZ,
    revoked_by   TEXT
);

CREATE INDEX IF NOT EXISTS idx_api_keys_hash ON api_keys (key_hash);
CREATE INDEX IF NOT EXISTS idx_api_keys_property ON api_keys (property_id);

-- 13. Trilha de Auditoria Imutável (Cadeia SHA-256 tamper-evident)
CREATE TABLE IF NOT EXISTS audit_logs (
    id            BIGSERIAL PRIMARY KEY,
    occurred_at   TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    actor_email   TEXT NOT NULL,
    actor_role    TEXT NOT NULL,
    method        TEXT NOT NULL,
    path          TEXT NOT NULL,
    action        TEXT NOT NULL,
    resource_type TEXT NOT NULL,
    resource_id   TEXT NOT NULL,
    status_code   INTEGER NOT NULL,
    client_ip     TEXT NOT NULL,
    summary       TEXT NOT NULL,
    metadata_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    entry_hash    CHAR(64) NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_audit_logs_occurred ON audit_logs (id DESC);
CREATE INDEX IF NOT EXISTS idx_audit_logs_actor ON audit_logs (actor_email);
CREATE INDEX IF NOT EXISTS idx_audit_logs_action ON audit_logs (action);

-- 14. Controle Idempotente de Migrações (v5.4.0 — Runner Dual-Backend)
CREATE TABLE IF NOT EXISTS schema_migrations (
    version          TEXT PRIMARY KEY,
    filename         TEXT NOT NULL,
    checksum_sha256  CHAR(64) NOT NULL,
    statements_count INTEGER NOT NULL CHECK (statements_count > 0),
    applied_at       TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- 15. Planos Agronômicos de Calda & Janelas Antideriva 72h (v5.5.0)
CREATE TABLE IF NOT EXISTS spray_plans (
    id                       BIGSERIAL PRIMARY KEY,
    parcel_id                TEXT NOT NULL REFERENCES parcels(id) ON DELETE CASCADE,
    created_by               TEXT NOT NULL,
    created_at               TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    volume_mode              TEXT NOT NULL CHECK (volume_mode IN ('vra_subzones', 'uniform', 'trv')),
    area_ha                  DOUBLE PRECISION NOT NULL CHECK (area_ha > 0),
    gross_mix_volume_l       DOUBLE PRECISION NOT NULL CHECK (gross_mix_volume_l > 0),
    tank_capacity_l          DOUBLE PRECISION NOT NULL CHECK (tank_capacity_l > 0),
    total_tanks_count        INTEGER NOT NULL CHECK (total_tanks_count > 0),
    total_operation_hours    DOUBLE PRECISION NOT NULL CHECK (total_operation_hours > 0),
    total_cost_brl           DOUBLE PRECISION NOT NULL DEFAULT 0.0 CHECK (total_cost_brl >= 0),
    max_phi_days             INTEGER NOT NULL DEFAULT 0 CHECK (max_phi_days >= 0),
    operational_verdict      TEXT NOT NULL,
    recommended_window_start TEXT,
    recommended_window_end   TEXT,
    notes                    TEXT NOT NULL DEFAULT '',
    plan_json                JSONB NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_spray_plans_parcel ON spray_plans (parcel_id, id DESC);

-- 16. Nós Hardware Edge LoRaWAN AU915 & Gateways MQTT Locais (v5.6.0)
CREATE TABLE IF NOT EXISTS edge_nodes (
    device_id              TEXT PRIMARY KEY,
    parcel_id              TEXT NOT NULL REFERENCES parcels(id) ON DELETE CASCADE,
    gateway_id             TEXT NOT NULL DEFAULT 'gw-fazenda-vacaria-01',
    protocol               TEXT NOT NULL DEFAULT 'lorawan_au915',
    dev_eui                TEXT NOT NULL DEFAULT '',
    sub_band               TEXT NOT NULL DEFAULT 'AU915-SB2',
    spreading_factor       INTEGER CHECK (spreading_factor IS NULL OR spreading_factor BETWEEN 7 AND 12),
    frequency_mhz          DOUBLE PRECISION,
    last_rssi_dbm          INTEGER,
    last_snr_db            DOUBLE PRECISION,
    link_quality           TEXT NOT NULL DEFAULT 'desconhecido',
    battery_v              DOUBLE PRECISION,
    packets_total          BIGINT NOT NULL DEFAULT 1,
    buffered_replays_total BIGINT NOT NULL DEFAULT 0,
    last_payload_b64       TEXT NOT NULL DEFAULT '',
    last_seen_at           TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    created_at             TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_edge_nodes_parcel ON edge_nodes (parcel_id);
CREATE INDEX IF NOT EXISTS idx_edge_nodes_seen ON edge_nodes (last_seen_at DESC);

-- 17. Histórico Conversacional do Copiloto IA Agronômico & Trilha ReAct (v6.2.0)
CREATE TABLE IF NOT EXISTS copilot_messages (
    id               BIGSERIAL PRIMARY KEY,
    session_id       TEXT NOT NULL,
    role             TEXT NOT NULL,
    content          TEXT NOT NULL,
    provider         TEXT NOT NULL,
    model            TEXT NOT NULL,
    tools_used_json  JSONB NOT NULL DEFAULT '[]'::jsonb,
    react_trace_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    elapsed_ms       DOUBLE PRECISION NOT NULL DEFAULT 0,
    created_at       TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

ALTER TABLE copilot_messages
    ADD COLUMN IF NOT EXISTS react_trace_json JSONB NOT NULL DEFAULT '{}'::jsonb;

CREATE INDEX IF NOT EXISTS idx_copilot_messages_session_time
    ON copilot_messages (session_id, created_at DESC);

-- 18. Histórico de Safras Reais para Motor ML Preditivo de Produtividade (v6.5.0 — Ridge + GBDS)
CREATE TABLE IF NOT EXISTS harvest_history (
    id                   BIGSERIAL PRIMARY KEY,
    parcel_id            TEXT NOT NULL REFERENCES parcels(id) ON DELETE CASCADE,
    season_year          INTEGER NOT NULL CHECK (season_year BETWEEN 1980 AND 2100),
    crop_type            TEXT NOT NULL CHECK (crop_type IN ('uva', 'maca')),
    cultivar             TEXT NOT NULL,
    ndvi_mean            DOUBLE PRECISION NOT NULL CHECK (ndvi_mean BETWEEN 0.05 AND 0.99),
    ndre_mean            DOUBLE PRECISION NOT NULL CHECK (ndre_mean BETWEEN 0.02 AND 0.95),
    chilling_hours       DOUBLE PRECISION NOT NULL CHECK (chilling_hours >= 0),
    gdd_accumulated      DOUBLE PRECISION NOT NULL CHECK (gdd_accumulated > 0),
    rainfall_mm          DOUBLE PRECISION NOT NULL CHECK (rainfall_mm >= 0),
    disease_severity_pct DOUBLE PRECISION NOT NULL DEFAULT 0.0 CHECK (disease_severity_pct BETWEEN 0 AND 100),
    clusters_per_plant   DOUBLE PRECISION NOT NULL CHECK (clusters_per_plant > 0),
    soil_moisture_pct    DOUBLE PRECISION NOT NULL CHECK (soil_moisture_pct BETWEEN 0 AND 100),
    altitude_m           INTEGER NOT NULL CHECK (altitude_m BETWEEN 0 AND 3500),
    actual_yield_t_ha    DOUBLE PRECISION NOT NULL CHECK (actual_yield_t_ha > 0),
    source               TEXT NOT NULL DEFAULT 'seed_historico',
    notes                TEXT NOT NULL DEFAULT '',
    created_at           TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_harvest_history_parcel_year
    ON harvest_history (parcel_id, season_year DESC);
CREATE INDEX IF NOT EXISTS idx_harvest_history_crop_year
    ON harvest_history (crop_type, season_year DESC);

-- 19. Observações Epidemiológicas Rotuladas para Classificador Probabilístico ML 72h (v6.6.0 — Logística L2 + Platt)
CREATE TABLE IF NOT EXISTS disease_observations (
    id                       BIGSERIAL PRIMARY KEY,
    parcel_id                TEXT NOT NULL REFERENCES parcels(id) ON DELETE CASCADE,
    observed_at              TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    crop_type                TEXT NOT NULL CHECK (crop_type IN ('uva', 'maca')),
    cultivar                 TEXT NOT NULL,
    temperature_c            DOUBLE PRECISION NOT NULL CHECK (temperature_c BETWEEN -15 AND 50),
    relative_humidity_pct    DOUBLE PRECISION NOT NULL CHECK (relative_humidity_pct BETWEEN 5 AND 100),
    leaf_wetness_hours_72h   DOUBLE PRECISION NOT NULL CHECK (leaf_wetness_hours_72h BETWEEN 0 AND 72),
    precipitation_mm_72h     DOUBLE PRECISION NOT NULL CHECK (precipitation_mm_72h BETWEEN 0 AND 600),
    soil_moisture_pct        DOUBLE PRECISION NOT NULL CHECK (soil_moisture_pct BETWEEN 2 AND 85),
    vpd_kpa                  DOUBLE PRECISION NOT NULL CHECK (vpd_kpa BETWEEN 0.01 AND 8.0),
    ndvi_mean                DOUBLE PRECISION NOT NULL CHECK (ndvi_mean BETWEEN 0.05 AND 0.99),
    ndre_mean                DOUBLE PRECISION NOT NULL CHECK (ndre_mean BETWEEN 0.02 AND 0.95),
    prior_disease_pct        DOUBLE PRECISION NOT NULL DEFAULT 0.0 CHECK (prior_disease_pct BETWEEN 0 AND 100),
    mildio_occurred          BOOLEAN NOT NULL DEFAULT FALSE,
    sarna_occurred           BOOLEAN NOT NULL DEFAULT FALSE,
    deficit_hidrico_occurred BOOLEAN NOT NULL DEFAULT FALSE,
    source                   TEXT NOT NULL DEFAULT 'seed_epidemiologico',
    notes                    TEXT NOT NULL DEFAULT '',
    created_at               TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_disease_obs_parcel_time
    ON disease_observations (parcel_id, observed_at DESC);
CREATE INDEX IF NOT EXISTS idx_disease_obs_crop
    ON disease_observations (crop_type, id DESC);

-- 20. Histórico de Simulações What-If do Laboratório de ML (v6.7.0 — cenários climáticos)
CREATE TABLE IF NOT EXISTS ml_whatif_runs (
    id                   BIGSERIAL PRIMARY KEY,
    scenario_key         TEXT NOT NULL,
    scenario_label       TEXT NOT NULL,
    parcel_scope         TEXT NOT NULL,
    deltas_json          JSONB NOT NULL,
    baseline_total_tons  DOUBLE PRECISION NOT NULL CHECK (baseline_total_tons >= 0),
    scenario_total_tons  DOUBLE PRECISION NOT NULL CHECK (scenario_total_tons >= 0),
    delta_pct            DOUBLE PRECISION NOT NULL,
    revenue_delta_brl    DOUBLE PRECISION NOT NULL,
    highest_risk_parcel  TEXT NOT NULL DEFAULT '',
    highest_risk_pct     DOUBLE PRECISION NOT NULL DEFAULT 0 CHECK (highest_risk_pct BETWEEN 0 AND 100),
    new_alerts           INTEGER NOT NULL DEFAULT 0 CHECK (new_alerts >= 0),
    compute_us           BIGINT NOT NULL DEFAULT 0,
    actor                TEXT NOT NULL DEFAULT 'anonimo',
    created_at           TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_whatif_runs_created
    ON ml_whatif_runs (created_at DESC);
CREATE INDEX IF NOT EXISTS idx_whatif_runs_scenario
    ON ml_whatif_runs (scenario_key, created_at DESC);

-- 21. Varreduras de Anomalias IoT (v6.8.0 — Z-score robusto MAD, pico, congelamento, deriva Theil-Sen)
CREATE TABLE IF NOT EXISTS ml_anomaly_scans (
    id                 BIGSERIAL PRIMARY KEY,
    scope              TEXT NOT NULL,
    readings_analyzed  INTEGER NOT NULL CHECK (readings_analyzed >= 0),
    stations_count     INTEGER NOT NULL CHECK (stations_count >= 0),
    anomalies_count    INTEGER NOT NULL CHECK (anomalies_count >= 0),
    critical_count     INTEGER NOT NULL DEFAULT 0 CHECK (critical_count >= 0),
    mean_reliability   DOUBLE PRECISION NOT NULL CHECK (mean_reliability BETWEEN 0 AND 100),
    worst_station      TEXT NOT NULL DEFAULT '',
    worst_score        DOUBLE PRECISION NOT NULL DEFAULT 100 CHECK (worst_score BETWEEN 0 AND 100),
    stations_json      JSONB NOT NULL,
    compute_us         BIGINT NOT NULL DEFAULT 0,
    actor              TEXT NOT NULL DEFAULT 'anonimo',
    created_at         TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_anomaly_scans_created
    ON ml_anomaly_scans (created_at DESC);

-- 22. Documentos do RAG Agronômico Local (v6.9.0 — índice BM25 em memória no servidor Rust)
CREATE TABLE IF NOT EXISTS rag_documents (
    id          BIGSERIAL PRIMARY KEY,
    title       TEXT NOT NULL CHECK (char_length(title) BETWEEN 3 AND 200),
    body        TEXT NOT NULL CHECK (char_length(body) BETWEEN 40 AND 50000),
    crop        TEXT NOT NULL DEFAULT 'geral' CHECK (crop IN ('uva', 'maca', 'geral')),
    tags        TEXT NOT NULL DEFAULT '',
    source      TEXT NOT NULL DEFAULT 'manual',
    created_by  TEXT NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_rag_documents_title
    ON rag_documents (lower(title));
-- Busca textual auxiliar no próprio PostgreSQL (o ranking principal BM25 roda no servidor Rust)
CREATE INDEX IF NOT EXISTS idx_rag_documents_fts
    ON rag_documents USING GIN (to_tsvector('portuguese', title || ' ' || body));

-- =============================================================================
-- Seed ilustrativo independente (Vacaria/RS — Campos de Cima da Serra, 970 m)
-- =============================================================================
INSERT INTO properties (id, name, region, municipality, state_code, altitude_avg_m, centroid)
VALUES (
    '11111111-1111-4111-8111-111111111111',
    'Vinhedo & Pomar Campos de Altitude (Demonstração)',
    'Campos de Cima da Serra',
    'Vacaria',
    'RS',
    970,
    ST_SetSRID(ST_MakePoint(-50.882, -28.514), 4326)
)
ON CONFLICT (id) DO NOTHING;

INSERT INTO parcels (
    id, property_id, code, name, crop_type, cultivar, area_ha, altitude_m,
    training_system, chilling_hours_req, ndvi_current, ndre_current, disease_pct,
    clusters_3d_est, estimated_yield_t_ha, maturity_stage, maturity_total_stages,
    recommended_action, geom
) VALUES
(
    'p1', '11111111-1111-4111-8111-111111111111', 'VF-01', 'Talhão 01 · Chardonnay', 'uva', 'Chardonnay',
    4.8, 972, 'Espaldeira', 400, 0.78, 0.49, 2.4, 38400, 11.2, 4, 5,
    'Monitoramento preventivo de míldio e desfolha leve na face leste',
    ST_SetSRID(ST_GeomFromText('POLYGON((-50.888 -28.511, -50.883 -28.511, -50.883 -28.514, -50.888 -28.514, -50.888 -28.511))'), 4326)
),
(
    'p2', '11111111-1111-4111-8111-111111111111', 'VF-02', 'Talhão 02 · Cabernet Sauvignon', 'uva', 'Cabernet Sauvignon',
    6.2, 985, 'Espaldeira', 450, 0.71, 0.41, 8.6, 51200, 10.4, 3, 5,
    'Aplicação localizada VRA para contenção de foco inicial de míldio',
    ST_SetSRID(ST_GeomFromText('POLYGON((-50.882 -28.511, -50.876 -28.511, -50.876 -28.514, -50.882 -28.514, -50.882 -28.511))'), 4326)
),
(
    'p3', '11111111-1111-4111-8111-111111111111', 'VF-03', 'Talhão 03 · Syrah', 'uva', 'Syrah',
    5.1, 968, 'Lira', 380, 0.81, 0.52, 1.8, 44900, 12.1, 4, 5,
    'Vigor equilibrado; programar raleio de cachos na zona norte',
    ST_SetSRID(ST_GeomFromText('POLYGON((-50.888 -28.515, -50.883 -28.515, -50.883 -28.518, -50.888 -28.518, -50.888 -28.515))'), 4326)
),
(
    'p4', '11111111-1111-4111-8111-111111111111', 'VF-04', 'Talhão 04 · Maçã Gala', 'maca', 'Gala',
    7.4, 978, 'Líder Central', 600, 0.76, 0.46, 5.2, 128000, 46.5, 4, 5,
    'Acompanhar molhamento foliar na Tabela de Mills para sarna da macieira',
    ST_SetSRID(ST_GeomFromText('POLYGON((-50.882 -28.515, -50.875 -28.515, -50.875 -28.518, -50.882 -28.518, -50.882 -28.515))'), 4326)
),
(
    'p5', '11111111-1111-4111-8111-111111111111', 'VF-05', 'Talhão 05 · Maçã Fuji', 'maca', 'Fuji',
    8.0, 992, 'Líder Central', 800, 0.74, 0.45, 3.1, 141500, 51.0, 3, 5,
    'Verificar acúmulo de horas de frio (meta 800 HF) e cobertura antigranizo',
    ST_SetSRID(ST_GeomFromText('POLYGON((-50.880 -28.519, -50.873 -28.519, -50.873 -28.522, -50.880 -28.522, -50.880 -28.519))'), 4326)
)
ON CONFLICT (id) DO NOTHING;

INSERT INTO iot_readings (parcel_id, recorded_at, temperature_c, relative_humidity_pct, soil_moisture_pct, leaf_wetness_hours, precipitation_mm, source)
SELECT 'p3', NOW(), 17.6, 87.0, 29.2, 8.0, 12.8, 'estacao_propria_esp32'
WHERE NOT EXISTS (SELECT 1 FROM iot_readings LIMIT 1);

INSERT INTO alerts (parcel_id, category, severity, title, message, resolved)
SELECT 'p3', 'mildio', 'alto',
       'Risco Alto de Míldio em P3 Syrah',
       'Leitura inicial registrou 12,8 mm de chuva e 8h de molhamento foliar a 17,6 °C. Priorizar pulverização dirigida.',
       FALSE
WHERE NOT EXISTS (SELECT 1 FROM alerts LIMIT 1);

INSERT INTO field_logs (
    parcel_id, operation_type, product_name, dose_per_ha, unit, cost_brl_ha,
    phi_days, operator_email, notes, performed_at, harvest_safe_after
)
SELECT
    'p3', 'pulverizacao', 'Calda Bordalesa 1% (Preventivo Míldio)', 280.0, 'L/ha', 185.0,
    7, 'admin@vitifield.local',
    'Aplicação VRA dirigida pós-chuva (12,8 mm) com período de carência de 7 dias.',
    NOW() - INTERVAL '2 days',
    NOW() + INTERVAL '5 days'
WHERE NOT EXISTS (SELECT 1 FROM field_logs LIMIT 1);

INSERT INTO harvest_history (
    parcel_id, season_year, crop_type, cultivar,
    ndvi_mean, ndre_mean, chilling_hours, gdd_accumulated,
    rainfall_mm, disease_severity_pct, clusters_per_plant,
    soil_moisture_pct, altitude_m, actual_yield_t_ha, source, notes
)
SELECT * FROM (VALUES
    ('p1', 2024, 'uva',  'Chardonnay',         0.80, 0.51, 452.0, 1545.0, 695.0, 2.0,  18.9, 29.1, 972, 11.85, 'seed_historico', 'Safra 2024 bom equilíbrio vegetativo'),
    ('p2', 2024, 'uva',  'Cabernet Sauvignon', 0.75, 0.46, 490.0, 1565.0, 710.0, 4.1,  17.9, 28.4, 985, 10.95, 'seed_historico', 'Safra 2024 manejo VRA efetivo'),
    ('p3', 2024, 'uva',  'Syrah',              0.82, 0.53, 435.0, 1560.0, 690.0, 1.9,  20.3, 29.6, 968, 12.75, 'seed_historico', 'Safra 2024 conduzida em lira com raleio'),
    ('p4', 2024, 'maca', 'Gala',               0.79, 0.49, 675.0, 1385.0, 705.0, 3.2, 128.0, 29.4, 978, 49.10, 'seed_historico', 'Safra 2024 calibre uniforme'),
    ('p5', 2024, 'maca', 'Fuji',               0.77, 0.48, 845.0, 1360.0, 700.0, 2.6, 140.0, 29.7, 992, 53.50, 'seed_historico', 'Safra 2024 tela antigranizo e frio pleno')
) AS seed_rows
WHERE NOT EXISTS (SELECT 1 FROM harvest_history LIMIT 1);

INSERT INTO disease_observations (
    parcel_id, observed_at, crop_type, cultivar,
    temperature_c, relative_humidity_pct, leaf_wetness_hours_72h,
    precipitation_mm_72h, soil_moisture_pct, vpd_kpa,
    ndvi_mean, ndre_mean, prior_disease_pct,
    mildio_occurred, sarna_occurred, deficit_hidrico_occurred, source, notes
)
SELECT * FROM (VALUES
    ('p3', NOW() - INTERVAL '18 days', 'uva',  'Syrah',      19.2, 91.0, 31.5, 38.0, 34.0, 0.20, 0.70, 0.44,  9.5, TRUE,  FALSE, FALSE, 'seed_epidemiologico', 'Frente fria úmida favorável a míldio'),
    ('p4', NOW() - INTERVAL '14 days', 'maca', 'Gala',       14.6, 92.5, 34.0, 24.0, 33.8, 0.12, 0.73, 0.47,  6.2, FALSE, TRUE,  FALSE, 'seed_epidemiologico', 'Molhamento prolongado Tabela de Mills'),
    ('p2', NOW() - INTERVAL '9 days',  'uva',  'Cabernet Sauvignon', 30.1, 44.0, 1.2, 0.5, 13.8, 2.38, 0.53, 0.31, 2.0, FALSE, FALSE, TRUE,  'seed_epidemiologico', 'Veranico seco com VPD elevado'),
    ('p1', NOW() - INTERVAL '5 days',  'uva',  'Chardonnay', 21.4, 66.0, 4.5,  5.0,  29.5, 0.87, 0.78, 0.52,  1.5, FALSE, FALSE, FALSE, 'seed_epidemiologico', 'Condição equilibrada sem sintomas'),
    ('p5', NOW() - INTERVAL '2 days',  'maca', 'Fuji',       15.4, 88.0, 26.0, 21.5, 31.5, 0.21, 0.74, 0.48,  4.8, FALSE, TRUE,  FALSE, 'seed_epidemiologico', 'Neblina serrana com risco de sarna')
) AS seed_disease
WHERE NOT EXISTS (SELECT 1 FROM disease_observations LIMIT 1);
