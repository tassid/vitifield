---
title: Segurança
parent: Português
nav_order: 11
---

> English version: [Security](../en/security.md)

# Segurança

## Login e perfis

- **JWT HS256** com validade de 24 horas, assinado com `VITIFIELD_JWT_SECRET`. Em produção, use um segredo longo e aleatório; nunca o valor de exemplo.
- Senhas guardadas com sal e 10.000 rodadas de SHA-256, comparadas em tempo constante.
- Três perfis:

| Perfil | Pode |
|---|---|
| `admin` | Tudo, inclusive chaves IoT, backup, migração e exclusões |
| `agronomo` | Cadastrar propriedades e talhões, treinar modelos, enviar documentos, ver auditoria |
| `produtor` | Consultar e usar as ferramentas do dia a dia |

Contas de demonstração (troque ou remova em produção): `admin@vitifield.local` / `vitifield2026` e `agronomo@vitifield.local` / `campo2026`.

Respostas de erro: `401` sem token ou token inválido, `403` perfil sem permissão, `404` recurso inexistente, `400` dados inválidos, `429` limite excedido.

## Chaves das estações

- Chave de demonstração: `vf_iot_demo_key_2026` (`VITIFIELD_IOT_API_KEY`). Troque em produção.
- Chaves por estação: `POST /api/v1/admin/api-keys` gera uma chave de alta entropia, opcionalmente presa a um talhão e com validade. O servidor guarda só o hash SHA-256 e mostra a chave uma vez.
- Revogação imediata: `POST /api/v1/admin/api-keys/{id}/revoke` ou `DELETE /api/v1/admin/api-keys/{id}`.

## Limites de requisições

| Grupo | Limite | Rotas |
|---|---|---|
| Login | 20 por minuto por IP | `auth/register`, `auth/login` |
| IoT | 180 por minuto por IP | `iot/readings`, `iot/lorawan`, `iot/edge/batch` |

A janela é deslizante e guarda no máximo 4096 IPs na memória.

## Trilha de auditoria

Cada operação autenticada que altera dados grava um registro em `audit_logs` com o hash SHA-256 do registro anterior. Alterar ou apagar uma linha quebra a cadeia, e `GET /api/v1/admin/audit-logs` devolve `chain_valid` e o primeiro registro quebrado.

## Cabeçalhos HTTP

Toda resposta sai com:

- `X-Content-Type-Options: nosniff`
- `X-Frame-Options: SAMEORIGIN`
- `Referrer-Policy: strict-origin-when-cross-origin`
- `Permissions-Policy: geolocation=(self), microphone=(), camera=(self)`

## Auditoria automática

`GET /api/v1/admin/security-audit` (admin) verifica JWT, chaves IoT, saúde do SQLite (WAL, chaves estrangeiras, `quick_check`), cadeia de auditoria, perfis, cabeçalhos, PostGIS e ONNX, e devolve um relatório de prontidão para produção. Também está na aba **Admin & Gov**.

## Em produção

1. Defina `VITIFIELD_JWT_SECRET` e `VITIFIELD_IOT_API_KEY` próprios.
2. Coloque o servidor atrás de HTTPS (o `infra/Caddyfile` faz isso com certificado automático).
3. Crie uma chave por estação e revogue a de demonstração.
4. Troque ou remova as contas de demonstração.
5. Rode a auditoria de segurança e agende backups.
6. Nunca publique o arquivo `.db`, `.env` ou chaves no repositório.
