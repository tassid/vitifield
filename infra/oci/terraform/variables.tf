# =============================================================================
# VitiField Pro v3.0.0 — Variáveis Terraform para OCI Always Free (ARM64)
# =============================================================================

variable "compartment_ocid" {
  description = "OCID do compartimento (ou tenancy raiz) na Oracle Cloud Infrastructure"
  type        = string
}

variable "region" {
  description = "Região OCI onde a instância Ampere A1 será provisionada (ex.: sa-saopaulo-1, sa-vinhedo-1, us-ashburn-1)"
  type        = string
  default     = "sa-saopaulo-1"
}

variable "availability_domain" {
  description = "Nome completo do Availability Domain OCI (ex.: AbCd:SA-SAOPAULO-1-AD-1)"
  type        = string
}

variable "ssh_public_key" {
  description = "Conteúdo da chave pública SSH (ex.: ssh-ed25519 AAAA...) para acesso ubuntu@<ip>"
  type        = string
}

variable "domain_name" {
  description = "Domínio HTTPS gerenciado pelo Caddy (ex.: app.seudominio.com.br). Use ':80' para acesso via IP público sem TLS."
  type        = string
  default     = ":80"
}

variable "jwt_secret" {
  description = "Segredo HMAC-SHA256 para assinatura de tokens JWT do VitiField Pro (mínimo 32 caracteres aleatórios)"
  type        = string
  sensitive   = true
}

variable "iot_api_key" {
  description = "Chave X-API-Key exigida para ingestão de leituras das estações ESP32 em POST /api/v1/iot/readings"
  type        = string
  sensitive   = true
  default     = "vf_iot_demo_key_2026"
}

variable "postgres_password" {
  description = "Senha do banco PostgreSQL 16 + PostGIS 3.4 interno da stack"
  type        = string
  sensitive   = true
  default     = "vitifield_oci_2026_trocar"
}

variable "repo_url" {
  description = "URL Git do repositório vitifield a ser clonado pelo cloud-init"
  type        = string
  default     = "https://github.com/tassid/vitifield.git"
}
