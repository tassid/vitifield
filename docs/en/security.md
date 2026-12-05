---
title: Security
parent: English
nav_order: 11
---

> Versão em português: [Segurança](../pt-br/seguranca.md)

# Security

## Login and roles

- **JWT HS256** valid for 24 hours, signed with `VITIFIELD_JWT_SECRET`. In production use a long random secret, never the sample value.
- Passwords stored with a salt and 10,000 rounds of SHA-256, compared in constant time.
- Three roles:

| Role | Can |
|---|---|
| `admin` | Everything, including IoT keys, backup, migration and deletions |
| `agronomo` (agronomist) | Register farms and parcels, train models, upload documents, view the audit trail |
| `produtor` (grower) | Query and use the everyday tools |

Demo accounts (change or remove them in production): `admin@vitifield.local` / `vitifield2026` and `agronomo@vitifield.local` / `campo2026`.

Error responses: `401` missing or invalid token, `403` role not allowed, `404` resource not found, `400` invalid data, `429` limit exceeded.

## Station keys

- Demo key: `vf_iot_demo_key_2026` (`VITIFIELD_IOT_API_KEY`). Change it in production.
- Per-station keys: `POST /api/v1/admin/api-keys` creates a high-entropy key, optionally bound to one parcel and with an expiry date. The server stores only the SHA-256 hash and shows the key once.
- Immediate revocation: `POST /api/v1/admin/api-keys/{id}/revoke` or `DELETE /api/v1/admin/api-keys/{id}`.

## Rate limits

| Group | Limit | Routes |
|---|---|---|
| Login | 20 per minute per IP | `auth/register`, `auth/login` |
| IoT | 180 per minute per IP | `iot/readings`, `iot/lorawan`, `iot/edge/batch` |

The window is sliding and keeps at most 4096 IPs in memory.

## Audit trail

Every authenticated operation that changes data writes a record to `audit_logs` with the SHA-256 hash of the previous record. Changing or deleting a row breaks the chain, and `GET /api/v1/admin/audit-logs` returns `chain_valid` and the first broken record.

## HTTP headers

Every response carries:

- `X-Content-Type-Options: nosniff`
- `X-Frame-Options: SAMEORIGIN`
- `Referrer-Policy: strict-origin-when-cross-origin`
- `Permissions-Policy: geolocation=(self), microphone=(), camera=(self)`

## Automatic audit

`GET /api/v1/admin/security-audit` (admin) checks JWT, IoT keys, SQLite health (WAL, foreign keys, `quick_check`), the audit chain, roles, headers, PostGIS and ONNX, and returns a production-readiness report. It is also in the **Admin & Gov** tab.

## In production

1. Set your own `VITIFIELD_JWT_SECRET` and `VITIFIELD_IOT_API_KEY`.
2. Put the server behind HTTPS (`infra/Caddyfile` does this with an automatic certificate).
3. Create one key per station and revoke the demo key.
4. Change or remove the demo accounts.
5. Run the security audit and schedule backups.
6. Never commit the `.db` file, `.env` or keys to the repository.
