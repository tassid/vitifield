---
title: Banco de dados
parent: Português
nav_order: 10
---

> English version: [Database](../en/database.md)

# Banco de dados

O VitiField Pro usa **SQLite embarcado** (modo WAL, chaves estrangeiras ligadas) por padrão: não há servidor para instalar e o banco é um único arquivo (`VITIFIELD_DB_PATH`). Para fazendas maiores ou consultas espaciais, existe o adaptador **PostgreSQL/PostGIS**, escolhido por `VITIFIELD_STORAGE_BACKEND` (`sqlite`, `postgis`, `postgres` ou `auto`). Ver [Configuração](configuracao.md).

## Tabelas

As tabelas são criadas automaticamente na primeira execução.

| Tabela | Conteúdo |
|---|---|
| `users` | Usuários, perfil (admin, agrônomo, produtor) e hash da senha |
| `properties` | Propriedades rurais |
| `parcels` | Talhões com geometria, cultura, cultivar e índices |
| `iot_readings` | Leituras das estações |
| `alerts` | Alertas gerados (geada, míldio, sarna, déficit hídrico, sensor suspeito) |
| `api_keys` | Chaves IoT por estação (apenas hash SHA-256) |
| `audit_logs` | Trilha de auditoria encadeada por SHA-256 |
| `field_logs` | Caderno de campo (aplicações, carência) |
| `spray_plans` | Planos de calda salvos |
| `harvest_history` | Histórico de safras para o modelo de produtividade |
| `disease_observations` | Observações de doença rotuladas para o classificador |
| `vision_logs` | Resultados da análise de imagem |
| `edge_nodes` | Nós e gateways LoRaWAN |
| `season_chill_cache` | Cache do frio acumulado da safra |
| `ml_whatif_runs` | Execuções do simulador what-if |
| `ml_anomaly_scans` | Varreduras de anomalias |
| `rag_documents` | Documentos da base de conhecimento |
| `copilot_messages` | Histórico de conversas do Copiloto |
| `schema_migrations` | Migrações aplicadas, com hash SHA-256 |

## Migração para PostGIS

O script `infra/migrations/postgis.sql` cria o mesmo modelo no PostgreSQL com geometrias PostGIS. A migração é idempotente e registrada em `schema_migrations`.

1. Suba um PostgreSQL com PostGIS (o `infra/docker-compose.yml` já traz `postgis/postgis:16-3.4-alpine`).
2. Configure `VITIFIELD_DATABASE_URL` (por exemplo `postgres://usuario:senha@host:5432/vitifield`).
3. Teste a conexão: `POST /api/v1/admin/storage/postgis/check` (admin ou agrônomo).
4. Simule: `POST /api/v1/admin/storage/postgis/migrate` com `dry_run=true`.
5. Execute: a mesma rota com `dry_run=false` (admin).
6. Confira em `GET /api/v1/admin/storage/status`.

Tudo isso também está na aba **Admin & Gov** do mapa.

## Backup

| Rota | O que faz | Perfil |
|---|---|---|
| `POST /api/v1/admin/backup` | Cópia atômica do SQLite com o servidor rodando (`VACUUM INTO`) | admin |
| `GET /api/v1/admin/backups` | Lista as cópias gravadas | admin |
| `GET /api/v1/admin/export-state` | Exporta todas as tabelas em JSON, sem segredos, com checksum SHA-256 e verificação da cadeia de auditoria | admin |

As cópias ficam na pasta `backups/` ao lado do arquivo do banco. Para restaurar, pare o servidor e substitua o arquivo do banco pela cópia desejada.

Recomendação: agende `POST /api/v1/admin/backup` diariamente e copie a pasta `backups/` para outro disco ou nuvem.
