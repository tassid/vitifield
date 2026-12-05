#!/usr/bin/env python3
"""
VitiField Pro v6.0 — Ponte MQTT-para-HTTP com Buffer Offline SQLite (Farm Edge Bridge)

Conecta gateways LoRaWAN locais (ChirpStack v4, TTN v3 ou brokers Mosquitto de fazenda)
ao backend nativo Rust `vitifield-rs` (`POST /api/v1/iot/edge/batch`), mantendo persistência
store-and-forward em SQLite WAL quando a internet rural cai.

Recursos de engenharia de produção:
  1. Codificador/decodificador binário de 10 bytes AU915 bit-a-bit idêntico a
     `src/services/lorawan.rs` e `firmware/esp32_lorawan_node/esp32_lorawan_node.ino`.
  2. Parser automático para ChirpStack v4 (`application/+/device/+/event/up`),
     TTN v3 (`v3/+/devices/+/up`) e JSON direto (`vitifield/+/telemetry`).
  3. Spool local SQLite WAL (`bridge_spool.db`) com idempotência por `event_id`,
     backoff exponencial com jitter, marcação `buffered_offline=true` em replays
     e quarentena (`dead_letter`) para erros HTTP 4xx permanentes.
  4. Cliente MQTT híbrido: usa `paho-mqtt` quando instalado ou cliente MQTT 3.1.1
     nativo em biblioteca padrão Python (zero dependências externas obrigatórias).
  5. Servidor local de saúde e métricas Prometheus (`:8091/health` e `:8091/metrics`).
  6. Modos CLI: daemon contínuo, `--self-test`, `--flush-once` e `--simulate-burst N`.
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import http.server
import json
import logging
import os
import random
import signal
import socket
import sqlite3
import struct
import sys
import threading
import time
import urllib.error
import urllib.request
from dataclasses import dataclass
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Callable, Dict, List, Optional, Tuple

BRIDGE_VERSION = "vitifield-mqtt-bridge/6.0.0"

logging.basicConfig(
    level=os.environ.get("BRIDGE_LOG_LEVEL", "INFO").upper(),
    format="%(asctime)s [%(levelname)s] %(name)s: %(message)s",
)
LOGGER = logging.getLogger("vitifield.edge.bridge")


# =============================================================================
# 1. CODEC BINÁRIO 10 BYTES AU915 (BIT-EXATO COM RUST & FIRMWARE C++)
# =============================================================================

def encode_compact_10b_bytes(
    temp_c: float,
    rh_pct: float,
    soil_pct: float,
    leaf_wet_hours: float,
    rain_mm: float,
    battery_v: Optional[float] = None,
) -> bytes:
    """Codifica grandezas meteorológicas em 10 bytes Big-Endian (+2B bateria opcional)."""
    t_raw = max(-32768, min(32767, int(round(temp_c * 100.0))))
    rh_raw = max(0, min(65535, int(round(rh_pct * 100.0))))
    soil_raw = max(0, min(65535, int(round(soil_pct * 100.0))))
    lw_min = max(0, min(65535, int(round(leaf_wet_hours * 60.0))))
    rain_raw = max(0, min(65535, int(round(rain_mm * 100.0))))
    frame = struct.pack(">hHHHH", t_raw, rh_raw, soil_raw, lw_min, rain_raw)
    if battery_v is not None:
        batt_mv = max(0, min(65535, int(round(battery_v * 1000.0))))
        frame += struct.pack(">H", batt_mv)
    return frame


def encode_compact_10b(
    temp_c: float,
    rh_pct: float,
    soil_pct: float,
    leaf_wet_hours: float,
    rain_mm: float,
    battery_v: Optional[float] = None,
) -> str:
    return base64.b64encode(
        encode_compact_10b_bytes(temp_c, rh_pct, soil_pct, leaf_wet_hours, rain_mm, battery_v)
    ).decode("ascii")


def decode_compact_10b_bytes(raw: bytes) -> Dict[str, Any]:
    """Decodifica 10 (ou 12) bytes Big-Endian com paridade bit-a-bit ao motor Rust."""
    if len(raw) < 10:
        raise ValueError(f"Payload binário requer >= 10 bytes (recebido {len(raw)} bytes).")
    t_raw, rh_raw, soil_raw, lw_min, rain_raw = struct.unpack(">hHHHH", raw[:10])
    out: Dict[str, Any] = {
        "temperature_c": round(t_raw / 100.0, 2),
        "relative_humidity_pct": round(min(100.0, max(0.0, rh_raw / 100.0)), 2),
        "soil_moisture_pct": round(min(100.0, max(0.0, soil_raw / 100.0)), 2),
        "leaf_wetness_hours": round(lw_min / 60.0, 2),
        "precipitation_mm": round(rain_raw / 100.0, 2),
    }
    if len(raw) >= 12:
        batt_mv = struct.unpack(">H", raw[10:12])[0]
        if 2500 <= batt_mv <= 5500:
            out["battery_v"] = round(batt_mv / 1000.0, 2)
    return out


# =============================================================================
# 2. NORMALIZADOR DE MENSAGENS MQTT (CHIRPSTACK v4, TTN v3, JSON DIRETO)
# =============================================================================

def infer_parcel_id(device_id: str, topic: str, default_parcel: str) -> str:
    combined = f"{device_id} {topic}".lower()
    for pid in ("p1", "p2", "p3", "p4", "p5"):
        if f"/{pid}/" in combined or f"-{pid}" in combined or f"_{pid}" in combined or combined.endswith(pid):
            return pid
    return default_parcel


def normalize_mqtt_message(
    topic: str,
    payload_bytes: bytes,
    default_gateway_id: str,
    default_parcel_id: str,
) -> Dict[str, Any]:
    """Transforma qualquer frame MQTT rural em um item compatível com POST /api/v1/iot/edge/batch."""
    now_iso = datetime.now(timezone.utc).isoformat().replace("+00:00", "Z")
    digest = hashlib.sha256(
        f"{topic}|{now_iso}|{len(payload_bytes)}|".encode("utf-8") + payload_bytes
    ).hexdigest()[:20]
    event_id = f"ev-{digest}"

    # Caso 1: payload binário puro de 10/12 bytes enviado em tópico dedicado
    text: Optional[str] = None
    try:
        text = payload_bytes.decode("utf-8").strip()
    except UnicodeDecodeError:
        text = None

    if text is None or (not text.startswith("{") and len(payload_bytes) in (10, 12)):
        b64 = base64.b64encode(payload_bytes).decode("ascii")
        parts = [p for p in topic.split("/") if p]
        dev_id = parts[1] if len(parts) >= 2 else "lora-raw-node"
        parcel_id = infer_parcel_id(dev_id, topic, default_parcel_id)
        return {
            "event_id": event_id,
            "device_id": dev_id,
            "parcel_id": parcel_id,
            "gateway_id": default_gateway_id,
            "protocol": "lorawan_au915",
            "recorded_at": now_iso,
            "frm_payload": b64,
        }

    obj = json.loads(text)
    if not isinstance(obj, dict):
        raise ValueError("Mensagem MQTT JSON deve ser um objeto.")

    # Caso 2: ChirpStack v4 (`deviceInfo` + `data` ou `object`)
    if "deviceInfo" in obj or "rxInfo" in obj:
        dev_info = obj.get("deviceInfo") or {}
        dev_id = str(dev_info.get("deviceName") or dev_info.get("devEui") or "chirpstack-node")
        tags = dev_info.get("tags") if isinstance(dev_info.get("tags"), dict) else {}
        parcel_id = str(tags.get("parcel_id") or obj.get("parcel_id") or infer_parcel_id(dev_id, topic, default_parcel_id))
        item: Dict[str, Any] = {
            "event_id": event_id,
            "device_id": dev_id,
            "dev_eui": dev_info.get("devEui"),
            "parcel_id": parcel_id,
            "gateway_id": default_gateway_id,
            "protocol": "lorawan_au915",
            "recorded_at": obj.get("time") or now_iso,
            "deviceInfo": dev_info,
        }
        if "data" in obj:
            item["data"] = obj["data"]
        if "object" in obj:
            item["object"] = obj["object"]
        if "rxInfo" in obj:
            item["rxInfo"] = obj["rxInfo"]
        if "txInfo" in obj:
            item["txInfo"] = obj["txInfo"]
        return item

    # Caso 3: The Things Network v3 (`end_device_ids` + `uplink_message`)
    if "end_device_ids" in obj and "uplink_message" in obj:
        ed = obj.get("end_device_ids") or {}
        dev_id = str(ed.get("device_id") or "ttn-node")
        parcel_id = str(obj.get("parcel_id") or infer_parcel_id(dev_id, topic, default_parcel_id))
        return {
            "event_id": event_id,
            "device_id": dev_id,
            "dev_eui": ed.get("dev_eui"),
            "parcel_id": parcel_id,
            "gateway_id": default_gateway_id,
            "protocol": "lorawan_au915",
            "recorded_at": obj.get("received_at") or now_iso,
            "end_device_ids": ed,
            "uplink_message": obj["uplink_message"],
        }

    # Caso 4: JSON direto (estruturado ou com `frm_payload`/`hex_payload`)
    dev_id = str(obj.get("device_id") or obj.get("station_id") or "mqtt-node-01")
    parcel_id = str(obj.get("parcel_id") or infer_parcel_id(dev_id, topic, default_parcel_id))
    item = dict(obj)
    item.setdefault("event_id", event_id)
    item.setdefault("device_id", dev_id)
    item.setdefault("parcel_id", parcel_id)
    item.setdefault("gateway_id", default_gateway_id)
    item.setdefault("protocol", "lorawan_au915" if ("frm_payload" in obj or "hex_payload" in obj) else "mqtt_bridge")
    item.setdefault("recorded_at", now_iso)
    return item


# =============================================================================
# 3. SPOOL OFFLINE PERSISTENTE EM SQLITE WAL (STORE-AND-FORWARD)
# =============================================================================

class BridgeSpool:
    """Fila persistente SQLite WAL para fazendas com quedas de internet."""

    def __init__(self, db_path: str) -> None:
        self.db_path = db_path
        Path(db_path).parent.mkdir(parents=True, exist_ok=True)
        self._lock = threading.Lock()
        self._conn = sqlite3.connect(db_path, check_same_thread=False)
        self._conn.execute("PRAGMA journal_mode=WAL;")
        self._conn.execute("PRAGMA synchronous=NORMAL;")
        self._conn.execute(
            """
            CREATE TABLE IF NOT EXISTS spool_queue (
                id            INTEGER PRIMARY KEY AUTOINCREMENT,
                event_id      TEXT UNIQUE NOT NULL,
                topic         TEXT NOT NULL,
                payload_json  TEXT NOT NULL,
                queued_at     TEXT NOT NULL,
                attempts      INTEGER NOT NULL DEFAULT 0,
                next_retry_ts REAL NOT NULL DEFAULT 0,
                status        TEXT NOT NULL DEFAULT 'pending',
                last_error    TEXT NOT NULL DEFAULT ''
            );
            """
        )
        self._conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_spool_status_retry ON spool_queue (status, next_retry_ts, id);"
        )
        self._conn.commit()

    def close(self) -> None:
        with self._lock:
            self._conn.close()

    def enqueue(self, topic: str, item: Dict[str, Any]) -> bool:
        event_id = str(item.get("event_id") or f"ev-{time.time_ns()}")
        queued_at = datetime.now(timezone.utc).isoformat().replace("+00:00", "Z")
        payload_json = json.dumps(item, ensure_ascii=False, separators=(",", ":"))
        with self._lock:
            try:
                self._conn.execute(
                    """
                    INSERT INTO spool_queue (event_id, topic, payload_json, queued_at, attempts, next_retry_ts, status)
                    VALUES (?, ?, ?, ?, 0, 0, 'pending')
                    """,
                    (event_id, topic, payload_json, queued_at),
                )
                self._conn.commit()
                return True
            except sqlite3.IntegrityError:
                return False

    def fetch_due(self, limit: int = 50) -> List[Tuple[int, str, Dict[str, Any], int, str]]:
        now_ts = time.time()
        with self._lock:
            rows = self._conn.execute(
                """
                SELECT id, event_id, payload_json, attempts, queued_at
                FROM spool_queue
                WHERE status = 'pending' AND next_retry_ts <= ?
                ORDER BY id ASC
                LIMIT ?
                """,
                (now_ts, limit),
            ).fetchall()
        result: List[Tuple[int, str, Dict[str, Any], int, str]] = []
        for row_id, event_id, payload_json, attempts, queued_at in rows:
            result.append((row_id, event_id, json.loads(payload_json), attempts, queued_at))
        return result

    def mark_sent(self, row_ids: List[int]) -> None:
        if not row_ids:
            return
        placeholders = ",".join("?" for _ in row_ids)
        with self._lock:
            self._conn.execute(f"DELETE FROM spool_queue WHERE id IN ({placeholders})", row_ids)
            self._conn.commit()

    def mark_dead_letter(self, row_id: int, error_msg: str) -> None:
        with self._lock:
            self._conn.execute(
                "UPDATE spool_queue SET status = 'dead_letter', attempts = attempts + 1, last_error = ? WHERE id = ?",
                (error_msg[:500], row_id),
            )
            self._conn.commit()

    def schedule_retry(self, row_ids: List[int], error_msg: str, base_backoff_s: float = 5.0, max_backoff_s: float = 300.0) -> None:
        if not row_ids:
            return
        now_ts = time.time()
        with self._lock:
            for row_id in row_ids:
                row = self._conn.execute("SELECT attempts FROM spool_queue WHERE id = ?", (row_id,)).fetchone()
                attempts = (row[0] if row else 0) + 1
                delay = min(max_backoff_s, base_backoff_s * (2 ** min(attempts - 1, 6)))
                delay += random.uniform(0.0, min(3.0, delay * 0.2))
                self._conn.execute(
                    "UPDATE spool_queue SET attempts = ?, next_retry_ts = ?, last_error = ? WHERE id = ?",
                    (attempts, now_ts + delay, error_msg[:500], row_id),
                )
            self._conn.commit()

    def stats(self) -> Dict[str, int]:
        with self._lock:
            pending = self._conn.execute("SELECT COUNT(*) FROM spool_queue WHERE status = 'pending'").fetchone()[0]
            dead = self._conn.execute("SELECT COUNT(*) FROM spool_queue WHERE status = 'dead_letter'").fetchone()[0]
        return {"pending": int(pending), "dead_letter": int(dead)}


# =============================================================================
# 4. CONFIGURAÇÃO E CLIENTE HTTP DE FLUSH EM LOTE
# =============================================================================

@dataclass
class BridgeConfig:
    mqtt_host: str = "127.0.0.1"
    mqtt_port: int = 1883
    mqtt_username: str = ""
    mqtt_password: str = ""
    mqtt_topics: Tuple[str, ...] = (
        "application/+/device/+/event/up",
        "v3/+/devices/+/up",
        "vitifield/+/telemetry",
    )
    vitifield_base_url: str = "http://127.0.0.1:8080"
    vitifield_api_key: str = "vf_iot_demo_key_2026"
    gateway_id: str = "gw-fazenda-vacaria-01"
    default_parcel_id: str = "p1"
    spool_db_path: str = "./bridge_spool.db"
    flush_interval_sec: float = 5.0
    batch_max: int = 50
    http_timeout_sec: float = 10.0
    health_port: int = 8091

    @classmethod
    def from_env(cls) -> "BridgeConfig":
        raw_topics = os.environ.get(
            "MQTT_TOPICS",
            "application/+/device/+/event/up,v3/+/devices/+/up,vitifield/+/telemetry",
        )
        topics = tuple(t.strip() for t in raw_topics.split(",") if t.strip())
        return cls(
            mqtt_host=os.environ.get("MQTT_BROKER_HOST", "127.0.0.1"),
            mqtt_port=int(os.environ.get("MQTT_BROKER_PORT", "1883")),
            mqtt_username=os.environ.get("MQTT_USERNAME", ""),
            mqtt_password=os.environ.get("MQTT_PASSWORD", ""),
            mqtt_topics=topics,
            vitifield_base_url=os.environ.get("VITIFIELD_BASE_URL", "http://127.0.0.1:8080").rstrip("/"),
            vitifield_api_key=os.environ.get("VITIFIELD_API_KEY", "vf_iot_demo_key_2026"),
            gateway_id=os.environ.get("VITIFIELD_GATEWAY_ID", "gw-fazenda-vacaria-01"),
            default_parcel_id=os.environ.get("VITIFIELD_DEFAULT_PARCEL", "p1"),
            spool_db_path=os.environ.get("BRIDGE_SPOOL_DB", "./bridge_spool.db"),
            flush_interval_sec=float(os.environ.get("BRIDGE_FLUSH_INTERVAL_SEC", "5.0")),
            batch_max=max(1, min(200, int(os.environ.get("BRIDGE_BATCH_MAX", "50")))),
            http_timeout_sec=float(os.environ.get("BRIDGE_HTTP_TIMEOUT_SEC", "10.0")),
            health_port=int(os.environ.get("BRIDGE_HEALTH_PORT", "8091")),
        )


class BridgeMetrics:
    def __init__(self) -> None:
        self.started_at = time.time()
        self.mqtt_messages_received = 0
        self.http_batches_sent = 0
        self.http_items_accepted = 0
        self.http_items_rejected = 0
        self.http_flush_errors = 0
        self.last_flush_ok_at: Optional[str] = None
        self.last_error: str = ""
        self.mqtt_connected = False


def flush_spool_once(cfg: BridgeConfig, spool: BridgeSpool, metrics: BridgeMetrics) -> Dict[str, Any]:
    """Drena até `cfg.batch_max` itens pendentes do spool SQLite para POST /api/v1/iot/edge/batch."""
    due = spool.fetch_due(cfg.batch_max)
    if not due:
        return {"flushed": 0, "accepted": 0, "rejected": 0, "status": "empty"}

    items: List[Dict[str, Any]] = []
    row_by_event: Dict[str, int] = {}
    all_row_ids: List[int] = []

    for row_id, event_id, item, attempts, _queued_at in due:
        enriched = dict(item)
        # Se já houve tentativa anterior, sinaliza replay de buffer offline para o backend Rust
        if attempts > 0:
            enriched["buffered_offline"] = True
        items.append(enriched)
        row_by_event[event_id] = row_id
        all_row_ids.append(row_id)

    body = json.dumps(
        {
            "gateway_id": cfg.gateway_id,
            "bridge_version": BRIDGE_VERSION,
            "items": items,
        },
        ensure_ascii=False,
    ).encode("utf-8")

    url = f"{cfg.vitifield_base_url}/api/v1/iot/edge/batch"
    req = urllib.request.Request(
        url,
        data=body,
        method="POST",
        headers={
            "Content-Type": "application/json",
            "X-API-Key": cfg.vitifield_api_key,
            "User-Agent": BRIDGE_VERSION,
        },
    )

    try:
        with urllib.request.urlopen(req, timeout=cfg.http_timeout_sec) as resp:
            status = resp.status
            resp_json = json.loads(resp.read().decode("utf-8"))
    except urllib.error.HTTPError as exc:
        err_body = exc.read().decode("utf-8", errors="replace")
        metrics.http_flush_errors += 1
        metrics.last_error = f"HTTP {exc.code}: {err_body[:200]}"
        if 400 <= exc.code < 500 and exc.code not in (408, 429):
            # Se retornou JSON detalhado de rejeição por item, move itens inválidos para dead_letter
            try:
                parsed = json.loads(err_body)
                if isinstance(parsed.get("results"), list):
                    for r in parsed["results"]:
                        ev = r.get("event_id")
                        if ev in row_by_event:
                            spool.mark_dead_letter(row_by_event[ev], str(r.get("error") or err_body))
                    return {"flushed": len(due), "accepted": 0, "rejected": len(due), "status": f"http_{exc.code}"}
            except Exception:
                pass
            # Erros de credencial (401/403) permanecem na fila com backoff para correção sem perda
            spool.schedule_retry(all_row_ids, metrics.last_error)
        else:
            spool.schedule_retry(all_row_ids, metrics.last_error)
        LOGGER.warning("Falha HTTP ao enviar lote (%d itens): %s", len(due), metrics.last_error)
        return {"flushed": 0, "accepted": 0, "rejected": 0, "status": "retry_scheduled", "error": metrics.last_error}
    except Exception as exc:
        metrics.http_flush_errors += 1
        metrics.last_error = f"{type(exc).__name__}: {exc}"
        spool.schedule_retry(all_row_ids, metrics.last_error)
        LOGGER.warning("Servidor indisponível; %d itens preservados no spool SQLite (%s)", len(due), metrics.last_error)
        return {"flushed": 0, "accepted": 0, "rejected": 0, "status": "offline_spooled", "error": metrics.last_error}

    sent_ids: List[int] = []
    accepted = 0
    rejected = 0
    for idx, res in enumerate(resp_json.get("results") or []):
        row_id = row_by_event.get(res.get("event_id")) if res.get("event_id") else all_row_ids[idx]
        if res.get("status") == "accepted":
            sent_ids.append(row_id)
            accepted += 1
        else:
            spool.mark_dead_letter(row_id, str(res.get("error") or "Item rejeitado pelo backend"))
            rejected += 1

    spool.mark_sent(sent_ids)
    metrics.http_batches_sent += 1
    metrics.http_items_accepted += accepted
    metrics.http_items_rejected += rejected
    metrics.last_flush_ok_at = datetime.now(timezone.utc).isoformat().replace("+00:00", "Z")
    metrics.last_error = ""

    LOGGER.info(
        "Lote Edge sincronizado (HTTP %d): %d aceitos, %d rejeitados, %d alertas disparados.",
        status,
        accepted,
        rejected,
        int(resp_json.get("alerts_triggered_count") or 0),
    )
    return {
        "flushed": len(due),
        "accepted": accepted,
        "rejected": rejected,
        "alerts_triggered": int(resp_json.get("alerts_triggered_count") or 0),
        "status": "ok",
    }


# =============================================================================
# 5. CLIENTE MQTT 3.1.1 PURE-STDLIB (FALLBACK QUANDO PAHO-MQTT NÃO ESTÁ PRESENTE)
# =============================================================================

def _encode_mqtt_remaining_length(length: int) -> bytes:
    out = bytearray()
    while True:
        byte = length % 128
        length //= 128
        if length > 0:
            byte |= 0x80
        out.append(byte)
        if length == 0:
            break
    return bytes(out)


def _encode_mqtt_string(text: str) -> bytes:
    raw = text.encode("utf-8")
    return struct.pack("!H", len(raw)) + raw


def _read_exact(sock: socket.socket, n: int) -> bytes:
    buf = bytearray()
    while len(buf) < n:
        chunk = sock.recv(n - len(buf))
        if not chunk:
            raise ConnectionError("Conexão MQTT encerrada pelo broker.")
        buf.extend(chunk)
    return bytes(buf)


def _read_remaining_length(sock: socket.socket) -> int:
    multiplier = 1
    value = 0
    for _ in range(4):
        b = _read_exact(sock, 1)[0]
        value += (b & 0x7F) * multiplier
        if (b & 0x80) == 0:
            return value
        multiplier *= 128
    raise ValueError("MQTT Remaining Length malformado.")


class StdlibMqttClient:
    """Cliente MQTT 3.1.1 mínimo em biblioteca padrão (CONNECT, SUBSCRIBE, PUBLISH QoS 0/1, PING)."""

    def __init__(
        self,
        host: str,
        port: int,
        topics: Tuple[str, ...],
        on_message: Callable[[str, bytes], None],
        username: str = "",
        password: str = "",
        client_id: str = "vitifield-edge-bridge",
        keepalive: int = 30,
    ) -> None:
        self.host = host
        self.port = port
        self.topics = topics
        self.on_message = on_message
        self.username = username
        self.password = password
        self.client_id = client_id
        self.keepalive = keepalive

    def run_until(self, stop_event: threading.Event, metrics: BridgeMetrics) -> None:
        packet_id = 1
        while not stop_event.is_set():
            sock: Optional[socket.socket] = None
            try:
                sock = socket.create_connection((self.host, self.port), timeout=10.0)
                sock.settimeout(2.0)

                # CONNECT (MQTT 3.1.1)
                flags = 0x02  # Clean Session
                payload = _encode_mqtt_string(self.client_id)
                if self.username:
                    flags |= 0x80
                    payload += _encode_mqtt_string(self.username)
                if self.password:
                    flags |= 0x40
                    payload += _encode_mqtt_string(self.password)
                var_hdr = _encode_mqtt_string("MQTT") + bytes([0x04, flags]) + struct.pack("!H", self.keepalive)
                body = var_hdr + payload
                sock.sendall(bytes([0x10]) + _encode_mqtt_remaining_length(len(body)) + body)

                # CONNACK
                hdr = _read_exact(sock, 2)
                if hdr[0] != 0x20 or hdr[1] != 2:
                    raise ConnectionError("CONNACK inválido do broker MQTT.")
                connack = _read_exact(sock, 2)
                if connack[1] != 0:
                    raise ConnectionError(f"Broker MQTT recusou conexão (código {connack[1]}).")

                # SUBSCRIBE
                sub_payload = bytearray()
                for topic in self.topics:
                    sub_payload.extend(_encode_mqtt_string(topic))
                    sub_payload.append(0x01)  # QoS 1
                sub_body = struct.pack("!H", packet_id) + bytes(sub_payload)
                packet_id = (packet_id % 65535) + 1
                sock.sendall(bytes([0x82]) + _encode_mqtt_remaining_length(len(sub_body)) + sub_body)

                metrics.mqtt_connected = True
                LOGGER.info("Conectado ao broker MQTT %s:%d (stdlib 3.1.1), tópicos=%s", self.host, self.port, self.topics)

                last_ping = time.time()
                while not stop_event.is_set():
                    if time.time() - last_ping >= self.keepalive * 0.7:
                        sock.sendall(bytes([0xC0, 0x00]))  # PINGREQ
                        last_ping = time.time()
                    try:
                        first = sock.recv(1)
                    except socket.timeout:
                        continue
                    if not first:
                        raise ConnectionError("Broker MQTT fechou o socket.")
                    pkt_type = (first[0] >> 4) & 0x0F
                    qos = (first[0] >> 1) & 0x03
                    rem_len = _read_remaining_length(sock)
                    pkt_body = _read_exact(sock, rem_len) if rem_len > 0 else b""
                    if pkt_type == 3:  # PUBLISH
                        t_len = struct.unpack("!H", pkt_body[:2])[0]
                        topic = pkt_body[2 : 2 + t_len].decode("utf-8", errors="replace")
                        pos = 2 + t_len
                        if qos > 0:
                            pid = struct.unpack("!H", pkt_body[pos : pos + 2])[0]
                            pos += 2
                            if qos == 1:
                                sock.sendall(bytes([0x40, 0x02]) + struct.pack("!H", pid))  # PUBACK
                        self.on_message(topic, pkt_body[pos:])
            except Exception as exc:
                metrics.mqtt_connected = False
                LOGGER.warning("Conexão MQTT indisponível (%s). Reconectando em 5s...", exc)
                stop_event.wait(5.0)
            finally:
                metrics.mqtt_connected = False
                if sock is not None:
                    try:
                        sock.close()
                    except OSError:
                        pass


# =============================================================================
# 6. SERVIDOR LOCAL DE HEALTHCHECK & MÉTRICAS PROMETHEUS (:8091)
# =============================================================================

def start_health_server(cfg: BridgeConfig, spool: BridgeSpool, metrics: BridgeMetrics) -> Optional[http.server.ThreadingHTTPServer]:
    if cfg.health_port <= 0:
        return None

    class Handler(http.server.BaseHTTPRequestHandler):
        def log_message(self, format: str, *args: Any) -> None:
            return

        def do_GET(self) -> None:
            st = spool.stats()
            if self.path.startswith("/metrics"):
                body = (
                    "# HELP vitifield_bridge_spool_pending Mensagens aguardando sincronizacao HTTP.\n"
                    "# TYPE vitifield_bridge_spool_pending gauge\n"
                    f"vitifield_bridge_spool_pending {st['pending']}\n"
                    "# HELP vitifield_bridge_spool_dead_letter Mensagens em quarentena permanente.\n"
                    "# TYPE vitifield_bridge_spool_dead_letter gauge\n"
                    f"vitifield_bridge_spool_dead_letter {st['dead_letter']}\n"
                    "# HELP vitifield_bridge_mqtt_connected Estado da conexao MQTT (1=online, 0=offline).\n"
                    "# TYPE vitifield_bridge_mqtt_connected gauge\n"
                    f"vitifield_bridge_mqtt_connected {1 if metrics.mqtt_connected else 0}\n"
                    "# HELP vitifield_bridge_items_accepted_total Total de leituras aceitas pelo vitifield-rs.\n"
                    "# TYPE vitifield_bridge_items_accepted_total counter\n"
                    f"vitifield_bridge_items_accepted_total {metrics.http_items_accepted}\n"
                ).encode("utf-8")
                self.send_response(200)
                self.send_header("Content-Type", "text/plain; version=0.0.4; charset=utf-8")
                self.end_headers()
                self.wfile.write(body)
                return

            payload = json.dumps(
                {
                    "status": "ok",
                    "bridge_version": BRIDGE_VERSION,
                    "gateway_id": cfg.gateway_id,
                    "mqtt_broker": f"{cfg.mqtt_host}:{cfg.mqtt_port}",
                    "mqtt_connected": metrics.mqtt_connected,
                    "target_url": f"{cfg.vitifield_base_url}/api/v1/iot/edge/batch",
                    "spool": st,
                    "uptime_seconds": int(time.time() - metrics.started_at),
                    "mqtt_messages_received": metrics.mqtt_messages_received,
                    "http_batches_sent": metrics.http_batches_sent,
                    "http_items_accepted": metrics.http_items_accepted,
                    "http_items_rejected": metrics.http_items_rejected,
                    "http_flush_errors": metrics.http_flush_errors,
                    "last_flush_ok_at": metrics.last_flush_ok_at,
                    "last_error": metrics.last_error,
                },
                ensure_ascii=False,
            ).encode("utf-8")
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.end_headers()
            self.wfile.write(payload)

    srv = http.server.ThreadingHTTPServer(("0.0.0.0", cfg.health_port), Handler)
    t = threading.Thread(target=srv.serve_forever, daemon=True)
    t.start()
    LOGGER.info("Health/Metrics local ativo em http://0.0.0.0:%d/health", cfg.health_port)
    return srv


# =============================================================================
# 7. SELF-TEST & SIMULADOR DE RAJADA OFFLINE PARA COMISSIONAMENTO
# =============================================================================

def run_self_test() -> int:
    """Valida paridade bit-a-bit do codec 10B, parsers ChirpStack/TTN e spool SQLite WAL."""
    raw = encode_compact_10b_bytes(-0.65, 95.5, 20.5, 8.5, 11.25)
    assert raw.hex().upper() == "FFBF254E080201FE0465", f"Hex inesperado: {raw.hex().upper()}"
    b64 = base64.b64encode(raw).decode("ascii")
    assert b64 == "/78lTggCAf4EZQ==", f"Base64 inesperado: {b64}"
    dec = decode_compact_10b_bytes(raw)
    assert dec == {
        "temperature_c": -0.65,
        "relative_humidity_pct": 95.5,
        "soil_moisture_pct": 20.5,
        "leaf_wetness_hours": 8.5,
        "precipitation_mm": 11.25,
    }, f"Decodificação divergente: {dec}"

    # Extensão opcional 12B com bateria 3,94 V
    raw12 = encode_compact_10b_bytes(1.15, 92.0, 44.0, 5.5, 2.25, battery_v=3.94)
    dec12 = decode_compact_10b_bytes(raw12)
    assert dec12["battery_v"] == 3.94

    # Parser ChirpStack v4
    cs_msg = json.dumps(
        {
            "deviceInfo": {"deviceName": "lora-au915-p4-gala", "devEui": "70B3D57ED0060004", "tags": {"parcel_id": "p4"}},
            "data": base64.b64encode(raw12).decode("ascii"),
            "rxInfo": [{"gatewayId": "gw-vacaria-01", "rssi": -98, "snr": 5.5}],
            "txInfo": {"frequency": 917200000, "modulation": {"lora": {"spreadingFactor": 9}}},
        }
    ).encode("utf-8")
    norm_cs = normalize_mqtt_message("application/1/device/70B3D57ED0060004/event/up", cs_msg, "gw-vacaria-01", "p1")
    assert norm_cs["parcel_id"] == "p4"
    assert norm_cs["data"] == base64.b64encode(raw12).decode("ascii")

    # Teste de spool SQLite temporário
    tmp_db = Path(os.environ.get("TEMP", ".")) / f"vitifield_bridge_selftest_{os.getpid()}.db"
    try:
        sp = BridgeSpool(str(tmp_db))
        assert sp.enqueue("application/1/device/70B3D57ED0060004/event/up", norm_cs) is True
        assert sp.enqueue("application/1/device/70B3D57ED0060004/event/up", norm_cs) is False  # Idempotência
        assert sp.stats()["pending"] == 1
        due = sp.fetch_due(10)
        assert len(due) == 1
        sp.mark_sent([due[0][0]])
        assert sp.stats()["pending"] == 0
        sp.close()
    finally:
        for suffix in ("", "-wal", "-shm"):
            p = Path(f"{tmp_db}{suffix}")
            if p.exists():
                p.unlink()

    print(
        json.dumps(
            {
                "self_test": "ok",
                "bridge_version": BRIDGE_VERSION,
                "canonical_10b_hex": raw.hex().upper(),
                "canonical_10b_base64": b64,
                "chirpstack_v4_parser": "ok",
                "sqlite_wal_spool": "ok",
            },
            ensure_ascii=False,
        )
    )
    return 0


def simulate_offline_burst(cfg: BridgeConfig, count: int) -> int:
    """Enfileira `count` pacotes realistas (AU915 10B/12B + ChirpStack v4) no spool e drena para o servidor."""
    spool = BridgeSpool(cfg.spool_db_path)
    metrics = BridgeMetrics()
    samples = [
        ("p1", "lora-au915-p1-chardonnay", -0.65, 95.5, 20.5, 8.5, 11.25, -93, 7.2, 4.04),
        ("p3", "lora-au915-p3-syrah", 16.8, 91.0, 31.4, 9.25, 12.5, -104, 2.5, 3.88),
        ("p4", "lora-au915-p4-gala", 12.4, 88.5, 42.0, 6.5, 4.75, -110, -1.2, 3.79),
    ]
    for i in range(count):
        pid, dev, t, rh, soil, lw, rain, rssi, snr, batt = samples[i % len(samples)]
        b64 = encode_compact_10b(t, rh, soil, lw, rain, battery_v=batt)
        item = {
            "event_id": f"sim-{int(time.time() * 1000)}-{i}",
            "device_id": dev,
            "dev_eui": f"70B3D57ED00600{i + 1:02X}",
            "parcel_id": pid,
            "gateway_id": cfg.gateway_id,
            "protocol": "lorawan_au915",
            "frm_payload": b64,
            "rssi_dbm": rssi,
            "snr_db": snr,
            "spreading_factor": 9,
            "frequency_mhz": 916.8 + (i % 8) * 0.2,
            "battery_v": batt,
            "buffered_offline": True,
            "recorded_at": datetime.now(timezone.utc).isoformat().replace("+00:00", "Z"),
        }
        spool.enqueue(f"vitifield/{pid}/telemetry", item)

    res = flush_spool_once(cfg, spool, metrics)
    st = spool.stats()
    spool.close()
    print(json.dumps({"simulate_burst": count, "flush": res, "spool_after": st}, ensure_ascii=False))
    return 0 if res.get("status") == "ok" else 1


def run_daemon(cfg: BridgeConfig) -> int:
    spool = BridgeSpool(cfg.spool_db_path)
    metrics = BridgeMetrics()
    stop_event = threading.Event()

    def _sig(_signum: int, _frame: Any) -> None:
        stop_event.set()

    signal.signal(signal.SIGINT, _sig)
    if hasattr(signal, "SIGTERM"):
        signal.signal(signal.SIGTERM, _sig)

    health_srv = start_health_server(cfg, spool, metrics)

    def handle_mqtt(topic: str, payload: bytes) -> None:
        metrics.mqtt_messages_received += 1
        try:
            item = normalize_mqtt_message(topic, payload, cfg.gateway_id, cfg.default_parcel_id)
            spool.enqueue(topic, item)
        except Exception as exc:
            LOGGER.error("Mensagem MQTT inválida em '%s': %s", topic, exc)

    def flush_loop() -> None:
        while not stop_event.is_set():
            try:
                flush_spool_once(cfg, spool, metrics)
            except Exception as exc:
                LOGGER.error("Erro inesperado no loop de flush: %s", exc)
            stop_event.wait(cfg.flush_interval_sec)

    flush_thread = threading.Thread(target=flush_loop, daemon=True)
    flush_thread.start()

    try:
        # Tenta usar paho-mqtt se instalado; caso contrário usa cliente MQTT 3.1.1 pure-stdlib
        try:
            import paho.mqtt.client as paho_mqtt  # type: ignore

            client = paho_mqtt.Client(client_id=f"vitifield-bridge-{cfg.gateway_id}")
            if cfg.mqtt_username:
                client.username_pw_set(cfg.mqtt_username, cfg.mqtt_password)

            def _on_connect(cl: Any, _ud: Any, _fl: Any, rc: int) -> None:
                metrics.mqtt_connected = rc == 0
                if rc == 0:
                    for topic in cfg.mqtt_topics:
                        cl.subscribe(topic, qos=1)
                    LOGGER.info("Conectado ao broker MQTT via paho-mqtt (%s:%d)", cfg.mqtt_host, cfg.mqtt_port)

            def _on_disconnect(_cl: Any, _ud: Any, _rc: int) -> None:
                metrics.mqtt_connected = False

            def _on_msg(_cl: Any, _ud: Any, msg: Any) -> None:
                handle_mqtt(msg.topic, msg.payload)

            client.on_connect = _on_connect
            client.on_disconnect = _on_disconnect
            client.on_message = _on_msg
            client.connect_async(cfg.mqtt_host, cfg.mqtt_port, keepalive=30)
            client.loop_start()
            while not stop_event.is_set():
                stop_event.wait(1.0)
            client.loop_stop()
            client.disconnect()
        except ImportError:
            client = StdlibMqttClient(
                host=cfg.mqtt_host,
                port=cfg.mqtt_port,
                topics=cfg.mqtt_topics,
                on_message=handle_mqtt,
                username=cfg.mqtt_username,
                password=cfg.mqtt_password,
                client_id=f"vitifield-bridge-{cfg.gateway_id}",
            )
            client.run_until(stop_event, metrics)
    finally:
        stop_event.set()
        if health_srv is not None:
            health_srv.shutdown()
        spool.close()
    return 0


def main(argv: Optional[List[str]] = None) -> int:
    parser = argparse.ArgumentParser(description="VitiField Pro v6.0 — Ponte MQTT-para-HTTP com Buffer Offline SQLite")
    parser.add_argument("--self-test", action="store_true", help="Valida codec 10B bit-exato, parsers e spool SQLite")
    parser.add_argument("--flush-once", action="store_true", help="Drena itens pendentes do spool uma vez e encerra")
    parser.add_argument("--simulate-burst", type=int, default=0, help="Enfileira N pacotes AU915 de teste e envia em lote")
    parser.add_argument("--base-url", type=str, default="", help="Sobrescreve VITIFIELD_BASE_URL")
    parser.add_argument("--api-key", type=str, default="", help="Sobrescreve VITIFIELD_API_KEY")
    parser.add_argument("--spool-db", type=str, default="", help="Sobrescreve BRIDGE_SPOOL_DB")
    args = parser.parse_args(argv)

    if args.self_test:
        return run_self_test()

    cfg = BridgeConfig.from_env()
    if args.base_url:
        cfg.vitifield_base_url = args.base_url.rstrip("/")
    if args.api_key:
        cfg.vitifield_api_key = args.api_key
    if args.spool_db:
        cfg.spool_db_path = args.spool_db

    if args.simulate_burst > 0:
        return simulate_offline_burst(cfg, args.simulate_burst)

    if args.flush_once:
        spool = BridgeSpool(cfg.spool_db_path)
        metrics = BridgeMetrics()
        res = flush_spool_once(cfg, spool, metrics)
        spool.close()
        print(json.dumps(res, ensure_ascii=False))
        return 0 if res.get("status") in ("ok", "empty") else 1

    return run_daemon(cfg)


if __name__ == "__main__":
    sys.exit(main())
