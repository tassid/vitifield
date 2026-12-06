/* ==========================================================================
   VitiField Pro v7.0 — WebGIS (Laboratório de IA em ai_lab.js · Anomalias IoT em ai_anomaly.js · RAG BM25 em ai_rag.js · Diagnóstico IA em ai_status.js) · Copiloto IA ReAct Streaming SSE, Segurança, Hardware Edge AU915, Calda Antideriva 72h, Dual-Backend SQLite/PostGIS & Governança (Rust)
   Integra 100% com vitifield-rs v6.2.0:
     - Copiloto IA Agronômico com Streaming SSE (/api/v1/copilot/stream), Plano ReAct Encadeado Multi-Ferramenta, Cartões de Evidências & Veredito Operacional (/api/v1/ai/providers, /api/v1/copilot/chat, /api/v1/copilot/history)
     - Auditoria de Segurança & Prontidão de Produção (/api/v1/admin/security-audit + headers HTTP + RBAC hardening)
     - Pacote Hardware Edge v2: LoRaWAN AU915 10B, ChirpStack/TTN, Ponte MQTT-HTTP Batch (/api/v1/iot/edge/*)
     - Calculadora Agronômica de Calda & Janela Climática Antideriva 72h (/api/v1/spray/windows, /plan, /plans)
     - Camada Dual-Backend SQLite/PostGIS (/api/v1/admin/storage/status, /postgis/check, /postgis/migrate)
     - Exportação de Snapshots JSON Completos e Sanitizados com SHA-256 (/api/v1/admin/export-state)
     - Multi-Propriedade CRUD (/api/v1/properties), filtro cartográfico por fazenda
     - Gestão de Chaves IoT por Estação com hash SHA-256 (/api/v1/admin/api-keys)
     - Trilha de Auditoria Imutável com cadeia SHA-256 (/api/v1/admin/audit-logs)
     - Rastreador Sazonal de Horas de Frio & Dormência (/api/v1/meteo/season-chill, /compare, /evaluate)
     - PWA Offline (manifest.json + sw.js v6.1) com cache de propriedades, parcelas, frio sazonal, janelas 72h e nós Edge
     - Spatial Studio: análise e importação GeoJSON / KML 2.2 / WKT (/api/v1/geo/analyze, /parcels/import-spatial)
     - Subzonas de Manejo VRA 2×2 (/api/v1/parcels/{id}/zones) + Localizador GPS (/api/v1/geo/locate)
     - Stream SSE Live (/api/v1/events/stream) para alertas, parcelas, propriedades, chaves IoT, planos de calda e auditoria
     - JWT HS256 estrito (POST /api/v1/auth/login + Authorization: Bearer)
     - MCP JSON-RPC 2.0 com 32 ferramentas (POST /mcp) + OpenAPI (/docs) + Prometheus (/metrics)
   ========================================================================== */

