/* ==========================================================================
   VitiField Pro v6.8 — Anomalias IoT & Confiabilidade das Estações (WebGIS)
   - Análise somente leitura: GET /api/v1/ml/anomalies
   - Varredura persistida + alertas: POST /api/v1/ml/anomalies/scan (JWT admin/agrônomo)
   - Série da estação com anomalias marcadas (GET /api/v1/iot/readings)
   Usa a ponte window.VitiFieldCore exposta por app.js.
   ========================================================================== */

(function () {
  "use strict";

  const ano = { report: null, loaded: false, busy: false };

  const SEV_CLASS = { critica: "lab-sev-crit", alta: "lab-sev-high", media: "lab-sev-med", baixa: "lab-sev-low" };
  const SEV_TXT = { critica: "crítica", alta: "alta", media: "média", baixa: "baixa" };
  const LABEL_TXT = { confiavel: "Confiável", atencao: "Atenção", nao_confiavel: "Não confiável" };

  function core() {
    return window.VitiFieldCore || null;
  }

  function num(v, d = 1) {
    const n = Number(v);
    return Number.isFinite(n) ? n.toFixed(d) : "—";
  }

  function scoreColor(score) {
    if (score >= 90) return "var(--forest-bright)";
    if (score >= 70) return "var(--amber-bright)";
    return "var(--burgundy-bright)";
  }

  function gaugeSvg(score) {
    const r = 26;
    const circ = 2 * Math.PI * r;
    const frac = Math.max(0, Math.min(100, Number(score) || 0)) / 100;
    return `<svg viewBox="0 0 64 64" width="64" height="64" role="img" aria-label="Confiabilidade ${num(score, 0)} de 100">
      <circle cx="32" cy="32" r="${r}" fill="none" stroke="var(--border)" stroke-width="6"/>
      <circle cx="32" cy="32" r="${r}" fill="none" stroke="${scoreColor(score)}" stroke-width="6" stroke-linecap="round"
        stroke-dasharray="${(circ * frac).toFixed(2)} ${circ.toFixed(2)}" transform="rotate(-90 32 32)"/>
      <text x="32" y="37" text-anchor="middle" font-size="15" font-family="IBM Plex Mono, monospace" fill="var(--text)">${num(score, 0)}</text>
    </svg>`;
  }

  function syncParcelSelect() {
    const c = core();
    const sel = c.$("labAnoParcel");
    if (!sel || sel.options.length > 1) return;
    (c.state.parcels || []).forEach((p) => {
      const o = document.createElement("option");
      o.value = p.id;
      o.textContent = `${p.code || p.id} · ${p.name || ""}`;
      sel.appendChild(o);
    });
  }

  function queryString() {
    const c = core();
    const qs = new URLSearchParams();
    const pid = c.$("labAnoParcel") ? c.$("labAnoParcel").value : "";
    const hours = c.$("labAnoHours") ? c.$("labAnoHours").value : "168";
    const sev = c.$("labAnoSeverity") ? c.$("labAnoSeverity").value : "";
    if (pid) qs.set("parcel_id", pid);
    if (hours) qs.set("hours", hours);
    if (sev) qs.set("severity", sev);
    qs.set("limit", "300");
    return qs;
  }

  function renderKpis(rep) {
    const c = core();
    const host = c.$("labAnoKpis");
    if (!host) return;
    const s = rep.summary || {};
    const crit = (s.by_severity && s.by_severity.critica) || 0;
    host.innerHTML = `
      <div class="kpi-card kpi-highlight"><span class="k-label">Confiabilidade média</span><strong class="k-val mono" style="color:${scoreColor(s.mean_reliability)}">${num(s.mean_reliability, 1)}</strong></div>
      <div class="kpi-card"><span class="k-label">Estações</span><strong class="k-val mono">${s.stations ?? 0}</strong></div>
      <div class="kpi-card"><span class="k-label">Leituras analisadas</span><strong class="k-val mono">${s.readings_analyzed ?? 0}</strong></div>
      <div class="kpi-card"><span class="k-label">Anomalias</span><strong class="k-val mono">${s.anomalies_total ?? 0}</strong></div>
      <div class="kpi-card"><span class="k-label">Críticas</span><strong class="k-val mono">${crit}</strong></div>
      <div class="kpi-card"><span class="k-label">Não confiáveis</span><strong class="k-val mono">${s.stations_unreliable ?? 0}</strong></div>
    `;
    const tag = c.$("labAnoTag");
    if (tag) {
      const last = rep.last_scan;
      tag.textContent = last
        ? `última varredura #${last.id} · ${c.formatIsoDateShort(last.created_at)}`
        : "análise atual";
    }
  }

  function renderStations(rep) {
    const c = core();
    const host = c.$("labAnoStations");
    if (!host) return;
    const stations = rep.stations || [];
    if (!stations.length) {
      host.innerHTML = `<div class="muted-sm">Nenhuma leitura de sensor no período selecionado.</div>`;
      return;
    }
    host.innerHTML = stations
      .map((s) => {
        const vars = (s.variables || [])
          .filter((v) => v.variable !== "leaf_wetness_hours" && v.variable !== "precipitation_mm")
          .map(
            (v) => `<span class="lab-ano-var lab-ano-var-${c.escapeHtml(v.status)}" title="mediana ${num(v.median, 2)} · MAD ${num(v.mad, 3)}${v.drift_per_day != null ? ` · deriva ${num(v.drift_per_day, 2)}/dia` : ""}">${c.escapeHtml(v.label)}</span>`
          )
          .join("");
        const notes = (s.notes || []).map((n) => `<div class="muted-sm">${c.escapeHtml(n)}</div>`).join("");
        return `
        <button type="button" class="lab-ano-station" data-station="${c.escapeHtml(s.station_id)}">
          ${gaugeSvg(s.reliability_score)}
          <div class="lab-ano-station-body">
            <div class="lab-ano-station-head">
              <b>${c.escapeHtml(s.parcel_id)}</b>
              <span class="lab-ano-label lab-ano-label-${c.escapeHtml(s.reliability_label)}">${LABEL_TXT[s.reliability_label] || c.escapeHtml(s.reliability_label)}</span>
            </div>
            <div class="mono muted-sm">${c.escapeHtml(s.source)}</div>
            <div class="mono muted-sm">${s.readings} leituras · ${num(s.completeness_pct, 0)}% completas · ${s.anomalies} anomalias</div>
            <div class="lab-ano-vars">${vars}</div>
            ${notes}
          </div>
        </button>`;
      })
      .join("");
    host.querySelectorAll(".lab-ano-station").forEach((el) => {
      el.addEventListener("click", () => {
        const sel = c.$("labAnoStationSel");
        if (sel) sel.value = el.dataset.station;
        renderSeries().catch(() => {});
      });
    });
  }

  function syncStationSelect(rep) {
    const c = core();
    const sel = c.$("labAnoStationSel");
    if (!sel) return;
    const prev = sel.value;
    const stations = (rep.stations || []).filter((s) => s.readings >= 2);
    sel.innerHTML = stations
      .map((s) => `<option value="${c.escapeHtml(s.station_id)}">${c.escapeHtml(s.station_id)} (${num(s.reliability_score, 0)})</option>`)
      .join("");
    if (prev && stations.some((s) => s.station_id === prev)) sel.value = prev;
  }

  function renderList(rep) {
    const c = core();
    const host = c.$("labAnoList");
    if (!host) return;
    const list = rep.anomalies || [];
    host.innerHTML = list.length
      ? list
          .slice(0, 60)
          .map(
            (a) => `
        <div class="lab-ano-row">
          <span class="lab-sev ${SEV_CLASS[a.severity] || ""}">${c.escapeHtml(SEV_TXT[a.severity] || a.severity)}</span>
          <span><b>${c.escapeHtml(a.kind_label)}</b> · ${c.escapeHtml(a.variable_label)}<br><span class="muted-sm">${c.escapeHtml(a.message)}</span></span>
          <span class="mono">${c.escapeHtml(a.station_id)}</span>
          <span class="mono muted-sm">${c.formatIsoDateShort(a.recorded_at)}</span>
        </div>`
          )
          .join("")
      : `<div class="muted-sm">Nenhuma anomalia nas séries analisadas.</div>`;
  }

  async function renderSeries() {
    const c = core();
    const host = c.$("labAnoSeriesSvg");
    const sel = c.$("labAnoStationSel");
    const varSel = c.$("labAnoVarSel");
    if (!host || !sel || !sel.value || !ano.report) return;
    const station = (ano.report.stations || []).find((s) => s.station_id === sel.value);
    if (!station) return;
    const variable = varSel ? varSel.value : "temperature_c";
    const { data } = await c.apiFetchJson(`/api/v1/iot/readings?parcel_id=${encodeURIComponent(station.parcel_id)}&limit=500`);
    const rows = (Array.isArray(data) ? data : data.readings || data.items || [])
      .filter((r) => r.source === station.source)
      .map((r) => ({ t: Date.parse(r.recorded_at), v: Number(r[variable]), at: r.recorded_at }))
      .filter((r) => Number.isFinite(r.t) && Number.isFinite(r.v))
      .sort((a, b) => a.t - b.t);
    const t0 = Date.parse(station.first_at);
    const series = rows.filter((r) => !Number.isFinite(t0) || r.t >= t0);
    if (series.length < 2) {
      host.innerHTML = `<div class="muted-sm">Série insuficiente para ${c.escapeHtml(station.station_id)}.</div>`;
      return;
    }
    const marks = (ano.report.anomalies || []).filter((a) => a.station_id === station.station_id && a.variable === variable);
    const W = 640, H = 200, L = 44, R = 12, T = 12, B = 26;
    const tmin = series[0].t, tmax = series[series.length - 1].t;
    let vmin = Math.min(...series.map((r) => r.v)), vmax = Math.max(...series.map((r) => r.v));
    if (vmax - vmin < 1e-6) { vmin -= 1; vmax += 1; }
    const pad = (vmax - vmin) * 0.08;
    vmin -= pad; vmax += pad;
    const x = (t) => L + ((t - tmin) / Math.max(1, tmax - tmin)) * (W - L - R);
    const y = (v) => T + (1 - (v - vmin) / (vmax - vmin)) * (H - T - B);
    const path = series.map((r, i) => `${i ? "L" : "M"}${x(r.t).toFixed(1)},${y(r.v).toFixed(1)}`).join(" ");
    const grid = [0, 0.25, 0.5, 0.75, 1]
      .map((f) => {
        const v = vmin + f * (vmax - vmin);
        return `<line x1="${L}" x2="${W - R}" y1="${y(v).toFixed(1)}" y2="${y(v).toFixed(1)}" stroke="var(--border)" stroke-width="0.6"/>
          <text x="${L - 6}" y="${(y(v) + 3).toFixed(1)}" text-anchor="end" font-size="9" fill="var(--text-muted)">${v.toFixed(1)}</text>`;
      })
      .join("");
    const markSvg = marks
      .map((a) => {
        const ta = Date.parse(a.recorded_at);
        const te = a.end_at ? Date.parse(a.end_at) : NaN;
        const color = a.severity === "critica" || a.severity === "alta" ? "var(--burgundy-bright)" : "var(--amber-bright)";
        if (Number.isFinite(te) && te > ta) {
          return `<rect x="${x(ta).toFixed(1)}" y="${T}" width="${Math.max(2, x(te) - x(ta)).toFixed(1)}" height="${H - T - B}" fill="${color}" opacity="0.14"><title>${c.escapeHtml(a.kind_label)}: ${c.escapeHtml(a.message)}</title></rect>`;
        }
        const near = series.reduce((best, r) => (Math.abs(r.t - ta) < Math.abs(best.t - ta) ? r : best), series[0]);
        return `<circle cx="${x(near.t).toFixed(1)}" cy="${y(near.v).toFixed(1)}" r="5" fill="none" stroke="${color}" stroke-width="2"><title>${c.escapeHtml(a.kind_label)}: ${c.escapeHtml(a.message)}</title></circle>`;
      })
      .join("");
    const v0 = (station.variables || []).find((v) => v.variable === variable);
    const titleEl = c.$("labAnoSeriesTitle");
    if (titleEl) titleEl.textContent = `${station.station_id} · ${v0 ? v0.label : variable} · ${marks.length} anomalia(s)`;
    host.innerHTML = `<svg viewBox="0 0 ${W} ${H}" class="vision-svg" role="img" aria-label="Série temporal com anomalias">
      ${grid}
      <path d="${path}" fill="none" stroke="var(--forest-bright)" stroke-width="1.6"/>
      ${markSvg}
      <text x="${L}" y="${H - 8}" font-size="9" fill="var(--text-muted)">${c.escapeHtml(c.formatIsoDateShort(series[0].at))}</text>
      <text x="${W - R}" y="${H - 8}" text-anchor="end" font-size="9" fill="var(--text-muted)">${c.escapeHtml(c.formatIsoDateShort(series[series.length - 1].at))}</text>
    </svg>`;
  }

  function renderAll(rep) {
    ano.report = rep;
    renderKpis(rep);
    renderStations(rep);
    syncStationSelect(rep);
    renderList(rep);
    renderSeries().catch(() => {});
  }

  async function analyze(showNotice) {
    const c = core();
    syncParcelSelect();
    try {
      const { data } = await c.apiFetchJson(`/api/v1/ml/anomalies?${queryString().toString()}`);
      ano.loaded = true;
      renderAll(data);
      if (showNotice) c.showToast(`Análise concluída: ${data.summary.anomalies_total} anomalia(s) em ${data.summary.stations} estação(ões).`, "success");
    } catch (e) {
      c.showToast(`Falha na análise de anomalias: ${e.message || e}`, "error");
    }
  }

  async function scan() {
    const c = core();
    if (ano.busy) return;
    if (!c.state.auth || !c.state.auth.token) {
      c.showToast("Entre como administrador ou agrônomo para gravar a varredura e gerar alertas.", "warning");
      c.openAuthModal();
      return;
    }
    ano.busy = true;
    const btn = c.$("btnLabAnoScan");
    if (btn) btn.disabled = true;
    try {
      const qs = queryString();
      const body = { hours: Number(qs.get("hours") || 168) };
      if (qs.get("parcel_id")) body.parcel_id = qs.get("parcel_id");
      const { data } = await c.apiFetchJson("/api/v1/ml/anomalies/scan", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(body),
      });
      c.showToast(`Varredura #${data.scan_id} gravada: ${data.summary.anomalies_total} anomalia(s), ${data.alerts_created} alerta(s) novo(s).`, "success");
      await analyze(false);
    } catch (e) {
      c.showToast(`Varredura recusada: ${e.message || e}`, "error");
    } finally {
      ano.busy = false;
      if (btn) btn.disabled = false;
    }
  }

  function bind() {
    const c = core();
    if (!c) return;
    if (c.$("btnLabAnoRefresh")) c.$("btnLabAnoRefresh").addEventListener("click", () => analyze(true));
    if (c.$("btnLabAnoScan")) c.$("btnLabAnoScan").addEventListener("click", scan);
    ["labAnoParcel", "labAnoHours", "labAnoSeverity"].forEach((id) => {
      if (c.$(id)) c.$(id).addEventListener("change", () => analyze(false));
    });
    if (c.$("labAnoStationSel")) c.$("labAnoStationSel").addEventListener("change", () => renderSeries().catch(() => {}));
    if (c.$("labAnoVarSel")) c.$("labAnoVarSel").addEventListener("change", () => renderSeries().catch(() => {}));
    document.addEventListener("vf:tab", (ev) => {
      if (ev.detail === "mllab") analyze(false);
    });
    const attachSse = (es) => {
      if (!es || typeof es.addEventListener !== "function" || es.__vfAnoBound) return;
      es.__vfAnoBound = true;
      es.addEventListener("ml_anomalies_detected", () => {
        if (ano.loaded) analyze(false);
      });
    };
    attachSse(c.state.sseSource);
    document.addEventListener("vf:sse", (ev) => attachSse(ev.detail));
  }

  window.VitiFieldAnomalies = { analyze, scan, state: ano };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", bind);
  } else {
    bind();
  }
})();
