-- =============================================================================
-- VitiField Pro — Schema Espacial Oracle Autonomous Database (Always Free 20 GB)
-- Plataforma 100% própria e independente para fruticultura de clima temperado
-- Inclui job DBMS_SCHEDULER anti-inatividade (evita auto-stop de 7 dias da OCI)
-- =============================================================================

-- 1. Parcelas / Talhões com geometria espacial SDO_GEOMETRY (WGS84 SRID 4326)
CREATE TABLE vf_parcels (
    id                    VARCHAR2(32)   PRIMARY KEY,
    code                  VARCHAR2(32)   NOT NULL UNIQUE,
    name                  VARCHAR2(120)  NOT NULL,
    crop_type             VARCHAR2(16)   NOT NULL CHECK (crop_type IN ('uva', 'maca')),
    cultivar              VARCHAR2(80)   NOT NULL,
    area_ha               NUMBER(10, 2)  NOT NULL,
    altitude_m            NUMBER(6)      NOT NULL,
    training_system       VARCHAR2(64)   NOT NULL,
    chilling_hours_req    NUMBER(6)      NOT NULL,
    ndvi_current          NUMBER(5, 3)   DEFAULT 0.72,
    ndre_current          NUMBER(5, 3)   DEFAULT 0.44,
    disease_pct           NUMBER(5, 2)   DEFAULT 0,
    estimated_yield_t_ha  NUMBER(8, 2)   DEFAULT 0,
    recommended_action    VARCHAR2(400),
    geom                  SDO_GEOMETRY,
    updated_at            TIMESTAMP WITH TIME ZONE DEFAULT SYSTIMESTAMP NOT NULL
);

INSERT INTO USER_SDO_GEOM_METADATA (TABLE_NAME, COLUMN_NAME, DIMINFO, SRID)
VALUES (
    'VF_PARCELS',
    'GEOM',
    SDO_DIM_ARRAY(
        SDO_DIM_ELEMENT('Longitude', -180, 180, 0.005),
        SDO_DIM_ELEMENT('Latitude',   -90,  90, 0.005)
    ),
    4326
);

CREATE INDEX idx_vf_parcels_geom ON vf_parcels (geom)
    INDEXTYPE IS MDSYS.SPATIAL_INDEX_V2;

-- 2. Telemetria meteorológica de estações próprias do produtor e Open-Meteo
CREATE TABLE vf_meteo_readings (
    id                    NUMBER GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    parcel_id             VARCHAR2(32) NOT NULL REFERENCES vf_parcels(id),
    recorded_at           TIMESTAMP WITH TIME ZONE NOT NULL,
    temperature_c         NUMBER(6, 2) NOT NULL,
    relative_humidity_pct NUMBER(5, 2) NOT NULL,
    soil_moisture_pct     NUMBER(5, 2),
    leaf_wetness_hours    NUMBER(5, 2) DEFAULT 0,
    precipitation_mm      NUMBER(6, 2) DEFAULT 0,
    source                VARCHAR2(64) DEFAULT 'estacao_propria_iot' NOT NULL
);

CREATE INDEX idx_vf_meteo_parcel_ts ON vf_meteo_readings (parcel_id, recorded_at DESC);

-- 3. Cenas de satélite Sentinel-2 (Copernicus Data Space STAC)
CREATE TABLE vf_satellite_scenes (
    id              NUMBER GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    parcel_id       VARCHAR2(32)  NOT NULL REFERENCES vf_parcels(id),
    scene_id        VARCHAR2(128) NOT NULL,
    acquired_at     TIMESTAMP WITH TIME ZONE NOT NULL,
    cloud_cover_pct NUMBER(5, 2)  NOT NULL,
    ndvi_mean       NUMBER(5, 3),
    ndre_mean       NUMBER(5, 3),
    stac_item_url   VARCHAR2(512),
    CONSTRAINT uq_vf_sat_parcel_scene UNIQUE (parcel_id, scene_id)
);

-- 4. Prescrições VRA e inspeções de visão computacional (JSON nativo Oracle 23ai/19c)
CREATE TABLE vf_vra_prescriptions (
    id                   VARCHAR2(64) PRIMARY KEY,
    parcel_id            VARCHAR2(32) NOT NULL REFERENCES vf_parcels(id),
    priority_mode        VARCHAR2(24) NOT NULL,
    optimizer_elapsed_us NUMBER(12)   NOT NULL,
    prescription_json    CLOB         NOT NULL CHECK (prescription_json IS JSON),
    created_at           TIMESTAMP WITH TIME ZONE DEFAULT SYSTIMESTAMP NOT NULL
);

