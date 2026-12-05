---
title: Database
parent: English
nav_order: 10
---

> Versão em português: [Banco de dados](../pt-br/banco-de-dados.md)

# Database

VitiField Pro uses **embedded SQLite** (WAL mode, foreign keys on) by default: there is no server to install and the database is a single file (`VITIFIELD_DB_PATH`). For larger farms or spatial queries there is a **PostgreSQL/PostGIS** adapter, chosen with `VITIFIELD_STORAGE_BACKEND` (`sqlite`, `postgis`, `postgres` or `auto`). See [Configuration](configuration.md).

## Tables

Tables are created automatically on first run.

| Table | Contents |
|---|---|
| `users` | Users, role (admin, agronomist, grower) and password hash |
| `properties` | Farms |
| `parcels` | Parcels with geometry, crop, cultivar and indices |
| `iot_readings` | Station readings |
| `alerts` | Generated alerts (frost, downy mildew, scab, water deficit, suspicious sensor) |
| `api_keys` | Per-station IoT keys (SHA-256 hash only) |
| `audit_logs` | SHA-256 chained audit trail |
| `field_logs` | Field log (applications, pre-harvest interval) |
| `spray_plans` | Saved tank-mix plans |
| `harvest_history` | Harvest history for the yield model |
| `disease_observations` | Labeled disease observations for the classifier |
| `vision_logs` | Image analysis results |
| `edge_nodes` | LoRaWAN nodes and gateways |
| `season_chill_cache` | Cache of the season's accumulated chill |
| `ml_whatif_runs` | What-if simulator runs |
| `ml_anomaly_scans` | Anomaly scans |
| `rag_documents` | Knowledge-base documents |
| `copilot_messages` | Copilot conversation history |
| `schema_migrations` | Applied migrations, with SHA-256 hash |

## Migrating to PostGIS

The script `infra/migrations/postgis.sql` creates the same model in PostgreSQL with PostGIS geometries. The migration is idempotent and recorded in `schema_migrations`.

1. Start a PostgreSQL with PostGIS (`infra/docker-compose.yml` already includes `postgis/postgis:16-3.4-alpine`).
2. Set `VITIFIELD_DATABASE_URL` (for example `postgres://user:password@host:5432/vitifield`).
3. Test the connection: `POST /api/v1/admin/storage/postgis/check` (admin or agronomist).
4. Dry run: `POST /api/v1/admin/storage/postgis/migrate` with `dry_run=true`.
5. Run it: the same route with `dry_run=false` (admin).
6. Check `GET /api/v1/admin/storage/status`.

All of this is also in the **Admin & Gov** tab of the map.

## Backup

| Route | What it does | Role |
|---|---|---|
| `POST /api/v1/admin/backup` | Atomic SQLite copy while the server runs (`VACUUM INTO`) | admin |
| `GET /api/v1/admin/backups` | Lists stored copies | admin |
| `GET /api/v1/admin/export-state` | Exports every table as JSON, without secrets, with a SHA-256 checksum and an audit-chain check | admin |

Copies go to a `backups/` folder next to the database file. To restore, stop the server and replace the database file with the chosen copy.

Recommendation: schedule `POST /api/v1/admin/backup` daily and copy the `backups/` folder to another disk or cloud storage.
