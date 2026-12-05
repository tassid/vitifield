# =============================================================================
# VitiField Pro v3.0.0 — Terraform IaC para Oracle Cloud Always Free (ARM64)
# Provisiona VCN, Subnet Pública, Internet Gateway, Route Table, Security List
# e instância VM.Standard.A1.Flex (2 OCPUs / 12 GB RAM — Limite Always Free 2026)
# =============================================================================

terraform {
  required_version = ">= 1.6.0"

  required_providers {
    oci = {
      source  = "oracle/oci"
      version = "~> 6.0"
    }
  }
}

provider "oci" {
  region = var.region
}

# Busca a imagem oficial mais recente do Ubuntu 24.04 Minimal/Standard ARM64 (aarch64)
data "oci_core_images" "ubuntu_arm64" {
  compartment_id           = var.compartment_ocid
  operating_system         = "Canonical Ubuntu"
  operating_system_version = "24.04"
  shape                    = "VM.Standard.A1.Flex"
  sort_by                  = "TIMECREATED"
  sort_order               = "DESC"
}

# --- Rede Virtual (VCN) ---
resource "oci_core_vcn" "vitifield_vcn" {
  compartment_id = var.compartment_ocid
  cidr_blocks    = ["10.0.0.0/16"]
  display_name   = "vitifield-vcn"
  dns_label      = "vitifieldvcn"
}

# --- Internet Gateway ---
resource "oci_core_internet_gateway" "vitifield_igw" {
  compartment_id = var.compartment_ocid
  vcn_id         = oci_core_vcn.vitifield_vcn.id
  display_name   = "vitifield-igw"
  enabled        = true
}

# --- Route Table (saída 0.0.0.0/0 -> Internet Gateway) ---
resource "oci_core_route_table" "vitifield_rt" {
  compartment_id = var.compartment_ocid
  vcn_id         = oci_core_vcn.vitifield_vcn.id
  display_name   = "vitifield-public-rt"

  route_rules {
    description       = "Rota padrao para Internet via IGW"
    destination       = "0.0.0.0/0"
    destination_type  = "CIDR_BLOCK"
    network_entity_id = oci_core_internet_gateway.vitifield_igw.id
  }
}

# --- Security List (TCP 22, 80, 443 + UDP 443 HTTP/3 para Caddy) ---
resource "oci_core_security_list" "vitifield_sl" {
  compartment_id = var.compartment_ocid
  vcn_id         = oci_core_vcn.vitifield_vcn.id
  display_name   = "vitifield-public-sl"

  egress_security_rules {
    description = "Trafego de saida liberado (Open-Meteo, Copernicus STAC, apt, Docker Hub, Let's Encrypt)"
    destination = "0.0.0.0/0"
    protocol    = "all"
    stateless   = false
  }

  ingress_security_rules {
    description = "SSH administrativo (TCP 22)"
    protocol    = "6"
    source      = "0.0.0.0/0"
    stateless   = false

    tcp_options {
      min = 22
      max = 22
    }
  }

  ingress_security_rules {
    description = "HTTP / ACME Let's Encrypt (TCP 80)"
    protocol    = "6"
    source      = "0.0.0.0/0"
    stateless   = false

    tcp_options {
      min = 80
      max = 80
    }
  }

  ingress_security_rules {
    description = "HTTPS WebGIS PWA, API REST, SSE e MCP (TCP 443)"
    protocol    = "6"
    source      = "0.0.0.0/0"
    stateless   = false

    tcp_options {
      min = 443
      max = 443
    }
  }

  ingress_security_rules {
    description = "HTTP/3 QUIC via Caddy (UDP 443)"
    protocol    = "17"
    source      = "0.0.0.0/0"
    stateless   = false

    udp_options {
      min = 443
      max = 443
    }
  }
}

# --- Subnet Pública ---
resource "oci_core_subnet" "vitifield_public_subnet" {
  compartment_id             = var.compartment_ocid
  vcn_id                     = oci_core_vcn.vitifield_vcn.id
  cidr_block                 = "10.0.1.0/24"
  display_name               = "vitifield-public-subnet"
  dns_label                  = "vfpub"
  route_table_id             = oci_core_route_table.vitifield_rt.id
  security_list_ids          = [oci_core_security_list.vitifield_sl.id]
  prohibit_public_ip_on_vnic = false
}

# --- Instância Compute Ampere A1 ARM64 (Always Free 2026: 2 OCPUs / 12 GB RAM) ---
resource "oci_core_instance" "vitifield_arm64" {
  compartment_id      = var.compartment_ocid
  availability_domain = var.availability_domain
  display_name        = "vitifield-pro-arm64"
  shape               = "VM.Standard.A1.Flex"

  shape_config {
    ocpus         = 2
    memory_in_gbs = 12
  }

  source_details {
    source_type             = "image"
    source_id               = data.oci_core_images.ubuntu_arm64.images[0].id
    boot_volume_size_in_gbs = 50
  }

  create_vnic_details {
    subnet_id        = oci_core_subnet.vitifield_public_subnet.id
    assign_public_ip = true
    display_name     = "vitifield-primary-vnic"
    hostname_label   = "vitifield"
  }

  metadata = {
    ssh_authorized_keys = var.ssh_public_key
    user_data = base64encode(templatefile("${path.module}/cloud-init.yaml", {
      domain_name       = var.domain_name
      jwt_secret        = var.jwt_secret
      iot_api_key       = var.iot_api_key
      postgres_password = var.postgres_password
      repo_url          = var.repo_url
    }))
  }

  preserve_boot_volume = false
}