-- 4b. Cache sazonal de Horas de Frio & Dormência (Maio–Setembro · Open-Meteo Archive)
CREATE TABLE vf_season_chill_cache (
    cache_key    VARCHAR2(128) PRIMARY KEY,
    season_year  NUMBER(4)     NOT NULL,
    lat          NUMBER(9, 5)  NOT NULL,
    lon          NUMBER(9, 5)  NOT NULL,
    start_date   DATE          NOT NULL,
    end_date     DATE          NOT NULL,
    data_origin  VARCHAR2(32)  NOT NULL,
    source_label VARCHAR2(200) NOT NULL,
    is_synthetic NUMBER(1)     DEFAULT 0 NOT NULL,
    hours_count  NUMBER(6)     NOT NULL,
    series_json  CLOB          NOT NULL CHECK (series_json IS JSON),
    cached_at    TIMESTAMP WITH TIME ZONE DEFAULT SYSTIMESTAMP NOT NULL
);

-- 4c. Multi-Propriedade, Chaves IoT (SHA-256) e Trilha de Auditoria (v5.3)
CREATE TABLE vf_properties (
    id             VARCHAR2(64)  PRIMARY KEY,
    code           VARCHAR2(32)  NOT NULL UNIQUE,
    name           VARCHAR2(140) NOT NULL,
    region         VARCHAR2(80)  NOT NULL,
    municipality   VARCHAR2(80)  NOT NULL,
    state_code     CHAR(2)       NOT NULL,
    altitude_avg_m NUMBER(6)     NOT NULL,
    center_lat     NUMBER(9, 5)  NOT NULL,
    center_lon     NUMBER(9, 5)  NOT NULL,
    total_area_ha  NUMBER(10, 2) NOT NULL,
    owner_name     VARCHAR2(120) NOT NULL,
    car_code       VARCHAR2(80),
    created_at     TIMESTAMP WITH TIME ZONE DEFAULT SYSTIMESTAMP NOT NULL,
    updated_at     TIMESTAMP WITH TIME ZONE DEFAULT SYSTIMESTAMP NOT NULL
);

CREATE TABLE vf_api_keys (
    id           NUMBER GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name         VARCHAR2(120) NOT NULL,
    station_id   VARCHAR2(64)  NOT NULL,
    property_id  VARCHAR2(64)  NOT NULL REFERENCES vf_properties(id),
    parcel_id    VARCHAR2(32)  REFERENCES vf_parcels(id),
    key_prefix   VARCHAR2(24)  NOT NULL,
    key_hash     CHAR(64)      NOT NULL UNIQUE,
    scopes       VARCHAR2(128) DEFAULT 'iot:write,lorawan:write' NOT NULL,
    created_by   VARCHAR2(120) NOT NULL,
    created_at   TIMESTAMP WITH TIME ZONE DEFAULT SYSTIMESTAMP NOT NULL,
    last_used_at TIMESTAMP WITH TIME ZONE,
    usage_count  NUMBER(12)    DEFAULT 0 NOT NULL,
    expires_at   TIMESTAMP WITH TIME ZONE,
    revoked      NUMBER(1)     DEFAULT 0 NOT NULL,
    revoked_at   TIMESTAMP WITH TIME ZONE,
    revoked_by   VARCHAR2(120)
);

CREATE TABLE vf_audit_logs (
    id            NUMBER GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    occurred_at   TIMESTAMP WITH TIME ZONE DEFAULT SYSTIMESTAMP NOT NULL,
    actor_email   VARCHAR2(120) NOT NULL,
    actor_role    VARCHAR2(32)  NOT NULL,
    method        VARCHAR2(16)  NOT NULL,
    path          VARCHAR2(256) NOT NULL,
    action        VARCHAR2(64)  NOT NULL,
    resource_type VARCHAR2(48)  NOT NULL,
    resource_id   VARCHAR2(128) NOT NULL,
    status_code   NUMBER(4)     NOT NULL,
    client_ip     VARCHAR2(64)  NOT NULL,
    summary       VARCHAR2(500) NOT NULL,
    metadata_json CLOB          DEFAULT '{}' NOT NULL CHECK (metadata_json IS JSON),
    entry_hash    CHAR(64)      NOT NULL
);

-- 4d. Controle de Migrações Dual-Backend (v5.4)
CREATE TABLE vf_schema_migrations (
    version          VARCHAR2(32)  PRIMARY KEY,
    filename         VARCHAR2(128) NOT NULL,
    checksum_sha256  CHAR(64)      NOT NULL,
    statements_count NUMBER(6)     NOT NULL,
    applied_at       TIMESTAMP WITH TIME ZONE DEFAULT SYSTIMESTAMP NOT NULL
);

