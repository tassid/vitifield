---
title: Solução de problemas
parent: Português
nav_order: 15
---

> English version: [Troubleshooting](../en/troubleshooting.md)

# Solução de problemas

### O servidor não sobe: "address already in use"

Outro programa usa a porta 8080. Troque com `VITIFIELD_PORT=8090` ou encerre o outro processo.

### Não consigo abrir o mapa de outro computador ou celular

O binário escuta em `0.0.0.0` por padrão, mas o `start_mac.sh` usa `127.0.0.1` (só a própria máquina). Defina `VITIFIELD_HOST=0.0.0.0` e libere a porta no firewall.

### Recebo `401`

Falta o token ou ele expirou (validade de 24 h). Faça login de novo em `POST /api/v1/auth/login` e envie `Authorization: Bearer <token>`. Para estações, confira o cabeçalho `X-API-Key` e se a chave não foi revogada ou expirou.

### Recebo `403`

O perfil não tem permissão. Ex.: backup e migração exigem `admin`. Ver [Segurança](seguranca.md).

### Recebo `429`

Limite de requisições: 20 logins ou 180 leituras IoT por minuto por IP. Espere um minuto ou use a ponte MQTT, que envia em lote.

### O Copiloto responde sem modelo de linguagem

Sem Ollama ativo, o Copiloto usa o roteador local fundamentado. Confira com `GET /api/v1/ai/status` ou pergunte "o Ollama está rodando?". No Mac, rode `scripts/setup_mac_ollama_ai.sh`. Ver [Copiloto](copiloto.md).

### A análise de imagem usa o "motor de reserva"

O modelo ONNX não foi encontrado ou o binário não foi compilado com `--features onnx`. Confira `VITIFIELD_ONNX_MODEL` e a rota `/api/v1/vision/onnx/status`. Ver [Inteligência artificial](inteligencia-artificial.md).

### Os alertas ao vivo não chegam atrás do proxy

O proxy está fazendo buffer do SSE. No Caddy, use `flush_interval -1` (já no `infra/Caddyfile`); no Nginx, `proxy_buffering off`.

### O PostGIS não conecta

Teste com `POST /api/v1/admin/storage/postgis/check`, que mostra a etapa que falhou (conexão, versão, extensão). Confira `VITIFIELD_DATABASE_URL` e se a extensão `postgis` existe no banco.

### Scripts `.sh` falham com `\r` no Mac ou Linux

O arquivo foi salvo com fim de linha do Windows. O repositório força LF pelo `.gitattributes`; clone de novo ou rode `sed -i 's/\r$//' arquivo.sh`.

### A cadeia de auditoria aparece inválida

Alguma linha de `audit_logs` foi alterada fora do sistema. `GET /api/v1/admin/audit-logs` indica o primeiro registro quebrado; restaure um backup anterior a esse ponto.
