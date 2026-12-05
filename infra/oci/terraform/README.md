# VitiField Pro v3.0.0 — Terraform IaC para Oracle Cloud Always Free (ARM64)

Provisionamento reproduzível de infraestrutura 100% independente na **Oracle Cloud Infrastructure (OCI)** respeitando os limites do plano **OCI Always Free 2026**:

- **Compute:** `VM.Standard.A1.Flex` (Ampere A1 ARM64) — **2 OCPUs / 12 GB RAM** e disco de boot **50 GB**
- **Rede:** VCN (`10.0.0.0/16`), Subnet Pública (`10.0.1.0/24`), Internet Gateway, Route Table e Security List (TCP `22`, `80`, `443` + UDP `443`)
- **Orçamento de memória da stack Docker (< 2,0 GB RAM):**
  - `vitifield-rs` (binário Rust + Axum + WebGIS v3 PWA + SSE + OpenAPI + MCP): **256 MB**
  - `postgis/postgis:16-3.4-alpine` (PostgreSQL 16 + PostGIS 3.4): **1.536 MB**
  - `caddy:2.8-alpine` (HTTPS automático Let's Encrypt + proxy SSE sem buffering): **128 MB**
  - **Total alocado:** `1,92 GB` — restando **> 10 GB livres** na VM para modelos ONNX e crescimento do banco espacial.

---

## Pré-requisitos

1. [Terraform >= 1.6](https://developer.hashicorp.com/terraform/install) instalado localmente.
2. Credenciais OCI configuradas em `~/.oci/config` (ou via variáveis de ambiente `TF_VAR_*` / `OCI_CLI_*`).
3. Uma chave pública SSH (ex.: `~/.ssh/id_ed25519.pub`).
4. O OCID do seu compartimento (`compartment_ocid`) e o nome do Availability Domain (`availability_domain`), obtido via:
   ```bash
   oci iam availability-domain list --compartment-id <SEU_TENANCY_OCID> --query 'data[].name'
   ```

---

## Passo a Passo (`init` -> `plan` -> `apply`)

### 1. Criar o arquivo de variáveis (`terraform.tfvars`)

Neste diretório (`infra/oci/terraform/`), crie um arquivo `terraform.tfvars` (não versione segredos no Git):

```hcl
compartment_ocid    = "ocid1.tenancy.oc1..aaaaaaaa..."
region              = "sa-saopaulo-1"
availability_domain = "AbCd:SA-SAOPAULO-1-AD-1"
ssh_public_key      = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAI... voce@host"

# Use ":80" para testar via IP público HTTP ou informe seu domínio para HTTPS automático via Caddy
domain_name         = ":80"

# Gere segredos fortes com: openssl rand -hex 32
jwt_secret          = "substitua_por_segredo_jwt_aleatorio_min_32_chars"
iot_api_key         = "vf_iot_producao_2026_substituir"
postgres_password   = "substitua_por_senha_forte_postgis"
```

### 2. Inicializar o provedor OCI

```bash
cd infra/oci/terraform
terraform init
```

### 3. Validar o plano de execução

```bash
terraform plan -out=tfplan
```

Verifique que a instância será criada com:
- `shape = "VM.Standard.A1.Flex"`
- `ocpus = 2`
- `memory_in_gbs = 12`

### 4. Provisionar a infraestrutura

```bash
terraform apply tfplan
```

Ao final, o Terraform exibirá os outputs:
- `public_ip`
- `dashboard_url` (WebGIS v3 PWA)
- `openapi_docs_url` (`/docs`)
- `mcp_http_url` (`/mcp`)
- `ssh_command` (`ssh ubuntu@<public_ip>`)

---

## Validação Pós-Provisionamento

Aguarde ~2–4 minutos para o `cloud-init` concluir a instalação do Docker e o primeiro build ARM64. Você pode acompanhar via SSH:

```bash
$(terraform output -raw ssh_command) 'sudo tail -f /var/log/cloud-init-output.log'
```

Depois, valide os endpoints:

```bash
BASE_URL=$(terraform output -raw dashboard_url)

# 1. Saúde do motor Rust v3.0.0
curl -fsS "${BASE_URL}/api/v1/health"

# 2. Documentação OpenAPI 3.1
curl -fsSI "${BASE_URL}/docs"

# 3. MCP JSON-RPC 2.0 (12 ferramentas)
curl -fsS -X POST "${BASE_URL}/mcp" \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}'

# 4. Stream SSE em tempo real
curl -N "${BASE_URL}/api/v1/events/stream"
```

### HTTPS Automático com Domínio Próprio

1. Aponte um registro DNS **Tipo A** do seu domínio (ex.: `app.seudominio.com.br`) para o `public_ip`.
2. Atualize `domain_name = "app.seudominio.com.br"` em `terraform.tfvars` (ou edite `VITIFIELD_DOMAIN` em `/opt/vitifield-rs/infra/.env` na VM e reinicie o container `caddy`).
3. O Caddy emitirá e renovará automaticamente o certificado TLS Let's Encrypt.

### Destruir Recursos

```bash
terraform destroy
```