(function () {
  "use strict";

  const CENTER_LAT = -28.514;
  const CENTER_LON = -50.882;
  const IOT_DEMO_API_KEY = "vf_iot_demo_key_2026";
  const DEMO_ADMIN_EMAIL = "admin@vitifield.local";
  const DEMO_ADMIN_PASS = "vitifield2026";

  const SAMPLE_CAR_GEOJSON = JSON.stringify(
    {
      type: "FeatureCollection",
      name: "CAR_Vacaria_RS_Novos_Talhoes",
      features: [
        {
          type: "Feature",
          properties: {
            code: "VF-CAR-06",
            name: "P6 · Pinot Noir (CAR Norte)",
            crop_type: "uva",
            cultivar: "Pinot Noir",
            altitude_m: 988,
            chilling_hours_req: 320,
          },
          geometry: {
            type: "Polygon",
            coordinates: [
              [
                [-50.874, -28.5072],
                [-50.8722, -28.5071],
                [-50.8721, -28.5093],
                [-50.8731, -28.5096],
                [-50.874, -28.5092],
                [-50.874, -28.5072],
              ],
            ],
          },
        },
        {
          type: "Feature",
          properties: {
            code: "VF-CAR-07",
            name: "P7 · Maçã Eva (CAR Leste)",
            crop_type: "maca",
            cultivar: "Eva",
            altitude_m: 982,
            chilling_hours_req: 350,
          },
          geometry: {
            type: "Polygon",
            coordinates: [
              [
                [-50.8718, -28.5074],
                [-50.8701, -28.5073],
                [-50.87, -28.5098],
                [-50.8717, -28.5099],
                [-50.8718, -28.5074],
              ],
            ],
          },
        },
      ],
    },
    null,
    2
  );

  const SAMPLE_KML_GOOGLE_EARTH = `<?xml version="1.0" encoding="UTF-8"?>
<kml xmlns="http://www.opengis.net/kml/2.2">
  <Document>
    <name>Vacaria RS — Novo Talhao Google Earth</name>
    <Placemark>
      <name>VF-KML-08 · Merlot Encosta Oeste</name>
      <Polygon>
        <outerBoundaryIs>
          <LinearRing>
            <coordinates>
              -50.8895,-28.5118,966
              -50.8872,-28.5116,969
              -50.8871,-28.5138,964
              -50.8884,-28.5141,962
              -50.8896,-28.5137,961
              -50.8895,-28.5118,966
            </coordinates>
          </LinearRing>
        </outerBoundaryIs>
      </Polygon>
    </Placemark>
  </Document>
</kml>`;

  const state = {
    properties: [],
    selectedPropertyId: "",
    iotKeys: [],
    auditLogs: [],
    auditChainValid: true,
    auditTotalEntries: 0,
    storageStatus: null,
    securityAudit: null,
    lastRevealedIoTKey: null,
    lastRevealedStationId: null,
    lastRevealedParcelId: null,
    parcels: [],
    alerts: [],
    fieldLogs: [],
    lastEconomics: null,
    selectedParcelId: "p1",
    indexLayer: "ndvi",
    basemap: "satellite",
    priority: "balanced",
    map: null,
    tileLayers: {},
    polygonLayers: new Map(),
    subzonesActive: false,
    subzonesLayerGroup: null,
    subzonesFeatures: [],
    previewLayerGroup: null,
    gpsMarker: null,
    lastSpatialAnalysis: null,
    seasonChillReport: null,
    seasonChillScope: "benchmarks",
    seasonChillYear: 2025,
    useSvgFallback: false,
    mcpRpcId: 1,
    lastGeeScript: "",
    lastMcpRaw: "",
    mlYield: {
      loaded: false,
      model: null,
      predictions: [],
      farmTotals: null,
      history: [],
      sampleCsv: "",
    },
    mlDisease: {
      loaded: false,
      model: null,
      predictions: [],
      farmSummary: null,
      selectedParcelId: "p3",
      selectedTarget: "mildio",
      observationsCount: 0,
    },
    lastUploadedFileBytes: null,
    lastUploadedFileName: null,
    lastAnnotatedObjectUrl: null,
    sseSource: null,
    auth: {
      token: null,
      user: null,
    },
    copilot: {
      sessionId: "webgis-main",
      providers: null,
      messages: [],
      loading: false,
      historyLoaded: false,
      abortController: null,
    },
  };

  // --- Helpers DOM & Formatacao ---
  const $ = (id) => document.getElementById(id);

  function escapeHtml(str) {
    return String(str ?? "")
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function showToast(msg) {
    const el = $("toast");
    if (!el) return;
    el.textContent = msg;
    el.classList.remove("hidden");
    clearTimeout(showToast._timer);
    showToast._timer = setTimeout(() => el.classList.add("hidden"), 3200);
  }

  function formatLatencyUs(usRaw) {
    const us = Number(usRaw);
    if (!Number.isFinite(us) || us < 0) return "— µs";
    if (us < 1000) return `${Math.round(us)} µs`;
    return `${(us / 1000).toFixed(2)} ms`;
  }

  function formatBrl(val) {
    const n = Number(val);
    if (!Number.isFinite(n)) return "0,00";
    return n.toLocaleString("pt-BR", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
  }

  // códigos que chegam do servidor sem acento, para exibição
  const ROTULOS = {
    critico: "crítico", critica: "crítica", moderado: "moderado", extrapolacao: "fora da faixa de treino", alta: "alta", moderada: "moderada",
    verde: "verde", amarela: "amarela", vermelha: "vermelha", alto: "alto", medio: "médio", baixo: "baixo",
    pulverizacao: "pulverização", colheita: "colheita", irrigacao: "irrigação", poda: "poda",
    adubacao: "adubação", monitoramento: "monitoramento", inspecao: "inspeção", raleio: "raleio",
  };
  function rotulo(codigo) {
    const c = String(codigo || "");
    return ROTULOS[c.toLowerCase()] || c.replace(/_/g, " ");
  }

  function formatIsoDateShort(isoStr) {
    if (!isoStr) return "—";
    // o servidor envia até 9 casas de fração de segundo; o Date só aceita 3
    const d = new Date(String(isoStr).replace(/(\.\d{3})\d+/, "$1"));
    if (Number.isNaN(d.getTime())) return String(isoStr).slice(0, 16);
    const dd = String(d.getDate()).padStart(2, "0");
    const mm = String(d.getMonth() + 1).padStart(2, "0");
    const yyyy = d.getFullYear();
    const hh = String(d.getHours()).padStart(2, "0");
    const mi = String(d.getMinutes()).padStart(2, "0");
    return `${dd}/${mm}/${yyyy} ${hh}:${mi}`;
  }

  function updateLatencyBadge(resp) {
    if (!resp || !resp.headers) return;
    const us = resp.headers.get("X-Response-Time-Us") || resp.headers.get("x-response-time-us");
    const eng = resp.headers.get("X-Engine") || resp.headers.get("x-engine");
    if (us !== null) {
      $("latencyValue").textContent = formatLatencyUs(us);
      const dot = $("engineDot");
      if (dot) {
        dot.classList.add("flash");
        setTimeout(() => dot.classList.remove("flash"), 240);
      }
    }
    if (eng) {
      $("engineVersion").textContent = eng;
    }
  }

  function buildAuthHeaders(extra = {}) {
    const headers = Object.assign({}, extra);
    if (state.auth.token && !headers.Authorization && !headers.authorization) {
      headers.Authorization = `Bearer ${state.auth.token}`;
    }
    return headers;
  }

  async function apiFetchJson(url, options = {}) {
    const reqOpts = Object.assign({}, options);
    reqOpts.headers = buildAuthHeaders(options.headers || {});
    const resp = await fetch(url, reqOpts);
    updateLatencyBadge(resp);
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      throw new Error(data.detail || `Erro HTTP ${resp.status}`);
    }
    return { data, resp };
  }

  // --- Autenticacao JWT (em memoria) ---
  function decodeJwtPayload(token) {
    try {
      const parts = String(token || "").split(".");
      if (parts.length !== 3) return null;
      const b64 = parts[1].replace(/-/g, "+").replace(/_/g, "/");
      const padded = b64 + "=".repeat((4 - (b64.length % 4)) % 4);
      return JSON.parse(atob(padded));
    } catch (_e) {
      return null;
    }
  }

  function renderAuthState() {
    const guest = $("authGuestGroup");
    const userGrp = $("authUserGroup");
    const hint = $("npAuthHint");
    const flHint = $("flAuthHint");
    const spHint = $("spAuthHint");
    if (!guest || !userGrp) return;

    if (state.auth.token && state.auth.user) {
      guest.classList.add("hidden");
      userGrp.classList.remove("hidden");
      $("authUserName").textContent = state.auth.user.name || state.auth.user.email || "Usuário";
      $("authUserRole").textContent = state.auth.user.role || "user";
      const activeMsg = `Conectado como ${state.auth.user.email || state.auth.user.name} (${state.auth.user.role}).`;
      if (hint) hint.textContent = activeMsg;
      if (flHint) flHint.textContent = activeMsg;
      if (spHint) spHint.textContent = activeMsg;
      if ($("adminAuthHint")) $("adminAuthHint").textContent = `${activeMsg} Controles de propriedades, chaves IoT SHA-256 e auditoria liberados.`;
    } else {
      guest.classList.remove("hidden");
      userGrp.classList.add("hidden");
      const guestMsg = 'Entre no topo da página para usar esta área.';
      if (hint) hint.textContent = guestMsg;
      if (flHint) flHint.textContent = guestMsg;
      if (spHint) spHint.textContent = 'Entre no topo da página para salvar planos.';
      if ($("adminAuthHint")) $("adminAuthHint").textContent = "Entre como administrador para cadastrar propriedades, gerar chaves das estações e ver a auditoria.";
    }
  }

  async function loginWithCredentials(email, password) {
    try {
      const resp = await fetch("/api/v1/auth/login", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ email, password }),
      });
      updateLatencyBadge(resp);
      const data = await resp.json().catch(() => ({}));
      if (!resp.ok) {
        throw new Error(data.detail || `Falha no login (HTTP ${resp.status})`);
      }

      const token = data.token || data.access_token;
      if (!token) {
        throw new Error("Servidor não retornou token JWT.");
      }

      const claims = decodeJwtPayload(token) || {};
      const user = data.user || {
        email: data.email || claims.sub || email,
        name: data.name || claims.name || email.split("@")[0],
        role: data.role || claims.role || "admin",
      };

      state.auth.token = token;
      state.auth.user = user;
      renderAuthState();
      closeAuthModal();
      showToast(`Você entrou como ${user.name} (${user.role}).`);
      loadIoTKeys().catch(() => {});
      loadAuditLogs().catch(() => {});
      loadStorageStatus().catch(() => {});
      if (user.role === "admin") {
        loadSecurityAudit().catch(() => {});
      }
      return true;
    } catch (err) {
      showToast(`Erro de autenticação: ${err.message}`);
      return false;
    }
  }

  function logoutJwt() {
    state.auth.token = null;
    state.auth.user = null;
    state.iotKeys = [];
    state.auditLogs = [];
    state.storageStatus = null;
    state.securityAudit = null;
    renderAuthState();
    renderIoTKeys();
    renderAuditLogs();
    renderStorageStatus();
    renderSecurityAudit();
    showToast("Você saiu da conta.");
  }

  function openAuthModal() {
    const el = $("authModalBackdrop");
    if (el) el.classList.remove("hidden");
  }

  function closeAuthModal() {
    const el = $("authModalBackdrop");
    if (el) el.classList.add("hidden");
  }

  // --- Cores Cartograficas por Indice ---
  function getParcelColor(parcel, mode) {
    if (mode === "crop") {
      return parcel.crop_type === "uva" ? "#7A1F3D" : "#1E4D3B";
    }
    if (mode === "disease") {
      if (parcel.disease_pct >= 8) return "#B8335B";
      if (parcel.disease_pct >= 4) return "#C97A16";
      return "#2D8A65";
    }
    if (mode === "ndre") {
      if (parcel.ndre_current >= 0.48) return "#278762";
      if (parcel.ndre_current >= 0.43) return "#C97A16";
      return "#A83358";
    }
    if (parcel.ndvi_current >= 0.78) return "#2A8F68";
    if (parcel.ndvi_current >= 0.72) return "#C97A16";
    return "#A83358";
  }

  function renderLegend() {
    const title = $("legendTitle");
    const scale = $("legendScale");
    if (!title || !scale) return;

    if (state.subzonesActive) {
      title.textContent = "Subzonas VRA 2×2 · Taxa de Calda";
      scale.innerHTML = [
        ["#2A8F68", "Baixa (< 270 L/ha)"],
        ["#C97A16", "Média (270–339 L/ha)"],
        ["#B8335B", "Alta (≥ 340 L/ha)"],
      ]
        .map(
          ([hex, txt]) =>
            `<span class="legend-item"><i class="legend-swatch" style="background:${hex}"></i>${escapeHtml(txt)}</span>`
        )
        .join("");
      return;
    }

    const specs = {
      ndvi: {
        label: "NDVI · Vigor Vegetativo",
        items: [
          ["#2A8F68", "Alto (≥ 0,78)"],
          ["#C97A16", "Médio (0,72–0,77)"],
          ["#A83358", "Atenção (< 0,72)"],
        ],
      },
      ndre: {
        label: "NDRE · Clorofila / Nitrogênio",
        items: [
          ["#278762", "Ótimo (≥ 0,48)"],
          ["#C97A16", "Moderado (0,43–0,47)"],
          ["#A83358", "Baixo (< 0,43)"],
        ],
      },
      disease: {
        label: "Sanidade · Sintomas Foliares",
        items: [
          ["#2D8A65", "Baixo (< 4%)"],
          ["#C97A16", "Alerta (4–7,9%)"],
          ["#B8335B", "Crítico (≥ 8%)"],
        ],
      },
      crop: {
        label: "Cultura de Clima Temperado",
        items: [
          ["#7A1F3D", "Uva (Vinífera)"],
          ["#1E4D3B", "Maçã (Gala / Fuji)"],
        ],
      },
    };

    const current = specs[state.indexLayer] || specs.ndvi;
    title.textContent = current.label;
    scale.innerHTML = current.items
      .map(
        ([hex, txt]) =>
          `<span class="legend-item"><i class="legend-swatch" style="background:${hex}"></i>${escapeHtml(txt)}</span>`
      )
      .join("");
  }

  // --- Mapa Leaflet 1.9.4 + Fallback SVG Interativo ---
  function initMapEngine() {
    if (typeof window.L === "undefined") {
      activateSvgFallback("Mapa offline");
      return;
    }

    try {
      const map = window.L.map("leafletMap", {
        center: [CENTER_LAT, CENTER_LON],
        zoom: 14,
        zoomControl: true,
      });

      const satLayer = window.L.tileLayer(
        "https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{z}/{y}/{x}",
        { maxZoom: 19, attribution: "Esri World Imagery" }
      );
      const topoLayer = window.L.tileLayer(
        "https://{s}.tile.openstreetmap.org/{z}/{x}/{y}.png",
        { maxZoom: 19, attribution: "OpenStreetMap" }
      );

      satLayer.addTo(map);
      state.map = map;
      state.tileLayers = { satellite: satLayer, topo: topoLayer };
      if ($("mapEnginePill")) $("mapEnginePill").textContent = "Leaflet 1.9.4";

      // Localizador GPS no mapa via botão direito ou Ctrl/Cmd+clique
      map.on("contextmenu", (ev) => {
        if (ev && ev.originalEvent) ev.originalEvent.preventDefault();
        if (ev && ev.latlng) {
          locateGpsAt(ev.latlng.lat, ev.latlng.lng);
        }
      });
      map.on("click", (ev) => {
        if (ev && ev.originalEvent && (ev.originalEvent.ctrlKey || ev.originalEvent.metaKey) && ev.latlng) {
          locateGpsAt(ev.latlng.lat, ev.latlng.lng);
        }
      });
    } catch (_err) {
      activateSvgFallback("Mapa simplificado");
    }
  }

  function activateSvgFallback(label) {
    state.useSvgFallback = true;
    $("leafletMap").classList.add("hidden");
    $("svgFallbackMap").classList.remove("hidden");
    if ($("mapEnginePill")) $("mapEnginePill").textContent = label;
    renderSvgParcels();
  }

  function renderMapParcels(refit = false) {
    renderLegend();
    if (state.useSvgFallback || !state.map) {
      renderSvgParcels();
      return;
    }

    state.polygonLayers.forEach((layer) => state.map.removeLayer(layer));
    state.polygonLayers.clear();

    const bounds = [];
    state.parcels.forEach((p) => {
      const ring = p.geometry && p.geometry.coordinates && p.geometry.coordinates[0];
      if (!Array.isArray(ring)) return;
      const latlngs = ring.map(([lon, lat]) => [lat, lon]);
      bounds.push(...latlngs);

      const selected = p.id === state.selectedParcelId;
      const color = getParcelColor(p, state.indexLayer);
      const poly = window.L.polygon(latlngs, {
        color: selected ? "#FFFFFF" : color,
        weight: selected ? 2.8 : 1.5,
        fillColor: color,
        fillOpacity: selected ? 0.62 : 0.42,
      }).addTo(state.map);

      poly.bindTooltip(
        `<strong>${escapeHtml(p.name)}</strong><br/>NDVI ${Number(p.ndvi_current || 0).toFixed(2)} · Doença ${Number(p.disease_pct || 0).toFixed(1)}%`,
        { sticky: true }
      );
      poly.on("click", (ev) => {
        if (ev && ev.originalEvent && (ev.originalEvent.ctrlKey || ev.originalEvent.metaKey) && ev.latlng) {
          locateGpsAt(ev.latlng.lat, ev.latlng.lng);
          return;
        }
        selectParcel(p.id);
      });
      poly.on("contextmenu", (ev) => {
        if (ev && ev.originalEvent) ev.originalEvent.preventDefault();
        if (ev && ev.latlng) {
          locateGpsAt(ev.latlng.lat, ev.latlng.lng);
        }
      });
      state.polygonLayers.set(p.id, poly);
    });

    if (bounds.length > 0 && (!renderMapParcels._fitted || refit)) {
      state.map.fitBounds(bounds, { padding: [26, 26] });
      renderMapParcels._fitted = true;
    }
  }

  function renderSvgParcels() {
    const svg = $("svgFallbackMap");
    if (!svg || state.parcels.length === 0) return;

    let minLon = Infinity;
    let maxLon = -Infinity;
    let minLat = Infinity;
    let maxLat = -Infinity;
    state.parcels.forEach((p) => {
      const ring = p.geometry && p.geometry.coordinates && p.geometry.coordinates[0];
      if (!Array.isArray(ring)) return;
      ring.forEach(([lon, lat]) => {
        if (lon < minLon) minLon = lon;
        if (lon > maxLon) maxLon = lon;
        if (lat < minLat) minLat = lat;
        if (lat > maxLat) maxLat = lat;
      });
    });

    const padX = 70;
    const padY = 48;
    const W = 760;
    const H = 440;
    const spanLon = Math.max(maxLon - minLon, 0.001);
    const spanLat = Math.max(maxLat - minLat, 0.001);
    const proj = (lon, lat) => [
      padX + ((lon - minLon) / spanLon) * (W - 2 * padX),
      H - padY - ((lat - minLat) / spanLat) * (H - 2 * padY),
    ];

    let grid = "";
    for (let x = 80; x < W; x += 100) {
      grid += `<line x1="${x}" y1="0" x2="${x}" y2="${H}" stroke="#1E2C26" stroke-width="1"/>`;
    }
    for (let y = 60; y < H; y += 80) {
      grid += `<line x1="0" y1="${y}" x2="${W}" y2="${y}" stroke="#1E2C26" stroke-width="1"/>`;
    }

    const shapes = state.parcels
      .map((p) => {
        const ring = p.geometry && p.geometry.coordinates && p.geometry.coordinates[0];
        if (!Array.isArray(ring)) return "";
        const pts = ring.map(([lon, lat]) => proj(lon, lat));
        const ptsAttr = pts.map(([x, y]) => `${x.toFixed(1)},${y.toFixed(1)}`).join(" ");
        const cx = pts.reduce((a, b) => a + b[0], 0) / pts.length;
        const cy = pts.reduce((a, b) => a + b[1], 0) / pts.length;
        const selected = p.id === state.selectedParcelId;
        const fill = getParcelColor(p, state.indexLayer);
        return `
          <g class="svg-parcel" data-id="${escapeHtml(p.id)}" style="cursor:pointer">
            <polygon points="${ptsAttr}" fill="${fill}" fill-opacity="${selected ? 0.65 : 0.4}" stroke="${selected ? "#FFFFFF" : fill}" stroke-width="${selected ? 2.5 : 1.4}" />
            <text x="${cx.toFixed(1)}" y="${(cy - 4).toFixed(1)}" text-anchor="middle" fill="#F2F7F5" font-size="11.5" font-weight="700">${escapeHtml(p.code)}</text>
            <text x="${cx.toFixed(1)}" y="${(cy + 12).toFixed(1)}" text-anchor="middle" fill="#D5E3DC" font-size="10.5">${escapeHtml(p.cultivar)}</text>
          </g>
        `;
      })
      .join("");

    const subzoneShapes =
      state.subzonesActive && Array.isArray(state.subzonesFeatures)
        ? state.subzonesFeatures
            .map((feat) => {
              const ring = feat.geometry && feat.geometry.coordinates && feat.geometry.coordinates[0];
              if (!Array.isArray(ring)) return "";
              const props = feat.properties || {};
              const pts = ring.map(([lon, lat]) => proj(lon, lat));
              const ptsAttr = pts.map(([x, y]) => `${x.toFixed(1)},${y.toFixed(1)}`).join(" ");
              const cx = pts.reduce((a, b) => a + b[0], 0) / pts.length;
              const cy = pts.reduce((a, b) => a + b[1], 0) / pts.length;
              const zFill = getSubzoneColor(props);
              return `
                <g class="svg-subzone">
                  <polygon points="${ptsAttr}" fill="${zFill}" fill-opacity="0.58" stroke="#FFFFFF" stroke-width="1.3" stroke-dasharray="4 3" />
                  <text x="${cx.toFixed(1)}" y="${cy.toFixed(1)}" text-anchor="middle" fill="#FFFFFF" font-size="9.5" font-family="IBM Plex Mono, monospace">${escapeHtml(props.spray_l_ha ?? "")} L/ha</text>
                </g>
              `;
            })
            .join("")
        : "";

    svg.innerHTML = `
      ${grid}
      <text x="16" y="24" fill="#93A69D" font-size="11" font-family="IBM Plex Mono, monospace">VACARIA/RS · -28.514, -50.882 · MODO VETORIAL INTERATIVO (${state.parcels.length} TALHÕES)</text>
      ${shapes}
      ${subzoneShapes}
    `;

    svg.querySelectorAll(".svg-parcel").forEach((g) => {
      g.addEventListener("click", () => selectParcel(g.getAttribute("data-id")));
    });
  }

  function renderParcelStrip() {
    const strip = $("parcelStrip");
    if (!strip) return;
    strip.innerHTML = state.parcels
      .map((p) => {
        const active = p.id === state.selectedParcelId ? "active" : "";
        return `
          <button type="button" class="parcel-chip ${active}" data-parcel-id="${escapeHtml(p.id)}">
            <span class="p-code mono"><span>${escapeHtml(p.code)}</span><span>${Number(p.area_ha || 0).toFixed(1)} ha</span></span>
            <span class="p-name">${escapeHtml(p.cultivar)}</span>
            <span class="p-sub mono">NDVI ${Number(p.ndvi_current || 0).toFixed(2)} · ${Number(p.disease_pct || 0).toFixed(1)}%</span>
          </button>
        `;
      })
      .join("");

    strip.querySelectorAll(".parcel-chip").forEach((btn) => {
      btn.addEventListener("click", () => selectParcel(btn.getAttribute("data-parcel-id")));
    });

    const wbSel = $("wbParcelSelect");
    if (wbSel) {
      wbSel.innerHTML = state.parcels
        .map((p) => `<option value="${escapeHtml(p.id)}">${escapeHtml(p.code)} · ${escapeHtml(p.cultivar)} (${Number(p.area_ha || 0).toFixed(1)} ha)</option>`)
        .join("");
      if (state.selectedParcelId) wbSel.value = state.selectedParcelId;
    }
  }

  function renderSelectedParcelDetails() {
    const p = state.parcels.find((item) => item.id === state.selectedParcelId) || state.parcels[0];
    if (!p) return;

    $("selCode").textContent = `${p.code} · ${p.crop_type === "uva" ? "VITICULTURA" : "POMICULTURA"}`;
    $("selName").textContent = p.name;
    $("selAreaAlt").textContent = `${Number(p.area_ha || 0).toFixed(1)} ha · ${p.altitude_m} m`;
    $("selTrainingChill").textContent = `${p.training_system} · ${p.chilling_hours_req} HF`;
    $("selSpectral").textContent = `${Number(p.ndvi_current || 0).toFixed(2)} / ${Number(p.ndre_current || 0).toFixed(2)}`;
    $("selDisease").textContent = `${Number(p.disease_pct || 0).toFixed(1)}%`;
    $("selYield").textContent = `${Number(p.clusters_3d_est || 0).toLocaleString("pt-BR")} · ${Number(p.estimated_yield_t_ha || 0).toFixed(1)} t/ha`;
    $("selAction").textContent = p.recommended_action;
    if ($("wbParcelSelect")) $("wbParcelSelect").value = p.id;
    if ($("wbParcelSummary")) {
      $("wbParcelSummary").textContent = `${Number(p.area_ha || 0).toFixed(1)} ha · NDVI ${Number(p.ndvi_current || 0).toFixed(2)} · ${Number(p.disease_pct || 0).toFixed(1)}% sintomas`;
    }
    updateCopilotParcelContextTag();
  }

  function selectParcel(parcelId) {
    if (!parcelId) return;
    const changed = state.selectedParcelId !== parcelId;
    state.selectedParcelId = parcelId;
    if (changed && state.subzonesActive) {
      clearSubzonesOverlay(true);
    }
    renderParcelStrip();
    renderSelectedParcelDetails();
    renderMapParcels(false);
    loadSatelliteScenes(parcelId);
    loadFieldLogs(parcelId);
    loadSprayWindows(parcelId).catch(() => {});
    loadSavedSprayPlans(parcelId).catch(() => {});
    if ($("sprayParcelTag")) {
      const pObj = state.parcels.find((p) => p.id === parcelId);
      $("sprayParcelTag").textContent = pObj ? `${pObj.code} (${pObj.area_ha} ha)` : `Parcela ${parcelId}`;
    }
    updateCopilotParcelContextTag();
    if ($("ecoScope") && $("ecoScope").value === "selected") {
      runEconomicsSimulation();
    }
  }

  async function refreshParcels(selectId = null, refitMap = false) {
    const qs = state.selectedPropertyId
      ? `?property_id=${encodeURIComponent(state.selectedPropertyId)}`
      : "";
    const { data: parcels } = await apiFetchJson(`/api/v1/parcels${qs}`);
    state.parcels = Array.isArray(parcels) ? parcels : [];
    syncIoTKeyParcelSelect();
    if (state.parcels.length > 0) {
      if (selectId && state.parcels.some((p) => p.id === selectId)) {
        state.selectedParcelId = selectId;
      } else if (!state.parcels.some((p) => p.id === state.selectedParcelId)) {
        state.selectedParcelId = state.parcels[0].id;
      }
      renderParcelStrip();
      renderSelectedParcelDetails();
      renderMapParcels(refitMap);
    } else {
      renderParcelStrip();
      renderMapParcels(false);
    }
  }

  // --- Spatial Studio v5.1: Subzonas VRA 2x2, Importacao GeoJSON/KML/WKT e Localizador GPS ---
  function getSubzoneColor(props) {
    const spray = Number(props && props.spray_l_ha);
    const label = String((props && props.priority_label) || "").toLowerCase();
    if (label.includes("alt") || (Number.isFinite(spray) && spray >= 340)) return "#B8335B";
    if (label.includes("med") || label.includes("méd") || (Number.isFinite(spray) && spray >= 270)) return "#C97A16";
    return "#2A8F68";
  }

  function clearSubzonesOverlay(resetButton = true) {
    if (state.map && state.subzonesLayerGroup) {
      state.map.removeLayer(state.subzonesLayerGroup);
    }
    state.subzonesLayerGroup = null;
    state.subzonesFeatures = [];
    if (resetButton) {
      state.subzonesActive = false;
      const btn = $("btnToggleSubzones");
      if (btn) {
        btn.classList.remove("active");
        btn.setAttribute("aria-pressed", "false");
      }
    }
    renderLegend();
    if (state.useSvgFallback) {
      renderSvgParcels();
    }
  }

  async function loadAndRenderSubzones() {
    const pid = state.selectedParcelId || (state.parcels[0] && state.parcels[0].id);
    if (!pid) {
      showToast("Selecione uma parcela para gerar as subzonas VRA 2×2.");
      return;
    }

    const btn = $("btnToggleSubzones");
    if (btn) btn.disabled = true;

    try {
      const { data } = await apiFetchJson(`/api/v1/parcels/${encodeURIComponent(pid)}/zones?rows=2&cols=2`);
      const features = Array.isArray(data.features) ? data.features : [];
      clearSubzonesOverlay(false);

      if (features.length === 0) {
        showToast(`Nenhuma subzona VRA gerada para a parcela ${pid}.`);
        clearSubzonesOverlay(true);
        return;
      }

      state.subzonesFeatures = features;
      state.subzonesActive = true;
      if (btn) {
        btn.classList.add("active");
        btn.setAttribute("aria-pressed", "true");
      }

      if (!state.useSvgFallback && state.map && typeof window.L !== "undefined") {
        const group = window.L.layerGroup();
        const zoneBounds = [];

        features.forEach((feat) => {
          const ring = feat.geometry && feat.geometry.coordinates && feat.geometry.coordinates[0];
          if (!Array.isArray(ring)) return;
          const props = feat.properties || {};
          const latlngs = ring.map(([lon, lat]) => [lat, lon]);
          zoneBounds.push(...latlngs);
          const fill = getSubzoneColor(props);

          const poly = window.L.polygon(latlngs, {
            color: "#FFFFFF",
            weight: 1.8,
            dashArray: "5 4",
            fillColor: fill,
            fillOpacity: 0.62,
          });

          const infoHtml = `
            <div class="mono" style="font-size:11.5px;line-height:1.45">
              <strong>${escapeHtml(props.zone_id || "Subzona")}</strong> (L${escapeHtml(props.row ?? "—")}·C${escapeHtml(props.col ?? "—")})<br/>
              Área: <strong>${Number(props.area_ha || 0).toFixed(2)} ha</strong><br/>
              NDVI Zona: <strong>${Number(props.ndvi_zone || 0).toFixed(2)}</strong><br/>
              Calda VRA: <strong>${Number(props.spray_l_ha || 0).toFixed(0)} L/ha</strong><br/>
              Prioridade: ${escapeHtml(props.priority_label || "—")}
            </div>
          `;
          poly.bindTooltip(infoHtml, { sticky: true });
          poly.bindPopup(infoHtml);
          poly.addTo(group);
        });

        group.addTo(state.map);
        state.subzonesLayerGroup = group;
        if (zoneBounds.length > 0) {
          state.map.fitBounds(zoneBounds, { padding: [36, 36], maxZoom: 16 });
        }
      } else {
        renderSvgParcels();
      }

      renderLegend();
      showToast(`Subzonas VRA 2×2 exibidas (${features.length} zonas) na parcela ${pid}.`);
    } catch (err) {
      clearSubzonesOverlay(true);
      showToast(`Erro ao carregar subzonas VRA: ${err.message}`);
    } finally {
      if (btn) btn.disabled = false;
    }
  }

  function toggleSubzonesOverlay() {
    if (state.subzonesActive) {
      clearSubzonesOverlay(true);
      showToast("Camada de subzonas VRA 2×2 ocultada.");
    } else {
      loadAndRenderSubzones();
    }
  }

  function clearSpatialPreview() {
    if (state.map && state.previewLayerGroup) {
      state.map.removeLayer(state.previewLayerGroup);
    }
    state.previewLayerGroup = null;
  }

  function renderSpatialPreview(features) {
    clearSpatialPreview();
    if (state.useSvgFallback || !state.map || typeof window.L === "undefined") return;
    if (!Array.isArray(features) || features.length === 0) return;

    const group = window.L.layerGroup();
    const previewBounds = [];

    features.forEach((f) => {
      const ring = f.geometry && f.geometry.coordinates && f.geometry.coordinates[0];
      if (!Array.isArray(ring)) return;
      const latlngs = ring.map(([lon, lat]) => [lat, lon]);
      previewBounds.push(...latlngs);
      const hasOverlap = Array.isArray(f.overlaps_with) && f.overlaps_with.length > 0;
      const stroke = hasOverlap ? "#D4527D" : "#EAB04E";

      const poly = window.L.polygon(latlngs, {
        color: stroke,
        weight: 2.4,
        dashArray: "6 4",
        fillColor: stroke,
        fillOpacity: 0.25,
      });
      poly.bindTooltip(
        `<strong>Prévia: ${escapeHtml(f.code || "GIS")}</strong> · ${escapeHtml(f.name || "")}<br/>${Number(f.area_ha || 0).toFixed(2)} ha · ${Number(f.perimeter_m || 0).toFixed(0)} m`,
        { sticky: true }
      );
      poly.addTo(group);
    });

    group.addTo(state.map);
    state.previewLayerGroup = group;
    if (previewBounds.length > 0) {
      state.map.fitBounds(previewBounds, { padding: [36, 36], maxZoom: 16 });
    }
  }

  function buildSpatialPayload() {
    const content = ($("spatialRawInput") && $("spatialRawInput").value ? $("spatialRawInput").value : "").trim();
    const format = ($("spFormatSelect") && $("spFormatSelect").value) || "auto";
    const defaultCropType = ($("spDefaultCrop") && $("spDefaultCrop").value) || "uva";
    const defaultCultivar =
      ($("spDefaultCultivar") && $("spDefaultCultivar").value.trim()) || "Pinot Noir";
    const defaultAltitudeM = Math.round(Number(($("spDefaultAltitude") && $("spDefaultAltitude").value) || 975));
    const propertyId = ($("spPropertyId") && $("spPropertyId").value) || state.selectedPropertyId || "prop-vacaria-01";

    return {
      content,
      format,
      default_crop_type: defaultCropType,
      default_cultivar: defaultCultivar,
      default_altitude_m: Number.isFinite(defaultAltitudeM) ? defaultAltitudeM : 975,
      property_id: propertyId,
    };
  }

  function renderSpatialAnalysisCard(data) {
    const card = $("spatialAnalysisCard");
    if (!card || !data) return;

    const features = Array.isArray(data.features) ? data.features : [];
    const anyOverlap = features.some((f) => Array.isArray(f.overlaps_with) && f.overlaps_with.length > 0);
    const fmtDetected = String(data.format_detected || "auto").toUpperCase();

    const pill = $("spatialFormatPill");
    if (pill) pill.textContent = `Formato: ${fmtDetected}`;

    card.classList.remove("hidden");
    card.classList.toggle("has-overlap", anyOverlap);

    const rowsHtml = features
      .map((f) => {
        const overlaps = Array.isArray(f.overlaps_with) ? f.overlaps_with : [];
        const hasOv = overlaps.length > 0;
        const cLon = Array.isArray(f.centroid) ? Number(f.centroid[0]).toFixed(5) : "—";
        const cLat = Array.isArray(f.centroid) ? Number(f.centroid[1]).toFixed(5) : "—";
        const badgeHtml = hasOv
          ? `<span class="overlap-badge is-warn mono">Sobreposição: ${escapeHtml(overlaps.join(", "))}</span>`
          : `<span class="overlap-badge is-clean mono">Sem sobreposição</span>`;

        return `
          <div class="spatial-feature-row ${hasOv ? "has-overlap" : ""}">
            <div class="spatial-feature-head">
              <span class="spatial-feature-title">${escapeHtml(f.code || "GIS")} · ${escapeHtml(f.name || "Talhão")}</span>
              ${badgeHtml}
            </div>
            <div class="spatial-feature-meta mono">
              <span>${escapeHtml((f.crop_type || "uva").toUpperCase())} · ${escapeHtml(f.cultivar || "—")}</span>
              <span>Área: <strong>${Number(f.area_ha || 0).toFixed(2)} ha</strong></span>
              <span>Perímetro: <strong>${Number(f.perimeter_m || 0).toFixed(1)} m</strong></span>
              <span>Vértices: ${escapeHtml(String(f.vertex_count ?? "—"))}</span>
              <span>Centroide: [${escapeHtml(cLon)}, ${escapeHtml(cLat)}]</span>
            </div>
          </div>
        `;
      })
      .join("");

    card.innerHTML = `
      <div class="spatial-summary-strip">
        <div class="spatial-stat">
          <span class="spatial-stat-label">Formato</span>
          <strong class="spatial-stat-val mono">${escapeHtml(fmtDetected)}</strong>
        </div>
        <div class="spatial-stat">
          <span class="spatial-stat-label">Feições</span>
          <strong class="spatial-stat-val mono">${escapeHtml(String(data.features_count ?? features.length))}</strong>
        </div>
        <div class="spatial-stat">
          <span class="spatial-stat-label">Área Total</span>
          <strong class="spatial-stat-val mono">${Number(data.total_area_ha || 0).toFixed(2)} ha</strong>
        </div>
        <div class="spatial-stat">
          <span class="spatial-stat-label">Perímetro Total</span>
          <strong class="spatial-stat-val mono">${Number(data.total_perimeter_m || 0).toFixed(1)} m</strong>
        </div>
      </div>
      <div class="spatial-features-list">${rowsHtml}</div>
    `;
  }

  async function analyzeSpatialContent() {
    const payload = buildSpatialPayload();
    if (!payload.content) {
      showToast("Cole um GeoJSON, KML ou WKT, ou clique em um dos exemplos acima.");
      return;
    }

    const btn = $("btnAnalyzeSpatial");
    if (btn) btn.disabled = true;

    try {
      const { data } = await apiFetchJson("/api/v1/geo/analyze", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload),
      });
      state.lastSpatialAnalysis = data;
      renderSpatialAnalysisCard(data);
      renderSpatialPreview(data.features);

      const overlapCount = (data.features || []).filter(
        (f) => Array.isArray(f.overlaps_with) && f.overlaps_with.length > 0
      ).length;
      showToast(
        overlapCount > 0
          ? `Análise (${data.format_detected}): ${data.features_count} feição(ões), ${Number(data.total_area_ha || 0).toFixed(2)} ha — atenção: ${overlapCount} sobreposição(ões) detectada(s).`
          : `Análise (${data.format_detected}): ${data.features_count} feição(ões), ${Number(data.total_area_ha || 0).toFixed(2)} ha, sem sobreposição.`
      );
    } catch (err) {
      showToast(`Erro na análise espacial: ${err.message}`);
    } finally {
      if (btn) btn.disabled = false;
    }
  }

  async function importSpatialContent() {
    const payload = buildSpatialPayload();
    if (!payload.content) {
      showToast("Cole um GeoJSON, KML ou WKT, ou carregue um arquivo GIS antes de importar.");
      return;
    }
    if (!state.auth.token) {
      showToast('Entre no topo da página para continuar.');
      openAuthModal();
      return;
    }

    const btn = $("btnImportSpatial");
    if (btn) btn.disabled = true;

    try {
      const { data } = await apiFetchJson("/api/v1/parcels/import-spatial", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload),
      });

      clearSpatialPreview();
      const imported = Array.isArray(data.parcels) ? data.parcels : [];
      const skipped = Array.isArray(data.skipped) ? data.skipped : [];
      const firstId = imported[0] && imported[0].id ? imported[0].id : null;

      await refreshParcels(firstId, true);

      // Enquadra os polígonos recém-importados no mapa Leaflet
      if (!state.useSvgFallback && state.map && imported.length > 0) {
        const importedBounds = [];
        imported.forEach((p) => {
          const ring = p.geometry && p.geometry.coordinates && p.geometry.coordinates[0];
          if (Array.isArray(ring)) {
            ring.forEach(([lon, lat]) => importedBounds.push([lat, lon]));
          }
        });
        if (importedBounds.length > 0) {
          state.map.fitBounds(importedBounds, { padding: [36, 36], maxZoom: 16 });
        }
      }

      if (firstId) {
        loadSatelliteScenes(firstId);
        loadFieldLogs(firstId);
      }
      runOptimizer();

      const card = $("spatialAnalysisCard");
      if (card) {
        card.classList.remove("hidden", "has-overlap");
        const codes = imported.map((p) => p.code || p.id).join(", ");
        const skippedNote = skipped.length > 0 ? ` · Ignorados: ${skipped.length}` : "";
        card.innerHTML = `
          <div class="spatial-feature-row">
            <div class="spatial-feature-head">
              <span class="spatial-feature-title">Importação concluída (${data.imported_count ?? imported.length} parcela(s))</span>
              <span class="overlap-badge is-clean mono">Gravado</span>
            </div>
            <div class="spatial-feature-meta mono">
              <span>Códigos: <strong>${escapeHtml(codes || "—")}</strong>${escapeHtml(skippedNote)}</span>
            </div>
          </div>
        `;
      }

      showToast(
        `${data.imported_count ?? imported.length} parcela(s) importada(s) e mostradas no mapa.`
      );
    } catch (err) {
      showToast(`Erro ao importar geometria: ${err.message}`);
    } finally {
      if (btn) btn.disabled = false;
    }
  }

  function renderGpsPin(lat, lon, labelHtml) {
    if (state.useSvgFallback || !state.map || typeof window.L === "undefined") return;
    if (state.gpsMarker) {
      state.map.removeLayer(state.gpsMarker);
      state.gpsMarker = null;
    }
    const icon = window.L.divIcon({
      className: "vf-gps-pin-wrap",
      html: '<div class="vf-gps-pin"></div>',
      iconSize: [16, 16],
      iconAnchor: [8, 8],
    });
    const marker = window.L.marker([lat, lon], { icon }).addTo(state.map);
    if (labelHtml) {
      marker.bindTooltip(labelHtml, { direction: "top", offset: [0, -8] });
      marker.bindPopup(labelHtml);
    }
    state.gpsMarker = marker;
  }

  async function locateGpsAt(latRaw, lonRaw) {
    const lat = Number(latRaw);
    const lon = Number(lonRaw);
    if (!Number.isFinite(lat) || !Number.isFinite(lon)) {
      showToast("Informe latitude e longitude válidas.");
      return;
    }

    if ($("gpsLatInput")) $("gpsLatInput").value = lat.toFixed(5);
    if ($("gpsLonInput")) $("gpsLonInput").value = lon.toFixed(5);

    try {
      const { data } = await apiFetchJson(
        `/api/v1/geo/locate?lat=${encodeURIComponent(lat.toFixed(6))}&lon=${encodeURIComponent(lon.toFixed(6))}`
      );
      const inside = data.inside_parcel || null;
      const nearest = data.nearest_parcel || null;
      const distM = Number(data.distance_m);
      const distStr = Number.isFinite(distM) && distM >= 0
        ? distM.toLocaleString("pt-BR", { minimumFractionDigits: 1, maximumFractionDigits: 1 })
        : "—";

      let summaryText = "";
      let pinHtml = "";

      if (inside) {
        selectParcel(inside.id);
        summaryText = `Ponto (${lat.toFixed(5)}, ${lon.toFixed(5)}) DENTRO de ${inside.code} · ${inside.name} (distância 0,0 m).`;
        pinHtml = `<strong>GPS dentro do talhão</strong><br/>${escapeHtml(inside.code)} · ${escapeHtml(inside.cultivar)}<br/><span class="mono">${lat.toFixed(5)}, ${lon.toFixed(5)}</span>`;
        showToast(`GPS localizado dentro de ${inside.code} (${inside.cultivar}).`);
      } else if (nearest) {
        selectParcel(nearest.id);
        summaryText = `Ponto (${lat.toFixed(5)}, ${lon.toFixed(5)}) fora dos talhões · Mais próxima: ${nearest.code} (${nearest.cultivar}) a ${distStr} m.`;
        pinHtml = `<strong>Fora dos talhões</strong><br/>Mais próxima: ${escapeHtml(nearest.code)} (${escapeHtml(distStr)} m)<br/><span class="mono">${lat.toFixed(5)}, ${lon.toFixed(5)}</span>`;
        showToast(`Fora dos talhões · Mais próxima: ${nearest.code} a ${distStr} m.`);
      } else {
        summaryText = `Nenhuma parcela encontrada próxima a (${lat.toFixed(5)}, ${lon.toFixed(5)}).`;
        pinHtml = `<strong>GPS</strong><br/><span class="mono">${lat.toFixed(5)}, ${lon.toFixed(5)}</span>`;
        showToast(summaryText);
      }

      if ($("gpsLocateResult")) {
        $("gpsLocateResult").textContent = summaryText;
      }
      renderGpsPin(lat, lon, pinHtml);
      if (state.map && !state.useSvgFallback) {
        state.map.panTo([lat, lon], { animate: true });
      }
    } catch (err) {
      showToast(`Erro ao localizar GPS: ${err.message}`);
    }
  }

  function locateBrowserGps() {
    if (!navigator.geolocation) {
      showToast("Geolocalização do navegador indisponível neste dispositivo.");
      return;
    }
    showToast("Consultando GPS do dispositivo...");
    navigator.geolocation.getCurrentPosition(
      (pos) => {
        locateGpsAt(pos.coords.latitude, pos.coords.longitude);
      },
      (err) => {
        showToast(`Não foi possível obter GPS do dispositivo: ${err.message}`);
      },
      { enableHighAccuracy: true, timeout: 8000 }
    );
  }

  // --- CRUD: Cadastro de Nova Parcela (POST /api/v1/parcels) ---
  function buildRectPolygon(latCenter, lonCenter, areaHa) {
    // Aproxima retângulo proporcional à área em hectares (1 ha ≈ 100m x 100m)
    const sideMeters = Math.sqrt(Math.max(0.2, areaHa) * 10000);
    const dLat = (sideMeters / 2) / 111320;
    const dLon = (sideMeters / 2) / (111320 * Math.cos((latCenter * Math.PI) / 180));
    const minLon = Number((lonCenter - dLon).toFixed(6));
    const maxLon = Number((lonCenter + dLon).toFixed(6));
    const minLat = Number((latCenter - dLat).toFixed(6));
    const maxLat = Number((latCenter + dLat).toFixed(6));

    return {
      geometry: {
        type: "Polygon",
        coordinates: [
          [
            [minLon, minLat],
            [maxLon, minLat],
            [maxLon, maxLat],
            [minLon, maxLat],
            [minLon, minLat],
          ],
        ],
      },
      bbox: [minLon, minLat, maxLon, maxLat],
    };
  }

  function suggestNextParcelDefaults() {
    const nextNum = state.parcels.length + 1;
    const codeEl = $("npCode");
    if (codeEl && !codeEl.value.trim()) {
      codeEl.value = `VF-${String(nextNum).padStart(2, "0")}`;
    }
    // Deslocamento leve para não sobrepor talhões existentes
    const latOffset = (nextNum % 3) * 0.0022;
    const lonOffset = (nextNum % 4) * 0.0026;
    if ($("npLat")) $("npLat").value = (-28.5095 + latOffset).toFixed(4);
    if ($("npLon")) $("npLon").value = (-50.8765 + lonOffset).toFixed(4);
  }

  async function handleCreateParcelSubmit(ev) {
    ev.preventDefault();
    if (!state.auth.token) {
      showToast('Entre no topo da página para continuar.');
      openAuthModal();
      return;
    }

    const code = ($("npCode").value || "").trim().toUpperCase();
    const name = ($("npName").value || "").trim();
    const cropType = $("npCropType").value || "uva";
    const cultivar = ($("npCultivar").value || "").trim();
    const areaHa = Number($("npAreaHa").value || 0);
    const altitudeM = Math.round(Number($("npAltitude").value || 970));
    const chillingReq = Math.round(Number($("npChilling").value || 350));
    const trainingSystem = ($("npTraining").value || "Espaldeira vertical (VSP)").trim();
    const lat = Number($("npLat").value || CENTER_LAT);
    const lon = Number($("npLon").value || CENTER_LON);

    if (!code || !name || !cultivar || !(areaHa > 0)) {
      showToast("Preencha código, nome, cultivar e área válida (> 0 ha).");
      return;
    }

    const { geometry, bbox } = buildRectPolygon(lat, lon, areaHa);
    const propertyId = ($("npPropertyId") && $("npPropertyId").value) || state.selectedPropertyId || "prop-vacaria-01";
    const payload = {
      property_id: propertyId,
      code,
      name,
      crop_type: cropType,
      cultivar,
      area_ha: areaHa,
      altitude_m: altitudeM,
      training_system: trainingSystem,
      chilling_hours_req: chillingReq,
      ndvi_current: cropType === "uva" ? 0.79 : 0.74,
      ndre_current: cropType === "uva" ? 0.51 : 0.46,
      disease_pct: 1.8,
      clusters_3d_est: Math.round(areaHa * 4200),
      estimated_yield_t_ha: cropType === "uva" ? 10.5 : 42.0,
      maturity_stage: 3,
      recommended_action: "Talhão recém-cadastrado: monitoramento IoT e STAC Sentinel-2 ativo.",
      geometry,
      bbox,
    };

    try {
      const { data: created } = await apiFetchJson("/api/v1/parcels", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload),
      });

      $("newParcelForm").reset();
      $("newParcelDrawer").classList.add("hidden");
      await refreshParcels(created.id || null, true);
      if (created.id) {
        loadSatelliteScenes(created.id);
      }
      runOptimizer();
      showToast(`Parcela ${created.code || code} salva.`);
    } catch (err) {
      showToast(`Erro ao cadastrar parcela: ${err.message}`);
    }
  }

  // --- Central de Alertas Automaticos (GET /api/v1/alerts + ESP32 Critical Sim) ---
  function alertCategoryLabel(cat) {
    const map = {
      geada: "Geada",
      mildio: "Míldio",
      sarna: "Sarna",
      hidrico: "Hídrico",
      sanidade: "Sanidade Crítica",
    };
    const key = String(cat || "").toLowerCase();
    return map[key] || cat || "Alerta";
  }

  function alertSeverityClass(sev) {
    const s = String(sev || "").toLowerCase();
    if (s.includes("crit")) return "sev-critico";
    if (s.includes("alt")) return "sev-alto";
    return "sev-moderado";
  }

  function renderAlertsList() {
    const host = $("alertsList");
    const countPill = $("alertsCountPill");
    const tabBadge = $("alertsTabBadge");
    if (!host) return;

    const activeAlerts = state.alerts.filter((a) => !a.resolved);
    const total = activeAlerts.length;

    if (countPill) {
      countPill.textContent = `${total} ${total === 1 ? "ativo" : "ativos"}`;
    }
    if (tabBadge) {
      tabBadge.textContent = String(total);
      tabBadge.classList.toggle("hidden", total === 0);
    }

    if (total === 0) {
      host.innerHTML = `<div class="muted-sm">Nenhum alerta ativo.</div>`;
      return;
    }

    host.innerHTML = activeAlerts
      .map((a) => {
        const sevCls = alertSeverityClass(a.severity);
        const catLabel = alertCategoryLabel(a.category);
        const parcelObj = state.parcels.find((p) => p.id === a.parcel_id);
        const parcelLabel = parcelObj ? `${parcelObj.code} (${parcelObj.cultivar})` : a.parcel_id;
        return `
          <div class="alert-item ${sevCls}">
            <div class="alert-item-head">
              <span class="alert-item-title">${escapeHtml(a.title || "Alerta Agronômico")}</span>
              <span class="alert-badges mono">
                <span class="alert-cat-pill">${escapeHtml(catLabel)}</span>
                <span class="alert-sev-pill ${sevCls}">${escapeHtml(rotulo(a.severity || "alto"))}</span>
              </span>
            </div>
            <p class="alert-item-msg">${escapeHtml(a.message || "")}</p>
            <div class="alert-item-meta mono">
              <span>Parcela ${escapeHtml(parcelLabel)} · ${escapeHtml(formatIsoDateShort(a.created_at))}</span>
              <button type="button" class="btn-ghost-sm btn-resolve-alert" data-alert-id="${escapeHtml(a.id)}">Resolver</button>
            </div>
          </div>
        `;
      })
      .join("");

    host.querySelectorAll(".btn-resolve-alert").forEach((btn) => {
      btn.addEventListener("click", () => resolveAlertById(btn.getAttribute("data-alert-id")));
    });
  }

  async function loadAlerts() {
    try {
      const { data } = await apiFetchJson("/api/v1/alerts?only_active=true");
      state.alerts = Array.isArray(data)
        ? data
        : Array.isArray(data.alerts)
          ? data.alerts
          : [];
      renderAlertsList();
    } catch (err) {
      const host = $("alertsList");
      if (host) {
        host.innerHTML = `<div class="muted-sm">Não foi possível consultar /api/v1/alerts: ${escapeHtml(err.message)}</div>`;
      }
    }
  }

  async function resolveAlertById(alertId) {
    if (!alertId) return;
    try {
      await apiFetchJson(`/api/v1/alerts/${encodeURIComponent(alertId)}/resolve`, {
        method: "POST",
      });
      await loadAlerts();
      showToast(`Alerta #${alertId} marcado como resolvido.`);
    } catch (err) {
      showToast(`Erro ao resolver alerta: ${err.message}`);
    }
  }

  async function simulateEsp32CriticalReading() {
    const pid = state.selectedParcelId || "p1";
    const payload = {
      parcel_id: pid,
      temperature_c: -0.8,
      relative_humidity_pct: 96.0,
      soil_moisture_pct: 24.5,
      leaf_wetness_hours: 14.0,
      precipitation_mm: 12.5,
      source: "esp32_meteo_node_sim_critico",
    };

    try {
      const { data } = await apiFetchJson("/api/v1/iot/readings", {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          "X-API-Key": IOT_DEMO_API_KEY,
        },
        body: JSON.stringify(payload),
      });

      const triggered = Array.isArray(data.alerts_triggered) ? data.alerts_triggered.length : 0;
      await loadAlerts();
      showToast(
        triggered > 0
          ? `Leitura do ESP32 registrada em ${pid}. ${triggered === 1 ? "1 alerta novo" : `${triggered} alertas novos`}.`
          : `Leitura crítica ESP32 gravada na parcela ${pid}.`
      );
    } catch (err) {
      showToast(`Erro ao simular leitura ESP32: ${err.message}`);
    }
  }

  // --- Aba 1: Clima ao Vivo + CSV Estacao Propria ---
  function renderMeteoSparkline(preview) {
    const host = $("meteoSparkContainer");
    if (!host) return;
    if (!Array.isArray(preview) || preview.length === 0) {
      host.innerHTML = `<div class="muted-sm">Sem pontos horários para exibir.</div>`;
      return;
    }

    const temps = preview.map((pt) => Number(pt.temp_c || 0));
    const rains = preview.map((pt) => Number(pt.rain_mm || 0));
    const minT = Math.min(...temps, 0);
    const maxT = Math.max(...temps, 25);
    const maxR = Math.max(...rains, 2);
    const W = 440;
    const H = 96;
    const pad = 12;

    const coords = temps.map((t, idx) => {
      const x = pad + (idx / Math.max(temps.length - 1, 1)) * (W - pad * 2);
      const y = H - pad - ((t - minT) / Math.max(maxT - minT, 1)) * (H - pad * 2);
      return [x, y];
    });

    const poly = coords.map(([x, y]) => `${x.toFixed(1)},${y.toFixed(1)}`).join(" ");
    const bars = rains
      .map((r, idx) => {
        if (r <= 0) return "";
        const x = pad + (idx / Math.max(rains.length - 1, 1)) * (W - pad * 2);
        const bh = Math.max(3, (r / maxR) * (H - pad * 2) * 0.55);
        return `<rect x="${(x - 3).toFixed(1)}" y="${(H - pad - bh).toFixed(1)}" width="6" height="${bh.toFixed(1)}" fill="#35A177" opacity="0.45"/>`;
      })
      .join("");

    host.innerHTML = `
      <svg viewBox="0 0 ${W} ${H}" width="100%" height="96" role="img" aria-label="Série de temperatura e chuva">
        <line x1="${pad}" y1="${H - pad}" x2="${W - pad}" y2="${H - pad}" stroke="#24332C" stroke-width="1"/>
        ${bars}
        <polyline points="${poly}" fill="none" stroke="#EAB04E" stroke-width="2" stroke-linejoin="round" stroke-linecap="round"/>
        <text x="${pad}" y="12" fill="#93A69D" font-size="10" font-family="IBM Plex Mono, monospace">Tmax ${maxT.toFixed(1)}°C · Tmin ${minT.toFixed(1)}°C · Barras: chuva (mm)</text>
      </svg>
    `;
  }

  function riskClass(level) {
    const s = String(level || "").toLowerCase();
    if (s.includes("crit") || s.includes("alto")) return "level-high";
    if (s.includes("alert") || s.includes("mod")) return "level-mod";
    return "";
  }

  async function loadLiveMeteo() {
    try {
      const { data } = await apiFetchJson("/api/v1/meteo/live");
      const idx = data.indices || {};
      $("meteoSourceLine").textContent = `${data.source} · ${data.region_reference || "Vacaria/RS"}`;
      $("meteoWindowTag").textContent = data.window || `${idx.hours_analyzed || 0}h`;

      const kpis = [
        ["HF ≤ 7,2 °C", `${idx.chilling_hours_le_7_2 ?? 0} h`, `Utah: ${idx.utah_chill_units ?? 0} CU`],
        ["Índice Frio Not.", `${idx.night_cool_index_c ?? "—"} °C`, `Tmin ${idx.temp_min_c ?? "—"} / Tmax ${idx.temp_max_c ?? "—"}`],
        ["GDD Uva / Maçã", `${idx.gdd_grape_base10 ?? 0} / ${idx.gdd_apple_base4_5 ?? 0}`, "Base 10 / 4,5 °C"],
        ["ET₀ / Balanço", `${idx.et0_total_mm ?? 0} mm`, `Chuva ${idx.precipitation_total_mm ?? 0} mm (${idx.water_balance_mm ?? 0})`],
      ];

      $("meteoKpiGrid").innerHTML = kpis
        .map(
          ([label, val, sub]) => `
          <div class="kpi-card">
            <span class="k-label">${escapeHtml(label)}</span>
            <strong class="k-val mono">${escapeHtml(val)}</strong>
            <span class="k-sub mono">${escapeHtml(sub)}</span>
          </div>`
        )
        .join("");

      const frost = idx.frost_risk || {};
      const dm = (idx.disease_models && idx.disease_models.grape_downy_mildew) || {};
      const scab = (idx.disease_models && idx.disease_models.apple_scab_mills) || {};

      $("meteoRiskStack").innerHTML = [
        {
          title: "Risco de Geada Radiativa",
          level: frost.level || "—",
          note: `Horas ≤ 2 °C: ${frost.hours_le_2c ?? 0}h · Horas ≤ 0 °C: ${frost.hours_le_0c ?? 0}h · ${idx.night_cool_classification || ""}`,
        },
        {
          title: "Míldio da Videira (Regra 3-10)",
          level: `${dm.level || "—"} (${dm.score ?? 0}/100)`,
          note: dm.note || "",
        },
        {
          title: "Sarna da Macieira (Tabela de Mills)",
          level: `${scab.level || "—"} (${scab.score ?? 0}/100)`,
          note: `${scab.note || ""} · Molhamento máx: ${idx.max_leaf_wetness_streak_h ?? 0}h`,
        },
      ]
        .map(
          (r) => `
          <div class="risk-card ${riskClass(r.level)}">
            <div class="risk-head">
              <span class="risk-title">${escapeHtml(r.title)}</span>
              <span class="risk-pill mono">${escapeHtml(r.level)}</span>
            </div>
            <p class="risk-note">${escapeHtml(r.note)}</p>
          </div>`
        )
        .join("");

      renderMeteoSparkline(idx.series_preview);
    } catch (err) {
      $("meteoSourceLine").textContent = `Falha ao carregar clima: ${err.message}`;
    }
  }

  // --- Rastreador Sazonal de Horas de Frio & Dormencia (v5.2) ---
  function dormancyStatusClass(status) {
    const s = String(status || "").toLowerCase();
    if (s === "satisfeito") return "st-ok";
    if (s.includes("severo")) return "st-crit";
    return "st-warn";
  }

  function renderSeasonCurveSvg(curve) {
    const host = $("seasonCurveContainer");
    if (!host) return;
    if (!Array.isArray(curve) || curve.length === 0) {
      host.innerHTML = `<div class="muted-sm">Sem série sazonal acumulada para desenhar.</div>`;
      return;
    }

    const vals = curve.map((pt) => Number(pt.hf_le_7_2_cum || 0));
    const maxY = Math.max(...vals, 800);
    const W = 440;
    const H = 112;
    const padL = 32;
    const padR = 12;
    const padT = 14;
    const padB = 18;
    const plotW = W - padL - padR;
    const plotH = H - padT - padB;

    const toX = (idx) => padL + (idx / Math.max(curve.length - 1, 1)) * plotW;
    const toY = (val) => H - padB - (val / Math.max(maxY, 1)) * plotH;

    const pts = vals.map((v, idx) => `${toX(idx).toFixed(1)},${toY(v).toFixed(1)}`);
    const areaPts = `${padL},${H - padB} ${pts.join(" ")} ${toX(curve.length - 1).toFixed(1)},${H - padB}`;

    const refLines = [
      { hf: 250, label: "Chard. 250", color: "#35A177" },
      { hf: 600, label: "Gala 600", color: "#EAB04E" },
      { hf: 750, label: "Fuji 750", color: "#D4527D" },
    ]
      .filter((r) => r.hf <= maxY)
      .map((r) => {
        const y = toY(r.hf).toFixed(1);
        return `
          <line x1="${padL}" y1="${y}" x2="${W - padR}" y2="${y}" stroke="${r.color}" stroke-width="1" stroke-dasharray="3 3" opacity="0.65"/>
          <text x="${W - padR - 2}" y="${(Number(y) - 2).toFixed(1)}" text-anchor="end" fill="${r.color}" font-size="8.5" font-family="IBM Plex Mono, monospace">${r.label}</text>
        `;
      })
      .join("");

    const firstDate = curve[0].date || "";
    const lastDate = curve[curve.length - 1].date || "";
    const lastVal = vals[vals.length - 1] || 0;

    host.innerHTML = `
      <svg viewBox="0 0 ${W} ${H}" width="100%" height="112" role="img" aria-label="Curva cumulativa de Horas de Frio">
        <line x1="${padL}" y1="${H - padB}" x2="${W - padR}" y2="${H - padB}" stroke="#24332C" stroke-width="1"/>
        <line x1="${padL}" y1="${padT}" x2="${padL}" y2="${H - padB}" stroke="#24332C" stroke-width="1"/>
        ${refLines}
        <polygon points="${areaPts}" fill="#35A177" opacity="0.16"/>
        <polyline points="${pts.join(" ")}" fill="none" stroke="#35A177" stroke-width="2.2" stroke-linejoin="round" stroke-linecap="round"/>
        <text x="${padL}" y="10" fill="#93A69D" font-size="9.5" font-family="IBM Plex Mono, monospace">Acumulado: ${lastVal} HF (≤7,2°C)</text>
        <text x="${padL}" y="${H - 4}" fill="#93A69D" font-size="9" font-family="IBM Plex Mono, monospace">${escapeHtml(firstDate)}</text>
        <text x="${W - padR}" y="${H - 4}" text-anchor="end" fill="#93A69D" font-size="9" font-family="IBM Plex Mono, monospace">${escapeHtml(lastDate)}</text>
      </svg>
    `;
  }

  function renderSeasonCultivarBars() {
    const host = $("seasonCultivarBars");
    const rep = state.seasonChillReport;
    if (!host || !rep) return;

    const list =
      state.seasonChillScope === "parcels"
        ? Array.isArray(rep.parcel_dormancy)
          ? rep.parcel_dormancy
          : []
        : Array.isArray(rep.cultivar_benchmarks)
          ? rep.cultivar_benchmarks
          : [];

    if (list.length === 0) {
      host.innerHTML = `<div class="muted-sm">Nenhuma cultivar ou parcela avaliada nesta janela.</div>`;
      return;
    }

    host.innerHTML = list
      .map((item) => {
        const cls = dormancyStatusClass(item.status);
        const pct = Number(item.progress_pct || 0);
        const widthPct = Math.min(100, Math.max(0, Number(item.progress_capped_pct || pct)));
        const breakInfo = item.dormancy_break_date
          ? `Quebra: ${item.dormancy_break_date}`
          : item.projected_break_date
            ? `Est.: ${item.projected_break_date}`
            : `Déficit: ${item.deficit_hf} HF`;
        const altTag =
          state.seasonChillScope === "parcels" && Number(item.altitude_temp_delta_c || 0) !== 0
            ? ` · ${item.altitude_m}m (${Number(item.altitude_temp_delta_c) > 0 ? "+" : ""}${Number(item.altitude_temp_delta_c).toFixed(2)}°C)`
            : "";

        return `
          <div class="dormancy-row">
            <div class="dormancy-head">
              <span class="dormancy-name">${escapeHtml(item.name || item.cultivar)}${escapeHtml(altTag)}</span>
              <span class="dormancy-stats mono">
                <strong>${item.accumulated_hf}/${item.required_hf} HF (${pct.toFixed(1)}%)</strong>
                <span class="dormancy-badge ${cls}">${escapeHtml(item.status_label || item.status)}</span>
              </span>
            </div>
            <div class="dormancy-track" role="progressbar" aria-valuenow="${Math.round(widthPct)}" aria-valuemin="0" aria-valuemax="100">
              <div class="dormancy-fill ${cls}" style="width:${widthPct.toFixed(1)}%"></div>
            </div>
            <p class="dormancy-note"><span class="mono">${escapeHtml(breakInfo)}</span> — ${escapeHtml(item.recommendation || "")}</p>
          </div>
        `;
      })
      .join("");
  }

  async function loadSeasonChill(year = null, refresh = false) {
    const chosenYear = Number(year || ($("seasonYearSelect") && $("seasonYearSelect").value) || state.seasonChillYear || 2025);
    state.seasonChillYear = chosenYear;

    const pill = $("seasonOriginPill");
    if (pill) pill.textContent = "Consultando...";

    try {
      const qs = new URLSearchParams({ year: String(chosenYear) });
      if (refresh) qs.set("refresh", "true");
      const { data } = await apiFetchJson(`/api/v1/meteo/season-chill?${qs.toString()}`);
      state.seasonChillReport = data;

      const s = data.summary || {};
      if (pill) {
        pill.textContent = data.is_synthetic
          ? "Estimado"
          : data.cache_hit
            ? "Histórico salvo"
            : "Open-Meteo Archive";
      }

      const meta = $("seasonSourceMeta");
      if (meta) {
        const warn = data.fallback_reason ? ` · Motivo: ${data.fallback_reason}` : "";
        meta.textContent = `${data.source_label || "Rastreador sazonal"} · ${s.hours_analyzed || 0}h (${s.days_analyzed || 0} dias)${warn}`;
      }

      const rangeTag = $("seasonCurveRangeTag");
      if (rangeTag && data.window) {
        rangeTag.textContent = `${data.window.start_date || "—"} → ${data.window.end_date || "—"}`;
      }

      const kpiHost = $("seasonKpiGrid");
      if (kpiHost) {
        const cards = [
          ["HF ≤ 7,2 °C", `${s.hf_le_7_2 ?? 0} h`, `0–7,2°C: ${s.hf_0_to_7_2 ?? 0} h`],
          ["Utah Mod.", `${s.utah_modified_cu ?? 0} UF`, `Líq.: ${s.utah_net_cu ?? 0} UF`],
          ["Dinâmico", `${s.chill_portions_dynamic ?? 0} CP`, `≤10°C: ${s.hf_le_10_0 ?? 0} h`],
          ["Geadas", `${s.frost_hours_le_2c ?? 0} h`, `≤0°C: ${s.frost_hours_le_0c ?? 0}h · Tmin ${s.temp_min_c ?? "—"}°C`],
        ];
        kpiHost.innerHTML = cards
          .map(
            ([label, val, sub]) => `
            <div class="kpi-card">
              <span class="k-label">${escapeHtml(label)}</span>
              <strong class="k-val mono">${escapeHtml(val)}</strong>
              <span class="k-sub mono">${escapeHtml(sub)}</span>
            </div>`
          )
          .join("");
      }

      renderSeasonCurveSvg(data.cumulative_curve);
      renderSeasonCultivarBars();
    } catch (err) {
      if (pill) pill.textContent = "Erro";
      const meta = $("seasonSourceMeta");
      if (meta) meta.textContent = `Falha no rastreador sazonal: ${err.message}`;
    }
  }

  async function compareSeasonChill() {
    const box = $("seasonCompareBox");
    const btn = $("btnCompareSeasons");
    if (!box) return;
    if (btn) btn.disabled = true;
    box.classList.remove("hidden");
    box.innerHTML = `<div class="muted-sm mono">Comparando invernos 2024 vs 2025...</div>`;

    try {
      const { data } = await apiFetchJson("/api/v1/meteo/season-chill/compare?years=2024,2025");
      const seasons = Array.isArray(data.seasons) ? data.seasons : [];
      const delta = data.delta_hf_last_minus_first;
      const deltaStr =
        delta === null || delta === undefined
          ? "—"
          : `${delta >= 0 ? "+" : ""}${delta} HF (2025 vs 2024)`;

      box.innerHTML = `
        <div class="block-head">
          <strong>Comparativo Interanual de Inverno</strong>
          <span class="mono muted-sm">${escapeHtml(deltaStr)}</span>
        </div>
        <div class="season-compare-grid">
          ${seasons
            .map(
              (s) => `
              <div class="season-compare-card mono">
                <div><strong>Safra ${escapeHtml(s.season_year)}</strong> (${s.is_synthetic ? "Sintético" : "Archive"})</div>
                <div>HF ≤7,2°C: <strong>${s.hf_le_7_2}h</strong> · Utah: ${s.utah_modified_cu}</div>
                <div>Porções: ${s.chill_portions_dynamic} CP · Geada ≤0°C: ${s.frost_hours_le_0c}h</div>
                <div>Gala: ${s.gala_600_progress_pct}% · Fuji: ${s.fuji_750_progress_pct}% (${s.cultivars_met_count}/${s.cultivars_total} metas)</div>
              </div>`
            )
            .join("")}
        </div>
      `;
    } catch (err) {
      box.innerHTML = `<div class="muted-sm">Erro comparando safras: ${escapeHtml(err.message)}</div>`;
    } finally {
      if (btn) btn.disabled = false;
    }
  }

  function buildSample48hCsv() {
    const rows = ["data;hora;temperatura;ur;chuva"];
    const baseTemps = [
      6.4, 5.8, 5.1, 4.6, 4.9, 6.2, 8.8, 12.1, 15.0, 17.2, 18.4, 18.0,
      16.2, 14.1, 12.6, 11.4, 10.2, 9.1, 8.0, 7.2, 6.5, 5.9, 5.4, 4.8,
      4.1, 3.6, 2.8, 1.9, 2.4, 5.1, 8.2, 11.8, 14.5, 16.4, 17.6, 17.1,
      15.5, 13.8, 12.4, 11.2, 10.6, 9.8, 8.9, 7.8, 6.9, 6.1, 5.6, 5.2,
    ];
    const baseRh = [
      91, 93, 94, 95, 94, 90, 82, 74, 66, 61, 60, 64,
      72, 80, 88, 91, 93, 94, 95, 93, 90, 89, 91, 93,
      94, 95, 96, 95, 92, 85, 76, 68, 62, 59, 60, 66,
      75, 84, 90, 92, 93, 94, 94, 92, 90, 89, 91, 92,
    ];
    const baseRain = [
      0, 0, 0.2, 0.4, 0, 0, 0, 0, 0, 0, 0, 0,
      0, 0.8, 2.4, 3.1, 1.8, 0.6, 0, 0, 0, 0, 0, 0,
      0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
      0, 1.2, 2.8, 2.1, 0.9, 0.2, 0, 0, 0, 0, 0, 0,
    ];
    for (let i = 0; i < 48; i += 1) {
      const day = i < 24 ? "2026-07-18" : "2026-07-19";
      const hour = `${String(i % 24).padStart(2, "0")}:00`;
      rows.push(`${day};${hour};${baseTemps[i].toFixed(1)};${baseRh[i]};${baseRain[i].toFixed(1)}`);
    }
    return rows.join("\n");
  }

  async function submitStationCsv() {
    const csvText = ($("csvTextarea").value || "").trim();
    if (!csvText) {
      showToast("Carregue o CSV exemplo 48h ou cole dados da estação.");
      return;
    }
    try {
      const { data } = await apiFetchJson("/api/v1/meteo/import-csv", {
        method: "POST",
        headers: { "Content-Type": "text/plain; charset=utf-8" },
        body: csvText,
      });
      const idx = data.indices || {};
      const box = $("csvResultBox");
      box.classList.remove("hidden");
      box.innerHTML = `
        <strong>${escapeHtml(data.source)}</strong> · <span class="mono">${data.rows_parsed} horas processadas</span><br/>
        <span class="mono">
          HF ≤ 7,2 °C: <strong>${idx.chilling_hours_le_7_2}h</strong> ·
          Utah: <strong>${idx.utah_chill_units} CU</strong> ·
          IF: <strong>${idx.night_cool_index_c} °C</strong> ·
          Geada: <strong>${escapeHtml(idx.frost_risk && idx.frost_risk.level)}</strong> ·
          Míldio: <strong>${escapeHtml(idx.disease_models && idx.disease_models.grape_downy_mildew && idx.disease_models.grape_downy_mildew.level)}</strong> ·
          Sarna: <strong>${escapeHtml(idx.disease_models && idx.disease_models.apple_scab_mills && idx.disease_models.apple_scab_mills.level)}</strong>
        </span>
      `;
      showToast(`CSV importado: ${data.rows_parsed} leituras.`);
    } catch (err) {
      showToast(`Erro CSV: ${err.message}`);
    }
  }

  // --- Aba 2: Satelite Copernicus STAC ---
  async function loadSatelliteScenes(parcelId) {
    const pid = parcelId || state.selectedParcelId || "p1";
    try {
      const { data } = await apiFetchJson(`/api/v1/satellite/scenes?parcel_id=${encodeURIComponent(pid)}`);
      $("satSourceLine").textContent = `${data.source} · ${data.parcel_name || pid}`;
      $("satCountTag").textContent = `${data.scenes_found ?? 0} cenas`;

      const ndviPct = Math.min(100, Math.max(0, Number(data.ndvi_current || 0) * 100));
      const ndrePct = Math.min(100, Math.max(0, Number(data.ndre_current || 0) * 100));

      $("satSpectralBars").innerHTML = `
        <div class="bar-card">
          <div class="block-head"><span>NDVI Atual</span><strong class="mono">${Number(data.ndvi_current || 0).toFixed(2)}</strong></div>
          <div class="bar-track"><div class="bar-fill" style="width:${ndviPct.toFixed(0)}%"></div></div>
        </div>
        <div class="bar-card">
          <div class="block-head"><span>NDRE Atual</span><strong class="mono">${Number(data.ndre_current || 0).toFixed(2)}</strong></div>
          <div class="bar-track"><div class="bar-fill" style="width:${ndrePct.toFixed(0)}%;background:#C97A16"></div></div>
        </div>
      `;

      const scenes = Array.isArray(data.scenes) ? data.scenes : [];
      $("satSceneList").innerHTML =
        scenes.length > 0
          ? scenes
              .map(
                (s) => `
                <div class="scene-row">
                  <div>
                    <div class="mono"><strong>${escapeHtml(s.scene_id)}</strong></div>
                    <div class="muted-sm mono">${escapeHtml(s.datetime ? formatIsoDateShort(s.datetime) : "—")} · ${escapeHtml(s.platform || "sentinel-2")} · ${s.gsd_m || 10}m</div>
                  </div>
                  <span class="risk-pill mono">Nuvens ${s.cloud_cover_pct ?? "—"}%</span>
                </div>`
              )
              .join("")
          : `<div class="muted-sm">Nenhuma cena abaixo do limite de nuvens na janela consultada.</div>`;

      state.lastGeeScript = data.gee_script || "";
      $("geeCodeBlock").textContent = state.lastGeeScript;
    } catch (err) {
      $("satSourceLine").textContent = `Erro STAC: ${err.message}`;
    }
  }

  // --- Aba 3: Visao Computacional Avancada (ONNX Runtime / CoreML YOLOv8 + Produtividade & Horsfall-Barratt) ---
  const HORSFALL_BARRATT_SCALE = [
    { grade: 1, label: "0%", sev: "sadio" },
    { grade: 2, label: "0-3%", sev: "baixo" },
    { grade: 3, label: "3-6%", sev: "baixo" },
    { grade: 4, label: "6-12%", sev: "moderado" },
    { grade: 5, label: "12-25%", sev: "moderado" },
    { grade: 6, label: "25-50%", sev: "alto" },
    { grade: 7, label: "50-75%", sev: "alto" },
    { grade: 8, label: "75-88%", sev: "critico" },
    { grade: 9, label: "88-94%", sev: "critico" },
    { grade: 10, label: "94-97%", sev: "critico" },
    { grade: 11, label: "97-99%", sev: "critico" },
    { grade: 12, label: "100%", sev: "critico" },
  ];

  function getVisionThresholds() {
    const confRaw = parseFloat(($("visionConfInput") && $("visionConfInput").value) || "0.25");
    const iouRaw = parseFloat(($("visionIouInput") && $("visionIouInput").value) || "0.45");
    const plantsRaw = parseFloat(($("visionPlantsInput") && $("visionPlantsInput").value) || "1.0");
    const occRaw = parseFloat(($("visionOcclusionInput") && $("visionOcclusionInput").value) || "");
    const conf = Number.isFinite(confRaw) ? Math.min(0.95, Math.max(0.05, confRaw)) : 0.25;
    const iou = Number.isFinite(iouRaw) ? Math.min(0.95, Math.max(0.05, iouRaw)) : 0.45;
    const plantsInFrame = Number.isFinite(plantsRaw) ? Math.min(50.0, Math.max(0.1, plantsRaw)) : 1.0;
    const occlusionFactor =
      Number.isFinite(occRaw) && occRaw >= 1.0 && occRaw <= 5.0 ? occRaw : null;
    return { conf, iou, plantsInFrame, occlusionFactor };
  }

  function buildVisionQueryString(pid, useSample) {
    const { conf, iou, plantsInFrame, occlusionFactor } = getVisionThresholds();
    const qs = new URLSearchParams({
      parcel_id: pid,
      conf: String(conf),
      iou: String(iou),
      plants_in_frame: String(plantsInFrame),
    });
    if (useSample) qs.set("use_sample", "true");
    if (occlusionFactor !== null) qs.set("occlusion_factor", String(occlusionFactor));
    return qs.toString();
  }

  function renderVisionAgronomicAnalytics(analytics) {
    const card = $("visionAgronomicCard");
    if (!card) return;
    if (!analytics || !analytics.yield_estimate || !analytics.foliar_severity) {
      card.classList.add("hidden");
      return;
    }
    card.classList.remove("hidden");
    const y = analytics.yield_estimate;
    const f = analytics.foliar_severity;
    const ci = y.confidence_interval || {};
    const unitLabel = y.unit_label || "cachos";
    const deltaSign = Number(y.delta_vs_baseline_pct || 0) >= 0 ? "+" : "";

    if ($("visionAgronomicCultivarTag")) {
      $("visionAgronomicCultivarTag").textContent =
        `${y.cultivar || "Cultivar"} · ${y.training_system || ""} · Oclusão ×${Number(y.effective_occlusion_factor || 1).toFixed(2)}`;
    }

    if ($("visionAgronomicKpis")) {
      $("visionAgronomicKpis").innerHTML = [
        [
          `${unitLabel === "frutos" ? "Frutos" : "Cachos"} / Planta`,
          `${Number(y.clusters_per_plant || 0).toFixed(1)}`,
          `Visíveis: ${Number(y.visible_units_per_plant || 0).toFixed(1)} · ${y.plants_in_frame} pl/quadro`,
        ],
        [
          "Carga por Planta",
          `${Number(y.kg_per_plant || 0).toFixed(2)} kg`,
          `Peso médio: ${Number(y.avg_unit_weight_g || 0).toFixed(0)} g · ${Number(y.plants_per_ha || 0).toFixed(0)} pl/ha`,
        ],
        [
          "Produtividade Est.",
          `${Number(y.estimated_yield_t_ha || 0).toFixed(2)} t/ha`,
          `IC: ${Number(ci.low_t_ha || 0).toFixed(1)}–${Number(ci.high_t_ha || 0).toFixed(1)} t/ha (${deltaSign}${Number(y.delta_vs_baseline_pct || 0).toFixed(1)}% vs base)`,
        ],
        [
          "Status da Carga",
          rotulo(y.crop_load_status || "—"),
          `Total talhão: ${Number(y.estimated_total_tons || 0).toFixed(1)} t`,
        ],
      ]
        .map(
          ([label, val, sub]) => `
          <div class="kpi-card">
            <span class="k-label">${escapeHtml(label)}</span>
            <strong class="k-val mono">${escapeHtml(val)}</strong>
            <span class="k-sub mono">${escapeHtml(sub)}</span>
          </div>`
        )
        .join("");
    }

    if ($("visionHbHeadline")) {
      $("visionHbHeadline").textContent =
        `Escala Horsfall-Barratt (1945): Grau ${f.grade} — ${f.range_label || ""}`;
    }
    if ($("visionHbMeta")) {
      $("visionHbMeta").textContent =
        `Dossel afetado: ${Number(f.canopy_severity_pct || 0).toFixed(2)}% · Ponto médio HB: ${Number(f.midpoint_pct || 0).toFixed(1)}% · Classe: ${String(f.severity_class || "").toUpperCase()}`;
    }
    if ($("visionHbScaleBar")) {
      $("visionHbScaleBar").innerHTML = HORSFALL_BARRATT_SCALE.map((entry) => {
        const active = entry.grade === Number(f.grade);
        return `
          <div class="hb-cell mono ${active ? `is-active sev-${entry.sev}` : ""}" title="Grau ${entry.grade}: ${entry.label} (${entry.sev})">
            <span class="hb-grade">G${entry.grade}</span>
            <span class="hb-pct">${entry.label}</span>
          </div>`;
      }).join("");
    }
    if ($("visionHbRecommendation")) {
      $("visionHbRecommendation").textContent = f.recommendation || "";
    }
    if ($("visionLoadRecommendation")) {
      $("visionLoadRecommendation").textContent = y.load_recommendation || "";
    }
  }

  function syncVisionHistoryParcelFilter() {
    const sel = $("visionHistoryParcelFilter");
    if (!sel) return;
    const current = sel.value;
    const parcels = Array.isArray(state.parcels) ? state.parcels : [];
    const options = [`<option value="">Todas as parcelas (${parcels.length})</option>`].concat(
      parcels.map(
        (p) =>
          `<option value="${escapeHtml(p.id)}">${escapeHtml(p.code)} · ${escapeHtml(p.cultivar)}</option>`
      )
    );
    sel.innerHTML = options.join("");
    if (current && parcels.some((p) => p.id === current)) {
      sel.value = current;
    }
  }

  function renderVisionYieldCompareSvg(trends) {
    const host = $("visionYieldCompareSvg");
    if (!host) return;
    if (!Array.isArray(trends) || trends.length === 0) {
      host.innerHTML = `<div class="muted-sm">Sem inspeções suficientes para comparativo.</div>`;
      return;
    }
    const width = 460;
    const height = 164;
    const padL = 34;
    const padR = 14;
    const padT = 18;
    const padB = 34;
    const chartW = width - padL - padR;
    const chartH = height - padT - padB;
    const maxVal = Math.max(
      10,
      ...trends.map((t) => Math.max(Number(t.latest_yield_t_ha || 0), Number(t.baseline_yield_t_ha || 0)))
    ) * 1.15;
    const groupW = chartW / trends.length;
    const barW = Math.min(24, Math.max(8, (groupW - 14) / 2));

    const bars = trends
      .map((t, i) => {
        const cx = padL + i * groupW + groupW / 2;
        const est = Number(t.latest_yield_t_ha || 0);
        const base = Number(t.baseline_yield_t_ha || 0);
        const estH = (est / maxVal) * chartH;
        const baseH = (base / maxVal) * chartH;
        const estY = padT + chartH - estH;
        const baseY = padT + chartH - baseH;
        const label = (t.parcel_id || "").toUpperCase();
        return `
          <rect x="${(cx - barW - 2).toFixed(1)}" y="${baseY.toFixed(1)}" width="${barW.toFixed(1)}" height="${Math.max(2, baseH).toFixed(1)}" rx="2" fill="var(--border-strong)" opacity="0.85">
            <title>${escapeHtml(t.parcel_name)}: Baseline ${base.toFixed(2)} t/ha</title>
          </rect>
          <rect x="${(cx + 2).toFixed(1)}" y="${estY.toFixed(1)}" width="${barW.toFixed(1)}" height="${Math.max(2, estH).toFixed(1)}" rx="2" fill="var(--forest-bright)">
            <title>${escapeHtml(t.parcel_name)}: Visão ${est.toFixed(2)} t/ha (${t.latest_clusters_per_plant} unid/planta)</title>
          </rect>
          <text x="${(cx + 2 + barW / 2).toFixed(1)}" y="${Math.max(11, estY - 4).toFixed(1)}" text-anchor="middle" font-size="9" fill="var(--text)" font-family="IBM Plex Mono, monospace">${est.toFixed(1)}</text>
          <text x="${cx.toFixed(1)}" y="${(height - 14).toFixed(1)}" text-anchor="middle" font-size="10" fill="var(--text-muted)" font-family="IBM Plex Mono, monospace">${escapeHtml(label)}</text>
        `;
      })
      .join("");

    host.innerHTML = `
      <svg viewBox="0 0 ${width} ${height}" role="img" aria-label="Comparativo de produtividade estimada vs baseline">
        <line x1="${padL}" y1="${padT + chartH}" x2="${width - padR}" y2="${padT + chartH}" stroke="var(--border-strong)" stroke-width="1"/>
        <text x="${padL - 4}" y="${padT + 8}" text-anchor="end" font-size="9" fill="var(--text-muted)" font-family="IBM Plex Mono, monospace">${maxVal.toFixed(0)}</text>
        <text x="${padL - 4}" y="${padT + chartH}" text-anchor="end" font-size="9" fill="var(--text-muted)" font-family="IBM Plex Mono, monospace">0</text>
        ${bars}
        <rect x="${padL}" y="${height - 8}" width="8" height="6" rx="1" fill="var(--border-strong)"/>
        <text x="${padL + 11}" y="${height - 2}" font-size="8.5" fill="var(--text-muted)">Baseline</text>
        <rect x="${padL + 66}" y="${height - 8}" width="8" height="6" rx="1" fill="var(--forest-bright)"/>
        <text x="${padL + 77}" y="${height - 2}" font-size="8.5" fill="var(--text-muted)">Estimado Visão</text>
      </svg>`;
  }

  function renderVisionTrendSvg(trends) {
    const host = $("visionTrendSvg");
    if (!host) return;
    const palette = ["#35A177", "#EAB04E", "#D9536F", "#5CA9E6", "#A78BFA"];
    const valid = (Array.isArray(trends) ? trends : []).filter(
      (t) => Array.isArray(t.sparkline_points) && t.sparkline_points.length > 0
    );
    if (valid.length === 0) {
      host.innerHTML = `<div class="muted-sm">Sem série temporal registrada.</div>`;
      return;
    }

    const width = 460;
    const height = 164;
    const padL = 34;
    const padR = 14;
    const padT = 16;
    const padB = 30;
    const chartW = width - padL - padR;
    const chartH = height - padT - padB;

    const allSev = valid.flatMap((t) => t.sparkline_points.map((pt) => Number(pt.canopy_severity_pct || 0)));
    const maxSev = Math.max(12, ...allSev) * 1.15;
    const actionY = padT + chartH - (6.0 / maxSev) * chartH;

    const seriesSvg = valid
      .map((t, idx) => {
        const color = palette[idx % palette.length];
        const pts = t.sparkline_points;
        const coords = pts.map((pt, j) => {
          const x =
            pts.length === 1
              ? padL + chartW * ((idx + 1) / (valid.length + 1))
              : padL + (j / (pts.length - 1)) * chartW;
          const y = padT + chartH - (Number(pt.canopy_severity_pct || 0) / maxSev) * chartH;
          return { x, y, pt };
        });
        const pathD =
          coords.length > 1
            ? coords.map((c, j) => `${j === 0 ? "M" : "L"}${c.x.toFixed(1)},${c.y.toFixed(1)}`).join(" ")
            : "";
        const dots = coords
          .map(
            (c) => `
            <circle cx="${c.x.toFixed(1)}" cy="${c.y.toFixed(1)}" r="3.6" fill="${color}" stroke="var(--bg)" stroke-width="1.2">
              <title>${escapeHtml(t.parcel_code)} · HB G${c.pt.horsfall_barratt_grade} · ${Number(c.pt.canopy_severity_pct || 0).toFixed(2)}% dossel · ${Number(c.pt.estimated_yield_t_ha || 0).toFixed(2)} t/ha</title>
            </circle>`
          )
          .join("");
        return `${pathD ? `<path d="${pathD}" fill="none" stroke="${color}" stroke-width="2" stroke-linecap="round"/>` : ""}${dots}`;
      })
      .join("");

    const legend = valid
      .slice(0, 5)
      .map((t, idx) => {
        const color = palette[idx % palette.length];
        const lx = padL + idx * 82;
        return `
          <circle cx="${lx + 4}" cy="${height - 8}" r="3.5" fill="${color}"/>
          <text x="${lx + 11}" y="${height - 5}" font-size="9" fill="var(--text-muted)" font-family="IBM Plex Mono, monospace">${escapeHtml(t.parcel_id.toUpperCase())} G${t.latest_hb_grade}</text>
        `;
      })
      .join("");

    host.innerHTML = `
      <svg viewBox="0 0 ${width} ${height}" role="img" aria-label="Evolução temporal da severidade foliar Horsfall-Barratt">
        <line x1="${padL}" y1="${padT + chartH}" x2="${width - padR}" y2="${padT + chartH}" stroke="var(--border-strong)" stroke-width="1"/>
        <line x1="${padL}" y1="${actionY.toFixed(1)}" x2="${width - padR}" y2="${actionY.toFixed(1)}" stroke="var(--amber)" stroke-width="1" stroke-dasharray="4 3" opacity="0.75"/>
        <text x="${width - padR}" y="${Math.max(11, actionY - 3).toFixed(1)}" text-anchor="end" font-size="8.5" fill="var(--amber)" font-family="IBM Plex Mono, monospace">Limiar HB G4 (6%)</text>
        <text x="${padL - 4}" y="${padT + 8}" text-anchor="end" font-size="9" fill="var(--text-muted)" font-family="IBM Plex Mono, monospace">${maxSev.toFixed(0)}%</text>
        <text x="${padL - 4}" y="${padT + chartH}" text-anchor="end" font-size="9" fill="var(--text-muted)" font-family="IBM Plex Mono, monospace">0%</text>
        ${seriesSvg}
        ${legend}
      </svg>`;
  }

  function renderVisionHistoryReport(report) {
    if (!report) return;
    const sum = report.comparative_summary || {};
    const trends = Array.isArray(report.parcel_trends) ? report.parcel_trends : [];
    const items = Array.isArray(report.items) ? report.items : [];

    if ($("visionCompareSummaryGrid")) {
      $("visionCompareSummaryGrid").innerHTML = [
        ["Parcelas Inspecionadas", String(sum.parcels_inspected ?? 0), `${sum.total_inspections ?? 0} registros`],
        ["Produtividade Média", `${Number(sum.mean_yield_t_ha || 0).toFixed(2)} t/ha`, `Maior: ${(sum.highest_yield_parcel_id || "—").toUpperCase()}`],
        ["Severidade Média Dossel", `${Number(sum.mean_canopy_severity_pct || 0).toFixed(2)}%`, `Pico HB: G${sum.highest_severity_hb_grade ?? "—"} (${(sum.highest_severity_parcel_id || "—").toUpperCase()})`],
        ["Acima Limiar HB ≥ 4", String(sum.parcels_above_action_threshold ?? 0), "Ação fitossanitária"],
      ]
        .map(
          ([label, val, sub]) => `
          <div class="kpi-card">
            <span class="k-label">${escapeHtml(label)}</span>
            <strong class="k-val mono">${escapeHtml(val)}</strong>
            <span class="k-sub mono">${escapeHtml(sub)}</span>
          </div>`
        )
        .join("");
    }

    renderVisionYieldCompareSvg(trends);
    renderVisionTrendSvg(trends);

    if ($("visionParcelTrendsGrid")) {
      $("visionParcelTrendsGrid").innerHTML =
        trends.length > 0
          ? trends
              .map((t) => {
                const sevCls = `sev-${t.latest_severity_class || "sadio"}`;
                const deltaSign = Number(t.yield_delta_vs_baseline_pct || 0) >= 0 ? "+" : "";
                return `
                  <div class="vision-trend-card ${escapeHtml(sevCls)}">
                    <div class="vision-trend-top">
                      <strong>${escapeHtml(t.parcel_code)} · ${escapeHtml(t.cultivar)}</strong>
                      <span class="hb-pill mono ${escapeHtml(sevCls)}">HB G${t.latest_hb_grade}</span>
                    </div>
                    <div class="vision-trend-stats mono">
                      <span>Prod.: <strong>${Number(t.latest_yield_t_ha || 0).toFixed(2)} t/ha</strong></span>
                      <span>vs Base: <strong>${deltaSign}${Number(t.yield_delta_vs_baseline_pct || 0).toFixed(1)}%</strong></span>
                      <span>Unid/pl: <strong>${Number(t.latest_clusters_per_plant || 0).toFixed(1)}</strong></span>
                      <span>kg/pl: <strong>${Number(t.latest_kg_per_plant || 0).toFixed(2)}</strong></span>
                      <span>Dossel: <strong>${Number(t.latest_canopy_severity_pct || 0).toFixed(2)}%</strong></span>
                      <span>Tend.: <strong>${escapeHtml(t.severity_trend_direction)}</strong> (${t.inspections_count}x)</span>
                    </div>
                  </div>`;
              })
              .join("")
          : `<div class="muted-sm">Nenhuma inspeção de visão registrada para o filtro atual.</div>`;
    }

    if ($("visionHistoryCountTag")) {
      $("visionHistoryCountTag").textContent = `${items.length} inspeção(ões)`;
    }
    if ($("visionHistoryLogList")) {
      $("visionHistoryLogList").innerHTML =
        items.length > 0
          ? items
              .slice(0, 20)
              .map((row) => {
                const sevCls = `sev-${row.severity_class || "sadio"}`;
                const dt = (row.analyzed_at || "").slice(0, 16).replace("T", " ");
                return `
                  <div class="vision-history-row mono">
                    <span><strong>#${row.id}</strong> · ${escapeHtml(row.parcel_id.toUpperCase())} (${escapeHtml(row.cultivar || "—")}) · ${escapeHtml(dt)}</span>
                    <span>${Number(row.clusters_per_plant || 0).toFixed(1)}/pl · <strong>${Number(row.estimated_yield_t_ha || 0).toFixed(2)} t/ha</strong> · <span class="hb-pill ${escapeHtml(sevCls)}">HB G${row.horsfall_barratt_grade} (${Number(row.canopy_severity_pct || 0).toFixed(1)}%)</span></span>
                  </div>`;
              })
              .join("")
          : `<div class="muted-sm">Sem inspeções gravadas no histórico.</div>`;
    }
  }

  async function loadVisionHistory(showNotice = false) {
    syncVisionHistoryParcelFilter();
    const filterPid = ($("visionHistoryParcelFilter") && $("visionHistoryParcelFilter").value) || "";
    const qs = new URLSearchParams({ limit: "60" });
    if (filterPid) qs.set("parcel_id", filterPid);
    else if (state.activePropertyId) qs.set("property_id", state.activePropertyId);
    try {
      const { data } = await apiFetchJson(`/api/v1/vision/history?${qs.toString()}`);
      state.visionHistory = data;
      renderVisionHistoryReport(data);
      if (showNotice) {
        showToast(`Histórico de visão atualizado (${data.total_inspections ?? 0} inspeções).`);
      }
    } catch (err) {
      if (showNotice) showToast(`Erro carregando histórico de visão: ${err.message}`);
    }
  }

  async function inspectAllParcelsSample() {
    const parcels = Array.isArray(state.parcels) ? state.parcels : [];
    if (parcels.length === 0) return;
    try {
      for (const p of parcels) {
        await apiFetchJson(`/api/v1/vision/analyze?${buildVisionQueryString(p.id, true)}`, {
          method: "POST",
        });
      }
      await loadVisionHistory(false);
      showToast(`Inspeção comparativa concluída em ${parcels.length} parcelas.`);
    } catch (err) {
      showToast(`Erro na inspeção em lote: ${err.message}`);
    }
  }

  function renderOnnxStatus(st) {
    const badgesEl = $("onnxStatusBadges");
    const detailEl = $("onnxStatusDetail");
    if (!badgesEl || !detailEl || !st) return;

    const badges = [
      {
        label: st.compiled_with_onnx_feature ? "Feature ort: ATIVA" : "Feature ort: zero-dep",
        cls: st.compiled_with_onnx_feature ? "is-ok" : "is-neutral",
      },
      {
        label: st.compiled_with_coreml_feature
          ? "CoreML ANE: ATIVO"
          : st.apple_silicon_host
            ? "Apple Silicon: pronto p/ CoreML"
            : `Host: ${st.target_os}/${st.target_arch}`,
        cls: st.compiled_with_coreml_feature ? "is-ok" : "is-neutral",
      },
      {
        label: st.model_exists
          ? st.model_onnx_header_valid
            ? `Modelo ONNX: VÁLIDO (IR v${st.onnx_ir_version || "?"})`
            : "Modelo ONNX: cabeçalho inválido"
          : "Modelo .onnx: ausente (usando modelo interno)",
        cls: st.model_exists && st.model_onnx_header_valid ? "is-ok" : "is-warn",
      },
      {
        label: st.session_ready
          ? `Provider: ${st.execution_provider_active}`
          : "Modelo interno ativo",
        cls: st.session_ready ? "is-ok" : "is-warn",
      },
    ];

    badgesEl.innerHTML = badges
      .map((b) => `<span class="onnx-badge ${b.cls} mono">${escapeHtml(b.label)}</span>`)
      .join("");

    const parts = [
      `Caminho: ${st.model_path || "models/vitifield_wgisd.onnx"}`,
      st.model_sha256_prefix ? `SHA-256: ${st.model_sha256_prefix}…` : null,
      st.onnx_producer ? `Produtor: ${st.onnx_producer}` : null,
      st.dylib_path_resolved ? `Runtime: ${st.dylib_path_resolved}` : null,
      st.session_error ? `Nota: ${st.session_error}` : null,
      `Build neural: ${st.recommended_build_command || "cargo build --release --features onnx"}`,
    ].filter(Boolean);
    detailEl.textContent = parts.join(" · ");
  }

  async function loadOnnxStatus(showNotice = false) {
    try {
      const { data } = await apiFetchJson("/api/v1/vision/onnx/status");
      state.onnxStatus = data;
      renderOnnxStatus(data);
      if (showNotice) {
        showToast(
          data.session_ready
            ? `ONNX Runtime pronto (${data.execution_provider_active}).`
            : "Status ONNX atualizado (fallback determinístico Rust ativo)."
        );
      }
    } catch (err) {
      if ($("onnxStatusDetail")) {
        $("onnxStatusDetail").textContent = `Falha ao consultar status ONNX: ${err.message}`;
      }
    }
  }

  function renderOnnxTelemetryBar(onnxRt) {
    const bar = $("visionOnnxTelemetry");
    if (!bar) return;
    if (!onnxRt) {
      bar.classList.add("hidden");
      bar.textContent = "";
      return;
    }
    bar.classList.remove("hidden");
    if (onnxRt.used) {
      const t = onnxRt.timings_ms || {};
      bar.textContent =
        `ONNX Runtime ATIVO (${onnxRt.execution_provider}) · Tensor ${JSON.stringify(onnxRt.tensor_shape || [1, 5, 8400])} · ` +
        `Candidatas: ${onnxRt.candidates_before_nms ?? 0} · Suprimidas NMS: ${onnxRt.suppressed_by_nms ?? 0} · ` +
        `Letterbox ${t.preprocess_letterbox ?? 0} ms | ORT ${t.ort_inference ?? 0} ms | NMS ${t.postprocess_decode_nms ?? 0} ms`;
    } else {
      bar.textContent =
        `Fallback transparente ativo (${onnxRt.execution_provider || "rust_native_image_cc_fallback"}) · ` +
        `conf=${onnxRt.conf_threshold ?? 0.25} · iou=${onnxRt.iou_threshold ?? 0.45} · ` +
        `${onnxRt.fallback_reason || "Modelo .onnx não instalado."}`;
    }
  }

  async function runVisionDecodeTest() {
    const pid = state.selectedParcelId || "p2";
    const { conf, iou } = getVisionThresholds();
    try {
      const { data } = await apiFetchJson("/api/v1/vision/onnx/decode-test", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          parcel_id: pid,
          orig_w: 640,
          orig_h: 360,
          num_classes: 1,
          num_anchors: 8400,
          conf_threshold: conf,
          iou_threshold: iou,
        }),
      });

      const adapted = {
        parcel_id: pid,
        engine: `yolov8_decoder (${data.layout} · ${JSON.stringify(data.tensor_shape)})`,
        elapsed_ms: data.decode_ms || 0,
        image_size: { width: data.letterbox?.orig_w || 640, height: data.letterbox?.orig_h || 360 },
        clusters_or_fruits_detected: (data.detections || []).filter((d) => d.class_id === 0).length,
        lesion_spots_detected: (data.detections || []).filter((d) => d.class_id === 1).length,
        coverage_pct: { clusters_or_fruits: "—", foliar_lesions: "—", green_canopy: "—" },
        detections: data.detections || [],
        onnx_runtime: {
          used: true,
          execution_provider: "yolov8_tensor_decoder_self_test",
          tensor_shape: data.tensor_shape,
          candidates_before_nms: data.candidates_before_nms,
          suppressed_by_nms: data.suppressed_by_nms,
          timings_ms: {
            preprocess_letterbox: 0,
            ort_inference: 0,
            postprocess_decode_nms: data.decode_ms || 0,
          },
        },
        scientific_benchmark_note:
          `Auto-teste do decodificador YOLOv8 ${JSON.stringify(data.tensor_shape)}: ` +
          `reversão de letterbox (scale=${data.letterbox?.scale}, pad_y=${data.letterbox?.pad_y}px) + ` +
          `NMS IoU (${data.iou_threshold}): ${data.candidates_before_nms} candidatas -> ${(data.detections || []).length} finais (${data.suppressed_by_nms} duplicatas suprimidas) em ${data.decode_ms} ms.`,
      };
      renderVisionResult(adapted, null);
      showToast(
        `Decodificador YOLOv8 [1,5,8400] validado: ${(data.detections || []).length} detecções (${data.suppressed_by_nms} suprimidas por NMS) em ${data.decode_ms} ms.`
      );
    } catch (err) {
      showToast(`Erro no teste YOLOv8: ${err.message}`);
    }
  }

  function setVisionDisplayMode(mode) {
    const canvas = $("visionCanvas");
    const img = $("visionAnnotatedImg");
    const dlLink = $("visionPngDownloadLink");
    if (!canvas || !img) return;
    if (mode === "png") {
      canvas.classList.add("hidden");
      img.classList.remove("hidden");
      if (dlLink) dlLink.classList.remove("hidden");
    } else {
      img.classList.add("hidden");
      canvas.classList.remove("hidden");
      if (dlLink) dlLink.classList.add("hidden");
    }
  }

  function drawSyntheticVineyardBase(ctx, w, h) {
    ctx.fillStyle = "rgb(28, 56, 38)";
    ctx.fillRect(0, 0, w, h);

    const drawEll = (cx, cy, rx, ry, color) => {
      ctx.fillStyle = color;
      ctx.beginPath();
      ctx.ellipse(cx, cy, rx, ry, 0, 0, Math.PI * 2);
      ctx.fill();
    };

    [
      [110, 70, 55, 35],
      [250, 60, 65, 38],
      [420, 68, 70, 36],
      [540, 120, 50, 42],
    ].forEach(([cx, cy, rx, ry]) => drawEll(cx, cy, rx, ry, "rgb(42, 108, 68)"));

    drawEll(458, 68, 28, 18, "rgb(158, 112, 24)");

    [
      [150, 145],
      [315, 155],
      [475, 165],
    ].forEach(([bx, by]) => {
      [
        [-18, 0],
        [0, 0],
        [18, 0],
        [-10, 18],
        [10, 18],
        [0, 36],
      ].forEach(([dx, dy]) => drawEll(bx + dx, by + dy, 14, 14, "rgb(92, 32, 126)"));
    });
  }

  function renderVisionResult(data, imgElement) {
    setVisionDisplayMode("canvas");
    const canvas = $("visionCanvas");
    const ctx = canvas.getContext("2d");
    const w = (data.image_size && data.image_size.width) || 640;
    const h = (data.image_size && data.image_size.height) || 360;
    canvas.width = w;
    canvas.height = h;

    if (imgElement) {
      ctx.drawImage(imgElement, 0, 0, w, h);
    } else {
      drawSyntheticVineyardBase(ctx, w, h);
    }

    const detections = Array.isArray(data.detections) ? data.detections : [];
    detections.forEach((d) => {
      const norm = d.bbox_norm || [0, 0, 0, 0];
      const x = norm[0] * w;
      const y = norm[1] * h;
      const bw = Math.max(4, (norm[2] - norm[0]) * w);
      const bh = Math.max(4, (norm[3] - norm[1]) * h);
      const isLesion = d.label === "sintoma_foliar_ou_lesao";
      const stroke = isLesion ? "#EAB04E" : "#35A177";

      ctx.strokeStyle = stroke;
      ctx.lineWidth = 2.2;
      ctx.strokeRect(x, y, bw, bh);

      const tag = `${d.track_3d_id} (${Math.round((d.confidence || 0) * 100)}%)`;
      ctx.font = "600 11px IBM Plex Mono, monospace";
      const tw = ctx.measureText(tag).width + 8;
      ctx.fillStyle = isLesion ? "rgba(201,122,22,0.92)" : "rgba(30,77,59,0.92)";
      ctx.fillRect(x, Math.max(0, y - 18), tw, 17);
      ctx.fillStyle = "#FFFFFF";
      ctx.fillText(tag, x + 4, Math.max(12, y - 6));
    });

    $("visionElapsedPill").textContent = `Análise: ${Number(data.elapsed_ms || 0).toFixed(0)} ms`;
    $("visionEngineTag").textContent = data.engine || "rust_native";
    $("visionCaption").textContent = `Parcela ${data.parcel_id} · ${w}×${h}px · ${detections.length} objetos segmentados`;

    const cov = data.coverage_pct || {};
    $("visionMetricsGrid").innerHTML = [
      ["Cachos / Frutos", String(data.clusters_or_fruits_detected ?? 0), `Cobertura ${cov.clusters_or_fruits ?? 0}%`],
      ["Focos Foliares", String(data.lesion_spots_detected ?? 0), `Lesão ${cov.foliar_lesions ?? 0}%`],
      ["Dossel Verde", `${cov.green_canopy ?? 0}%`, `Log #${data.log_id ?? "—"}`],
    ]
      .map(
        ([label, val, sub]) => `
        <div class="kpi-card">
          <span class="k-label">${escapeHtml(label)}</span>
          <strong class="k-val mono">${escapeHtml(val)}</strong>
          <span class="k-sub mono">${escapeHtml(sub)}</span>
        </div>`
      )
      .join("");

    $("visionDetectionsList").innerHTML =
      detections.length > 0
        ? detections
            .map(
              (d) => `
              <div class="det-row mono">
                <span><strong>${escapeHtml(d.track_3d_id)}</strong> · ${escapeHtml(d.label)}</span>
                <span>conf ${(Number(d.confidence || 0) * 100).toFixed(0)}% · ${d.area_px} px²</span>
              </div>`
            )
            .join("")
        : `<div class="muted-sm">Nenhuma detecção acima do limiar mínimo.</div>`;

    $("visionBenchmarkNote").textContent = data.scientific_benchmark_note || "";
    renderOnnxTelemetryBar(data.onnx_runtime || null);
    renderVisionAgronomicAnalytics(data.agronomic_analytics || null);
  }

  async function runVisionSample() {
    const pid = state.selectedParcelId || "p2";
    state.lastUploadedFileBytes = null;
    state.lastUploadedFileName = null;
    try {
      const { data } = await apiFetchJson(
        `/api/v1/vision/analyze?${buildVisionQueryString(pid, true)}`,
        { method: "POST" }
      );
      renderVisionResult(data, null);
      loadVisionHistory(false).catch(() => {});
      const yStr = data.agronomic_analytics?.yield_estimate?.estimated_yield_t_ha;
      const hbG = data.agronomic_analytics?.foliar_severity?.grade;
      showToast(
        `Análise concluída em ${data.elapsed_ms} ms` +
          (yStr !== undefined ? ` · ${Number(yStr).toFixed(2)} t/ha · HB G${hbG}` : "") +
          ` (${data.onnx_runtime?.used ? "ONNX Runtime" : "modelo interno"}).`
      );
    } catch (err) {
      showToast(`Erro visão: ${err.message}`);
    }
  }

  async function runVisionAnnotatePng() {
    const pid = state.selectedParcelId || "p2";
    const useUploaded = state.lastUploadedFileBytes !== null;
    const url = `/api/v1/vision/annotate?${buildVisionQueryString(pid, !useUploaded)}`;

    const opts = {
      method: "POST",
      headers: buildAuthHeaders(useUploaded ? { "Content-Type": "application/octet-stream" } : {}),
    };
    if (useUploaded) {
      opts.body = state.lastUploadedFileBytes;
    }

    try {
      const resp = await fetch(url, opts);
      updateLatencyBadge(resp);
      if (!resp.ok) {
        const errBody = await resp.json().catch(() => ({}));
        throw new Error(errBody.detail || `Erro HTTP ${resp.status}`);
      }

      const blob = await resp.blob();
      if (state.lastAnnotatedObjectUrl) {
        URL.revokeObjectURL(state.lastAnnotatedObjectUrl);
      }
      const objectUrl = URL.createObjectURL(blob);
      state.lastAnnotatedObjectUrl = objectUrl;

      const img = $("visionAnnotatedImg");
      img.src = objectUrl;
      setVisionDisplayMode("png");

      const dlLink = $("visionPngDownloadLink");
      if (dlLink) {
        dlLink.href = objectUrl;
        dlLink.download = `vitifield_anotado_${pid}.png`;
      }

      const clusters = resp.headers.get("X-Clusters-Detected") || resp.headers.get("x-clusters-detected") || "—";
      const lesions = resp.headers.get("X-Lesions-Detected") || resp.headers.get("x-lesions-detected") || "—";
      const visionBackend = resp.headers.get("X-Vision-Backend") || resp.headers.get("x-vision-backend") || "rust_native_annotate_png";
      const yieldEst = resp.headers.get("X-Yield-Est-T-Ha") || resp.headers.get("x-yield-est-t-ha") || "—";
      const hbGrade = resp.headers.get("X-HB-Grade") || resp.headers.get("x-hb-grade") || "—";
      const us = resp.headers.get("X-Response-Time-Us") || resp.headers.get("x-response-time-us");
      const sizeKb = (blob.size / 1024).toFixed(1);

      $("visionElapsedPill").textContent = `Imagem: ${formatLatencyUs(us)}`;
      $("visionEngineTag").textContent = visionBackend;
      $("visionCaption").textContent = `Parcela ${pid} · Prod. ${yieldEst} t/ha · HB G${hbGrade} · Cachos: ${clusters} · Lesões: ${lesions}`;
      $("visionMetricsGrid").innerHTML = [
        ["Cachos / Frutos", String(clusters), `Prod. ${yieldEst} t/ha`],
        ["Focos Foliares", String(lesions), `Horsfall-Barratt G${hbGrade}`],
        ["Saída Binária", `${sizeKb} KB`, "image/png real"],
      ]
        .map(
          ([label, val, sub]) => `
          <div class="kpi-card">
            <span class="k-label">${escapeHtml(label)}</span>
            <strong class="k-val mono">${escapeHtml(val)}</strong>
            <span class="k-sub mono">${escapeHtml(sub)}</span>
          </div>`
        )
        .join("");

      loadVisionHistory(false).catch(() => {});
      showToast(`Imagem anotada gerada (${yieldEst} t/ha, grau HB ${hbGrade}).`);
    } catch (err) {
      showToast(`Erro ao gerar PNG anotado: ${err.message}`);
    }
  }

  async function runVisionUpload(file) {
    if (!file) return;
    const pid = state.selectedParcelId || "p2";
    try {
      const buf = await file.arrayBuffer();
      state.lastUploadedFileBytes = buf;
      state.lastUploadedFileName = file.name;

      const previewUrl = URL.createObjectURL(file);
      const img = new Image();
      const imgLoaded = new Promise((resolve, reject) => {
        img.onload = () => resolve(img);
        img.onerror = reject;
      });
      img.src = previewUrl;

      const { data } = await apiFetchJson(
        `/api/v1/vision/analyze?${buildVisionQueryString(pid, false)}`,
        {
          method: "POST",
          headers: { "Content-Type": "application/octet-stream" },
          body: buf,
        }
      );

      const loaded = await imgLoaded.catch(() => null);
      renderVisionResult(data, loaded);
      loadVisionHistory(false).catch(() => {});
      URL.revokeObjectURL(previewUrl);
      showToast(`Foto analisada em ${data.elapsed_ms} ms.`);
    } catch (err) {
      showToast(`Erro upload imagem: ${err.message}`);
    }
  }

  // --- Aba 4: Otimizador VitiGEOSS ---
  async function runOptimizer() {
    try {
      const { data } = await apiFetchJson("/api/v1/optimizer/schedule", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ priority: state.priority }),
      });

      $("optElapsedUs").textContent = `${data.elapsed_us ?? 0} µs`;
      $("optIterations").textContent = String(data.local_search_iterations ?? 0);
      $("optAlgoTag").textContent = data.priority || state.priority;

      const s = data.summary || {};
      const d = s.delta_vs_baseline_pct || {};
      const fmtDelta = (v) => `${Number(v) > 0 ? "+" : ""}${Number(v || 0).toFixed(1)}% vs base`;

      $("optSummaryGrid").innerHTML = [
        ["Prazo Total", `${s.makespan_days ?? 0} dias`, fmtDelta(d.time_pct)],
        ["Custo Operacional", `R$ ${Number(s.total_economic_cost_brl || 0).toLocaleString("pt-BR")}`, fmtDelta(d.cost_pct)],
        ["Índice Ambiental", String(s.total_environmental_index ?? 0), fmtDelta(d.environment_pct)],
      ]
        .map(
          ([label, val, sub]) => `
          <div class="kpi-card">
            <span class="k-label">${escapeHtml(label)}</span>
            <strong class="k-val mono">${escapeHtml(val)}</strong>
            <span class="k-sub mono">${escapeHtml(sub)}</span>
          </div>`
        )
        .join("");

      const sched = Array.isArray(data.schedule) ? data.schedule : [];
      const maxDay = Math.max(Number(s.makespan_days || 1), 1);

      $("optTimeline").innerHTML = sched
        .map((item) => {
          const left = (Number(item.start_day || 0) / maxDay) * 100;
          const width = Math.max(6, (Number(item.duration_days || 0.2) / maxDay) * 100);
          const isSpray = item.task_type === "pulverizacao";
          return `
            <div class="timeline-item">
              <div class="timeline-head">
                <span>${escapeHtml(item.parcel_name)} · ${escapeHtml(rotulo(item.task_type))}</span>
                <span class="mono">D+${item.start_day} → D+${item.end_day} (${item.duration_days}d)</span>
              </div>
              <div class="timeline-sub">
                ${escapeHtml(item.team_name)} · R$ ${Number(item.economic_cost_brl || 0).toLocaleString("pt-BR")} · Env ${item.environmental_score} — ${escapeHtml(item.description)}
              </div>
              <div class="gantt-track">
                <div class="gantt-bar ${isSpray ? "spray" : ""}" style="left:${left.toFixed(1)}%;width:${Math.min(100 - left, width).toFixed(1)}%"></div>
              </div>
            </div>
          `;
        })
        .join("");
    } catch (err) {
      showToast(`Erro otimizador: ${err.message}`);
    }
  }

  // --- Aba 5: MCP Playground JSON-RPC 2.0 (32 ferramentas) ---
  async function mcpRpcCall(method, params = {}) {
    const payload = {
      jsonrpc: "2.0",
      id: state.mcpRpcId++,
      method,
      params,
    };
    const { data, resp } = await apiFetchJson("/mcp", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    const us = resp.headers.get("X-Response-Time-Us");
    $("mcpCallMeta").textContent = `${method} · JSON-RPC id=${payload.id} · ${formatLatencyUs(us)}`;
    state.lastMcpRaw = JSON.stringify(data, null, 2);
    $("mcpResponsePre").textContent = state.lastMcpRaw;
    return data;
  }

  async function loadMcpToolsList() {
    try {
      const data = await mcpRpcCall("tools/list", {});
      const tools = (data.result && data.result.tools) || [];
      const sel = $("mcpToolSelect");
      const countLbl = $("mcpToolsCountLabel");
      if (countLbl) {
        countLbl.textContent = `${tools.length} ferramentas`;
      }
      sel.innerHTML = tools
        .map((t) => `<option value="${escapeHtml(t.name)}">${escapeHtml(t.name)} — ${escapeHtml(t.description).slice(0, 62)}</option>`)
        .join("");
    } catch (err) {
      $("mcpResponsePre").textContent = `Erro ao chamar POST /mcp: ${err.message}`;
    }
  }

  async function executeSelectedMcpTool() {
    const name = $("mcpToolSelect").value;
    if (!name) return;
    let args = {};
    try {
      const raw = ($("mcpArgsInput").value || "{}").trim();
      args = raw ? JSON.parse(raw) : {};
    } catch (err) {
      showToast(`JSON inválido nos argumentos: ${err.message}`);
      return;
    }
    try {
      const rpcRes = await mcpRpcCall("tools/call", { name, arguments: args });
      const isErr = rpcRes && rpcRes.result && rpcRes.result.isError;
      if (!isErr) {
        if (name === "criar_parcela") {
          const createdId = rpcRes.result && rpcRes.result.structuredContent && rpcRes.result.structuredContent.id;
          await refreshParcels(createdId || null, true);
          runOptimizer();
        } else if (name === "registrar_leitura_iot" || name === "listar_alertas_ativos") {
          await loadAlerts();
        } else if (name === "registrar_manejo_campo" || name === "listar_manejo_campo") {
          await loadFieldLogs(state.selectedParcelId);
        } else if (name === "simular_margem_safra") {
          const sc = rpcRes.result && rpcRes.result.structuredContent;
          if (sc && sc.summary) {
            renderEconomicsResult(sc);
          }
        } else if (name === "localizar_parcela_gps") {
          const sc = rpcRes.result && rpcRes.result.structuredContent;
          if (sc && Number.isFinite(Number(sc.lat)) && Number.isFinite(Number(sc.lon))) {
            const targetParcel = sc.inside_parcel || sc.nearest_parcel;
            if (targetParcel && targetParcel.id) {
              selectParcel(targetParcel.id);
            }
            renderGpsPin(
              Number(sc.lat),
              Number(sc.lon),
              `<strong>MCP GPS</strong><br/>${escapeHtml(targetParcel ? targetParcel.code : "Ponto")}`
            );
          }
        }
      }
      showToast(`Ferramenta MCP '${name}' executada.`);
    } catch (err) {
      $("mcpResponsePre").textContent = `Erro tools/call: ${err.message}`;
    }
  }

  // --- Aba 6: Caderno de Campo (PHI) & Simulador Econômico / ROI ---
  function fieldOperationLabel(op) {
    const map = {
      pulverizacao: "Pulverização",
      adubacao: "Adubação",
      poda: "Poda",
      irrigacao: "Irrigação",
      manejo_dossel: "Manejo Dossel",
      colheita: "Colheita",
    };
    const key = String(op || "").toLowerCase();
    return map[key] || op || "Manejo";
  }

  function renderFieldLogs() {
    const host = $("fieldLogsList");
    const parcelTag = $("fieldLogsParcelTag");
    const phiPill = $("fieldPhiSummaryPill");
    if (!host) return;

    const pid = state.selectedParcelId || "p1";
    const parcelObj = state.parcels.find((p) => p.id === pid);
    if (parcelTag) {
      parcelTag.textContent = parcelObj ? `${parcelObj.code} · ${parcelObj.cultivar}` : `Parcela ${pid}`;
    }

    const logs = Array.isArray(state.fieldLogs) ? state.fieldLogs : [];
    const activePhis = logs.filter((l) => Boolean(l.phi_active));

    if (phiPill) {
      phiPill.classList.remove("phi-safe", "phi-active");
      if (activePhis.length > 0) {
        const latestSafe = activePhis
          .map((l) => l.harvest_safe_after)
          .filter(Boolean)
          .sort()
          .pop();
        phiPill.classList.add("phi-active");
        phiPill.textContent = `Em carência até ${formatIsoDateShort(latestSafe)}`;
      } else {
        phiPill.classList.add("phi-safe");
        phiPill.textContent = "Liberado p/ colheita";
      }
    }

    if (logs.length === 0) {
      host.innerHTML = `<div class="muted-sm">Nenhum manejo registrado para esta parcela. Entre e use o formulário abaixo para registrar uma operação.</div>`;
      return;
    }

    host.innerHTML = logs
      .map((item) => {
        const isPhiActive = Boolean(item.phi_active);
        const safeLabel = isPhiActive
          ? `Em carência até ${formatIsoDateShort(item.harvest_safe_after)}`
          : "Liberado p/ colheita";
        const badgeCls = isPhiActive ? "phi-active" : "phi-safe";
        const doseStr = `${Number(item.dose_per_ha || 0).toLocaleString("pt-BR", { maximumFractionDigits: 2 })} ${item.unit || ""}`.trim();
        return `
          <div class="field-log-item ${isPhiActive ? "is-phi-active" : ""}">
            <div class="field-log-head">
              <span class="field-log-title">
                <span class="field-log-op mono">${escapeHtml(fieldOperationLabel(item.operation_type))}</span>
                ${escapeHtml(item.product_name || "Operação de campo")}
              </span>
              <span class="phi-badge ${badgeCls} mono">${escapeHtml(safeLabel)}</span>
            </div>
            <div class="field-log-meta mono">
              <span>Dose: ${escapeHtml(doseStr)}</span>
              <span>Custo: R$ ${escapeHtml(formatBrl(item.cost_brl_ha))}/ha</span>
              <span>PHI: ${escapeHtml(String(item.phi_days ?? 0))}d</span>
              <span>Op: ${escapeHtml(item.operator_email || "—")}</span>
              <span>${escapeHtml(formatIsoDateShort(item.performed_at))}</span>
            </div>
            ${item.notes ? `<p class="field-log-notes">${escapeHtml(item.notes)}</p>` : ""}
          </div>
        `;
      })
      .join("");
  }

  async function loadFieldLogs(parcelId) {
    const pid = parcelId || state.selectedParcelId || "p1";
    try {
      const { data } = await apiFetchJson(
        `/api/v1/field-logs?parcel_id=${encodeURIComponent(pid)}&limit=50`
      );
      state.fieldLogs = Array.isArray(data)
        ? data
        : Array.isArray(data.field_logs)
          ? data.field_logs
          : [];
      renderFieldLogs();
    } catch (err) {
      const host = $("fieldLogsList");
      if (host) {
        host.innerHTML = `<div class="muted-sm">Não foi possível consultar /api/v1/field-logs: ${escapeHtml(err.message)}</div>`;
      }
    }
  }

  async function handleCreateFieldLogSubmit(ev) {
    ev.preventDefault();
    if (!state.auth.token) {
      showToast('Entre no topo da página para continuar.');
      openAuthModal();
      return;
    }

    const pid = state.selectedParcelId || "p1";
    const productName = ($("flProductName").value || "").trim();
    if (!productName) {
      showToast("Informe o produto ou insumo aplicado.");
      return;
    }

    const payload = {
      parcel_id: pid,
      operation_type: $("flOperationType").value || "pulverizacao",
      product_name: productName,
      dose_per_ha: Number($("flDose").value || 0),
      unit: ($("flUnit").value || "L/ha").trim(),
      cost_brl_ha: Number($("flCost").value || 0),
      phi_days: Math.max(0, Math.round(Number($("flPhiDays").value || 0))),
      notes: ($("flNotes").value || "").trim(),
    };

    try {
      const { data: created } = await apiFetchJson("/api/v1/field-logs", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload),
      });

      $("flProductName").value = "";
      $("flNotes").value = "";
      await loadFieldLogs(pid);
      const phiNote = created && created.phi_active
        ? `Carência ativa até ${formatIsoDateShort(created.harvest_safe_after)}`
        : "Liberado p/ colheita";
      showToast(`Manejo registrado no Caderno de Campo (${pid}): ${phiNote}.`);
    } catch (err) {
      showToast(`Erro ao registrar manejo: ${err.message}`);
    }
  }

  function renderEconomicsResult(data) {
    if (!data || !data.summary) return;
    state.lastEconomics = data;
    const s = data.summary;

    const kpiGrid = $("ecoKpiGrid");
    if (kpiGrid) {
      const cards = [
        {
          label: "Receita Bruta",
          val: `R$ ${formatBrl(s.total_gross_revenue_brl)}`,
          sub: `${s.parcels_evaluated ?? 0} talhão(ões) · ${Number(s.total_area_ha || 0).toFixed(1)} ha`,
          highlight: false,
        },
        {
          label: "Economia VRA",
          val: `R$ ${formatBrl(s.vra_input_savings_brl)}`,
          sub: "Otimização de insumos",
          highlight: false,
        },
        {
          label: "Perda Evitada",
          val: `R$ ${formatBrl(s.avoided_climate_disease_loss_brl)}`,
          sub: "Clima + fitossanidade",
          highlight: false,
        },
        {
          label: "Benefício Anual",
          val: `R$ ${formatBrl(s.total_annual_benefit_brl)}`,
          sub: `Cloud OCI: R$ ${formatBrl(s.cloud_opex_oci_always_free_brl)}/mês`,
          highlight: false,
        },
        {
          label: "Payback (dias)",
          val: `${Number(s.estimated_payback_days ?? 0).toLocaleString("pt-BR", { maximumFractionDigits: 1 })} d`,
          sub: `ESP32 CAPEX: R$ ${formatBrl(s.hardware_capex_esp32_brl)}`,
          highlight: true,
        },
        {
          label: "ROI 1º Ano (%)",
          val: `${Number(s.first_year_roi_pct ?? 0).toLocaleString("pt-BR", { maximumFractionDigits: 1 })}%`,
          sub: `Ganho líq.: R$ ${formatBrl(s.net_first_year_gain_brl)}`,
          highlight: true,
        },
      ];

      kpiGrid.innerHTML = cards
        .map(
          (c) => `
          <div class="kpi-card ${c.highlight ? "kpi-highlight" : ""}">
            <span class="k-label">${escapeHtml(c.label)}</span>
            <strong class="k-val mono">${escapeHtml(c.val)}</strong>
            <span class="k-sub mono">${escapeHtml(c.sub)}</span>
          </div>`
        )
        .join("");
    }

    const breakdown = $("ecoParcelsBreakdown");
    if (breakdown) {
      const parcels = Array.isArray(data.parcels) ? data.parcels : [];
      breakdown.innerHTML = parcels
        .map((p) => {
          const title = p.parcel_name || p.name || p.parcel_code || p.code || p.parcel_id || "Talhão";
          const rev = p.gross_revenue_brl ?? 0;
          const benefit = p.total_annual_benefit_brl ?? ((p.vra_input_savings_brl || 0) + (p.avoided_loss_brl || p.avoided_climate_disease_loss_brl || 0));
          return `
            <div class="eco-parcel-row mono">
              <span><strong>${escapeHtml(title)}</strong> · ${Number(p.area_ha || 0).toFixed(1)} ha</span>
              <span>Receita R$ ${escapeHtml(formatBrl(rev))} · Benefício R$ ${escapeHtml(formatBrl(benefit))}</span>
            </div>`;
        })
        .join("");
    }

    const noteEl = $("ecoModelNote");
    if (noteEl) {
      if (data.model_note) {
        noteEl.textContent = data.model_note;
        noteEl.classList.remove("hidden");
      } else {
        noteEl.classList.add("hidden");
      }
    }
  }

  async function runEconomicsSimulation() {
    const scope = $("ecoScope") ? $("ecoScope").value : "all";
    const pid = state.selectedParcelId || "p1";
    const scopeTag = $("ecoScopeTag");
    if (scopeTag) {
      if (scope === "selected") {
        const pObj = state.parcels.find((p) => p.id === pid);
        scopeTag.textContent = pObj ? pObj.code : pid;
      } else {
        scopeTag.textContent = "Propriedade";
      }
    }

    const payload = {
      grape_price_brl_kg: Number($("ecoGrapePrice")?.value || 5.8),
      apple_price_brl_kg: Number($("ecoApplePrice")?.value || 3.2),
      conventional_spray_cost_brl_ha: Number($("ecoSprayCost")?.value || 420),
      esp32_nodes_count: Math.max(1, Math.round(Number($("ecoEsp32Nodes")?.value || 2))),
      avoided_loss_pct: Number($("ecoAvoidedLoss")?.value || 12),
    };
    if (scope === "selected") {
      payload.parcel_id = pid;
    }

    try {
      const { data } = await apiFetchJson("/api/v1/economics/simulate", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload),
      });
      renderEconomicsResult(data);
    } catch (err) {
      showToast(`Erro na simulação econômica: ${err.message}`);
    }
  }

  // --- Download Real Prescricao GeoJSON, KML 2.2, Relatorio Agronomico & Export IoT CSV ---
  function openSelectedParcelReport() {
    const pid = state.selectedParcelId || "p1";
    const url = `/api/v1/parcels/${encodeURIComponent(pid)}/report`;
    window.open(url, "_blank", "noopener");
    showToast(`Relatório agronômico da parcela ${pid} aberto em nova aba.`);
  }

  async function exportIotCsv() {
    const url = "/api/v1/iot/export.csv";
    try {
      const resp = await fetch(url, {
        headers: buildAuthHeaders(),
      });
      updateLatencyBadge(resp);
      if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
      const blob = await resp.blob();
      const objUrl = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = objUrl;
      a.download = "vitifield_iot_leituras.csv";
      document.body.appendChild(a);
      a.click();
      a.remove();
      URL.revokeObjectURL(objUrl);
      showToast("Histórico dos sensores exportado (.csv).");
    } catch (err) {
      showToast(`Erro ao exportar CSV IoT: ${err.message}`);
    }
  }

  async function downloadPrescriptionGeoJson() {
    const pid = state.selectedParcelId || "p1";
    try {
      const resp = await fetch(`/api/v1/prescriptions/${encodeURIComponent(pid)}/geojson`, {
        headers: buildAuthHeaders(),
      });
      updateLatencyBadge(resp);
      if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
      const blob = await resp.blob();
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `prescricao_${pid}.geojson`;
      document.body.appendChild(a);
      a.click();
      a.remove();
      URL.revokeObjectURL(url);
      showToast(`Prescrição GeoJSON da parcela ${pid} baixada.`);
    } catch (err) {
      showToast(`Erro ao baixar GeoJSON: ${err.message}`);
    }
  }

  async function downloadPrescriptionKml() {
    const pid = state.selectedParcelId || "p1";
    try {
      const resp = await fetch(`/api/v1/prescriptions/${encodeURIComponent(pid)}/kml`, {
        headers: buildAuthHeaders(),
      });
      updateLatencyBadge(resp);
      if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
      const blob = await resp.blob();
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `prescricao_${pid}.kml`;
      document.body.appendChild(a);
      a.click();
      a.remove();
      URL.revokeObjectURL(url);
      showToast(`Prescrição KML (Google Earth / QGIS) da parcela ${pid} baixada.`);
    } catch (err) {
      showToast(`Erro ao baixar KML: ${err.message}`);
    }
  }

  // --- PWA Service Worker & SSE Live Stream (/api/v1/events/stream) ---
  function registerServiceWorker() {
    if (!("serviceWorker" in navigator)) return;
    navigator.serviceWorker.register("./sw.js").catch(() => {});
  }

  function setSseStatus(status, label) {
    const pill = $("sseStatusPill");
    const txt = $("sseStatusText");
    if (!pill || !txt) return;
    pill.classList.remove("is-live", "is-reconnecting");
    if (status === "live") {
      pill.classList.add("is-live");
    } else if (status === "reconnecting") {
      pill.classList.add("is-reconnecting");
    }
    txt.textContent = label;
  }

  function pulseAlertsTabBadge() {
    const badge = $("alertsTabBadge");
    if (!badge) return;
    badge.classList.remove("hidden", "alert-pulse");
    void badge.offsetWidth;
    badge.classList.add("alert-pulse");
    clearTimeout(pulseAlertsTabBadge._timer);
    pulseAlertsTabBadge._timer = setTimeout(() => {
      badge.classList.remove("alert-pulse");
    }, 2400);
  }

  function parseSseJson(ev) {
    try {
      return ev && ev.data ? JSON.parse(ev.data) : {};
    } catch (_err) {
      return {};
    }
  }

  function initSseStream() {
    if (typeof window.EventSource === "undefined") {
      setSseStatus("reconnecting", "Sem conexão");
      return;
    }
    if (state.sseSource) {
      try {
        state.sseSource.close();
      } catch (_e) {}
    }

    setSseStatus("reconnecting", "Conectando");
    const es = new EventSource("/api/v1/events/stream");
    state.sseSource = es;
    document.dispatchEvent(new CustomEvent("vf:sse", { detail: es }));

    es.onopen = () => {
      setSseStatus("live", "Ao vivo");
    };

    es.onerror = () => {
      setSseStatus("reconnecting", "Reconectando");
    };

    es.addEventListener("connected", () => {
      setSseStatus("live", "Ao vivo");
    });

    es.addEventListener("ml_yield_retrained", (ev) => {
      setSseStatus("live", "Ao vivo");
      const data = parseSseJson(ev) || {};
      if (state.mlYield && state.mlYield.loaded) {
        loadMlYieldAll(false).catch(() => {});
      }
      if (data.cv_r2 != null) {
        showToast(`Modelo ML re-treinado (CV R²=${Number(data.cv_r2).toFixed(4)} · RMSE=${Number(data.cv_rmse_t_ha || 0).toFixed(2)} t/ha).`);
      }
    });

    es.addEventListener("ml_disease_retrained", (ev) => {
      setSseStatus("live", "Ao vivo");
      const data = parseSseJson(ev) || {};
      if (state.mlDisease && state.mlDisease.loaded) {
        loadMlDiseaseAll(false).catch(() => {});
      }
      if (data.macro_roc_auc != null) {
        showToast(`Classificadores ML 72h re-treinados (Macro ROC-AUC=${Number(data.macro_roc_auc).toFixed(4)} · F1=${Number(data.macro_f1 || 0).toFixed(4)}).`);
      }
    });

    es.addEventListener("alert", (ev) => {
      setSseStatus("live", "Ao vivo");
      const data = parseSseJson(ev);
      const alertObj = (data && data.alert) || data || {};
      const title = alertObj.title || "Novo alerta agronômico recebido";
      showToast(`Alerta SSE: ${title}`);
      pulseAlertsTabBadge();
      loadAlerts().then(() => pulseAlertsTabBadge());
    });

    es.addEventListener("alert_resolved", () => {
      loadAlerts();
    });

    es.addEventListener("parcel_created", (ev) => {
      setSseStatus("live", "Ao vivo");
      const data = parseSseJson(ev);
      const parcel = (data && data.parcel) || data || {};
      refreshParcels(parcel.id || null, true).catch(() => {});
      if (parcel.code || parcel.name) {
        showToast(`Mapa atualizado (SSE): nova parcela ${parcel.code || parcel.name}.`);
      }
    });

    es.addEventListener("parcel_deleted", (ev) => {
      setSseStatus("live", "Ao vivo");
      const data = parseSseJson(ev);
      const removedId = data && data.id;
      refreshParcels(null, true).catch(() => {});
      if (removedId) {
        showToast(`Mapa atualizado (SSE): parcela ${removedId} removida.`);
      }
    });

    es.addEventListener("iot_reading", () => {
      setSseStatus("live", "Ao vivo");
      const dot = $("engineDot");
      if (dot) {
        dot.classList.add("flash");
        setTimeout(() => dot.classList.remove("flash"), 240);
      }
    });

    es.addEventListener("field_log_created", (ev) => {
      setSseStatus("live", "Ao vivo");
      const data = parseSseJson(ev);
      const logObj = (data && data.field_log) || data || {};
      loadFieldLogs(state.selectedParcelId).catch(() => {});
      const label = logObj.product_name || logObj.operation_type || "novo registro";
      showToast(`Caderno de Campo atualizado (SSE): ${label}.`);
    });

    es.addEventListener("property_created", () => {
      setSseStatus("live", "Ao vivo");
      loadProperties().catch(() => {});
    });

    es.addEventListener("property_updated", () => {
      setSseStatus("live", "Ao vivo");
      loadProperties().catch(() => {});
    });

    es.addEventListener("property_deleted", () => {
      setSseStatus("live", "Ao vivo");
      loadProperties().catch(() => {});
    });

    es.addEventListener("api_key_created", () => {
      setSseStatus("live", "Ao vivo");
      if (state.auth.token) loadIoTKeys().catch(() => {});
      loadProperties().catch(() => {});
    });

    es.addEventListener("api_key_revoked", () => {
      setSseStatus("live", "Ao vivo");
      if (state.auth.token) loadIoTKeys().catch(() => {});
      loadProperties().catch(() => {});
    });

    es.addEventListener("audit_event", () => {
      setSseStatus("live", "Ao vivo");
      if (state.auth.token) loadAuditLogs().catch(() => {});
    });

    es.addEventListener("spray_plan_created", (ev) => {
      setSseStatus("live", "Ao vivo");
      const data = parseSseJson(ev);
      loadSavedSprayPlans(state.selectedParcelId).catch(() => {});
      if (data && data.id) {
        showToast(`Plano de calda #${data.id} salvo via SSE (${data.gross_mix_volume_l || 0} L).`);
      }
    });

    es.addEventListener("edge_node_seen", () => {
      setSseStatus("live", "Ao vivo");
      loadEdgeNodes().catch(() => {});
    });

    es.addEventListener("edge_batch_ingested", (ev) => {
      setSseStatus("live", "Ao vivo");
      const data = parseSseJson(ev);
      loadEdgeNodes().catch(() => {});
      loadAlerts().catch(() => {});
      if (data && data.accepted_count) {
        showToast(`Ponte MQTT sincronizou ${data.accepted_count} pacote(s) Edge (${data.buffered_replays_count || 0} offline).`);
      }
    });

    window.addEventListener("beforeunload", () => {
      if (state.sseSource) {
        state.sseSource.close();
      }
    });
  }

  // --- Event Bindings ---
  function bindEvents() {
    // Theme toggle
    $("themeToggle").addEventListener("click", () => {
      const root = document.documentElement;
      const isDark = root.getAttribute("data-theme") === "dark";
      root.setAttribute("data-theme", isDark ? "light" : "dark");
      $("themeLabel").textContent = isDark ? "Escuro" : "Claro";
    });

    // JWT Auth controls
    $("btnDemoLogin").addEventListener("click", () => {
      loginWithCredentials(DEMO_ADMIN_EMAIL, DEMO_ADMIN_PASS);
    });
    $("btnOpenAuthModal").addEventListener("click", openAuthModal);
    $("btnCloseAuthModal").addEventListener("click", closeAuthModal);
    $("btnLogout").addEventListener("click", logoutJwt);
    $("authModalBackdrop").addEventListener("click", (ev) => {
      if (ev.target === $("authModalBackdrop")) closeAuthModal();
    });
    $("authLoginForm").addEventListener("submit", (ev) => {
      ev.preventDefault();
      loginWithCredentials($("authEmailInput").value.trim(), $("authPasswordInput").value);
    });
    $("btnModalDemoLogin").addEventListener("click", () => {
      $("authEmailInput").value = DEMO_ADMIN_EMAIL;
      $("authPasswordInput").value = DEMO_ADMIN_PASS;
      loginWithCredentials(DEMO_ADMIN_EMAIL, DEMO_ADMIN_PASS);
    });

    // New Parcel CRUD drawer
    $("btnToggleNewParcel").addEventListener("click", () => {
      const drawer = $("newParcelDrawer");
      const willOpen = drawer.classList.contains("hidden");
      drawer.classList.toggle("hidden");
      if (willOpen) {
        if ($("spatialImportDrawer")) {
          $("spatialImportDrawer").classList.add("hidden");
          clearSpatialPreview();
        }
        if ($("btnToggleSpatialImport")) {
          $("btnToggleSpatialImport").classList.remove("is-open");
          $("btnToggleSpatialImport").setAttribute("aria-expanded", "false");
        }
        suggestNextParcelDefaults();
        renderAuthState();
      }
    });
    $("btnCloseNewParcel").addEventListener("click", () => {
      $("newParcelDrawer").classList.add("hidden");
    });
    $("newParcelForm").addEventListener("submit", handleCreateParcelSubmit);

    // Spatial Studio v5.1: Importar GeoJSON/KML/WKT, Subzonas VRA 2x2 e Localizador GPS
    if ($("btnToggleSpatialImport")) {
      $("btnToggleSpatialImport").addEventListener("click", () => {
        const drawer = $("spatialImportDrawer");
        if (!drawer) return;
        const willOpen = drawer.classList.contains("hidden");
        drawer.classList.toggle("hidden");
        $("btnToggleSpatialImport").classList.toggle("is-open", willOpen);
        $("btnToggleSpatialImport").setAttribute("aria-expanded", String(willOpen));
        if (willOpen) {
          if ($("newParcelDrawer")) $("newParcelDrawer").classList.add("hidden");
          renderAuthState();
        } else {
          clearSpatialPreview();
        }
      });
    }
    if ($("btnCloseSpatialImport")) {
      $("btnCloseSpatialImport").addEventListener("click", () => {
        if ($("spatialImportDrawer")) $("spatialImportDrawer").classList.add("hidden");
        if ($("btnToggleSpatialImport")) {
          $("btnToggleSpatialImport").classList.remove("is-open");
          $("btnToggleSpatialImport").setAttribute("aria-expanded", "false");
        }
        clearSpatialPreview();
      });
    }
    if ($("spatialFileInput")) {
      $("spatialFileInput").addEventListener("change", async (ev) => {
        const file = ev.target.files && ev.target.files[0];
        if (!file) return;
        const text = await file.text();
        if ($("spatialRawInput")) $("spatialRawInput").value = text;
        const lower = file.name.toLowerCase();
        if ($("spatialFormatPill")) {
          $("spatialFormatPill").textContent = lower.endsWith(".kml")
            ? "Arquivo KML"
            : lower.endsWith(".wkt")
              ? "Arquivo WKT"
              : "Arquivo GeoJSON";
        }
        showToast(`Arquivo espacial "${file.name}" carregado. Clique em Analisar Geometria ou Importar.`);
      });
    }
    if ($("btnLoadSampleCarGeoJson")) {
      $("btnLoadSampleCarGeoJson").addEventListener("click", () => {
        if ($("spatialRawInput")) $("spatialRawInput").value = SAMPLE_CAR_GEOJSON;
        if ($("spFormatSelect")) $("spFormatSelect").value = "auto";
        if ($("spDefaultCrop")) $("spDefaultCrop").value = "uva";
        if ($("spDefaultCultivar")) $("spDefaultCultivar").value = "Pinot Noir";
        if ($("spDefaultAltitude")) $("spDefaultAltitude").value = "985";
        if ($("spatialFormatPill")) $("spatialFormatPill").textContent = "GeoJSON · CAR";
        showToast("Exemplo CAR (2 talhões) carregado. Clique em Analisar Geometria ou Importar.");
      });
    }
    if ($("btnLoadSampleKml")) {
      $("btnLoadSampleKml").addEventListener("click", () => {
        if ($("spatialRawInput")) $("spatialRawInput").value = SAMPLE_KML_GOOGLE_EARTH;
        if ($("spFormatSelect")) $("spFormatSelect").value = "auto";
        if ($("spDefaultCrop")) $("spDefaultCrop").value = "uva";
        if ($("spDefaultCultivar")) $("spDefaultCultivar").value = "Merlot";
        if ($("spDefaultAltitude")) $("spDefaultAltitude").value = "966";
        if ($("spatialFormatPill")) $("spatialFormatPill").textContent = "KML 2.2 · Google Earth";
        showToast("Exemplo KML (Google Earth) carregado. Clique em Analisar Geometria ou Importar.");
      });
    }
    if ($("btnClearSpatialInput")) {
      $("btnClearSpatialInput").addEventListener("click", () => {
        if ($("spatialRawInput")) $("spatialRawInput").value = "";
        if ($("spatialAnalysisCard")) {
          $("spatialAnalysisCard").innerHTML = "";
          $("spatialAnalysisCard").classList.add("hidden");
        }
        if ($("spatialFormatPill")) $("spatialFormatPill").textContent = "Auto-detectar";
        clearSpatialPreview();
      });
    }
    if ($("btnAnalyzeSpatial")) {
      $("btnAnalyzeSpatial").addEventListener("click", analyzeSpatialContent);
    }
    if ($("btnImportSpatial")) {
      $("btnImportSpatial").addEventListener("click", importSpatialContent);
    }
    if ($("btnToggleSubzones")) {
      $("btnToggleSubzones").addEventListener("click", toggleSubzonesOverlay);
    }
    if ($("btnLocateGps")) {
      $("btnLocateGps").addEventListener("click", () => {
        const bar = $("gpsLocatorBar");
        if (!bar) return;
        const willOpen = bar.classList.contains("hidden");
        bar.classList.toggle("hidden");
        $("btnLocateGps").setAttribute("aria-expanded", String(willOpen));
        $("btnLocateGps").classList.toggle("is-open", willOpen);
      });
    }
    if ($("btnCloseGpsBar")) {
      $("btnCloseGpsBar").addEventListener("click", () => {
        if ($("gpsLocatorBar")) $("gpsLocatorBar").classList.add("hidden");
        if ($("btnLocateGps")) {
          $("btnLocateGps").setAttribute("aria-expanded", "false");
          $("btnLocateGps").classList.remove("is-open");
        }
      });
    }
    if ($("btnRunGpsLocate")) {
      $("btnRunGpsLocate").addEventListener("click", () => {
        locateGpsAt($("gpsLatInput")?.value, $("gpsLonInput")?.value);
      });
    }
    if ($("btnUseBrowserGps")) {
      $("btnUseBrowserGps").addEventListener("click", locateBrowserGps);
    }

    // Alerts center & IoT CSV export
    $("btnRefreshAlerts").addEventListener("click", loadAlerts);
    $("btnSimulateEsp32Critical").addEventListener("click", simulateEsp32CriticalReading);
    if ($("btnSimulateLoRaWan")) {
      $("btnSimulateLoRaWan").addEventListener("click", async () => {
        const btn = $("btnSimulateLoRaWan");
        btn.disabled = true;
        try {
          // 10-byte big-endian AU915 payload: -0.80 C, 95.0% RH, 19.0% soil, 10h wetness, 12.5mm rain
          const bytes = new Uint8Array([0xff, 0xb0, 0x25, 0x1c, 0x07, 0x6c, 0x02, 0x58, 0x04, 0xe2]);
          let bin = "";
          bytes.forEach((b) => { bin += String.fromCharCode(b); });
          const b64 = btoa(bin);
          const pid = state.selectedParcelId || "p5";
          const { data } = await apiFetchJson("/api/v1/iot/lorawan", {
            method: "POST",
            headers: { "Content-Type": "application/json", "X-API-Key": IOT_DEMO_API_KEY },
            body: JSON.stringify({
              parcel_id: pid,
              end_device_ids: { device_id: `lora-au915-${pid}` },
              uplink_message: { frm_payload: b64, rx_metadata: [{ rssi: -102, snr: 7.2 }] },
            }),
          });
          const count = Array.isArray(data.alerts_triggered) ? data.alerts_triggered.length : 0;
          showToast(`Uplink LoRaWAN 10B decodificado (${data.packet?.format || "binario"}): ${count} alerta(s).`);
          loadAlerts();
        } catch (err) {
          showToast(`Falha LoRaWAN: ${err.message}`);
        } finally {
          btn.disabled = false;
        }
      });
    }
    if ($("btnExportIotCsv")) {
      $("btnExportIotCsv").addEventListener("click", exportIotCsv);
    }

    // Tabs
    document.querySelectorAll(".tab-btn").forEach((btn) => {
      btn.addEventListener("click", () => {
        const target = btn.getAttribute("data-tab");
        if (target) switchWorkbenchTab(target);
      });
    });
    if ($("wbParcelSelect")) {
      $("wbParcelSelect").addEventListener("change", (e) => selectParcel(e.target.value));
    }
    if ($("btnBackToMap")) {
      $("btnBackToMap").addEventListener("click", () => switchWorkbenchTab("map"));
    }

    // Sprint 9 (v6.1): Copiloto IA Agronômico
    if ($("btnOpenCopilotTab")) {
      $("btnOpenCopilotTab").addEventListener("click", () => {
        switchWorkbenchTab("copilot");
        const inp = $("copilotInput");
        if (inp) {
          inp.focus();
        }
      });
    }

    // Sprint AI-5 (v6.5): Motor ML Preditivo de Produtividade (Ridge + GBDS)
    if ($("btnMlRetrain")) {
      $("btnMlRetrain").addEventListener("click", () => retrainMlYieldModel());
    }
    if ($("btnMlRefresh")) {
      $("btnMlRefresh").addEventListener("click", () => loadMlYieldAll(true));
    }
    if ($("btnMlLoadSampleCsv")) {
      $("btnMlLoadSampleCsv").addEventListener("click", () => {
        if ($("mlCsvTextarea") && state.mlYield.sampleCsv) {
          $("mlCsvTextarea").value = state.mlYield.sampleCsv;
          showToast("CSV exemplo de safras 2026 carregado (5 talhões).");
        } else {
          loadMlYieldHistory(false).then(() => {
            if ($("mlCsvTextarea") && state.mlYield.sampleCsv) {
              $("mlCsvTextarea").value = state.mlYield.sampleCsv;
              showToast("CSV exemplo de safras 2026 carregado (5 talhões).");
            }
          });
        }
      });
    }
    if ($("mlCsvFileInput")) {
      $("mlCsvFileInput").addEventListener("change", async (ev) => {
        const file = ev.target.files && ev.target.files[0];
        if (!file) return;
        const text = await file.text();
        if ($("mlCsvTextarea")) $("mlCsvTextarea").value = text;
        showToast(`Arquivo CSV "${file.name}" carregado. Clique em "Importar CSV".`);
      });
    }
    if ($("btnMlImportCsv")) {
      $("btnMlImportCsv").addEventListener("click", () => importMlHistoryCsv());
    }
    if ($("mlHistoryCropFilter")) {
      $("mlHistoryCropFilter").addEventListener("change", () => loadMlYieldHistory(false));
    }
    // Sprint AI-6 (v6.6): Classificador Probabilístico ML de Doenças & Estresse 72h
    if ($("btnMlDiseaseRetrain")) {
      $("btnMlDiseaseRetrain").addEventListener("click", () => retrainMlDiseaseSuite());
    }
    if ($("btnMlDiseaseRefresh")) {
      $("btnMlDiseaseRefresh").addEventListener("click", () => loadMlDiseaseAll(true));
    }
    if ($("mlDiseaseExplainTargetSelect")) {
      $("mlDiseaseExplainTargetSelect").addEventListener("change", () => {
        state.mlDisease.selectedTarget = $("mlDiseaseExplainTargetSelect").value || "mildio";
        renderMlDiseaseExplainSvg();
      });
    }
    if ($("mlDiseaseObsForm")) {
      $("mlDiseaseObsForm").addEventListener("submit", (ev) => {
        ev.preventDefault();
        submitMlDiseaseObservation();
      });
    }
    if ($("btnRefreshAiProviders")) {
      $("btnRefreshAiProviders").addEventListener("click", () => loadAiProviders(true));
    }
    if ($("btnClearCopilot")) {
      $("btnClearCopilot").addEventListener("click", clearCopilotHistory);
    }
    if ($("btnAbortCopilot")) {
      $("btnAbortCopilot").addEventListener("click", () => {
        if (state.copilot.abortController) {
          state.copilot.abortController.abort();
        }
      });
    }
    if ($("copilotUseParcelCtx")) {
      $("copilotUseParcelCtx").addEventListener("change", updateCopilotParcelContextTag);
    }
    if ($("copilotForm")) {
      $("copilotForm").addEventListener("submit", (ev) => {
        ev.preventDefault();
        sendCopilotMessage();
      });
    }
    if ($("copilotInput")) {
      $("copilotInput").addEventListener("keydown", (ev) => {
        if (ev.key === "Enter" && !ev.shiftKey) {
          ev.preventDefault();
          sendCopilotMessage();
        }
      });
    }
    if ($("copilotQuickPrompts")) {
      $("copilotQuickPrompts").querySelectorAll(".copilot-prompt-chip").forEach((chip) => {
        chip.addEventListener("click", () => {
          const prompt = chip.getAttribute("data-prompt");
          if (prompt) sendCopilotMessage(prompt);
        });
      });
    }

    // Layer index selector
    $("indexModeGroup").querySelectorAll(".seg-btn").forEach((btn) => {
      btn.addEventListener("click", () => {
        $("indexModeGroup").querySelectorAll(".seg-btn").forEach((b) => b.classList.remove("active"));
        btn.classList.add("active");
        state.indexLayer = btn.getAttribute("data-layer");
        renderMapParcels(false);
      });
    });

    // Basemap selector
    $("basemapGroup").querySelectorAll(".seg-btn").forEach((btn) => {
      btn.addEventListener("click", () => {
        $("basemapGroup").querySelectorAll(".seg-btn").forEach((b) => b.classList.remove("active"));
        btn.classList.add("active");
        const chosen = btn.getAttribute("data-base");
        state.basemap = chosen;
        if (state.map && state.tileLayers.satellite && state.tileLayers.topo) {
          Object.values(state.tileLayers).forEach((l) => state.map.removeLayer(l));
          state.tileLayers[chosen].addTo(state.map);
        }
      });
    });

    // GeoJSON download, KML 2.2 download & Parcel Agronomic Report
    $("btnDownloadGeoJson").addEventListener("click", downloadPrescriptionGeoJson);

    // Sprint 7 (v5.6): Hardware Edge v2 (LoRaWAN AU915 & Ponte MQTT)
    if ($("btnRefreshEdgeNodes")) {
      $("btnRefreshEdgeNodes").addEventListener("click", () => loadEdgeNodes());
    }
    if ($("btnSimulateEdgeBurst")) {
      $("btnSimulateEdgeBurst").addEventListener("click", simulateEdgeOfflineBurst);
    }
    if ($("btnLoadCanonicalEdgeVector")) {
      $("btnLoadCanonicalEdgeVector").addEventListener("click", () => {
        if ($("ecTemp")) $("ecTemp").value = "-0.65";
        if ($("ecRh")) $("ecRh").value = "95.5";
        if ($("ecSoil")) $("ecSoil").value = "20.5";
        if ($("ecLeaf")) $("ecLeaf").value = "8.5";
        if ($("ecRain")) $("ecRain").value = "11.25";
        if ($("ecSf")) $("ecSf").value = "9";
        runEdgeCodecEncode();
      });
    }
    if ($("edgeCodecEncodeForm")) {
      $("edgeCodecEncodeForm").addEventListener("submit", (ev) => {
        ev.preventDefault();
        runEdgeCodecEncode();
      });
    }
    if ($("btnRunEdgeDecode")) {
      $("btnRunEdgeDecode").addEventListener("click", runEdgeCodecDecode);
    }
    if ($("btnInjectEdgeLoRa")) {
      $("btnInjectEdgeLoRa").addEventListener("click", injectDecodedToLoRaWan);
    }
    if ($("btnLoadEdgeProvision")) {
      $("btnLoadEdgeProvision").addEventListener("click", loadEdgeProvision);
    }
    document.querySelectorAll("[data-copy-target]").forEach((btn) => {
      btn.addEventListener("click", () => {
        const targetId = btn.getAttribute("data-copy-target");
        const pre = targetId ? $(targetId) : null;
        if (pre && pre.textContent && navigator.clipboard) {
          navigator.clipboard.writeText(pre.textContent).then(() => {
            showToast("Trecho copiado para a área de transferência.");
          }).catch(() => {});
        }
      });
    });
    if ($("btnDownloadKml")) {
      $("btnDownloadKml").addEventListener("click", downloadPrescriptionKml);
    }
    if ($("btnOpenParcelReport")) {
      $("btnOpenParcelReport").addEventListener("click", openSelectedParcelReport);
    }

    // Caderno de Campo (PHI) & Simulador Econômico / ROI
    if ($("btnRefreshFieldLogs")) {
      $("btnRefreshFieldLogs").addEventListener("click", () => loadFieldLogs(state.selectedParcelId));
    }
    if ($("fieldLogForm")) {
      $("fieldLogForm").addEventListener("submit", handleCreateFieldLogSubmit);
    }
    if ($("economicsForm")) {
      $("economicsForm").addEventListener("submit", (ev) => {
        ev.preventDefault();
        runEconomicsSimulation();
      });
    }
    if ($("ecoScope")) {
      $("ecoScope").addEventListener("change", runEconomicsSimulation);
    }

    // Meteo, Season Chill & CSV
    $("btnRefreshMeteo").addEventListener("click", loadLiveMeteo);
    if ($("seasonYearSelect")) {
      $("seasonYearSelect").addEventListener("change", () => loadSeasonChill($("seasonYearSelect").value, false));
    }
    if ($("btnRefreshSeasonChill")) {
      $("btnRefreshSeasonChill").addEventListener("click", () => loadSeasonChill(state.seasonChillYear, true));
    }
    if ($("btnCompareSeasons")) {
      $("btnCompareSeasons").addEventListener("click", compareSeasonChill);
    }
    if ($("seasonScopeGroup")) {
      $("seasonScopeGroup").querySelectorAll(".seg-btn").forEach((btn) => {
        btn.addEventListener("click", () => {
          $("seasonScopeGroup").querySelectorAll(".seg-btn").forEach((b) => b.classList.remove("active"));
          btn.classList.add("active");
          state.seasonChillScope = btn.getAttribute("data-scope") || "benchmarks";
          renderSeasonCultivarBars();
        });
      });
    }
    $("btnLoadSampleCsv").addEventListener("click", () => {
      $("csvTextarea").value = buildSample48hCsv();
      showToast("CSV de exemplo 48h carregado no editor.");
    });
    $("csvFileInput").addEventListener("change", async (ev) => {
      const file = ev.target.files && ev.target.files[0];
      if (!file) return;
      $("csvTextarea").value = await file.text();
      showToast(`Arquivo ${file.name} pronto para envio.`);
    });
    $("btnImportCsv").addEventListener("click", submitStationCsv);

    // Satellite
    $("btnRefreshSat").addEventListener("click", () => loadSatelliteScenes(state.selectedParcelId));
    $("btnCopyGee").addEventListener("click", async () => {
      if (!state.lastGeeScript) return;
      await navigator.clipboard.writeText(state.lastGeeScript).catch(() => {});
      showToast("Script GEE copiado para a área de transferência.");
    });

    // Vision
    $("btnVisionSample").addEventListener("click", runVisionSample);
    $("btnVisionAnnotate").addEventListener("click", runVisionAnnotatePng);
    if ($("btnRefreshOnnxStatus")) {
      $("btnRefreshOnnxStatus").addEventListener("click", () => loadOnnxStatus(true));
    }
    if ($("btnVisionDecodeTest")) {
      $("btnVisionDecodeTest").addEventListener("click", runVisionDecodeTest);
    }
    if ($("btnRefreshVisionHistory")) {
      $("btnRefreshVisionHistory").addEventListener("click", () => loadVisionHistory(true));
    }
    if ($("btnInspectAllParcels")) {
      $("btnInspectAllParcels").addEventListener("click", inspectAllParcelsSample);
    }
    if ($("visionHistoryParcelFilter")) {
      $("visionHistoryParcelFilter").addEventListener("change", () => loadVisionHistory(false));
    }
    $("visionFileInput").addEventListener("change", (ev) => {
      const file = ev.target.files && ev.target.files[0];
      if (file) runVisionUpload(file);
    });

    // Optimizer
    $("priorityGroup").querySelectorAll(".seg-btn").forEach((btn) => {
      btn.addEventListener("click", () => {
        $("priorityGroup").querySelectorAll(".seg-btn").forEach((b) => b.classList.remove("active"));
        btn.classList.add("active");
        state.priority = btn.getAttribute("data-priority");
        runOptimizer();
      });
    });
    $("btnRunOptimizer").addEventListener("click", runOptimizer);

    // MCP Playground
    $("btnMcpList").addEventListener("click", loadMcpToolsList);
    $("btnMcpCall").addEventListener("click", executeSelectedMcpTool);
    $("btnCopyMcp").addEventListener("click", async () => {
      if (!state.lastMcpRaw) return;
      await navigator.clipboard.writeText(state.lastMcpRaw).catch(() => {});
      showToast("Resposta JSON-RPC copiada.");
    });

    $("mcpQuickChips").querySelectorAll(".chip-btn").forEach((btn) => {
      btn.addEventListener("click", () => {
        const tool = btn.getAttribute("data-tool");
        const args = btn.getAttribute("data-args") || "{}";
        const sel = $("mcpToolSelect");
        if (sel && Array.from(sel.options).some((o) => o.value === tool)) {
          sel.value = tool;
        } else if (sel) {
          const opt = document.createElement("option");
          opt.value = tool;
          opt.textContent = tool;
          sel.appendChild(opt);
          sel.value = tool;
        }
        $("mcpArgsInput").value = args;
        executeSelectedMcpTool();
      });
    });

    // Sprint 4 (v5.3): Filtro de Propriedades & Painel Admin/Gov
    if ($("propertyFilterSelect")) {
      $("propertyFilterSelect").addEventListener("change", async (ev) => {
        state.selectedPropertyId = ev.target.value || "";
        await refreshParcels(null, true);
        const prop = state.properties.find((p) => p.id === state.selectedPropertyId);
        if (prop && !state.useSvgFallback && state.map && state.parcels.length === 0) {
          state.map.setView([prop.center_lat, prop.center_lon], 13);
        }
        showToast(
          prop
            ? `Filtrado para propriedade ${prop.code} (${prop.municipality}/${prop.state_code}).`
            : "Exibindo todas as propriedades cadastradas."
        );
      });
    }
    if ($("btnRefreshAdminAll")) {
      $("btnRefreshAdminAll").addEventListener("click", async () => {
        await loadProperties();
        if (state.auth.token) {
          await Promise.allSettled([
            loadIoTKeys(),
            loadAuditLogs(),
            loadStorageStatus(),
            state.auth.user?.role === "admin" ? loadSecurityAudit() : Promise.resolve(),
          ]);
        }
        showToast("Painel de governança e storage atualizado.");
      });
    }
    if ($("btnRefreshProperties")) {
      $("btnRefreshProperties").addEventListener("click", () => loadProperties());
    }
    if ($("propertyCreateForm")) {
      $("propertyCreateForm").addEventListener("submit", handleCreatePropertySubmit);
    }
    if ($("btnRefreshIoTKeys")) {
      $("btnRefreshIoTKeys").addEventListener("click", () => loadIoTKeys());
    }
    if ($("iotKeyCreateForm")) {
      $("iotKeyCreateForm").addEventListener("submit", handleCreateIoTKeySubmit);
    }
    if ($("btnDismissIoTKeyReveal")) {
      $("btnDismissIoTKeyReveal").addEventListener("click", () => {
        state.lastRevealedIoTKey = null;
        if ($("iotKeyRevealBox")) $("iotKeyRevealBox").classList.add("hidden");
      });
    }
    if ($("btnCopyRevealedIoTKey")) {
      $("btnCopyRevealedIoTKey").addEventListener("click", async () => {
        if (!state.lastRevealedIoTKey) return;
        await navigator.clipboard.writeText(state.lastRevealedIoTKey).catch(() => {});
        showToast("Chave X-API-Key copiada para a área de transferência.");
      });
    }
    if ($("btnTestRevealedIoTKey")) {
      $("btnTestRevealedIoTKey").addEventListener("click", testRevealedIoTKey);
    }
    if ($("btnRefreshAuditLogs")) {
      $("btnRefreshAuditLogs").addEventListener("click", () => loadAuditLogs());
    }
    if ($("auditResourceFilter")) {
      $("auditResourceFilter").addEventListener("change", () => loadAuditLogs());
    }
    if ($("btnTriggerAdminBackup")) {
      $("btnTriggerAdminBackup").addEventListener("click", triggerAdminBackup);
    }

    // Sprint 5 (v5.4): Storage Dual-Backend & Exportação de Estado JSON
    if ($("btnRefreshStorageStatus")) {
      $("btnRefreshStorageStatus").addEventListener("click", () => loadStorageStatus());
    }
    if ($("btnCheckPostgis")) {
      $("btnCheckPostgis").addEventListener("click", runPostgisCheck);
    }
    if ($("btnDryRunPostgis")) {
      $("btnDryRunPostgis").addEventListener("click", () => runPostgisMigrate(true));
    }
    if ($("btnApplyPostgis")) {
      $("btnApplyPostgis").addEventListener("click", () => runPostgisMigrate(false));
    }
    if ($("btnInspectStateJson")) {
      $("btnInspectStateJson").addEventListener("click", () => runExportState(false));
    }
    if ($("btnRunSecurityAudit")) {
      $("btnRunSecurityAudit").addEventListener("click", () => loadSecurityAudit(true));
    }
    if ($("btnDownloadStateJson")) {
      $("btnDownloadStateJson").addEventListener("click", () => runExportState(true));
    }

    // Sprint 6 (v5.5): Calculadora de Calda & Janela Antideriva 72h
    if ($("btnRefreshSprayWindows")) {
      $("btnRefreshSprayWindows").addEventListener("click", () => loadSprayWindows(state.selectedParcelId));
    }
    if ($("btnQuickRunSprayPlan")) {
      $("btnQuickRunSprayPlan").addEventListener("click", () => runSprayPlan(false));
    }
    if ($("sprayPlanForm")) {
      $("sprayPlanForm").addEventListener("submit", (e) => {
        e.preventDefault();
        runSprayPlan(false);
      });
    }
    if ($("btnSaveSprayPlan")) {
      $("btnSaveSprayPlan").addEventListener("click", () => runSprayPlan(true));
    }
    if ($("btnRefreshSavedSprayPlans")) {
      $("btnRefreshSavedSprayPlans").addEventListener("click", () => loadSavedSprayPlans(state.selectedParcelId));
    }
    document.querySelectorAll(".spray-tank-preset").forEach((btn) => {
      btn.addEventListener("click", () => {
        const v = btn.getAttribute("data-tank");
        if ($("spTankCapacity") && v) {
          $("spTankCapacity").value = v;
        }
      });
    });
    if ($("spVolumeMode")) {
      $("spVolumeMode").addEventListener("change", syncSprayModeFields);
      syncSprayModeFields();
    }
    if ($("spRecipePreset")) {
      $("spRecipePreset").addEventListener("change", syncSprayModeFields);
    }
  }

  // --- Sprint 4 (v5.3): Multi-Propriedade, Chaves IoT SHA-256 & Trilha de Auditoria ---
  function syncPropertySelects() {
    const props = Array.isArray(state.properties) ? state.properties : [];
    const filterSel = $("propertyFilterSelect");
    if (filterSel) {
      const prev = state.selectedPropertyId || "";
      filterSel.innerHTML =
        `<option value="">Todas (${props.length})</option>` +
        props
          .map(
            (p) =>
              `<option value="${escapeHtml(p.id)}">${escapeHtml(p.code)} · ${escapeHtml(p.municipality)}/${escapeHtml(p.state_code)} (${p.parcels_count})</option>`
          )
          .join("");
      filterSel.value = props.some((p) => p.id === prev) ? prev : "";
    }

    const optsHtml =
      props.length > 0
        ? props
            .map(
              (p) =>
                `<option value="${escapeHtml(p.id)}">${escapeHtml(p.code)} · ${escapeHtml(p.name)}</option>`
            )
            .join("")
        : `<option value="prop-vacaria-01">PROP-RS-01 · Vacaria</option>`;

    ["npPropertyId", "spPropertyId", "ikPropertyId"].forEach((id) => {
      const el = $(id);
      if (!el) return;
      const prev = el.value;
      el.innerHTML = optsHtml;
      if (props.some((p) => p.id === prev)) {
        el.value = prev;
      } else if (state.selectedPropertyId && props.some((p) => p.id === state.selectedPropertyId)) {
        el.value = state.selectedPropertyId;
      }
    });

    const expSel = $("exportScopeSelect");
    if (expSel) {
      const prev = expSel.value;
      expSel.innerHTML =
        `<option value="">Todas as propriedades (${props.length})</option>` +
        props
          .map((p) => `<option value="${escapeHtml(p.id)}">${escapeHtml(p.code)} · ${escapeHtml(p.name)}</option>`)
          .join("");
      expSel.value = props.some((p) => p.id === prev) ? prev : "";
    }
  }

  function syncIoTKeyParcelSelect() {
    const sel = $("ikParcelId");
    if (!sel) return;
    const prev = sel.value;
    const parcels = Array.isArray(state.parcels) ? state.parcels : [];
    sel.innerHTML =
      `<option value="">Qualquer parcela</option>` +
      parcels
        .map(
          (p) =>
            `<option value="${escapeHtml(p.id)}">${escapeHtml(p.id)} · ${escapeHtml(p.code)} (${escapeHtml(p.cultivar)})</option>`
        )
        .join("");
    if (parcels.some((p) => p.id === prev)) {
      sel.value = prev;
    }
  }

  function renderProperties() {
    const host = $("propertiesList");
    const pill = $("propertiesCountPill");
    const props = Array.isArray(state.properties) ? state.properties : [];
    if (pill) {
      pill.textContent = `${props.length} ${props.length === 1 ? "propriedade" : "propriedades"}`;
    }
    if (!host) return;
    if (props.length === 0) {
      host.innerHTML = `<div class="muted-sm">Nenhuma propriedade cadastrada.</div>`;
      return;
    }
    host.innerHTML = props
      .map((p) => {
        const isFiltered = state.selectedPropertyId === p.id;
        return `
          <div class="admin-item">
            <div class="admin-item-head">
              <span class="admin-item-title">${escapeHtml(p.code)} · ${escapeHtml(p.name)}</span>
              <div class="admin-item-actions">
                <button type="button" class="btn-ghost-sm" data-focus-prop="${escapeHtml(p.id)}">${isFiltered ? "Mostrar Todas" : "Filtrar Mapa"}</button>
                <button type="button" class="btn-danger-sm" data-del-prop="${escapeHtml(p.id)}" ${p.parcels_count > 0 ? 'title="Possui parcelas vinculadas"' : ""}>Remover</button>
              </div>
            </div>
            <div class="admin-item-meta mono">
              <span>${escapeHtml(p.municipality)}/${escapeHtml(p.state_code)} (${escapeHtml(p.region)})</span>
              <span>Alt: ${p.altitude_avg_m} m</span>
              <span>Área: ${Number(p.total_area_ha || 0).toFixed(1)} ha</span>
              <span>Parcelas: ${p.parcels_count} (${Number(p.parcels_area_ha || 0).toFixed(1)} ha)</span>
              <span>Chaves IoT: ${p.active_iot_keys_count}</span>
              ${p.car_code ? `<span>CAR: ${escapeHtml(p.car_code)}</span>` : ""}
            </div>
          </div>
        `;
      })
      .join("");

    host.querySelectorAll("[data-focus-prop]").forEach((btn) => {
      btn.addEventListener("click", async () => {
        const pid = btn.getAttribute("data-focus-prop");
        state.selectedPropertyId = state.selectedPropertyId === pid ? "" : pid;
        syncPropertySelects();
        await refreshParcels(null, true);
        renderProperties();
        const prop = state.properties.find((x) => x.id === state.selectedPropertyId);
        if (prop && !state.useSvgFallback && state.map && state.parcels.length === 0) {
          state.map.setView([prop.center_lat, prop.center_lon], 13);
        }
      });
    });

    host.querySelectorAll("[data-del-prop]").forEach((btn) => {
      btn.addEventListener("click", () => deletePropertyById(btn.getAttribute("data-del-prop")));
    });
  }

  async function loadProperties() {
    try {
      const { data } = await apiFetchJson("/api/v1/properties");
      state.properties = Array.isArray(data) ? data : [];
      syncPropertySelects();
      renderProperties();
    } catch (err) {
      if ($("propertiesList")) {
        $("propertiesList").innerHTML = `<div class="muted-sm">Erro ao listar propriedades: ${escapeHtml(err.message)}</div>`;
      }
    }
  }

  async function handleCreatePropertySubmit(ev) {
    ev.preventDefault();
    if (!state.auth.token) {
      showToast('Entre no topo da página para continuar.');
      openAuthModal();
      return;
    }
    const payload = {
      code: ($("prCode")?.value || "").trim().toUpperCase(),
      name: ($("prName")?.value || "").trim(),
      municipality: ($("prMunicipality")?.value || "").trim(),
      state_code: ($("prStateCode")?.value || "RS").trim().toUpperCase(),
      region: ($("prRegion")?.value || "").trim(),
      altitude_avg_m: Math.round(Number($("prAltitude")?.value || 970)),
      total_area_ha: Number($("prAreaHa")?.value || 0),
      car_code: ($("prCarCode")?.value || "").trim(),
      center_lat: Number($("prLat")?.value || CENTER_LAT),
      center_lon: Number($("prLon")?.value || CENTER_LON),
      owner_name: ($("prOwner")?.value || "").trim(),
    };
    try {
      const { data } = await apiFetchJson("/api/v1/properties", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload),
      });
      showToast(`Propriedade ${data.code} cadastrada e registrada na trilha de auditoria.`);
      await Promise.allSettled([loadProperties(), loadAuditLogs()]);
    } catch (err) {
      showToast(`Erro ao cadastrar propriedade: ${err.message}`);
    }
  }

  async function deletePropertyById(propId) {
    if (!propId) return;
    if (!state.auth.token) {
      showToast("Entre como administrador para remover propriedades.");
      openAuthModal();
      return;
    }
    try {
      await apiFetchJson(`/api/v1/properties/${encodeURIComponent(propId)}`, {
        method: "DELETE",
      });
      if (state.selectedPropertyId === propId) {
        state.selectedPropertyId = "";
      }
      showToast(`Propriedade '${propId}' removida.`);
      await Promise.allSettled([loadProperties(), refreshParcels(null, false), loadAuditLogs()]);
    } catch (err) {
      showToast(`Não foi possível remover: ${err.message}`);
    }
  }

  function renderIoTKeys() {
    const host = $("iotKeysList");
    const pill = $("iotKeysCountPill");
    const keys = Array.isArray(state.iotKeys) ? state.iotKeys : [];
    const activeCount = keys.filter((k) => !k.revoked).length;
    if (pill) {
      pill.textContent = `${activeCount} ativa${activeCount === 1 ? "" : "s"}`;
    }
    if (!host) return;
    if (!state.auth.token) {
      host.innerHTML = `<div class="muted-sm">Entre como administrador ou agrônomo para ver e gerenciar as chaves das estações.</div>`;
      return;
    }
    if (keys.length === 0) {
      host.innerHTML = `<div class="muted-sm">Nenhuma chave IoT dedicada emitida ainda. Use o formulário acima para gerar uma chave SHA-256 por estação ESP32/LoRaWAN.</div>`;
      return;
    }
    host.innerHTML = keys
      .map((k) => {
        const badge = k.revoked
          ? `<span class="status-badge st-revoked mono">Revogada</span>`
          : `<span class="status-badge st-active mono">Ativa</span>`;
        return `
          <div class="admin-item ${k.revoked ? "is-revoked" : ""}">
            <div class="admin-item-head">
              <span class="admin-item-title">${escapeHtml(k.name)} · <code class="mono">${escapeHtml(k.station_id)}</code></span>
              <div class="admin-item-actions">
                ${badge}
                ${!k.revoked ? `<button type="button" class="btn-danger-sm" data-revoke-key="${k.id}">Revogar</button>` : ""}
              </div>
            </div>
            <div class="admin-item-meta mono">
              <span>Prefixo: <strong>${escapeHtml(k.key_prefix)}…</strong></span>
              <span>Prop: ${escapeHtml(k.property_id)}</span>
              <span>Parcela: ${escapeHtml(k.parcel_id || "todas")}</span>
              <span>Usos: ${k.usage_count ?? 0}</span>
              <span>Último uso: ${k.last_used_at ? escapeHtml(formatIsoDateShort(k.last_used_at)) : "nunca"}</span>
              <span>Criada: ${escapeHtml(formatIsoDateShort(k.created_at))}</span>
            </div>
          </div>
        `;
      })
      .join("");

    host.querySelectorAll("[data-revoke-key]").forEach((btn) => {
      btn.addEventListener("click", () => revokeIoTKeyById(Number(btn.getAttribute("data-revoke-key"))));
    });
  }

  async function loadIoTKeys() {
    if (!state.auth.token) {
      renderIoTKeys();
      return;
    }
    try {
      const { data } = await apiFetchJson("/api/v1/admin/api-keys?include_revoked=true");
      state.iotKeys = Array.isArray(data) ? data : [];
      renderIoTKeys();
    } catch (err) {
      if ($("iotKeysList")) {
        $("iotKeysList").innerHTML = `<div class="muted-sm">Erro ao consultar chaves IoT: ${escapeHtml(err.message)}</div>`;
      }
    }
  }

  async function handleCreateIoTKeySubmit(ev) {
    ev.preventDefault();
    if (!state.auth.token) {
      showToast('Entre como administrador no topo da página.');
      openAuthModal();
      return;
    }
    const expRaw = $("ikExpiresDays")?.value;
    const payload = {
      name: ($("ikName")?.value || "").trim(),
      station_id: ($("ikStationId")?.value || "").trim(),
      property_id: ($("ikPropertyId")?.value || "prop-vacaria-01").trim(),
      parcel_id: ($("ikParcelId")?.value || "").trim() || null,
      scopes: ($("ikScopes")?.value || "iot:write,lorawan:write").trim(),
      expires_in_days: expRaw ? Number(expRaw) : null,
    };
    try {
      const { data } = await apiFetchJson("/api/v1/admin/api-keys", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload),
      });
      state.lastRevealedIoTKey = data.api_key || null;
      state.lastRevealedStationId = data.key?.station_id || payload.station_id;
      state.lastRevealedParcelId = data.key?.parcel_id || state.selectedParcelId || "p1";
      if ($("iotKeyRevealValue")) $("iotKeyRevealValue").textContent = data.api_key || "—";
      if ($("iotKeyRevealBox")) $("iotKeyRevealBox").classList.remove("hidden");
      showToast(`Chave gerada para ${state.lastRevealedStationId}. Copie agora: ela não aparece de novo.`);
      await Promise.allSettled([loadIoTKeys(), loadProperties(), loadAuditLogs()]);
    } catch (err) {
      showToast(`Erro ao gerar chave IoT: ${err.message}`);
    }
  }

  async function revokeIoTKeyById(keyId) {
    if (!keyId || !state.auth.token) return;
    try {
      await apiFetchJson(`/api/v1/admin/api-keys/${keyId}/revoke`, { method: "POST" });
      showToast(`Chave IoT #${keyId} revogada imediatamente.`);
      await Promise.allSettled([loadIoTKeys(), loadProperties(), loadAuditLogs()]);
    } catch (err) {
      showToast(`Erro ao revogar chave: ${err.message}`);
    }
  }

  async function testRevealedIoTKey() {
    if (!state.lastRevealedIoTKey) {
      showToast("Gere uma chave IoT primeiro para testar.");
      return;
    }
    const targetParcel = state.lastRevealedParcelId || state.selectedParcelId || "p1";
    try {
      const resp = await fetch("/api/v1/iot/readings", {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          "X-API-Key": state.lastRevealedIoTKey,
        },
        body: JSON.stringify({
          parcel_id: targetParcel,
          temperature_c: 14.8,
          relative_humidity_pct: 78.0,
          soil_moisture_pct: 42.0,
          leaf_wetness_hours: 1.5,
          precipitation_mm: 0.4,
          source: state.lastRevealedStationId || "estacao_chave_sha256",
        }),
      });
      updateLatencyBadge(resp);
      const data = await resp.json().catch(() => ({}));
      if (!resp.ok) {
        throw new Error(data.detail || `Erro HTTP ${resp.status}`);
      }
      showToast(`Leitura aceita na parcela ${targetParcel} (estação ${data.auth?.station_id || "sem identificação"}).`);
      await loadIoTKeys();
    } catch (err) {
      showToast(`Falha no teste da chave IoT: ${err.message}`);
    }
  }

  function renderAuditLogs() {
    const host = $("auditLogsList");
    const badge = $("auditChainBadge");
    if (!host) return;
    if (!state.auth.token) {
      if (badge) {
        badge.className = "status-badge chain-ok mono";
        badge.textContent = "Entre para ver";
      }
      host.innerHTML = `<div class="muted-sm">Autentique como Admin ou Agrônomo para consultar a trilha de auditoria.</div>`;
      return;
    }
    if (badge) {
      badge.className = `status-badge ${state.auditChainValid ? "chain-ok" : "chain-fail"} mono`;
      badge.textContent = state.auditChainValid
        ? `Cadeia SHA-256 Íntegra · ${state.auditTotalEntries} eventos`
        : "Alerta: Quebra na Cadeia SHA-256";
    }
    const logs = Array.isArray(state.auditLogs) ? state.auditLogs : [];
    if (logs.length === 0) {
      host.innerHTML = `<div class="muted-sm">Nenhum evento registrado ainda para o filtro selecionado. Crie uma parcela, propriedade, chave IoT ou backup para ver a auditoria ao vivo.</div>`;
      return;
    }
    host.innerHTML = logs
      .map(
        (ev) => `
        <div class="admin-item">
          <div class="admin-item-head">
            <span class="admin-item-title mono">${escapeHtml(ev.action)} · <span class="field-log-op">${escapeHtml(ev.method)} ${escapeHtml(String(ev.status_code))}</span></span>
            <span class="mono muted-sm">${escapeHtml(formatIsoDateShort(ev.occurred_at))}</span>
          </div>
          <p class="audit-summary">${escapeHtml(ev.summary)}</p>
          <div class="admin-item-meta mono">
            <span>Ator: ${escapeHtml(ev.actor_email)} (${escapeHtml(ev.actor_role)})</span>
            <span>Recurso: ${escapeHtml(ev.resource_type)}/${escapeHtml(ev.resource_id)}</span>
            <span>IP: ${escapeHtml(ev.client_ip)}</span>
            <span class="audit-hash">SHA-256: ${escapeHtml(String(ev.entry_hash || "").slice(0, 14))}…</span>
          </div>
        </div>
      `
      )
      .join("");
  }

  async function loadAuditLogs() {
    if (!state.auth.token) {
      renderAuditLogs();
      return;
    }
    const resType = ($("auditResourceFilter")?.value || "").trim();
    const qs = resType
      ? `?resource_type=${encodeURIComponent(resType)}&limit=50`
      : `?limit=50`;
    try {
      const { data } = await apiFetchJson(`/api/v1/admin/audit-logs${qs}`);
      state.auditLogs = Array.isArray(data.logs) ? data.logs : [];
      state.auditChainValid = Boolean(data.chain_valid);
      state.auditTotalEntries = Number(data.total_entries ?? state.auditLogs.length);
      renderAuditLogs();
    } catch (err) {
      if ($("auditLogsList")) {
        $("auditLogsList").innerHTML = `<div class="muted-sm">Erro ao consultar auditoria: ${escapeHtml(err.message)}</div>`;
      }
    }
  }

  async function triggerAdminBackup() {
    if (!state.auth.token) {
      showToast("Entre como administrador para criar um backup.");
      openAuthModal();
      return;
    }
    try {
      const { data } = await apiFetchJson("/api/v1/admin/backup", { method: "POST" });
      showToast(`Backup criado: ${data.filename} (${Math.round((data.size_bytes || 0) / 1024)} KB).`);
      await loadAuditLogs();
    } catch (err) {
      showToast(`Erro no backup: ${err.message}`);
    }
  }

  // --- Sprint 5 (v5.4): Storage Dual-Backend (SQLite / PostGIS) & Exportação de Estado JSON ---
  function renderStorageStatus() {
    const grid = $("storageStatusGrid");
    const badge = $("storageBackendBadge");
    if (!grid) return;

    if (!state.auth.token) {
      if (badge) {
        badge.className = "status-badge chain-ok mono";
        badge.textContent = "Entre para ver";
      }
      grid.innerHTML = `<div class="muted-sm">Entre como administrador ou agrônomo para ver o estado do banco de dados.</div>`;
      return;
    }

    const st = state.storageStatus;
    if (!st) {
      grid.innerHTML = `<div class="muted-sm">Carregando diagnóstico da camada dual-backend...</div>`;
      return;
    }

    const sq = st.sqlite || {};
    const pg = st.postgis || {};
    const plan = pg.migration_plan || {};
    const sizeKb = Math.round((sq.disk_size_bytes || sq.estimated_db_bytes || 0) / 1024);

    if (badge) {
      badge.className = "status-badge chain-ok mono";
      badge.textContent = `Ativo: ${String(st.active_backend || "sqlite").toUpperCase()} · ${pg.configured ? "PostGIS Configurado" : "PostGIS Pronto"}`;
    }

    const cards = [
      [
        "SQLite Embarcado",
        `v${sq.sqlite_version || "3"}`,
        `${sizeKb} KB · ${sq.total_rows ?? 0} registros · ${sq.journal_mode || "delete"}`,
      ],
      [
        "Plano postgis.sql",
        `${plan.statements_count ?? 0} SQL`,
        `${(plan.tables || []).length} tabelas · ${(plan.indexes || []).length} índices · ${(plan.extensions || []).length} ext.`,
      ],
      [
        "Checksum Migração",
        `${String(plan.checksum_sha256 || "—").slice(0, 10)}…`,
        `Origem: ${plan.source || "filesystem"} · v${plan.version || "5.4.0"}`,
      ],
      [
        "Adaptador PostGIS",
        pg.configured ? (pg.dsn_valid ? "DSN Válida" : "DSN Inválida") : "Standby",
        pg.sanitized_dsn || "Informe DSN ou DATABASE_URL",
      ],
    ];

    grid.innerHTML = cards
      .map(
        ([label, val, sub]) => `
        <div class="kpi-card">
          <span class="k-label">${escapeHtml(label)}</span>
          <strong class="k-val mono">${escapeHtml(val)}</strong>
          <span class="k-sub mono">${escapeHtml(sub)}</span>
        </div>`
      )
      .join("");
  }

  async function loadStorageStatus() {
    if (!state.auth.token) {
      renderStorageStatus();
      return;
    }
    try {
      const { data } = await apiFetchJson("/api/v1/admin/storage/status");
      state.storageStatus = data;
      renderStorageStatus();
    } catch (err) {
      if ($("storageStatusGrid")) {
        $("storageStatusGrid").innerHTML = `<div class="muted-sm">Erro ao consultar status de storage: ${escapeHtml(err.message)}</div>`;
      }
    }
  }

  async function runPostgisCheck() {
    if (!state.auth.token) {
      showToast("Entre para testar a conexão com o PostGIS.");
      openAuthModal();
      return;
    }
    const dsn = ($("pgDsnInput")?.value || "").trim();
    const box = $("postgisResultBox");
    if (box) {
      box.classList.remove("hidden");
      box.innerHTML = `<div class="muted-sm mono">Executando handshake TCP/PostgreSQL...</div>`;
    }
    try {
      const body = dsn ? { database_url: dsn, timeout_ms: 3000 } : { timeout_ms: 3000 };
      const { data } = await apiFetchJson("/api/v1/admin/storage/postgis/check", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(body),
      });
      if (box) {
        const cls = data.reachable ? "st-active" : "st-revoked";
        const label = data.reachable ? "CONECTADO" : (data.error_kind || "INDISPONÍVEL").toUpperCase();
        box.innerHTML = `
          <div class="admin-item-head">
            <span class="status-badge ${cls} mono">${escapeHtml(label)}</span>
            <span class="mono muted-sm">${Number(data.latency_ms || 0).toFixed(2)} ms</span>
          </div>
          <p class="storage-meta-line">${escapeHtml(data.detail || "")}</p>
          <div class="admin-item-meta mono">
            ${data.sanitized_dsn ? `<span>DSN: ${escapeHtml(data.sanitized_dsn)}</span>` : ""}
            ${data.postgis_version ? `<span>PostGIS: ${escapeHtml(data.postgis_version)}</span>` : ""}
            <span>Tabelas detectadas: ${(data.tables_present || []).length}/${data.expected_tables_count ?? 0}</span>
          </div>
        `;
      }
      await loadAuditLogs();
    } catch (err) {
      if (box) {
        box.innerHTML = `<div class="muted-sm">Erro na verificação PostGIS: ${escapeHtml(err.message)}</div>`;
      }
      showToast(`Erro PostGIS: ${err.message}`);
    }
  }

  async function runPostgisMigrate(dryRun) {
    if (!state.auth.token) {
      showToast("Entre como administrador para migrar o banco para PostGIS.");
      openAuthModal();
      return;
    }
    const dsn = ($("pgDsnInput")?.value || "").trim();
    const box = $("postgisResultBox");
    if (box) {
      box.classList.remove("hidden");
      box.innerHTML = `<div class="muted-sm mono">${dryRun ? "Validando plano de migração postgis.sql..." : "Aplicando migração postgis.sql..."}</div>`;
    }
    try {
      const payload = { dry_run: Boolean(dryRun), timeout_ms: 5000 };
      if (dsn) payload.database_url = dsn;
      const { data } = await apiFetchJson("/api/v1/admin/storage/postgis/migrate", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload),
      });
      const plan = data.plan || {};
      if (box) {
        box.innerHTML = `
          <div class="admin-item-head">
            <span class="status-badge st-active mono">${data.dry_run ? "DRY-RUN OK" : data.applied ? "APLICADA" : "JÁ APLICADA"}</span>
            <span class="mono muted-sm">${Number(data.elapsed_ms || 0).toFixed(2)} ms</span>
          </div>
          <p class="storage-meta-line">${escapeHtml(data.detail || "")}</p>
          <div class="admin-item-meta mono">
            <span>Comandos: ${plan.statements_count ?? 0}</span>
            <span>Tabelas: ${(plan.tables || []).length}</span>
            <span>Índices: ${(plan.indexes || []).length}</span>
            <span>SHA-256: ${escapeHtml(String(plan.checksum_sha256 || "").slice(0, 16))}…</span>
          </div>
        `;
      }
      showToast(data.dry_run ? "Teste da migração PostGIS sem erros." : "Migração PostGIS concluída.");
      await loadAuditLogs();
    } catch (err) {
      if (box) {
        box.innerHTML = `<div class="muted-sm">Erro no runner PostGIS: ${escapeHtml(err.message)}</div>`;
      }
      showToast(`Erro na migração PostGIS: ${err.message}`);
    }
  }

  async function runExportState(triggerDownload) {
    if (!state.auth.token) {
      showToast("Entre como administrador para exportar os dados.");
      openAuthModal();
      return;
    }
    const propId = ($("exportScopeSelect")?.value || "").trim();
    const incSeries = Boolean($("exportIncludeSeason")?.checked);
    const params = new URLSearchParams();
    if (propId) params.set("property_id", propId);
    if (incSeries) params.set("include_season_series", "true");
    if (triggerDownload) params.set("download", "true");

    const box = $("exportStateResultBox");
    try {
      const resp = await fetch(`/api/v1/admin/export-state?${params.toString()}`, {
        headers: { Authorization: `Bearer ${state.auth.token}` },
      });
      updateLatencyBadge(resp);
      const rawText = await resp.text();
      if (!resp.ok) {
        let msg = `Erro HTTP ${resp.status}`;
        try {
          const parsedErr = JSON.parse(rawText);
          if (parsedErr.detail) msg = parsedErr.detail;
        } catch (_e) {
          // ignore
        }
        throw new Error(msg);
      }
      const data = JSON.parse(rawText);
      const sha = data.integrity?.snapshot_sha256 || resp.headers.get("X-Snapshot-Sha256") || "";
      const c = data.counts || {};
      if ($("exportStateShaTag")) {
        $("exportStateShaTag").textContent = sha ? `SHA-256: ${sha.slice(0, 14)}…` : "Snapshot gerado";
      }
      if (box) {
        box.classList.remove("hidden");
        box.innerHTML = `
          <div class="admin-item-head">
            <span class="status-badge ${data.integrity?.audit_chain_valid ? "chain-ok" : "chain-fail"} mono">${data.integrity?.audit_chain_valid ? "Auditoria Íntegra" : "Alerta Auditoria"} · ${c.total_records ?? 0} registros</span>
            <span class="mono muted-sm">${(rawText.length / 1024).toFixed(1)} KB JSON</span>
          </div>
          <p class="storage-meta-line mono">SHA-256: ${escapeHtml(sha)}</p>
          <div class="admin-item-meta mono">
            <span>Propriedades: ${c.properties ?? 0}</span>
            <span>Parcelas: ${c.parcels ?? 0}</span>
            <span>IoT: ${c.iot_readings ?? 0}</span>
            <span>Alertas: ${c.alerts ?? 0}</span>
            <span>Manejos: ${c.field_logs ?? 0}</span>
            <span>Chaves IoT: ${c.api_keys ?? 0}</span>
            <span>Auditoria: ${c.audit_logs ?? 0}</span>
          </div>
          <p class="storage-meta-line">Campos sensíveis redigidos: <code class="mono">${escapeHtml((data.integrity?.sensitive_fields_redacted || []).join(", "))}</code></p>
        `;
      }

      if (triggerDownload) {
        const blob = new Blob([rawText], { type: "application/json;charset=utf-8" });
        const url = URL.createObjectURL(blob);
        const a = document.createElement("a");
        a.href = url;
        a.download = `vitifield_state_${propId || "all"}_${new Date().toISOString().replace(/[:.]/g, "-")}.json`;
        document.body.appendChild(a);
        a.click();
        a.remove();
        URL.revokeObjectURL(url);
        showToast(`Snapshot JSON baixado (${c.total_records ?? 0} registros, SHA-256 verificado).`);
      } else {
        showToast(`Snapshot JSON inspecionado (${c.total_records ?? 0} registros).`);
      }
      await loadAuditLogs();
    } catch (err) {
      if (box) {
        box.classList.remove("hidden");
        box.innerHTML = `<div class="muted-sm">Erro ao exportar estado: ${escapeHtml(err.message)}</div>`;
      }
      showToast(`Erro ao exportar estado JSON: ${err.message}`);
    }
  }

  // --- Sprint 6 (v5.5): Calculadora Agronômica de Calda & Janela Climática sem Deriva 72h ---
  function syncSprayModeFields() {
    const mode = $("spVolumeMode") ? $("spVolumeMode").value : "vra_subzones";
    const unifEl = $("spUniformRateField");
    if (unifEl) {
      unifEl.classList.toggle("hidden", mode !== "uniform");
    }
    document.querySelectorAll(".spray-trv-field").forEach((el) => {
      el.classList.toggle("hidden", mode !== "trv");
    });
    const preset = $("spRecipePreset") ? $("spRecipePreset").value : "auto";
    const custRow = $("spCustomProductRow");
    if (custRow) {
      custRow.classList.toggle("hidden", preset !== "custom");
    }
  }

  function formatShortHour(isoStr) {
    if (!isoStr) return "—";
    const s = String(isoStr);
    const idx = s.indexOf("T");
    if (idx > 0 && s.length >= idx + 6) {
      return `${s.slice(5, 10)} ${s.slice(idx + 1, idx + 6)}`;
    }
    return s.slice(0, 16);
  }

  function renderSprayHourInspector(h) {
    const el = $("sprayHourInspector");
    if (!el || !h) return;
    const statusMap = { verde: "VERDE (Ótima)", amarela: "AMARELA (Cautela)", vermelha: "VERMELHA (Proibida)" };
    const reasons = Array.isArray(h.limiting_factors) && h.limiting_factors.length > 0
      ? ` · Fatores: ${h.limiting_factors.join("; ")}`
      : " · Todos os critérios antideriva atendidos";
    const inv = h.inversion_risk ? " · ⚠ Atenção inversão térmica" : "";
    el.textContent = `${formatShortHour(h.time)} | ${statusMap[h.status] || h.status} | T ${h.temp_c}°C · UR ${h.rh_pct}% · Vento ${h.wind_kmh} km/h (raj. ${h.wind_gusts_kmh}) · ΔT ${h.delta_t_c}°C · Chuva ${h.precip_mm} mm (${h.precip_prob_pct}%) | Bico: ${h.recommended_nozzle}${reasons}${inv}`;
  }

  function renderSprayWindows(report) {
    if (!report) return;
    const s = report.summary || {};
    const pill = $("sprayWindowStatusPill");
    if (pill) {
      const clsMap = { verde: "risk-low", amarela: "risk-mid", vermelha: "risk-high" };
      pill.className = `risk-pill mono ${clsMap[s.current_status] || ""}`;
      pill.textContent = `Agora: ${rotulo(s.current_status || "—")} (${s.green_hours ?? 0} h verdes)`;
    }
    if ($("sprayWindowSourceTag")) {
      $("sprayWindowSourceTag").textContent = report.is_synthetic ? "Fallback Sintético" : "Open-Meteo 72h Live";
    }

    const kpi = $("sprayWindowsKpiGrid");
    if (kpi) {
      const best = s.best_green_window;
      kpi.innerHTML = `
        <div class="kpi-card kpi-highlight">
          <span class="k-label">Horas Verdes (Ótimas)</span>
          <strong class="k-val mono">${s.green_hours ?? 0}h (${s.green_pct ?? 0}%)</strong>
        </div>
        <div class="kpi-card">
          <span class="k-label">Amarelas / Vermelhas</span>
          <strong class="k-val mono">${s.yellow_hours ?? 0}h / ${s.red_hours ?? 0}h</strong>
        </div>
        <div class="kpi-card">
          <span class="k-label">Maior Janela Verde</span>
          <strong class="k-val mono">${best ? `${best.duration_hours}h · ${formatShortHour(best.start_time)}` : "Nenhuma em 72h"}</strong>
        </div>
      `;
    }

    const strip = $("sprayHourlyStrip");
    const hourly = Array.isArray(report.hourly) ? report.hourly : [];
    if (strip) {
      strip.innerHTML = "";
      hourly.forEach((h, idx) => {
        const cell = document.createElement("button");
        cell.type = "button";
        cell.className = `spray-hour-cell sw-${h.status || "vermelha"}`;
        cell.title = `${formatShortHour(h.time)} · ${h.status} · Vento ${h.wind_kmh} km/h · UR ${h.rh_pct}% · T ${h.temp_c}°C · ΔT ${h.delta_t_c}°C`;
        cell.setAttribute("aria-label", cell.title);
        const onFocus = () => {
          strip.querySelectorAll(".is-selected").forEach((c) => c.classList.remove("is-selected"));
          cell.classList.add("is-selected");
          renderSprayHourInspector(h);
        };
        cell.addEventListener("mouseenter", onFocus);
        cell.addEventListener("click", onFocus);
        strip.appendChild(cell);
        if (idx === 0) renderSprayHourInspector(h);
      });
    }

    const list = $("sprayBestWindowsList");
    if (list) {
      const greens = Array.isArray(report.best_windows) ? report.best_windows : [];
      const cautions = Array.isArray(report.caution_windows) ? report.caution_windows : [];
      if (greens.length > 0) {
        list.innerHTML = greens
          .slice(0, 5)
          .map(
            (w) => `
            <div class="spray-window-item">
              <div class="admin-item-head">
                <strong class="mono">${escapeHtml(formatShortHour(w.start_time))} → ${escapeHtml(formatShortHour(w.end_time))} (${w.duration_hours}h)</strong>
                <span class="status-badge st-active mono">Score ${w.suitability_score}/100</span>
              </div>
              <div class="admin-item-meta mono">
                <span>Vento méd. ${w.avg_wind_kmh} km/h (máx ${w.max_wind_kmh})</span>
                <span>UR ${w.avg_rh_pct}%</span>
                <span>T ${w.avg_temp_c}°C</span>
                <span>ΔT ${w.avg_delta_t_c}°C</span>
              </div>
            </div>
          `
          )
          .join("");
      } else if (cautions.length > 0) {
        list.innerHTML = cautions
          .slice(0, 3)
          .map(
            (w) => `
            <div class="spray-window-item is-yellow">
              <div class="admin-item-head">
                <strong class="mono">Cautela: ${escapeHtml(formatShortHour(w.start_time))} → ${escapeHtml(formatShortHour(w.end_time))} (${w.duration_hours}h)</strong>
                <span class="status-badge mono">Bico Gota Grossa</span>
              </div>
              <div class="admin-item-meta mono">
                <span>Vento ${w.avg_wind_kmh} km/h</span>
                <span>UR ${w.avg_rh_pct}%</span>
                <span>T ${w.avg_temp_c}°C</span>
              </div>
            </div>
          `
          )
          .join("");
      } else {
        list.innerHTML = `<div class="muted-sm">Nenhuma janela verde ou amarela disponível nas próximas 72h.</div>`;
      }
    }
  }

  async function loadSprayWindows(parcelId) {
    const pid = parcelId || state.selectedParcelId || "p1";
    if ($("sprayParcelTag")) {
      const pObj = state.parcels.find((p) => p.id === pid);
      $("sprayParcelTag").textContent = pObj ? `${pObj.code} (${pObj.area_ha} ha)` : `Parcela ${pid}`;
    }
    try {
      const { data } = await apiFetchJson(`/api/v1/spray/windows?parcel_id=${encodeURIComponent(pid)}&hours=72`);
      state.sprayWindows = data;
      renderSprayWindows(data);
    } catch (err) {
      if ($("sprayWindowStatusPill")) {
        $("sprayWindowStatusPill").textContent = "Erro 72h";
      }
      showToast(`Erro ao consultar janelas de pulverização: ${err.message}`);
    }
  }

  function buildSprayRecipeFromPreset() {
    const preset = $("spRecipePreset") ? $("spRecipePreset").value : "auto";
    if (preset === "auto") return [];
    if (preset === "uva_mildio") {
      return [
        { name: "Oxicloreto de Cobre 500 WG", formulation: "WG", dose_value: 2.0, dose_basis: "per_ha", unit: "kg", unit_price_brl: 52.0, phi_days: 7 },
        { name: "Fosfito de Potássio 40-20 SL", formulation: "SL", dose_value: 2.5, dose_basis: "per_ha", unit: "L", unit_price_brl: 38.0, phi_days: 0 },
        { name: "Adjuvante Antideriva Siliconado", formulation: "AD", dose_value: 0.1, dose_basis: "pct_vv", unit: "L", unit_price_brl: 58.0, phi_days: 0 },
      ];
    }
    if (preset === "maca_sarna") {
      return [
        { name: "Mancozebe 800 WG (Sarna)", formulation: "WG", dose_value: 200.0, dose_basis: "per_100l", unit: "g", unit_price_brl: 0.055, phi_days: 21 },
        { name: "Captana 480 SC (Protetor)", formulation: "SC", dose_value: 250.0, dose_basis: "per_100l", unit: "mL", unit_price_brl: 0.068, phi_days: 14 },
        { name: "Adjuvante Antideriva", formulation: "AD", dose_value: 0.1, dose_basis: "pct_vv", unit: "L", unit_price_brl: 48.0, phi_days: 0 },
      ];
    }
    return [
      {
        name: ($("spCustName")?.value || "Fungicida Protetor WG").trim(),
        formulation: $("spCustForm")?.value || "WG",
        dose_value: Number($("spCustDose")?.value || 2.0),
        dose_basis: $("spCustBasis")?.value || "per_ha",
        unit: $("spCustUnit")?.value || "kg",
        unit_price_brl: Number($("spCustPrice")?.value || 0),
        phi_days: Math.max(0, Math.round(Number($("spCustPhi")?.value || 0))),
      },
    ];
  }

  function renderSprayPlanResult(plan) {
    if (!plan) return;
    if (plan.weather_windows) {
      renderSprayWindows(plan.weather_windows);
    }

    const banner = $("sprayVerdictBanner");
    if (banner) {
      banner.classList.remove("hidden", "verdict-green", "verdict-yellow", "verdict-red");
      const v = String(plan.operational_verdict || "");
      const cls = v.includes("VERDE") && !v.includes("FRACIONAR")
        ? "verdict-green"
        : v.includes("ADIAR")
          ? "verdict-red"
          : "verdict-yellow";
      banner.classList.add(cls);
      banner.innerHTML = `<strong class="mono">${escapeHtml(v)}</strong> · ${escapeHtml(plan.operational_recommendation || "")}`;
    }

    const kpi = $("sprayPlanKpiGrid");
    if (kpi) {
      const tankLabel = plan.partial_tank_l > 0
        ? `${plan.full_tanks_count} cheios + ${plan.partial_tank_l} L`
        : `${plan.full_tanks_count} cheios`;
      kpi.innerHTML = `
        <div class="kpi-card kpi-highlight">
          <span class="k-label">Calda Total (+${plan.safety_margin_pct}%)</span>
          <strong class="k-val mono">${plan.gross_mix_volume_l} L</strong>
        </div>
        <div class="kpi-card">
          <span class="k-label">Taxa Média / Economia VRA</span>
          <strong class="k-val mono">${plan.weighted_volume_l_ha} L/ha (${plan.vra_savings_pct}% ↓)</strong>
        </div>
        <div class="kpi-card">
          <span class="k-label">Cargas (${plan.effective_tank_l} L úteis)</span>
          <strong class="k-val mono">${tankLabel}</strong>
        </div>
        <div class="kpi-card">
          <span class="k-label">Tempo Operacional</span>
          <strong class="k-val mono">${plan.total_operation_hours}h (${plan.spray_time_hours}h + ${plan.refill_time_hours}h)</strong>
        </div>
        <div class="kpi-card">
          <span class="k-label">Custo Insumos</span>
          <strong class="k-val mono">R$ ${Number(plan.total_products_cost_brl || 0).toFixed(2)} (R$ ${Number(plan.cost_per_ha_brl || 0).toFixed(2)}/ha)</strong>
        </div>
        <div class="kpi-card">
          <span class="k-label">Carência Máx. (PHI)</span>
          <strong class="k-val mono">${plan.max_phi_days} dias (lib. ${escapeHtml(plan.harvest_safe_after_estimate || "—")})</strong>
        </div>
      `;
    }

    const details = $("sprayPlanDetailsWrap");
    if (details) details.classList.remove("hidden");

    if ($("sprayZonesList")) {
      const zones = Array.isArray(plan.zones) ? plan.zones : [];
      $("sprayZonesList").innerHTML = zones
        .map(
          (z) => `
          <div class="spray-compact-row">
            <div class="admin-item-head">
              <strong class="mono">${escapeHtml(z.zone_id)}</strong>
              <span class="mono">${z.area_ha} ha · ${z.spray_l_ha} L/ha → <strong>${z.mix_volume_l} L</strong></span>
            </div>
            <div class="admin-item-meta mono">
              <span>NDVI ${z.ndvi_zone}</span>
              <span>${escapeHtml(z.priority_label || "")}</span>
            </div>
          </div>
        `
        )
        .join("");
    }

    if ($("sprayTankLoadsList")) {
      const loads = Array.isArray(plan.tank_loads) ? plan.tank_loads : [];
      $("sprayTankLoadsList").innerHTML = loads
        .map((t) => {
          const prods = (t.products || [])
            .map((p) => `${escapeHtml(p.name)} [${escapeHtml(p.formulation)}]: <strong>${p.amount} ${escapeHtml(p.unit)}</strong>`)
            .join(" · ");
          const isPartial = t.kind === "parcial_final";
          return `
            <div class="spray-compact-row ${isPartial ? "is-partial" : ""}">
              <div class="admin-item-head">
                <strong class="mono">Tanque #${t.load_number} (${isPartial ? "PARCIAL FINAL" : "CHEIO"})</strong>
                <span class="mono">${t.mix_volume_l} L (${t.load_pct_of_effective}%) · ~${t.area_covered_ha} ha</span>
              </div>
              <div class="storage-meta-line">${prods}</div>
            </div>
          `;
        })
        .join("");
    }

    if ($("sprayMixingOrderList")) {
      const steps = Array.isArray(plan.mixing_sequence) ? plan.mixing_sequence : [];
      $("sprayMixingOrderList").innerHTML = steps
        .map(
          (st) => `
          <div class="spray-compact-row is-step">
            <strong class="mono">Passo ${st.step} · ${escapeHtml(st.stage)}</strong>
            <div class="storage-meta-line">${escapeHtml(st.instruction)}</div>
          </div>
        `
        )
        .join("");
    }
  }

  async function runSprayPlan(savePlan) {
    if (savePlan && !state.auth.token) {
      showToast("Entre no topo da página para salvar o plano de calda.");
      openAuthModal();
      return;
    }
    const pid = state.selectedParcelId || "p1";
    const mode = $("spVolumeMode") ? $("spVolumeMode").value : "vra_subzones";
    const payload = {
      parcel_id: pid,
      volume_mode: mode,
      vra_rows: 2,
      vra_cols: 2,
      tank_capacity_l: Number($("spTankCapacity")?.value || 400),
      dead_volume_l: Number($("spDeadVolume")?.value || 12),
      safety_margin_pct: Number($("spSafetyMargin")?.value || 5),
      work_rate_ha_h: Number($("spWorkRate")?.value || 1.6),
      refill_time_min: Number($("spRefillMin")?.value || 18),
      products: buildSprayRecipeFromPreset(),
      include_weather_windows: true,
      hours: 72,
      save_plan: Boolean(savePlan),
      notes: ($("spPlanNotes")?.value || "").trim(),
    };
    if (mode === "uniform" && $("spBaseVolume")) {
      payload.base_volume_l_ha = Number($("spBaseVolume").value || 350);
    }
    if (mode === "trv") {
      payload.canopy_height_m = Number($("spCanopyHeight")?.value || 1.9);
      payload.canopy_width_m = Number($("spCanopyWidth")?.value || 0.9);
      payload.row_spacing_m = Number($("spRowSpacing")?.value || 2.6);
    }

    try {
      const { data } = await apiFetchJson("/api/v1/spray/plan", {
        method: "POST",
        headers: { "Content-Type": "application/json", ...buildAuthHeaders() },
        body: JSON.stringify(payload),
      });
      state.sprayPlanLoaded = true;
      state.sprayPlan = data;
      renderSprayPlanResult(data);
      if (savePlan) {
        showToast(`Plano de calda #${data.saved_plan_id} salvo.`);
        await loadSavedSprayPlans(pid);
        if (state.auth.token) loadAuditLogs().catch(() => {});
      } else {
        showToast(`Calda calculada: ${data.gross_mix_volume_l} L em ${data.total_tanks_count} tanques.`);
      }
    } catch (err) {
      showToast(`Erro na calculadora de calda: ${err.message}`);
    }
  }

  async function loadSavedSprayPlans(parcelId) {
    const pid = parcelId || state.selectedParcelId || "";
    const qs = pid ? `?parcel_id=${encodeURIComponent(pid)}&limit=10` : "?limit=10";
    try {
      const { data } = await apiFetchJson(`/api/v1/spray/plans${qs}`);
      const plans = Array.isArray(data.plans) ? data.plans : [];
      if ($("spraySavedCountPill")) {
        $("spraySavedCountPill").textContent = `${plans.length} salvos`;
      }
      const list = $("spraySavedPlansList");
      if (!list) return;
      if (plans.length === 0) {
        list.innerHTML = `<div class="muted-sm">Nenhum plano salvo ainda para esta parcela.</div>`;
        return;
      }
      list.innerHTML = plans
        .map(
          (pl) => `
          <div class="admin-item">
            <div class="admin-item-head">
              <strong class="mono">#${pl.id} · ${escapeHtml(pl.parcel_id)} (${escapeHtml(pl.volume_mode)})</strong>
              <span class="status-badge st-active mono">${escapeHtml(pl.operational_verdict)}</span>
            </div>
            <div class="admin-item-meta mono">
              <span>${pl.gross_mix_volume_l} L (${pl.total_tanks_count} tanques de ${pl.tank_capacity_l} L)</span>
              <span>${pl.total_operation_hours}h</span>
              <span>R$ ${Number(pl.total_cost_brl || 0).toFixed(2)}</span>
              <span>PHI ${pl.max_phi_days}d</span>
              <span>Por: ${escapeHtml(pl.created_by)}</span>
            </div>
            ${pl.notes ? `<div class="storage-meta-line">${escapeHtml(pl.notes)}</div>` : ""}
          </div>
        `
        )
        .join("");
    } catch (_err) {
      // ignore on initial load
    }
  }

  // --- Sprint 7 (v5.6): Hardware Edge v2 (LoRaWAN AU915, Codec 10B & Ponte MQTT-HTTP) ---
  async function loadEdgeNodes() {
    try {
      const { data } = await apiFetchJson("/api/v1/iot/edge/nodes");
      const nodes = Array.isArray(data.nodes) ? data.nodes : [];
      if ($("edgeNodesCountPill")) {
        $("edgeNodesCountPill").textContent = `${nodes.length} nó(s)`;
      }
      if ($("edgeKpiGrid")) {
        const cards = [
          { label: "Nós Online", val: `${data.online_count ?? 0}/${data.count ?? 0}`, sub: `Limiar ${data.stale_after_min ?? 60} min`, highlight: true },
          { label: "Pacotes Totais", val: String(data.total_packets ?? 0), sub: "AU915 + MQTT", highlight: false },
          { label: "Replays Offline", val: String(data.total_buffered_replays ?? 0), sub: "Spool SQLite WAL", highlight: false },
          { label: "Canais AU915", val: "8 (SB2)", sub: "916,8–918,2 MHz", highlight: false },
        ];
        $("edgeKpiGrid").innerHTML = cards
          .map(
            (c) => `
            <div class="kpi-card ${c.highlight ? "kpi-highlight" : ""}">
              <span class="k-label">${escapeHtml(c.label)}</span>
              <strong class="k-val mono">${escapeHtml(c.val)}</strong>
              <span class="k-sub mono">${escapeHtml(c.sub)}</span>
            </div>`
          )
          .join("");
      }
      const list = $("edgeNodesList");
      if (!list) return;
      if (nodes.length === 0) {
        list.innerHTML = `<div class="muted-sm">Nenhum nó Edge registrado ainda.</div>`;
        return;
      }
      list.innerHTML = nodes
        .map((n) => {
          const lq = String(n.link_quality || "desconhecido").toLowerCase();
          const rfCls = ["excelente", "bom", "marginal", "critico"].includes(lq) ? `rf-${lq}` : "";
          const rssiTxt = n.last_rssi_dbm != null ? `${n.last_rssi_dbm} dBm` : "—";
          const snrTxt = n.last_snr_db != null ? `${Number(n.last_snr_db).toFixed(1)} dB` : "—";
          const sfTxt = n.spreading_factor != null ? `SF${n.spreading_factor}` : "SF—";
          const freqTxt = n.frequency_mhz != null ? `${Number(n.frequency_mhz).toFixed(1)} MHz` : n.sub_band || "AU915";
          const battTxt = n.battery_v != null ? `${Number(n.battery_v).toFixed(2)} V (${n.battery_pct_est ?? 0}%)` : "—";
          return `
            <div class="admin-item">
              <div class="admin-item-head">
                <strong class="mono">${escapeHtml(n.device_id)}</strong>
                <div class="admin-item-actions">
                  <span class="rf-pill ${rfCls} mono">${escapeHtml(lq)}</span>
                  <span class="status-badge st-active mono">${escapeHtml(n.status || "online")}</span>
                </div>
              </div>
              <div class="admin-item-meta mono">
                <span>Parcela: <strong>${escapeHtml(n.parcel_id)}</strong></span>
                <span>GW: ${escapeHtml(n.gateway_id || "—")}</span>
                <span>RF: ${rssiTxt} · SNR ${snrTxt} · ${sfTxt} (${escapeHtml(freqTxt)})</span>
                <span>Bat: ${battTxt}</span>
                <span>Pkts: ${n.packets_total ?? 0} (${n.buffered_replays_total ?? 0} offline)</span>
              </div>
            </div>`;
        })
        .join("");
    } catch (_err) {
      // ignore on initial load
    }
  }

  function renderEdgeCodecResult(res) {
    const box = $("edgeCodecOutput");
    if (!box || !res) return;
    box.classList.remove("hidden");
    const rf = res.rf_au915 || {};
    if ($("edgeToaPill")) {
      $("edgeToaPill").textContent = `SF${rf.spreading_factor || 9} · ${rf.time_on_air_ms || 0} ms ToA`;
    }
    const breakdown = Array.isArray(res.breakdown) ? res.breakdown : [];
    const bytesHtml = breakdown
      .map(
        (b) => `
        <div class="edge-byte-chip mono">
          <div><strong>[${escapeHtml(b.byte_range)}]</strong> ${escapeHtml(b.hex)}</div>
          <div class="muted-sm">${escapeHtml(b.field)}</div>
          <div>${b.engineering_value} ${escapeHtml(b.unit)}</div>
        </div>`
      )
      .join("");

    box.innerHTML = `
      <div class="edge-frame-strip mono">
        <div class="edge-frame-cell">
          <div class="muted-sm">Base64 (frm_payload · ${res.payload_bytes}B)</div>
          <strong>${escapeHtml(res.frm_payload_base64)}</strong>
        </div>
        <div class="edge-frame-cell">
          <div class="muted-sm">Hexadecimal Big-Endian</div>
          <strong>${escapeHtml(res.hex_payload)}</strong>
        </div>
      </div>
      <div class="edge-breakdown-grid">${bytesHtml}</div>
      <div class="admin-item-meta mono">
        <span><strong>Time-on-Air:</strong> ${rf.time_on_air_ms ?? 0} ms (SF${rf.spreading_factor ?? 9}/${rf.bandwidth_khz ?? 125}kHz, CR ${escapeHtml(rf.coding_rate || "4/5")})</span>
        <span><strong>LDRO:</strong> ${rf.low_data_rate_optimize ? "ON" : "OFF"}</span>
        <span><strong>Autonomia 18650 (sem solar):</strong> ${rf.estimated_battery_days_no_solar ?? 0} dias (${rf.avg_current_ua ?? 0} µA méd.)</span>
        <span><strong>Enlace RF:</strong> ${escapeHtml(rf.link_quality || "desconhecido")}</span>
      </div>
    `;
    if ($("ecDecodeInput") && res.frm_payload_base64) {
      $("ecDecodeInput").value = res.frm_payload_base64;
    }
  }

  async function runEdgeCodecEncode() {
    const payload = {
      mode: "encode",
      temperature_c: Number($("ecTemp")?.value ?? -0.65),
      relative_humidity_pct: Number($("ecRh")?.value ?? 95.5),
      soil_moisture_pct: Number($("ecSoil")?.value ?? 20.5),
      leaf_wetness_hours: Number($("ecLeaf")?.value ?? 8.5),
      precipitation_mm: Number($("ecRain")?.value ?? 11.25),
      spreading_factor: Number($("ecSf")?.value ?? 9),
      tx_interval_sec: Number($("ecInterval")?.value ?? 900),
      battery_mah: Number($("ecBatteryMah")?.value ?? 3000),
    };
    try {
      const { data } = await apiFetchJson("/api/v1/iot/edge/codec", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload),
      });
      state.edgeCodecLoaded = true;
      renderEdgeCodecResult(data);
    } catch (err) {
      showToast(`Erro no codec 10B: ${err.message}`);
    }
  }

  async function runEdgeCodecDecode() {
    const raw = ($("ecDecodeInput")?.value || "").trim();
    if (!raw) {
      showToast("Informe um frm_payload Base64 ou Hex de 10 bytes para decodificar.");
      return;
    }
    const isHex = /^[0-9a-fA-F:\-\s]{20,}$/.test(raw) && !/[=+/]/.test(raw) && raw.replace(/[^0-9a-fA-F]/g, "").length >= 20;
    const payload = {
      mode: "decode",
      spreading_factor: Number($("ecSf")?.value ?? 9),
      rssi_dbm: $("ecDecodeRssi")?.value !== "" ? Number($("ecDecodeRssi").value) : null,
      snr_db: $("ecDecodeSnr")?.value !== "" ? Number($("ecDecodeSnr").value) : null,
    };
    if (isHex) {
      payload.hex_payload = raw;
    } else {
      payload.frm_payload = raw;
    }
    try {
      const { data } = await apiFetchJson("/api/v1/iot/edge/codec", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload),
      });
      state.edgeCodecLoaded = true;
      renderEdgeCodecResult(data);
      showToast(`Decodificado: T=${data.temperature_c} °C · UR=${data.relative_humidity_pct}% · Chuva=${data.precipitation_mm} mm.`);
    } catch (err) {
      showToast(`Erro ao decodificar 10B: ${err.message}`);
    }
  }

  async function injectDecodedToLoRaWan() {
    const raw = ($("ecDecodeInput")?.value || "").trim();
    if (!raw) {
      showToast("Codifique ou cole um payload 10B antes de injetar.");
      return;
    }
    const pid = state.selectedParcelId || "p1";
    const isHex = /^[0-9a-fA-F:\-\s]{20,}$/.test(raw) && !/[=+/]/.test(raw) && raw.replace(/[^0-9a-fA-F]/g, "").length >= 20;
    const body = {
      parcel_id: pid,
      device_id: ($("epDeviceId")?.value || "").trim() || `lora-au915-${pid}`,
      gateway_id: ($("epGatewayId")?.value || "").trim() || "gw-fazenda-vacaria-01",
      rssi_dbm: $("ecDecodeRssi")?.value !== "" ? Number($("ecDecodeRssi").value) : -94,
      snr_db: $("ecDecodeSnr")?.value !== "" ? Number($("ecDecodeSnr").value) : 6.5,
      spreading_factor: Number($("ecSf")?.value ?? 9),
      frequency_mhz: 917.2,
      battery_v: 3.96,
    };
    if (isHex) body.hex_payload = raw;
    else body.frm_payload = raw;

    try {
      const { data } = await apiFetchJson("/api/v1/iot/lorawan", {
        method: "POST",
        headers: { "Content-Type": "application/json", "X-API-Key": DEMO_IOT_API_KEY },
        body: JSON.stringify(body),
      });
      await Promise.allSettled([loadEdgeNodes(), loadAlerts()]);
      const alertsN = Array.isArray(data.alerts_triggered) ? data.alerts_triggered.length : 0;
      showToast(`Uplink LoRaWAN AU915 ingerido em ${pid} (${alertsN} alerta(s) disparados).`);
    } catch (err) {
      showToast(`Erro ao injetar uplink LoRaWAN: ${err.message}`);
    }
  }

  async function simulateEdgeOfflineBurst() {
    const pid = state.selectedParcelId || "p3";
    const gw = ($("epGatewayId")?.value || "").trim() || "gw-fazenda-vacaria-01";
    const now = Date.now();
    const batch = {
      gateway_id: gw,
      bridge_version: "vitifield-mqtt-bridge/6.0.0-webgis",
      items: [
        {
          event_id: `webgis-burst-${now}-1`,
          device_id: `lora-au915-${pid}`,
          parcel_id: pid,
          protocol: "lorawan_au915",
          frm_payload: "/78lTggCAf4EZQ==",
          rssi_dbm: -93,
          snr_db: 7.2,
          spreading_factor: 9,
          frequency_mhz: 916.8,
          battery_v: 4.02,
          buffered_offline: true,
        },
        {
          event_id: `webgis-burst-${now}-2`,
          device_id: "mqtt-gw-vacaria-p3",
          parcel_id: "p3",
          protocol: "mqtt_bridge",
          temperature_c: 18.2,
          relative_humidity_pct: 91.5,
          soil_moisture_pct: 33.0,
          leaf_wetness_hours: 10.5,
          precipitation_mm: 14.0,
          rssi_dbm: -103,
          snr_db: 2.0,
          battery_v: 3.85,
          buffered_offline: true,
        },
        {
          event_id: `webgis-burst-${now}-3`,
          device_id: "lora-au915-p4-gala",
          parcel_id: "p4",
          protocol: "lorawan_au915",
          hex_payload: "04D822921068018601E0",
          rssi_dbm: -109,
          snr_db: -0.5,
          spreading_factor: 10,
          frequency_mhz: 917.4,
          battery_v: 3.79,
          buffered_offline: true,
        },
      ],
    };
    try {
      const { data } = await apiFetchJson("/api/v1/iot/edge/batch", {
        method: "POST",
        headers: { "Content-Type": "application/json", "X-API-Key": DEMO_IOT_API_KEY },
        body: JSON.stringify(batch),
      });
      await Promise.allSettled([loadEdgeNodes(), loadAlerts()]);
      showToast(`Rajada offline sincronizada: ${data.accepted_count} aceitos, ${data.buffered_replays_count} replays, ${data.alerts_triggered_count} alerta(s).`);
    } catch (err) {
      showToast(`Erro na rajada Edge: ${err.message}`);
    }
  }

  async function loadEdgeProvision() {
    const pid = state.selectedParcelId || "p1";
    const dev = ($("epDeviceId")?.value || "").trim();
    const gw = ($("epGatewayId")?.value || "").trim() || "gw-fazenda-vacaria-01";
    const srv = window.location.origin;
    const qs = new URLSearchParams({
      parcel_id: pid,
      gateway_id: gw,
      server_url: srv,
    });
    if (dev) qs.set("device_id", dev);
    try {
      const { data } = await apiFetchJson(`/api/v1/iot/edge/provision?${qs.toString()}`);
      state.edgeProvisionLoaded = true;
      if ($("edgeProvParcelTag")) {
        $("edgeProvParcelTag").textContent = `${data.parcel_code || pid} · ${data.device_id || ""}`;
      }
      if ($("epDeviceId") && !dev && data.device_id) {
        $("epDeviceId").value = data.device_id;
      }
      if ($("epSnippetFirmware")) $("epSnippetFirmware").textContent = data.snippets?.esp32_lorawan_defines_h || "";
      if ($("epSnippetBridge")) $("epSnippetBridge").textContent = data.snippets?.mqtt_bridge_env || "";
      if ($("epSnippetMosquitto")) $("epSnippetMosquitto").textContent = data.snippets?.mosquitto_pub_test || "";
      if ($("edgeProvisionSnippets")) $("edgeProvisionSnippets").classList.remove("hidden");
    } catch (err) {
      showToast(`Erro gerando kit de provisionamento: ${err.message}`);
    }
  }

  // --- Sprint 8 (v6.0 Final): Auditoria de Segurança & Prontidão de Produção ---
  function renderSecurityAudit() {
    const kpis = $("securityAuditKpis");
    const list = $("securityAuditChecks");
    const badge = $("securityAuditBadge");
    if (!kpis || !list) return;

    if (!state.auth.token || state.auth.user?.role !== "admin") {
      if (badge) {
        badge.textContent = "Só administrador";
        badge.className = "status-badge mono";
      }
      kpis.innerHTML = `<div class="muted-sm">Autentique como Admin para executar a auditoria de prontidão de produção.</div>`;
      list.innerHTML = "";
      return;
    }

    const rep = state.securityAudit;
    if (!rep) {
      kpis.innerHTML = `<div class="muted-sm">Clique em "Executar Auditoria" para inspecionar segurança, SQLite WAL e cadeia SHA-256.</div>`;
      list.innerHTML = "";
      return;
    }

    const readinessMap = {
      production_ready: ["Pronto p/ Produção", "chain-ok"],
      staging_hardening_required: ["Ajustes Recomendados", "status-warn"],
      dev_defaults_active: ["Segredos Demo Ativos", "status-warn"],
      action_required: ["Ação Crítica", "chain-broken"],
    };
    const [rLabel, rCls] = readinessMap[rep.readiness_level] || [rep.readiness_level, "chain-ok"];
    if (badge) {
      badge.textContent = `Score ${rep.security_score_pct}% · ${rLabel}`;
      badge.className = `status-badge ${rCls} mono`;
    }

    kpis.innerHTML = `
      <div class="kpi-tile"><span class="kpi-label">Score Segurança</span><strong class="kpi-val mono">${rep.security_score_pct}%</strong></div>
      <div class="kpi-tile"><span class="kpi-label">Checks OK / Warn / Fail</span><strong class="kpi-val mono">${rep.passed_checks} / ${rep.warning_checks} / ${rep.failed_checks}</strong></div>
      <div class="kpi-tile"><span class="kpi-label">SQLite Journal / FK</span><strong class="kpi-val mono">${escapeHtml(rep.sqlite?.journal_mode || "-")} · ${rep.sqlite?.foreign_keys_enabled ? "FK ON" : "FK OFF"}</strong></div>
      <div class="kpi-tile"><span class="kpi-label">Cadeia Auditoria</span><strong class="kpi-val mono">${rep.audit_chain?.valid ? "Íntegra" : "Violada"} (${rep.audit_chain?.total_entries ?? 0})</strong></div>
    `;

    list.innerHTML = (rep.checks || [])
      .map((c) => {
        const cls = c.status === "fail" ? "status-fail" : c.status === "warn" ? "status-warn" : "status-pass";
        const tag = c.status === "fail" ? "FALHA" : c.status === "warn" ? "ATENÇÃO" : "OK";
        return `
          <div class="security-check-item ${cls}">
            <div class="security-check-head">
              <strong class="mono">${escapeHtml(c.category)} · ${escapeHtml(c.id)}</strong>
              <span class="mono">${tag}</span>
            </div>
            <div class="security-check-summary">${escapeHtml(c.summary)}</div>
            ${c.remediation ? `<div class="security-check-remediation">Ação: ${escapeHtml(c.remediation)}</div>` : ""}
          </div>
        `;
      })
      .join("");
  }

  async function loadSecurityAudit(notify = false) {
    if (!state.auth.token || state.auth.user?.role !== "admin") {
      renderSecurityAudit();
      return;
    }
    try {
      const { data } = await apiFetchJson("/api/v1/admin/security-audit");
      state.securityAudit = data;
      renderSecurityAudit();
      if (notify) {
        showToast(`Auditoria v${data.app_version}: score ${data.security_score_pct}% (${data.passed_checks}/${data.total_checks} OK).`);
      }
    } catch (err) {
      if ($("securityAuditKpis")) {
        $("securityAuditKpis").innerHTML = `<div class="muted-sm">Erro na auditoria de segurança: ${escapeHtml(err.message)}</div>`;
      }
    }
  }

  // --- Sprint 9 (v6.1): Copiloto IA Agronômico (Ollama / Router Local + 32 MCP Tools) ---
  function switchWorkbenchTab(target) {
    if (!target) return;
    const isMap = target === "map";
    document.body.classList.toggle("view-map", isMap);
    document.querySelectorAll(".tab-btn").forEach((b) => {
      const isMatch = b.getAttribute("data-tab") === target;
      b.classList.toggle("active", isMatch);
      b.setAttribute("aria-selected", String(isMatch));
    });
    if (isMap) {
      if (state.map && typeof state.map.invalidateSize === "function") {
        setTimeout(() => state.map.invalidateSize(), 60);
      }
      return;
    }
    document.querySelectorAll(".tab-panel").forEach((p) => p.classList.remove("active"));
    const panel = $(`panel-${target}`);
    if (panel) panel.classList.add("active");
    document.dispatchEvent(new CustomEvent("vf:tab", { detail: target }));

    if (target === "vision") {
      loadOnnxStatus(false).catch(() => {});
      loadVisionHistory(false).catch(() => {});
    }
    if (target === "ml") {
      loadMlYieldAll(false).catch(() => {});
      loadMlDiseaseAll(false).catch(() => {});
    }
    if (target === "copilot") {
      updateCopilotParcelContextTag();
      loadAiProviders(false).catch(() => {});
      if (!state.copilot.historyLoaded) {
        loadCopilotHistory().catch(() => {});
      }
    }
    if (target === "spray") {
      loadSprayWindows(state.selectedParcelId).catch(() => {});
      loadSavedSprayPlans(state.selectedParcelId).catch(() => {});
      if (!state.sprayPlanLoaded) {
        runSprayPlan(false).catch(() => {});
      }
    }
    if (target === "edge") {
      loadEdgeNodes().catch(() => {});
      if (!state.edgeCodecLoaded) {
        runEdgeCodecEncode().catch(() => {});
      }
      if (!state.edgeProvisionLoaded) {
        loadEdgeProvision().catch(() => {});
      }
    }
    if (target === "admin") {
      loadProperties().catch(() => {});
      if (state.auth.token) {
        loadIoTKeys().catch(() => {});
        loadAuditLogs().catch(() => {});
        loadStorageStatus().catch(() => {});
        if (state.auth.user?.role === "admin") {
          loadSecurityAudit().catch(() => {});
        }
      }
    }
  }

  function updateCopilotParcelContextTag() {
    const tag = $("copilotParcelContextTag");
    if (!tag) return;
    const useCtx = $("copilotUseParcelCtx") ? $("copilotUseParcelCtx").checked : true;
    if (!useCtx) {
      tag.textContent = "Propriedade inteira";
      return;
    }
    const pid = state.selectedParcelId || "p1";
    const pObj = state.parcels.find((p) => p.id === pid);
    tag.textContent = pObj ? `${pObj.code} · ${pObj.cultivar}` : `Parcela ${pid}`;
  }

  function formatCopilotProviderLabel(provider) {
    const map = {
      local_grounded_router: "Router Local",
      local_router: "Router Local",
      ollama: "Ollama Local",
      openai_compatible: "OpenAI Compat",
    };
    const key = String(provider || "").toLowerCase();
    return map[key] || provider || "Router Local";
  }

  function normalizeCopilotTools(raw) {
    if (!raw) return [];
    let parsed = raw;
    if (typeof raw === "string") {
      try {
        parsed = JSON.parse(raw);
      } catch (_e) {
        return [];
      }
    }
    if (!Array.isArray(parsed)) return [];
    return parsed
      .map((item) => {
        if (typeof item === "string") {
          return { name: item, ok: true, summary: "" };
        }
        if (item && typeof item === "object") {
          return {
            name: String(item.name || item.tool || "mcp_tool"),
            ok: item.ok !== false,
            summary: String(item.summary || item.detail || ""),
          };
        }
        return null;
      })
      .filter(Boolean);
  }

  function formatCopilotMarkdown(rawText) {
    const escaped = escapeHtml(String(rawText || "").trim());
    if (!escaped) return "<p>—</p>";
    const applyInline = (s) =>
      s
        .replace(/\*\*([^*\n]+)\*\*/g, "<strong>$1</strong>")
        .replace(/`([^`\n]+)`/g, '<code class="mono">$1</code>');

    const lines = escaped.split(/\r?\n/);
    const out = [];
    let inList = false;

    for (const line of lines) {
      const trimmed = line.trim();
      const bulletMatch = trimmed.match(/^[-*•]\s+(.+)$/);
      if (bulletMatch) {
        if (!inList) {
          out.push("<ul>");
          inList = true;
        }
        out.push(`<li>${applyInline(bulletMatch[1])}</li>`);
      } else {
        if (inList) {
          out.push("</ul>");
          inList = false;
        }
        if (trimmed) {
          out.push(`<p>${applyInline(trimmed)}</p>`);
        }
      }
    }
    if (inList) out.push("</ul>");
    return out.join("");
  }

  function renderAiProviders(info) {
    const pill = $("copilotProviderPill");
    const sub = $("copilotSubLine");
    const provSel = $("copilotProviderSelect");
    const modelSel = $("copilotModelSelect");
    if (!info) return;

    const ollama = info.ollama || {};
    const openai = info.openai_compatible || {};
    const router = info.local_router || {};
    const onnx = info.onnx_vision || {};
    const mcpCount = Number(router.mcp_tools_connected ?? 33);
    const installedModels = Array.isArray(ollama.installed_models) ? ollama.installed_models : [];

    if (pill) {
      pill.classList.remove("is-ollama", "is-openai", "is-local");
      if (ollama.reachable) {
        pill.classList.add("is-ollama");
        const modelTag = ollama.configured_model ? ` · ${ollama.configured_model}` : "";
        pill.textContent = `Ollama Apple Silicon${modelTag}`;
      } else if (openai.configured) {
        pill.classList.add("is-openai");
        pill.textContent = `OpenAI Compat · ${openai.model || "api"}`;
      } else {
        pill.classList.add("is-local");
        pill.textContent = `Local (${mcpCount} ferramentas)`;
      }
      pill.title = `Padrão: ${info.default_provider || "auto"} | Ollama (${ollama.url || "127.0.0.1:11434"}): ${ollama.reachable ? `online (${installedModels.length} modelos)` : "offline"} | Ferramentas: ${mcpCount} | Visão: ${onnx.model_loaded ? "carregado" : "estimativa local"}`;
    }

    if (sub) {
      const modeHint = ollama.reachable
        ? `Ollama ativo (${installedModels.length} modelo(s)) com ${mcpCount} ferramentas agronômicas.`
        : openai.configured
          ? `Modelo remoto (${openai.model}) com ${mcpCount} ferramentas agronômicas.`
          : `Modo local ativo com ${mcpCount} ferramentas agronômicas.`;
      sub.innerHTML = `${escapeHtml(modeHint)}<span class="api-ref"> (<code class="mono">POST /api/v1/copilot/stream</code>)</span>`;
    }

    if (provSel) {
      const hasOpenAiOpt = Array.from(provSel.options).some((o) => o.value === "openai_compatible");
      if (openai.configured && !hasOpenAiOpt) {
        const opt = document.createElement("option");
        opt.value = "openai_compatible";
        opt.textContent = `openai_compatible (${openai.model || "remoto"})`;
        provSel.appendChild(opt);
      } else if (!openai.configured && hasOpenAiOpt) {
        const opt = Array.from(provSel.options).find((o) => o.value === "openai_compatible");
        if (opt) opt.remove();
      }
    }

    if (modelSel) {
      const prevVal = modelSel.value;
      const opts = [];
      const defaultLbl = ollama.reachable && ollama.configured_model
        ? `Padrão (${ollama.configured_model})`
        : "Modelo padrão do provedor";
      opts.push(`<option value="">${escapeHtml(defaultLbl)}</option>`);

      if (ollama.reachable && installedModels.length > 0) {
        const seen = new Set();
        installedModels.forEach((m) => {
          const name = typeof m === "string" ? m : (m && (m.name || m.model)) || "";
          if (!name || seen.has(name)) return;
          seen.add(name);
          opts.push(`<option value="${escapeHtml(name)}">${escapeHtml(name)} (Ollama)</option>`);
        });
      }
      modelSel.innerHTML = opts.join("");
      if (prevVal && Array.from(modelSel.options).some((o) => o.value === prevVal)) {
        modelSel.value = prevVal;
      }
      modelSel.disabled = !(ollama.reachable && installedModels.length > 0);
    }
  }

  async function loadAiProviders(notify = false) {
    try {
      const { data } = await apiFetchJson("/api/v1/ai/providers");
      state.copilot.providers = data;
      renderAiProviders(data);
      if (notify) {
        const mcpCount = data.local_router?.mcp_tools_connected ?? 32;
        const statusMsg = data.ollama?.reachable
          ? `Ollama online (${(data.ollama.installed_models || []).length} modelo(s)) + ${mcpCount} tools MCP.`
          : `Router Local pronto com ${mcpCount} ferramentas MCP (Ollama offline).`;
        showToast(statusMsg);
      }
    } catch (err) {
      if ($("copilotProviderPill")) {
        $("copilotProviderPill").textContent = "Router Local (32 MCP)";
      }
      if (notify) {
        showToast(`Erro consultando provedores IA: ${err.message}`);
      }
    }
  }

  function renderCopilotDecisionHtml(decision) {
    if (!decision || !decision.verdict) return "";
    const v = String(decision.verdict).toUpperCase();
    const cls =
      v === "APROVADO"
        ? "verdict-approved"
        : v === "BLOQUEADO"
          ? "verdict-blocked"
          : "verdict-caution";
    const labelMap = {
      APROVADO: "APROVADO",
      APROVADO_COM_RESSALVAS: "APROVADO COM RESSALVAS",
      BLOQUEADO: "BLOQUEADO",
      INFORMATIVO: "INFORMATIVO",
    };
    const badge = labelMap[v] || v;
    const winHtml = decision.recommended_window
      ? `<div class="copilot-verdict-row"><strong>Janela recomendada:</strong> <span>${escapeHtml(decision.recommended_window)}</span></div>`
      : "";
    const blockers = Array.isArray(decision.blockers) ? decision.blockers : [];
    const cautions = Array.isArray(decision.cautions) ? decision.cautions : [];
    const blockersHtml = blockers.length
      ? `<div class="copilot-verdict-list is-blocker"><strong>Impedimentos:</strong> ${blockers.map((b) => `<span>${escapeHtml(b)}</span>`).join(" · ")}</div>`
      : "";
    const cautionsHtml = cautions.length
      ? `<div class="copilot-verdict-list is-caution"><strong>Ressalvas:</strong> ${cautions.map((c) => `<span>${escapeHtml(c)}</span>`).join(" · ")}</div>`
      : "";
    const conf = Number.isFinite(Number(decision.confidence_pct))
      ? `<span class="copilot-verdict-conf mono">${Number(decision.confidence_pct)}% conf.</span>`
      : "";

    return `
      <div class="copilot-verdict-card ${cls}">
        <div class="copilot-verdict-head">
          <span class="copilot-verdict-badge mono">${escapeHtml(badge)}</span>
          <span class="copilot-verdict-parcel mono">${escapeHtml(decision.parcel_id || "")}</span>
          ${conf}
        </div>
        <div class="copilot-verdict-headline">${escapeHtml(decision.headline || "")}</div>
        ${winHtml}
        ${blockersHtml}
        ${cautionsHtml}
      </div>
    `;
  }

  function renderCopilotReactStepsHtml(steps, chainedCount, isStreaming) {
    if (!Array.isArray(steps) || steps.length === 0) return "";
    const chainNote =
      Number(chainedCount || 0) > 0
        ? ` · ${Number(chainedCount)} encadeado(s)`
        : "";
    const openAttr = isStreaming ? " open" : "";
    return `
      <details class="copilot-react-details"${openAttr}>
        <summary class="copilot-react-summary mono">
          <span>Plano ReAct (${steps.length} passo${steps.length > 1 ? "s" : ""}${escapeHtml(chainNote)})</span>
          <span class="copilot-react-toggle-hint">${isStreaming ? "executando..." : "ver raciocínio"}</span>
        </summary>
        <ol class="copilot-react-list">
          ${steps
            .map((s) => {
              const isChain = s.phase === "chain_followup";
              const isRunning = s.status === "running";
              const stCls = isRunning ? "is-running" : s.ok === false ? "is-err" : "is-ok";
              const dur =
                Number.isFinite(Number(s.duration_ms)) && Number(s.duration_ms) > 0
                  ? `<span class="copilot-react-dur mono">${Number(s.duration_ms).toFixed(1)} ms</span>`
                  : isRunning
                    ? `<span class="copilot-react-dur mono">em curso...</span>`
                    : "";
              const phaseBadge = isChain
                ? `<span class="copilot-chain-badge mono">encadeado ReAct</span>`
                : `<span class="copilot-plan-badge mono">plano</span>`;
              const obsHtml = s.observation
                ? `<div class="copilot-react-obs"><strong>Observação:</strong> ${escapeHtml(s.observation)}</div>`
                : "";
              return `
                <li class="copilot-react-step ${stCls}">
                  <div class="copilot-react-step-head">
                    <span class="copilot-step-num mono">#${Number(s.step || 1)}</span>
                    <code class="mono">${escapeHtml(s.tool_name || "")}</code>
                    ${phaseBadge}
                    ${dur}
                  </div>
                  ${s.thought ? `<div class="copilot-react-thought">${escapeHtml(s.thought)}</div>` : ""}
                  ${obsHtml}
                </li>
              `;
            })
            .join("")}
        </ol>
      </details>
    `;
  }

  // Sprint AI-9: citacoes do RAG local BM25 anexadas a resposta do Copiloto
  function renderCopilotCitationsHtml(citations) {
    if (!Array.isArray(citations) || citations.length === 0) return "";
    const items = citations
      .map(
        (c) => `<li class="copilot-cite"><span class="mono copilot-cite-rank">[${Number(c.rank) || "?"}]</span>
          <span><b>${escapeHtml(c.title || "")}</b> <span class="muted-sm">· ${escapeHtml(c.source_label || "")} · BM25 ${Number(c.score || 0).toFixed(2)}</span><br>
          <span class="copilot-cite-snippet">${escapeHtml(c.snippet || "")}</span></span></li>`
      )
      .join("");
    return `<div class="copilot-citations"><span class="copilot-tools-label mono">Fontes RAG (${citations.length})</span><ol>${items}</ol></div>`;
  }

  function renderCopilotEvidenceCardsHtml(cards) {
    if (!Array.isArray(cards) || cards.length === 0) return "";
    return `
      <div class="copilot-evidence-wrap">
        <span class="copilot-tools-label mono">Cartões de Evidências MCP (${cards.length})</span>
        <div class="copilot-evidence-grid">
          ${cards
            .map((c) => {
              const st = String(c.status || "ok").toLowerCase();
              const metrics = Array.isArray(c.metrics) ? c.metrics : [];
              const metricsHtml = metrics
                .map(
                  (mt) => `
                    <div class="copilot-ev-metric">
                      <span class="copilot-ev-k">${escapeHtml(mt.label)}</span>
                      <strong class="copilot-ev-v mono">${escapeHtml(mt.value)}</strong>
                    </div>
                  `
                )
                .join("");
              return `
                <div class="copilot-evidence-card status-${escapeHtml(st)}">
                  <div class="copilot-ev-head">
                    <span class="copilot-ev-title">${escapeHtml(c.title || c.tool_name)}</span>
                    <span class="copilot-ev-dur mono">${Number(c.duration_ms || 0).toFixed(1)} ms</span>
                  </div>
                  <div class="copilot-ev-tool mono">${escapeHtml(c.tool_name || "")}</div>
                  ${metricsHtml ? `<div class="copilot-ev-metrics">${metricsHtml}</div>` : ""}
                </div>
              `;
            })
            .join("")}
        </div>
      </div>
    `;
  }

  function renderCopilotMessages() {
    const host = $("copilotMessages");
    if (!host) return;

    const msgs = Array.isArray(state.copilot.messages) ? state.copilot.messages : [];
    const sendBtn = $("btnSendCopilot");
    const abortBtn = $("btnAbortCopilot");
    if (sendBtn) {
      sendBtn.disabled = state.copilot.loading;
      sendBtn.textContent = state.copilot.loading ? "Streaming..." : "Enviar";
    }
    if (abortBtn) {
      abortBtn.classList.toggle("hidden", !state.copilot.loading || !state.copilot.abortController);
    }
    if ($("copilotQuickPrompts")) {
      $("copilotQuickPrompts").querySelectorAll(".copilot-prompt-chip").forEach((c) => {
        c.disabled = state.copilot.loading;
      });
    }

    if (msgs.length === 0 && !state.copilot.loading) {
      host.innerHTML = `
        <div class="copilot-empty">
          <strong>Copiloto IA ReAct conectado ao motor nativo Rust (SSE)</strong>
          <p>Faça uma pergunta composta (ex.: "posso pulverizar a P3 amanhã considerando vento, carência e alertas?"). O Copiloto planeja e encadeia múltiplas ferramentas MCP em sequência, exibe os cartões de evidências e emite o veredito em tempo real.</p>
        </div>
      `;
      return;
    }

    const hasLiveStreamingMsg = msgs.some((m) => m.is_streaming);

    const html = msgs
      .map((m) => {
        const isUser = String(m.role || "").toLowerCase() === "user";
        const tools = isUser ? [] : normalizeCopilotTools(m.tools_used || m.tools_executed);
        const reactSteps = !isUser && Array.isArray(m.react_steps) ? m.react_steps : [];
        const evidenceCards = !isUser && Array.isArray(m.evidence_cards) ? m.evidence_cards : [];
        const decisionHtml = !isUser ? renderCopilotDecisionHtml(m.decision) : "";
        const reactHtml = !isUser
          ? renderCopilotReactStepsHtml(reactSteps, m.chained_followups, !!m.is_streaming)
          : "";
        const evidenceHtml = !isUser ? renderCopilotEvidenceCardsHtml(evidenceCards) : "";
        const citationsHtml = !isUser ? renderCopilotCitationsHtml(m.citations) : "";

        const toolsHtml =
          tools.length > 0 && evidenceCards.length === 0
            ? `
              <div class="copilot-tools-wrap">
                <span class="copilot-tools-label mono">MCP Tools Executed (${tools.length})</span>
                <div class="copilot-tools-row">
                  ${tools
                    .map((t) => {
                      const cls = t.ok ? "is-ok" : "is-err";
                      const titleAttr = t.summary ? ` title="${escapeHtml(t.summary)}"` : "";
                      const sumHtml = t.summary
                        ? `<span class="copilot-tool-summary">· ${escapeHtml(t.summary)}</span>`
                        : "";
                      return `<span class="copilot-tool-chip ${cls} mono"${titleAttr}><span class="copilot-tool-dot" aria-hidden="true"></span><span>${escapeHtml(t.name)}</span>${sumHtml}</span>`;
                    })
                    .join("")}
                </div>
              </div>
            `
            : "";

        const bodyHtml = m.content
          ? `${formatCopilotMarkdown(m.content)}${m.is_streaming ? '<span class="copilot-stream-cursor" aria-hidden="true"></span>' : ""}`
          : m.is_streaming
            ? `<div class="copilot-typing mono"><span class="copilot-typing-dot" aria-hidden="true"></span><span>${escapeHtml(m.stream_status || "Planejando etapas ReAct e consultando ferramentas MCP...")}</span></div>`
            : "<p>—</p>";

        const metaParts = [];
        if (isUser) {
          metaParts.push("<span>Você</span>");
          if (m.parcel_id) {
            metaParts.push(`<span class="copilot-meta-tag mono">talhão: ${escapeHtml(m.parcel_id)}</span>`);
          }
        } else {
          if (m.is_streaming) {
            metaParts.push(`<span class="copilot-meta-tag mono is-live">SSE ao vivo</span>`);
          }
          if (m.provider) {
            metaParts.push(`<span class="copilot-meta-tag mono">${escapeHtml(formatCopilotProviderLabel(m.provider))}</span>`);
          }
          if (m.model) {
            metaParts.push(`<span class="copilot-meta-tag mono">${escapeHtml(m.model)}</span>`);
          }
          if (Number(m.chained_followups || 0) > 0) {
            metaParts.push(`<span class="copilot-meta-tag mono">+${Number(m.chained_followups)} ReAct</span>`);
          }
          if (Number.isFinite(Number(m.elapsed_ms)) && Number(m.elapsed_ms) > 0) {
            metaParts.push(`<span class="copilot-meta-tag mono">${Number(m.elapsed_ms).toFixed(1)} ms</span>`);
          }
        }
        if (m.created_at) {
          metaParts.push(`<span class="mono">${escapeHtml(formatIsoDateShort(m.created_at))}</span>`);
        }

        return `
          <article class="copilot-msg ${isUser ? "copilot-msg-user" : "copilot-msg-assistant"}${m.is_error ? " is-error" : ""}${m.is_streaming ? " is-streaming" : ""}">
            <div class="copilot-msg-bubble">
              ${decisionHtml}
              <div class="copilot-msg-body">${bodyHtml}</div>
              ${reactHtml}
              ${evidenceHtml}${citationsHtml}
              ${toolsHtml}
            </div>
            <div class="copilot-msg-meta">${metaParts.join("")}</div>
          </article>
        `;
      })
      .join("");

    const loadingHtml =
      state.copilot.loading && !hasLiveStreamingMsg
        ? `
        <article class="copilot-msg copilot-msg-assistant">
          <div class="copilot-msg-bubble">
            <div class="copilot-typing mono">
              <span class="copilot-typing-dot" aria-hidden="true"></span>
              <span>Consultando ferramentas MCP e gerando resposta agronômica...</span>
            </div>
          </div>
        </article>
      `
        : "";

    host.innerHTML = html + loadingHtml;
    host.scrollTop = host.scrollHeight;
  }

  async function loadCopilotHistory() {
    const sid = state.copilot.sessionId || "webgis-main";
    try {
      const { data } = await apiFetchJson(
        `/api/v1/copilot/history?session_id=${encodeURIComponent(sid)}&limit=40`
      );
      const list = Array.isArray(data)
        ? data
        : Array.isArray(data.messages)
          ? data.messages
          : [];
      state.copilot.messages = list.map((item) => ({
        id: item.id,
        session_id: item.session_id || sid,
        role: item.role || "assistant",
        content: item.content || "",
        provider: item.provider || "",
        model: item.model || "",
        tools_used: normalizeCopilotTools(item.tools_used || item.tools_used_json),
        react_steps: Array.isArray(item.react_steps) ? item.react_steps : [],
        evidence_cards: Array.isArray(item.evidence_cards) ? item.evidence_cards : [],
        decision: item.decision || null,
        chained_followups: Number(item.chained_followups || 0),
        elapsed_ms: Number(item.elapsed_ms || 0),
        created_at: item.created_at || "",
      }));
      state.copilot.historyLoaded = true;
      renderCopilotMessages();
    } catch (_err) {
      state.copilot.historyLoaded = true;
      renderCopilotMessages();
    }
  }

  async function streamCopilotSse(payload, onEvent, signal) {
    const res = await fetch("/api/v1/copilot/stream", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Accept: "text/event-stream",
      },
      body: JSON.stringify(payload),
      signal,
    });
    if (!res.ok) {
      let detail = `HTTP ${res.status}`;
      try {
        const j = await res.json();
        if (j && j.detail) detail = j.detail;
      } catch (_e) {
        // ignore parse error
      }
      throw new Error(detail);
    }
    if (!res.body || typeof res.body.getReader !== "function") {
      throw new Error("Streaming SSE não suportado neste navegador.");
    }

    const reader = res.body.getReader();
    const decoder = new TextDecoder("utf-8");
    let buffer = "";

    const dispatchFrame = (rawFrame) => {
      const lines = rawFrame.split(/\r?\n/);
      let evName = "message";
      const dataLines = [];
      for (const line of lines) {
        if (!line || line.startsWith(":")) continue;
        if (line.startsWith("event:")) {
          evName = line.slice(6).trim();
        } else if (line.startsWith("data:")) {
          dataLines.push(line.slice(5).trimStart());
        }
      }
      if (dataLines.length === 0) return;
      const rawData = dataLines.join("\n");
      let parsed = rawData;
      try {
        parsed = JSON.parse(rawData);
      } catch (_e) {
        // keep raw text
      }
      onEvent(evName, parsed);
    };

    while (true) {
      const { value, done } = await reader.read();
      if (value) {
        buffer += decoder.decode(value, { stream: !done });
        const parts = buffer.split(/\r?\n\r?\n/);
        buffer = parts.pop() || "";
        for (const frame of parts) {
          if (frame.trim()) dispatchFrame(frame);
        }
      }
      if (done) {
        buffer += decoder.decode();
        if (buffer.trim()) dispatchFrame(buffer);
        break;
      }
    }
  }

  async function sendCopilotMessage(overrideText = null) {
    if (state.copilot.loading) return;
    const inputEl = $("copilotInput");
    const text = String(overrideText !== null ? overrideText : inputEl ? inputEl.value : "").trim();
    if (!text) return;

    const sid = state.copilot.sessionId || "webgis-main";
    const provider = $("copilotProviderSelect") ? $("copilotProviderSelect").value : "auto";
    const modelRaw = $("copilotModelSelect") ? $("copilotModelSelect").value.trim() : "";
    const useParcel = $("copilotUseParcelCtx") ? $("copilotUseParcelCtx").checked : true;
    const useStream = $("copilotUseStream") ? $("copilotUseStream").checked : true;
    const parcelId = useParcel ? state.selectedParcelId || "p1" : null;

    if (inputEl && overrideText === null) {
      inputEl.value = "";
    }

    state.copilot.messages.push({
      role: "user",
      content: text,
      parcel_id: parcelId,
      created_at: new Date().toISOString(),
    });
    state.copilot.loading = true;

    const payload = {
      message: text,
      session_id: sid,
      parcel_id: parcelId,
      provider: provider || "auto",
      model: modelRaw || null,
      max_steps: 5,
    };

    if (!useStream) {
      renderCopilotMessages();
      try {
        const { data } = await apiFetchJson("/api/v1/copilot/chat", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(payload),
        });

        state.copilot.messages.push({
          role: "assistant",
          content: data.reply || "Sem resposta do copiloto.",
          provider: data.provider_used || provider || "local_grounded_router",
          model: data.model_used || modelRaw || "vitifield-react-v2",
          elapsed_ms: Number(data.elapsed_ms || 0),
          tools_used: normalizeCopilotTools(data.tools_executed || data.tools_used),
          react_steps: Array.isArray(data.react_steps) ? data.react_steps : [],
          evidence_cards: Array.isArray(data.evidence_cards) ? data.evidence_cards : [],
          decision: data.decision || null,
          chained_followups: Number(data.chained_followups || 0),
          citations: Array.isArray(data.citations) ? data.citations : [],
          created_at: new Date().toISOString(),
        });
      } catch (err) {
        state.copilot.messages.push({
          role: "assistant",
          content: `Não foi possível obter resposta do Copiloto IA: ${err.message}`,
          provider: "erro",
          model: "",
          elapsed_ms: 0,
          tools_used: [],
          react_steps: [],
          evidence_cards: [],
          decision: null,
          chained_followups: 0,
          created_at: new Date().toISOString(),
          is_error: true,
        });
        showToast(`Erro no Copiloto IA: ${err.message}`);
      } finally {
        state.copilot.loading = false;
        renderCopilotMessages();
        if (inputEl) inputEl.focus();
      }
      return;
    }

    // Modo Streaming SSE progressivo (POST /api/v1/copilot/stream)
    const liveMsg = {
      role: "assistant",
      content: "",
      provider: provider || "auto",
      model: modelRaw || "vitifield-react-v2",
      elapsed_ms: 0,
      tools_used: [],
      react_steps: [],
      evidence_cards: [],
      decision: null,
      chained_followups: 0,
      created_at: new Date().toISOString(),
      is_streaming: true,
      stream_status: "Iniciando plano ReAct multi-ferramenta...",
    };
    state.copilot.messages.push(liveMsg);
    const controller = new AbortController();
    state.copilot.abortController = controller;
    renderCopilotMessages();

    try {
      await streamCopilotSse(
        payload,
        (evName, data) => {
          if (!data || typeof data !== "object") return;
          if (evName === "session_start") {
            const count = Array.isArray(data.planned_initial_tools) ? data.planned_initial_tools.length : 0;
            liveMsg.stream_status = `Plano inicial traçado (${count} ferramenta(s) MCP) para ${data.parcel_id || "propriedade"}...`;
          } else if (evName === "thought") {
            liveMsg.stream_status = `Passo #${data.step}: ${data.thought || data.tool_name}`;
            const existing = liveMsg.react_steps.find((s) => s.step === data.step);
            if (!existing) {
              liveMsg.react_steps.push({
                step: data.step,
                phase: data.phase || "plan",
                thought: data.thought || "",
                tool_name: data.tool_name || "",
                arguments: data.arguments || {},
                status: "running",
                ok: true,
                observation: "",
                duration_ms: 0,
              });
            }
          } else if (evName === "chain_planned") {
            liveMsg.chained_followups = Number(liveMsg.chained_followups || 0) + 1;
            liveMsg.stream_status = `Encadeamento ReAct: adicionando ${data.added_tool}...`;
          } else if (evName === "tool_result") {
            const stepObj = liveMsg.react_steps.find((s) => s.step === data.step);
            if (stepObj) {
              stepObj.status = data.ok ? "done" : "error";
              stepObj.ok = data.ok !== false;
              stepObj.observation = data.observation || data.summary || "";
              stepObj.duration_ms = Number(data.duration_ms || 0);
            }
            if (data.evidence) {
              liveMsg.evidence_cards.push(data.evidence);
            }
            liveMsg.tools_used.push({
              name: data.tool_name || "mcp_tool",
              ok: data.ok !== false,
              summary: data.summary || "",
            });
          } else if (evName === "citations") {
            liveMsg.citations = Array.isArray(data.citations) ? data.citations : [];
          } else if (evName === "decision") {
            liveMsg.decision = data;
            liveMsg.stream_status = `Veredito cruzado emitido (${data.verdict}); redigindo síntese...`;
          } else if (evName === "token") {
            if (typeof data.delta === "string") {
              liveMsg.content += data.delta;
            }
            if (data.provider) liveMsg.provider = data.provider;
            if (data.model) liveMsg.model = data.model;
          } else if (evName === "done") {
            liveMsg.is_streaming = false;
            liveMsg.content = data.reply || liveMsg.content || "Sem resposta do copiloto.";
            liveMsg.provider = data.provider_used || liveMsg.provider;
            liveMsg.model = data.model_used || liveMsg.model;
            liveMsg.elapsed_ms = Number(data.elapsed_ms || 0);
            liveMsg.tools_used = normalizeCopilotTools(data.tools_executed || liveMsg.tools_used);
            if (Array.isArray(data.react_steps) && data.react_steps.length > 0) {
              liveMsg.react_steps = data.react_steps;
            }
            if (Array.isArray(data.evidence_cards) && data.evidence_cards.length > 0) {
              liveMsg.evidence_cards = data.evidence_cards;
            }
            if (data.decision) liveMsg.decision = data.decision;
            liveMsg.chained_followups = Number(data.chained_followups ?? liveMsg.chained_followups ?? 0);
            if (Array.isArray(data.citations)) liveMsg.citations = data.citations;
          } else if (evName === "error") {
            liveMsg.is_streaming = false;
            liveMsg.is_error = true;
            liveMsg.content = `Erro no Copiloto IA: ${data.detail || "falha no stream SSE"}`;
          }
          renderCopilotMessages();
        },
        controller.signal
      );
      liveMsg.is_streaming = false;
    } catch (err) {
      liveMsg.is_streaming = false;
      if (err && err.name === "AbortError") {
        liveMsg.content = liveMsg.content
          ? `${liveMsg.content}\n\n_(Streaming interrompido pelo usuário.)_`
          : "Streaming interrompido pelo usuário.";
      } else {
        liveMsg.is_error = true;
        liveMsg.provider = "erro";
        liveMsg.content = `Não foi possível concluir o streaming SSE do Copiloto IA: ${err.message}`;
        showToast(`Erro no streaming do Copiloto IA: ${err.message}`);
      }
    } finally {
      state.copilot.abortController = null;
      state.copilot.loading = false;
      renderCopilotMessages();
      if (inputEl) inputEl.focus();
    }
  }

  async function clearCopilotHistory() {
    const sid = state.copilot.sessionId || "webgis-main";
    try {
      const { data } = await apiFetchJson(
        `/api/v1/copilot/history?session_id=${encodeURIComponent(sid)}`,
        { method: "DELETE" }
      );
      state.copilot.messages = [];
      renderCopilotMessages();
      const deleted = Number(data.deleted_rows ?? 0);
      showToast(
        deleted > 0
          ? `Histórico do Copiloto limpo (${deleted} mensagem(ns) removida(s)).`
          : "Histórico do Copiloto limpo."
      );
    } catch (err) {
      showToast(`Erro ao limpar histórico do Copiloto: ${err.message}`);
    }
  }

  // --- Sprint AI-5 (v6.5): Motor ML Preditivo de Produtividade (Ridge L2 + GBDS · Rust Puro) ---
  function renderMlFeatureImportanceSvg(items) {
    const host = $("mlFeatureImportanceSvg");
    if (!host) return;
    const rows = Array.isArray(items) ? items.slice(0, 8) : [];
    if (rows.length === 0) {
      host.innerHTML = `<div class="muted-sm">Sem dados de importância de variáveis.</div>`;
      return;
    }
    const maxPct = Math.max(10, ...rows.map((r) => Number(r.combined_importance_pct || 0)));
    const rowH = 24;
    const padTop = 8;
    const width = 460;
    const labelW = 195;
    const barMaxW = width - labelW - 58;
    const height = padTop + rows.length * rowH + 8;

    const bars = rows
      .map((item, idx) => {
        const y = padTop + idx * rowH;
        const pct = Number(item.combined_importance_pct || 0);
        const w = Math.max(4, (pct / maxPct) * barMaxW);
        const color =
          item.direction === "negativo"
            ? "#c4426d"
            : item.direction === "nao_linear"
              ? "#d4922a"
              : "#35a177";
        const shortLabel =
          String(item.agronomic_label || item.feature_key).length > 29
            ? `${String(item.agronomic_label).slice(0, 28)}…`
            : String(item.agronomic_label || item.feature_key);
        return `
          <g>
            <text x="4" y="${y + 14}" fill="currentColor" font-size="10.5" opacity="0.88">${escapeHtml(shortLabel)}</text>
            <rect x="${labelW}" y="${y + 4}" width="${barMaxW}" height="12" rx="3" fill="currentColor" opacity="0.08" />
            <rect x="${labelW}" y="${y + 4}" width="${w.toFixed(1)}" height="12" rx="3" fill="${color}" />
            <text x="${(labelW + barMaxW + 6).toFixed(1)}" y="${y + 14}" fill="currentColor" font-family="IBM Plex Mono, monospace" font-size="10.5" font-weight="600">${pct.toFixed(1)}%</text>
          </g>
        `;
      })
      .join("");

    host.innerHTML = `<svg viewBox="0 0 ${width} ${height}" role="img" aria-label="Gráfico de importância de variáveis ML">${bars}</svg>`;
  }

  function renderMlYieldRangeSvg(predictions) {
    const host = $("mlYieldRangeSvg");
    if (!host) return;
    const rows = Array.isArray(predictions) ? predictions : [];
    if (rows.length === 0) {
      host.innerHTML = `<div class="muted-sm">Nenhuma previsão de parcela disponível.</div>`;
      return;
    }
    const maxVal = Math.max(15, ...rows.map((p) => Number(p.ci90_high_t_ha || p.predicted_yield_t_ha || 0))) * 1.08;
    const rowH = 30;
    const padTop = 10;
    const width = 460;
    const labelW = 128;
    const trackW = width - labelW - 72;
    const height = padTop + rows.length * rowH + 16;

    const toX = (val) => labelW + (Math.max(0, Number(val || 0)) / maxVal) * trackW;

    const itemsSvg = rows
      .map((p, idx) => {
        const y = padTop + idx * rowH;
        const xLo = toX(p.ci90_low_t_ha);
        const xHi = toX(p.ci90_high_t_ha);
        const xPred = toX(p.predicted_yield_t_ha);
        const xBase = p.baseline_yield_t_ha != null ? toX(p.baseline_yield_t_ha) : null;
        const isApple = p.crop_type === "maca";
        const accent = isApple ? "#d4922a" : "#35a177";
        const lbl = `${p.parcel_code || p.parcel_id || "—"} (${String(p.cultivar || "").slice(0, 10)})`;
        return `
          <g>
            <text x="4" y="${y + 16}" fill="currentColor" font-family="IBM Plex Mono, monospace" font-size="10.2" opacity="0.9">${escapeHtml(lbl)}</text>
            <line x1="${labelW}" y1="${y + 13}" x2="${labelW + trackW}" y2="${y + 13}" stroke="currentColor" stroke-opacity="0.14" stroke-width="2" />
            <rect x="${xLo.toFixed(1)}" y="${y + 7}" width="${Math.max(4, xHi - xLo).toFixed(1)}" height="12" rx="4" fill="${accent}" fill-opacity="0.28" stroke="${accent}" stroke-width="1.2" />
            ${xBase != null ? `<line x1="${xBase.toFixed(1)}" y1="${y + 5}" x2="${xBase.toFixed(1)}" y2="${y + 21}" stroke="#9fb0a8" stroke-dasharray="2,2" stroke-width="1.5" />` : ""}
            <circle cx="${xPred.toFixed(1)}" cy="${y + 13}" r="4.2" fill="${accent}" />
            <text x="${(labelW + trackW + 6).toFixed(1)}" y="${y + 16}" fill="currentColor" font-family="IBM Plex Mono, monospace" font-size="10.2" font-weight="600">${Number(p.predicted_yield_t_ha || 0).toFixed(1)} t/ha</text>
          </g>
        `;
      })
      .join("");

    host.innerHTML = `<svg viewBox="0 0 ${width} ${height}" role="img" aria-label="Intervalos de confiança 90% de produtividade por parcela">${itemsSvg}</svg>`;
  }

  function renderMlYieldModel(model) {
    if (!model) return;
    const cv = model.cv_metrics || {};
    const kpiGrid = $("mlMetricsKpiGrid");
    if (kpiGrid) {
      kpiGrid.innerHTML = `
        <div class="kpi-card kpi-highlight">
          <span class="k-label">R² (validação cruzada)</span>
          <strong class="k-val mono">${Number(cv.r2 || 0).toFixed(4)}</strong>
        </div>
        <div class="kpi-card">
          <span class="k-label">MAE / RMSE (t/ha)</span>
          <strong class="k-val mono">${Number(cv.mae_t_ha || 0).toFixed(2)} / ${Number(cv.rmse_t_ha || 0).toFixed(2)}</strong>
        </div>
        <div class="kpi-card">
          <span class="k-label">Cobertura IC 90%</span>
          <strong class="k-val mono">${Number(model.ci90_coverage_oof_pct || 0).toFixed(1)}%</strong>
        </div>
        <div class="kpi-card">
          <span class="k-label">Safras no treino</span>
          <strong class="k-val mono">${model.sample_count || 0} reg · ${Number(model.train_elapsed_ms || 0).toFixed(2)} ms</strong>
        </div>
      `;
    }
    if ($("mlModelBadge")) {
      $("mlModelBadge").textContent = `R² ${Number(cv.r2 || 0).toFixed(3)}`;
    }
    if ($("mlTrainMetaTag")) {
      const seasons = Array.isArray(model.seasons_covered) ? model.seasons_covered : [];
      const rangeStr = seasons.length ? `${seasons[0]}–${seasons[seasons.length - 1]}` : "—";
      $("mlTrainMetaTag").textContent = `Safras ${rangeStr}`;
    }

    const compGrid = $("mlModelCompareGrid");
    if (compGrid) {
      const rows = Array.isArray(model.model_comparison) ? model.model_comparison : [];
      compGrid.innerHTML = rows
        .map(
          (m) => `
          <div class="ml-compare-card ${m.is_selected ? "is-selected" : ""}">
            <div class="ml-compare-head">
              <span>${escapeHtml(m.label || m.model_name)}</span>
              ${m.is_selected ? `<span class="status-badge st-active mono">Ativo</span>` : ""}
            </div>
            <div class="ml-compare-stats mono">
              <span>R² <strong>${Number(m.r2 || 0).toFixed(4)}</strong></span>
              <span>MAE <strong>${Number(m.mae_t_ha || 0).toFixed(2)}</strong></span>
              <span>RMSE <strong>${Number(m.rmse_t_ha || 0).toFixed(2)}</strong></span>
              <span>MAPE <strong>${Number(m.mape_pct || 0).toFixed(1)}%</strong></span>
            </div>
          </div>
        `
        )
        .join("");
    }

    const cropStrip = $("mlCropCvStrip");
    if (cropStrip && model.cv_by_crop) {
      const pills = Object.entries(model.cv_by_crop).map(([crop, m]) => {
        const q90 = model.conformal_q90_by_crop ? model.conformal_q90_by_crop[crop] : model.conformal_q90_global_t_ha;
        return `<span class="ml-crop-pill">${escapeHtml(crop.toUpperCase())}: R²=${Number(m.r2 || 0).toFixed(3)} · MAE=${Number(m.mae_t_ha || 0).toFixed(2)} · RMSE=${Number(m.rmse_t_ha || 0).toFixed(2)} t/ha · q90=±${Number(q90 || 0).toFixed(2)} (n=${m.sample_count})</span>`;
      });
      cropStrip.innerHTML = pills.join("");
    }

    renderMlFeatureImportanceSvg(model.feature_importance);
  }

  function renderMlYieldPredictions(predictions, farmTotals) {
    const grid = $("mlYieldPredictionsGrid");
    if ($("mlFarmTotalTag") && farmTotals) {
      $("mlFarmTotalTag").textContent = `Safra Fazenda: ${Number(farmTotals.predicted_total_tons || 0).toFixed(1)} t (IC 90%: ${Number(farmTotals.ci90_total_tons_low || 0).toFixed(1)}–${Number(farmTotals.ci90_total_tons_high || 0).toFixed(1)} t)`;
    }
    renderMlYieldRangeSvg(predictions);
    if (!grid) return;
    if (!Array.isArray(predictions) || predictions.length === 0) {
      grid.innerHTML = `<div class="muted-sm">Nenhuma previsão calculada ainda.</div>`;
      return;
    }
    grid.innerHTML = predictions
      .map((p) => {
        const isSel = p.parcel_id === state.selectedParcelId;
        const delta = p.delta_vs_baseline_pct != null ? `${p.delta_vs_baseline_pct >= 0 ? "+" : ""}${Number(p.delta_vs_baseline_pct).toFixed(1)}% vs base` : "";
        const pos = (p.top_positive_drivers || []).slice(0, 2).map((d) => `<span class="ml-driver-chip is-pos mono">+ ${escapeHtml(d)}</span>`).join("");
        const neg = (p.top_negative_drivers || []).slice(0, 2).map((d) => `<span class="ml-driver-chip is-neg mono">− ${escapeHtml(d)}</span>`).join("");
        return `
          <div class="ml-pred-card ${isSel ? "is-selected-parcel" : ""}">
            <div class="ml-pred-top">
              <strong class="mono">${escapeHtml(p.parcel_code || p.parcel_id || "—")} · ${escapeHtml(p.cultivar)}</strong>
              <span class="risk-pill mono">${escapeHtml(rotulo(p.confidence_level || "alta"))}</span>
            </div>
            <div class="ml-pred-top">
              <span class="ml-pred-main mono">${Number(p.predicted_yield_t_ha || 0).toFixed(2)} t/ha</span>
              <span class="mono muted-sm">${p.predicted_total_tons != null ? `${Number(p.predicted_total_tons).toFixed(1)} t totais` : ""}</span>
            </div>
            <div class="ml-pred-ci mono">
              IC 90%: [${Number(p.ci90_low_t_ha || 0).toFixed(2)} – ${Number(p.ci90_high_t_ha || 0).toFixed(2)} t/ha] · Ridge ${Number(p.ridge_component_t_ha || 0).toFixed(2)} + GBDS ${Number(p.gbds_residual_t_ha || 0) >= 0 ? "+" : ""}${Number(p.gbds_residual_t_ha || 0).toFixed(2)} ${delta ? `· ${delta}` : ""}
            </div>
            <div class="ml-drivers-row">${pos}${neg}</div>
          </div>
        `;
      })
      .join("");
  }

  function renderMlHistoryList(records, totalDb) {
    const list = $("mlHistoryList");
    if ($("mlHistoryCountTag")) {
      $("mlHistoryCountTag").textContent = `${records.length} exibidos / ${totalDb} no banco`;
    }
    if (!list) return;
    if (!Array.isArray(records) || records.length === 0) {
      list.innerHTML = `<div class="muted-sm">Nenhum registro histórico encontrado para o filtro selecionado.</div>`;
      return;
    }
    list.innerHTML = records
      .slice(0, 40)
      .map(
        (r) => `
        <div class="ml-history-row mono">
          <span><strong>${r.season_year}</strong> · ${escapeHtml(r.parcel_id)} (${escapeHtml(r.cultivar)})</span>
          <span>NDVI ${Number(r.ndvi_mean).toFixed(2)} · HF ${Number(r.chilling_hours).toFixed(0)} · Chuva ${Number(r.rainfall_mm).toFixed(0)} mm · Doença ${Number(r.disease_severity_pct).toFixed(1)}%</span>
          <span><strong>${Number(r.actual_yield_t_ha).toFixed(2)} t/ha</strong> <span class="muted-sm">(${escapeHtml(r.source)})</span></span>
        </div>
      `
      )
      .join("");
  }

  async function loadMlYieldHistory(showNotice) {
    const crop = $("mlHistoryCropFilter") ? $("mlHistoryCropFilter").value : "";
    const qs = new URLSearchParams({ limit: "200" });
    if (crop) qs.set("crop_type", crop);
    const { data } = await apiFetchJson(`/api/v1/ml/yield/history?${qs.toString()}`);
    state.mlYield.history = Array.isArray(data.records) ? data.records : [];
    if (data.sample_csv) state.mlYield.sampleCsv = data.sample_csv;
    renderMlHistoryList(state.mlYield.history, data.total_in_database ?? state.mlYield.history.length);
    if (showNotice) showToast(`Histórico harvest_history atualizado (${state.mlYield.history.length} registros).`);
  }

  async function loadMlYieldAll(showNotice) {
    try {
      const [predRes] = await Promise.all([
        apiFetchJson("/api/v1/ml/yield/predict"),
        loadMlYieldHistory(false),
      ]);
      const payload = predRes.data || {};
      state.mlYield.loaded = true;
      state.mlYield.model = payload.model || null;
      state.mlYield.predictions = Array.isArray(payload.predictions) ? payload.predictions : [];
      state.mlYield.farmTotals = payload.farm_totals || null;
      if (state.mlYield.model) renderMlYieldModel(state.mlYield.model);
      renderMlYieldPredictions(state.mlYield.predictions, state.mlYield.farmTotals);
      if (showNotice) showToast("Previsões ML Ridge + GBDS atualizadas.");
    } catch (err) {
      showToast(`Erro no motor ML de produtividade: ${err.message}`);
    }
  }

  async function retrainMlYieldModel() {
    const btn = $("btnMlRetrain");
    if (btn) btn.disabled = true;
    try {
      const { data: report } = await apiFetchJson("/api/v1/ml/yield/train", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({}),
      });
      state.mlYield.model = report;
      renderMlYieldModel(report);
      await loadMlYieldAll(false);
      showToast(`Modelo ML re-treinado em ${Number(report.train_elapsed_ms || 0).toFixed(2)} ms (5-Fold CV R²=${Number(report.cv_metrics?.r2 || 0).toFixed(4)}).`);
    } catch (err) {
      showToast(`Erro ao treinar modelo ML: ${err.message}`);
    } finally {
      if (btn) btn.disabled = false;
    }
  }

  async function importMlHistoryCsv() {
    if (!state.auth.token) {
      showToast("Autentique como Admin ou Agrônomo (JWT) para importar CSV de safras reais.");
      openAuthModal();
      return;
    }
    const csvText = ($("mlCsvTextarea")?.value || "").trim();
    if (!csvText) {
      showToast("Cole um CSV de safras reais ou clique em 'Carregar CSV Exemplo (2026)'.");
      return;
    }
    const replaceExisting = Boolean($("mlCsvReplaceCheck")?.checked);
    const box = $("mlCsvResultBox");
    const btn = $("btnMlImportCsv");
    if (btn) btn.disabled = true;
    try {
      const { data } = await apiFetchJson("/api/v1/ml/import-history-csv", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ csv_text: csvText, replace_existing: replaceExisting }),
      });
      if (box) {
        box.classList.remove("hidden");
        const cv = data.retrained_model?.cv_metrics || {};
        box.innerHTML = `
          <div class="admin-item-head">
            <span class="status-badge st-active mono">Importados: ${data.imported_count} · Rejeitados: ${data.rejected_count}</span>
            <span class="mono muted-sm">Total BD: ${data.total_history_records} registros</span>
          </div>
          <p class="storage-meta-line mono">Modelo re-treinado em ${Number(data.retrained_model?.train_elapsed_ms || 0).toFixed(2)} ms · 5-Fold CV R²=${Number(cv.r2 || 0).toFixed(4)} · MAE=${Number(cv.mae_t_ha || 0).toFixed(2)} t/ha · RMSE=${Number(cv.rmse_t_ha || 0).toFixed(2)} t/ha</p>
        `;
      }
      await loadMlYieldAll(false);
      showToast(`${data.imported_count} safras importadas. Modelo treinado de novo.`);
    } catch (err) {
      if (box) {
        box.classList.remove("hidden");
        box.innerHTML = `<div class="muted-sm">Erro ao importar CSV: ${escapeHtml(err.message)}</div>`;
      }
      showToast(`Erro na importação CSV ML: ${err.message}`);
    } finally {
      if (btn) btn.disabled = false;
    }
  }

  // --- Sprint AI-6 (v6.6): Classificador Probabilístico ML de Doenças & Estresse 72h (Logística L2 + Platt) ---
  function renderMlDiseaseRocSvg(model) {
    const host = $("mlDiseaseRocSvg");
    if (!host) return;
    const targets = Array.isArray(model?.targets) ? model.targets : [];
    if (targets.length === 0) {
      host.innerHTML = `<div class="muted-sm">Sem curvas ROC disponíveis.</div>`;
      return;
    }

    const width = 440;
    const height = 228;
    const padL = 42;
    const padR = 16;
    const padT = 14;
    const padB = 34;
    const plotW = width - padL - padR;
    const plotH = height - padT - padB;
    const toX = (fpr) => padL + Math.max(0, Math.min(1, Number(fpr || 0))) * plotW;
    const toY = (tpr) => padT + (1 - Math.max(0, Math.min(1, Number(tpr || 0)))) * plotH;

    const palette = {
      mildio: "#35a177",
      sarna: "#d4922a",
      deficit_hidrico: "#d4527d",
    };

    const gridLines = [0.25, 0.5, 0.75, 1.0]
      .map((v) => {
        const x = toX(v).toFixed(1);
        const y = toY(v).toFixed(1);
        return `
          <line x1="${padL}" y1="${y}" x2="${padL + plotW}" y2="${y}" stroke="currentColor" stroke-opacity="0.10" />
          <line x1="${x}" y1="${padT}" x2="${x}" y2="${padT + plotH}" stroke="currentColor" stroke-opacity="0.10" />
        `;
      })
      .join("");

    const curvesSvg = targets
      .map((t) => {
        const pts = Array.isArray(t.cv_metrics?.roc_curve) ? t.cv_metrics.roc_curve : [];
        if (pts.length < 2) return "";
        const color = palette[t.target] || "#35a177";
        const poly = pts.map((p) => `${toX(p.fpr).toFixed(1)},${toY(p.tpr).toFixed(1)}`).join(" ");
        return `<polyline fill="none" stroke="${color}" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" points="${poly}" />`;
      })
      .join("");

    const legendItems = targets
      .map((t, idx) => {
        const color = palette[t.target] || "#35a177";
        const x = padL + 8 + idx * 126;
        const y = height - 10;
        const auc = Number(t.cv_metrics?.roc_auc || 0).toFixed(3);
        const lbl = t.target === "mildio" ? "Míldio" : t.target === "sarna" ? "Sarna" : "Déficit";
        return `
          <g>
            <rect x="${x}" y="${y - 7}" width="10" height="4" rx="2" fill="${color}" />
            <text x="${x + 14}" y="${y - 2}" fill="currentColor" font-family="IBM Plex Mono, monospace" font-size="9.8">${lbl} ${auc}</text>
          </g>
        `;
      })
      .join("");

    if ($("mlDiseaseRocLegendTag")) {
      $("mlDiseaseRocLegendTag").textContent = `Macro AUC ${Number(model.macro_roc_auc || 0).toFixed(4)}`;
    }

    host.innerHTML = `
      <svg viewBox="0 0 ${width} ${height}" role="img" aria-label="Curvas ROC out-of-fold para Míldio, Sarna e Déficit Hídrico">
        ${gridLines}
        <rect x="${padL}" y="${padT}" width="${plotW}" height="${plotH}" fill="none" stroke="currentColor" stroke-opacity="0.24" />
        <line x1="${toX(0).toFixed(1)}" y1="${toY(0).toFixed(1)}" x2="${toX(1).toFixed(1)}" y2="${toY(1).toFixed(1)}" stroke="currentColor" stroke-opacity="0.32" stroke-dasharray="4,4" stroke-width="1.2" />
        ${curvesSvg}
        <text x="${padL - 6}" y="${toY(1) + 4}" text-anchor="end" fill="currentColor" font-family="IBM Plex Mono, monospace" font-size="9.5" opacity="0.72">1.0</text>
        <text x="${padL - 6}" y="${toY(0.5) + 4}" text-anchor="end" fill="currentColor" font-family="IBM Plex Mono, monospace" font-size="9.5" opacity="0.72">0.5</text>
        <text x="${padL - 6}" y="${toY(0) + 4}" text-anchor="end" fill="currentColor" font-family="IBM Plex Mono, monospace" font-size="9.5" opacity="0.72">0.0</text>
        <text x="${padL + plotW / 2}" y="${padT + plotH + 13}" text-anchor="middle" fill="currentColor" font-size="9.5" opacity="0.72">Taxa de Falsos Positivos (FPR) · Eixo Y = Sensibilidade (TPR)</text>
        ${legendItems}
      </svg>
    `;
  }

  function renderMlDiseaseExplainSvg() {
    const host = $("mlDiseaseExplainSvg");
    if (!host) return;
    const preds = Array.isArray(state.mlDisease.predictions) ? state.mlDisease.predictions : [];
    const targetKey = state.mlDisease.selectedTarget || "mildio";
    const chosenParcel =
      preds.find((p) => p.parcel_id === state.mlDisease.selectedParcelId) ||
      preds.find((p) => p.parcel_id === state.selectedParcelId) ||
      preds[0];
    if (!chosenParcel) {
      host.innerHTML = `<div class="muted-sm">Sem previsão carregada para explicabilidade aditiva.</div>`;
      return;
    }
    const tObj = (chosenParcel.targets || []).find((t) => t.target === targetKey) || (chosenParcel.targets || [])[0];
    if (!tObj) {
      host.innerHTML = `<div class="muted-sm">Alvo não encontrado.</div>`;
      return;
    }

    if ($("mlDiseaseExplainTitle")) {
      const pCode = (chosenParcel.parcel_id || "—").toUpperCase();
      $("mlDiseaseExplainTitle").textContent = `Fatores Aditivos · ${pCode} (${tObj.short_label_pt}: Base ${Number(tObj.baseline_probability_pct || 0).toFixed(1)}% → ${Number(tObj.probability_pct || 0).toFixed(1)}%)`;
    }

    const contribs = (Array.isArray(tObj.contributions) ? tObj.contributions : []).slice(0, 7);
    const maxAbs = Math.max(0.5, ...contribs.map((c) => Math.abs(Number(c.logit_contribution || 0))));
    const width = 460;
    const rowH = 26;
    const padTop = 10;
    const labelW = 188;
    const rightMetaW = 76;
    const barZoneW = width - labelW - rightMetaW;
    const midX = labelW + barZoneW / 2;
    const halfW = barZoneW / 2 - 4;
    const height = padTop + contribs.length * rowH + 14;

    const bars = contribs
      .map((c, idx) => {
        const y = padTop + idx * rowH;
        const val = Number(c.logit_contribution || 0);
        const pp = Number(c.probability_impact_pct || 0);
        const w = Math.max(3, (Math.abs(val) / maxAbs) * halfW);
        const x = val >= 0 ? midX : midX - w;
        const color = val >= 0 ? "#d4527d" : "#35a177";
        const shortLbl = String(c.label || c.feature).length > 27
          ? `${String(c.label || c.feature).slice(0, 26)}…`
          : String(c.label || c.feature);
        const sign = pp >= 0 ? "+" : "";
        return `
          <g>
            <text x="4" y="${y + 15}" fill="currentColor" font-size="10.2" opacity="0.88">${escapeHtml(shortLbl)}</text>
            <rect x="${x.toFixed(1)}" y="${y + 5}" width="${w.toFixed(1)}" height="12" rx="3" fill="${color}" />
            <text x="${(width - 4).toFixed(1)}" y="${y + 15}" text-anchor="end" fill="${color}" font-family="IBM Plex Mono, monospace" font-size="10.2" font-weight="600">${sign}${pp.toFixed(1)} pp</text>
          </g>
        `;
      })
      .join("");

    host.innerHTML = `
      <svg viewBox="0 0 ${width} ${height}" role="img" aria-label="Explicabilidade aditiva de risco de doenças 72h">
        <line x1="${midX.toFixed(1)}" y1="${padTop - 2}" x2="${midX.toFixed(1)}" y2="${height - 8}" stroke="currentColor" stroke-opacity="0.32" stroke-dasharray="2,2" />
        ${bars}
      </svg>
    `;
  }

  function renderMlDiseaseModel(model) {
    if (!model) return;
    const kpiGrid = $("mlDiseaseKpiGrid");
    if (kpiGrid) {
      kpiGrid.innerHTML = `
        <div class="kpi-card kpi-highlight">
          <span class="k-label">Macro ROC-AUC (5-Fold)</span>
          <strong class="k-val mono">${Number(model.macro_roc_auc || 0).toFixed(4)}</strong>
        </div>
        <div class="kpi-card">
          <span class="k-label">Macro F1-Score</span>
          <strong class="k-val mono">${Number(model.macro_f1 || 0).toFixed(4)}</strong>
        </div>
        <div class="kpi-card">
          <span class="k-label">Precision / Recall</span>
          <strong class="k-val mono">${Number(model.macro_precision || 0).toFixed(3)} / ${Number(model.macro_recall || 0).toFixed(3)}</strong>
        </div>
        <div class="kpi-card">
          <span class="k-label">Brier Calib. / Treino</span>
          <strong class="k-val mono">${Number(model.macro_brier_calibrated || 0).toFixed(4)} · ${Number(model.train_elapsed_ms || 0).toFixed(2)} ms</strong>
        </div>
      `;
    }
    if ($("mlDiseaseModelBadge")) {
      $("mlDiseaseModelBadge").textContent = `L2 + Platt · AUC ${Number(model.macro_roc_auc || 0).toFixed(3)} · F1 ${Number(model.macro_f1 || 0).toFixed(3)}`;
    }
    if ($("mlDiseaseMetaTag")) {
      $("mlDiseaseMetaTag").textContent = `${model.sample_count || 0} observações · λ=${model.config?.l2_lambda ?? 1.5} · ${model.config?.cv_folds ?? 5}-fold estratificado`;
    }

    const targetsGrid = $("mlDiseaseTargetMetricsGrid");
    if (targetsGrid) {
      const targets = Array.isArray(model.targets) ? model.targets : [];
      targetsGrid.innerHTML = targets
        .map((t) => {
          const m = t.cv_metrics || {};
          const cm = m.confusion_matrix || {};
          return `
            <div class="ml-compare-card is-selected">
              <div class="ml-compare-head">
                <span>${escapeHtml(t.short_label_pt || t.target)}</span>
                <span class="status-badge st-active mono">AUC ${Number(m.roc_auc || 0).toFixed(3)}</span>
              </div>
              <div class="ml-compare-stats mono">
                <span>F1 <strong>${Number(m.f1_score || 0).toFixed(3)}</strong></span>
                <span>Prec <strong>${Number(m.precision || 0).toFixed(3)}</strong></span>
                <span>Rec <strong>${Number(m.recall || 0).toFixed(3)}</strong></span>
                <span>PR-AUC <strong>${Number(m.pr_auc || 0).toFixed(3)}</strong></span>
              </div>
              <div class="ml-cm-strip mono">
                <span>Brier ${Number(m.brier_score_raw || 0).toFixed(3)}→<strong>${Number(m.brier_score_calibrated || 0).toFixed(3)}</strong></span>
                <span>ECE ${Number(m.ece_calibrated || 0).toFixed(3)}</span>
                <span>Thr ${Math.round(Number(m.optimal_threshold || 0.5) * 100)}%</span>
                <span>TP:${cm.tp ?? 0} FP:${cm.fp ?? 0} TN:${cm.tn ?? 0} FN:${cm.fn_count ?? 0}</span>
              </div>
            </div>
          `;
        })
        .join("");
    }

    renderMlDiseaseRocSvg(model);
  }

  function renderMlDiseasePredictions(predictions, farmSummary) {
    const grid = $("mlDiseasePredictionsGrid");
    if ($("mlDiseaseFarmSummaryTag") && farmSummary) {
      const top = farmSummary.top_priority_parcel || "nenhuma";
      $("mlDiseaseFarmSummaryTag").textContent = `Alto/Crítico: ${farmSummary.high_risk_parcels ?? 0} talhão(ões) · Prioridade: ${top}`;
    }
    if (!grid) return;
    if (!Array.isArray(predictions) || predictions.length === 0) {
      grid.innerHTML = `<div class="muted-sm">Nenhuma previsão probabilística 72h calculada ainda.</div>`;
      return;
    }

    grid.innerHTML = predictions
      .map((p) => {
        const isSel = p.parcel_id === state.mlDisease.selectedParcelId;
        const lvl = String(p.overall_risk_level || "baixo").toLowerCase();
        const topTargetObj = (p.targets || []).find((t) => t.target === p.highest_risk_target) || (p.targets || [])[0];
        const barsHtml = (p.targets || [])
          .map((t) => {
            const pct = Math.max(0, Math.min(100, Number(t.probability_pct || 0)));
            const thr = Math.max(0, Math.min(100, Number(t.decision_threshold_pct || 50)));
            const tLvl = String(t.risk_level || "baixo").toLowerCase();
            return `
              <div class="ml-disease-bar-row">
                <div class="ml-disease-bar-head mono">
                  <span>${escapeHtml(t.short_label_pt || t.target)}</span>
                  <strong>${pct.toFixed(1)}% <span class="muted-sm">(${escapeHtml(tLvl)})</span></strong>
                </div>
                <div class="ml-disease-track" title="Limiar ótimo F1: ${thr.toFixed(0)}%">
                  <div class="ml-disease-fill lvl-${tLvl}" style="width:${pct.toFixed(1)}%"></div>
                  <span class="ml-disease-thr-mark" style="left:${thr.toFixed(1)}%"></span>
                </div>
              </div>
            `;
          })
          .join("");

        return `
          <div class="ml-disease-card risk-${lvl} ${isSel ? "is-selected-parcel" : ""}" data-disease-parcel="${escapeHtml(p.parcel_id || "")}">
            <div class="ml-pred-top">
              <strong class="mono">${escapeHtml((p.parcel_id || "—").toUpperCase())} · ${escapeHtml(p.cultivar || p.crop_type)}</strong>
              <span class="risk-pill mono">${escapeHtml(rotulo(lvl))} · ${Number(p.highest_probability_pct || 0).toFixed(1)}%</span>
            </div>
            <div class="ml-disease-bars">${barsHtml}</div>
            ${topTargetObj ? `<p class="ml-disease-rec"><strong>Fator líder:</strong> ${escapeHtml(topTargetObj.dominant_driver || "—")}</p>` : ""}
            ${topTargetObj ? `<p class="ml-disease-rec">${escapeHtml(topTargetObj.recommendation || "")}</p>` : ""}
          </div>
        `;
      })
      .join("");

    grid.querySelectorAll(".ml-disease-card").forEach((card) => {
      card.addEventListener("click", () => {
        const pid = card.getAttribute("data-disease-parcel");
        if (!pid) return;
        state.mlDisease.selectedParcelId = pid;
        const pObj = state.mlDisease.predictions.find((x) => x.parcel_id === pid);
        if (pObj && pObj.highest_risk_target) {
          state.mlDisease.selectedTarget = pObj.highest_risk_target;
          if ($("mlDiseaseExplainTargetSelect")) {
            $("mlDiseaseExplainTargetSelect").value = pObj.highest_risk_target;
          }
        }
        renderMlDiseasePredictions(state.mlDisease.predictions, state.mlDisease.farmSummary);
        renderMlDiseaseExplainSvg();
      });
    });

    renderMlDiseaseExplainSvg();
  }

  async function loadMlDiseaseAll(showNotice) {
    try {
      const [predRes, obsRes] = await Promise.all([
        apiFetchJson("/api/v1/ml/predict-disease"),
        apiFetchJson("/api/v1/ml/disease/observations?limit=20"),
      ]);
      const payload = predRes.data || {};
      const obsPayload = obsRes.data || {};
      state.mlDisease.loaded = true;
      state.mlDisease.model = payload.model || null;
      state.mlDisease.predictions = Array.isArray(payload.predictions) ? payload.predictions : [];
      state.mlDisease.farmSummary = payload.farm_summary || null;
      state.mlDisease.observationsCount = Number(obsPayload.total_in_db || 0);
      if (
        state.selectedParcelId &&
        state.mlDisease.predictions.some((p) => p.parcel_id === state.selectedParcelId) &&
        !state.mlDisease.selectedParcelId
      ) {
        state.mlDisease.selectedParcelId = state.selectedParcelId;
      }
      if ($("mlDiseaseObsCountTag")) {
        $("mlDiseaseObsCountTag").textContent = `${state.mlDisease.observationsCount} observações no banco`;
      }
      if (state.mlDisease.model) renderMlDiseaseModel(state.mlDisease.model);
      renderMlDiseasePredictions(state.mlDisease.predictions, state.mlDisease.farmSummary);
      if (showNotice) showToast("Classificador probabilístico 72h (Logística L2 + Platt) atualizado.");
    } catch (err) {
      showToast(`Erro no classificador ML de doenças 72h: ${err.message}`);
    }
  }

  async function retrainMlDiseaseSuite() {
    const btn = $("btnMlDiseaseRetrain");
    if (btn) btn.disabled = true;
    try {
      const { data: report } = await apiFetchJson("/api/v1/ml/train-disease", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({}),
      });
      state.mlDisease.model = report;
      renderMlDiseaseModel(report);
      await loadMlDiseaseAll(false);
      showToast(`Classificadores L2 + Platt re-treinados em ${Number(report.train_elapsed_ms || 0).toFixed(2)} ms (Macro ROC-AUC=${Number(report.macro_roc_auc || 0).toFixed(4)}).`);
    } catch (err) {
      showToast(`Erro ao re-treinar classificadores de doenças: ${err.message}`);
    } finally {
      if (btn) btn.disabled = false;
    }
  }

  async function submitMlDiseaseObservation() {
    if (!state.auth.token) {
      showToast("Autentique como Admin ou Agrônomo (JWT) para gravar observação epidemiológica.");
      openAuthModal();
      return;
    }
    const pid = $("mlObsParcelSelect")?.value || "p3";
    const pObj = state.parcels.find((p) => p.id === pid);
    const cropType = pObj ? pObj.crop_type : (pid === "p4" || pid === "p5" ? "maca" : "uva");
    const cultivar = pObj ? pObj.cultivar : "";
    const payload = {
      parcel_id: pid,
      crop_type: cropType,
      cultivar,
      temperature_c: Number($("mlObsTemp")?.value ?? 19.2),
      relative_humidity_pct: Number($("mlObsRh")?.value ?? 91.0),
      leaf_wetness_hours_72h: Number($("mlObsWet")?.value ?? 30.0),
      precipitation_mm_72h: Number($("mlObsRain")?.value ?? 32.0),
      soil_moisture_pct: Number($("mlObsSoil")?.value ?? 33.0),
      ndvi_mean: Number($("mlObsNdvi")?.value ?? 0.70),
      ndre_mean: Number($("mlObsNdre")?.value ?? 0.44),
      prior_disease_pct: Number($("mlObsPrior")?.value ?? 9.0),
      mildio_occurred: Boolean($("mlObsMildio")?.checked),
      sarna_occurred: Boolean($("mlObsSarna")?.checked),
      deficit_hidrico_occurred: Boolean($("mlObsDeficit")?.checked),
      source: "webgis_campo",
      notes: "Observação rotulada registrada via painel WebGIS ML 72h",
    };

    const btn = $("btnMlSaveDiseaseObs");
    const box = $("mlDiseaseObsResultBox");
    if (btn) btn.disabled = true;
    try {
      const { data } = await apiFetchJson("/api/v1/ml/disease/observations", {
        method: "POST",
        headers: { "Content-Type": "application/json", ...buildAuthHeaders() },
        body: JSON.stringify(payload),
      });
      if (box) {
        box.classList.remove("hidden");
        const rm = data.retrained_model || {};
        box.innerHTML = `
          <div class="admin-item-head">
            <span class="status-badge st-active mono">Observação #${data.observation?.id ?? "—"} gravada (${escapeHtml(pid.toUpperCase())})</span>
            <span class="mono muted-sm">${rm.sample_count ?? 0} registros no banco</span>
          </div>
          <p class="storage-meta-line mono">Suite re-treinada em ${Number(rm.train_elapsed_ms || 0).toFixed(2)} ms · Macro ROC-AUC=${Number(rm.macro_roc_auc || 0).toFixed(4)} · Macro F1=${Number(rm.macro_f1 || 0).toFixed(4)} · Brier=${Number(rm.macro_brier_calibrated || 0).toFixed(4)}</p>
        `;
      }
      await loadMlDiseaseAll(false);
      showToast(`Observação #${data.observation?.id} registrada. Modelos de risco treinados de novo.`);
    } catch (err) {
      if (box) {
        box.classList.remove("hidden");
        box.innerHTML = `<div class="muted-sm">Erro ao registrar observação: ${escapeHtml(err.message)}</div>`;
      }
      showToast(`Erro ao gravar observação epidemiológica: ${err.message}`);
    } finally {
      if (btn) btn.disabled = false;
    }
  }

  // --- Ponte para modulos WebGIS externos (Laboratorio de IA · ai_lab.js) ---
  window.VitiFieldCore = {
    $,
    state,
    escapeHtml,
    showToast,
    apiFetchJson,
    buildAuthHeaders,
    openAuthModal,
    formatLatencyUs,
    formatBrl,
    formatIsoDateShort,
    switchWorkbenchTab,
  };

  // --- Bootstrap ---
  async function bootstrap() {
    registerServiceWorker();
    initMapEngine();
    if (new URLSearchParams(location.search).has("dev")) document.body.classList.add("show-api");
    bindEvents();
    renderAuthState();
    initSseStream();

    // 1. Health check Rust engine
    try {
      const { data: health } = await apiFetchJson("/api/v1/health");
      if (health && health.version) {
        $("engineVersion").textContent = `v${health.version}`;
      }
    } catch (_e) {
      $("engineVersion").textContent = "offline";
    }

    // 2. Properties & Parcels
    await loadProperties();
    try {
      await refreshParcels(null, true);
    } catch (err) {
      showToast(`Erro carregando parcelas: ${err.message}`);
    }
    updateCopilotParcelContextTag();

    // 3. Initial parallel loads
    await Promise.allSettled([
      loadAlerts(),
      loadLiveMeteo(),
      loadSeasonChill(2025, false),
      loadSatelliteScenes(state.selectedParcelId),
      loadFieldLogs(state.selectedParcelId),
      runEconomicsSimulation(),
      runOptimizer(),
      loadSprayWindows(state.selectedParcelId),
      loadSavedSprayPlans(state.selectedParcelId),
      loadEdgeNodes(),
      loadMcpToolsList(),
      loadAiProviders(false),
      loadCopilotHistory(),
    ]);
  }

  document.addEventListener("DOMContentLoaded", bootstrap);
})();