-- 4e. Planos Agronômicos de Calda & Janelas Antideriva 72h (v5.5)
CREATE TABLE vf_spray_plans (
    id                       NUMBER GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    parcel_id                VARCHAR2(32)  NOT NULL REFERENCES vf_parcels(id),
    created_by               VARCHAR2(120) NOT NULL,
    created_at               TIMESTAMP WITH TIME ZONE DEFAULT SYSTIMESTAMP NOT NULL,
    volume_mode              VARCHAR2(24)  NOT NULL,
    area_ha                  NUMBER(10, 3) NOT NULL,
    gross_mix_volume_l       NUMBER(12, 2) NOT NULL,
    tank_capacity_l          NUMBER(10, 2) NOT NULL,
    total_tanks_count        NUMBER(6)     NOT NULL,
    total_operation_hours    NUMBER(8, 2)  NOT NULL,
    total_cost_brl           NUMBER(12, 2) DEFAULT 0 NOT NULL,
    max_phi_days             NUMBER(4)     DEFAULT 0 NOT NULL,
    operational_verdict      VARCHAR2(48)  NOT NULL,
    recommended_window_start VARCHAR2(40),
    recommended_window_end   VARCHAR2(40),
    notes                    VARCHAR2(500),
    plan_json                CLOB          NOT NULL CHECK (plan_json IS JSON)
);

-- 4f. Nós Hardware Edge LoRaWAN AU915 & Gateways MQTT Locais (v5.6)
CREATE TABLE vf_edge_nodes (
    device_id              VARCHAR2(80)  PRIMARY KEY,
    parcel_id              VARCHAR2(32)  NOT NULL REFERENCES vf_parcels(id),
    gateway_id             VARCHAR2(80)  DEFAULT 'gw-fazenda-vacaria-01' NOT NULL,
    protocol               VARCHAR2(32)  DEFAULT 'lorawan_au915' NOT NULL,
    dev_eui                VARCHAR2(32)  DEFAULT '' NOT NULL,
    sub_band               VARCHAR2(24)  DEFAULT 'AU915-SB2' NOT NULL,
    spreading_factor       NUMBER(2),
    frequency_mhz          NUMBER(7, 3),
    last_rssi_dbm          NUMBER(4),
    last_snr_db            NUMBER(5, 2),
    link_quality           VARCHAR2(24)  DEFAULT 'desconhecido' NOT NULL,
    battery_v              NUMBER(4, 2),
    packets_total          NUMBER(12)    DEFAULT 1 NOT NULL,
    buffered_replays_total NUMBER(12)    DEFAULT 0 NOT NULL,
    last_payload_b64       VARCHAR2(128) DEFAULT '' NOT NULL,
    last_seen_at           TIMESTAMP WITH TIME ZONE DEFAULT SYSTIMESTAMP NOT NULL,
    created_at             TIMESTAMP WITH TIME ZONE DEFAULT SYSTIMESTAMP NOT NULL
);

-- 5. Tabela e Job Anti-Inatividade (OCI Always Free pausa ADB após 7 dias sem SQL)
CREATE TABLE vf_oci_heartbeat (
    heartbeat_id   NUMBER PRIMARY KEY,
    last_ping_utc  TIMESTAMP WITH TIME ZONE NOT NULL,
    ping_count     NUMBER DEFAULT 1 NOT NULL
);

MERGE INTO vf_oci_heartbeat t
USING (SELECT 1 AS heartbeat_id FROM DUAL) s
ON (t.heartbeat_id = s.heartbeat_id)
WHEN NOT MATCHED THEN
    INSERT (heartbeat_id, last_ping_utc, ping_count)
    VALUES (1, SYSTIMESTAMP AT TIME ZONE 'UTC', 1);

COMMIT;

BEGIN
    DBMS_SCHEDULER.CREATE_JOB (
        job_name        => 'VF_KEEPALIVE_OCI_ADB_JOB',
        job_type        => 'PLSQL_BLOCK',
        job_action      => 'BEGIN
                              UPDATE vf_oci_heartbeat
                                 SET last_ping_utc = SYSTIMESTAMP AT TIME ZONE ''UTC'',
                                     ping_count    = ping_count + 1
                               WHERE heartbeat_id  = 1;
                              COMMIT;
                            END;',
        start_date      => SYSTIMESTAMP,
        repeat_interval => 'FREQ=DAILY;INTERVAL=3;BYHOUR=6;BYMINUTE=0;BYSECOND=0',
        enabled         => TRUE,
        auto_drop       => FALSE,
        comments        => 'Heartbeat a cada 3 dias para impedir auto-stop de 7 dias na OCI Autonomous Database Always Free.'
    );
END;
/
