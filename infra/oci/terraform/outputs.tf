# =============================================================================
# VitiField Pro v3.0.0 — Outputs do Provisionamento OCI Always Free (ARM64)
# =============================================================================

locals {
  base_url = var.domain_name == ":80" ? "http://${oci_core_instance.vitifield_arm64.public_ip}" : "https://${var.domain_name}"
}

output "public_ip" {
  description = "Endereço IPv4 público da instância Ampere A1 ARM64"
  value       = oci_core_instance.vitifield_arm64.public_ip
}

output "dashboard_url" {
  description = "URL do painel WebGIS v3 PWA do VitiField Pro"
  value       = local.base_url
}

output "openapi_docs_url" {
  description = "URL da documentação interativa OpenAPI 3.1 / Swagger"
  value       = "${local.base_url}/docs"
}

output "mcp_http_url" {
  description = "URL do endpoint MCP JSON-RPC 2.0 sobre HTTP"
  value       = "${local.base_url}/mcp"
}

output "ssh_command" {
  description = "Comando SSH pronto para conectar na instância Ubuntu 24.04 ARM64"
  value       = "ssh ubuntu@${oci_core_instance.vitifield_arm64.public_ip}"
}
