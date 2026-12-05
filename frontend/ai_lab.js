/* ==========================================================================
   VitiField Pro v6.7 — Laboratório de IA (WebGIS)
   - Catálogo de modelos ML com nota de qualidade (/api/v1/ml/models)
   - Re-treino em lote em milissegundos (/api/v1/ml/models/retrain · JWT)
   - Upload de CSV histórico de safras (/api/v1/ml/import-history-csv · JWT)
   - Simulador What-If com curva de sensibilidade e tornado (/api/v1/ml/what-if)
   - Histórico de simulações (/api/v1/ml/what-if/runs)
   Usa a ponte window.VitiFieldCore exposta por app.js.
   ========================================================================== */

(function () {
  "use strict";

  const SLIDERS = [
    ["labWiTemp", "temperature_delta_c"],
    ["labWiHum", "humidity_delta_pct"],
    ["labWiRain", "rainfall_delta_pct"],
    ["labWiWet", "leaf_wetness_delta_h"],
    ["labWiSoil", "soil_moisture_delta_pct"],
    ["labWiChill", "chilling_hours_delta"],
    ["labWiNdvi", "ndvi_delta"],
    ["labWiDisease", "disease_severity_delta_pct"],
  ];

  const lab = {
    catalog: null,
    presets: [],
    lastResult: null,
    loaded: false,
    busy: false,
  };

  function core() {
    return window.VitiFieldCore || null;
  }

  function num(v, d = 2) {
    const n = Number(v);
    return Number.isFinite(n) ? n.toFixed(d) : "—";
  }

  function signed(v, d = 1, unit = "") {
    const n = Number(v);
    if (!Number.isFinite(n)) return "—";
    return `${n > 0 ? "+" : ""}${n.toFixed(d)}${unit}`;
  }

  function deltaClass(v) {
    const n = Number(v);
    if (!Number.isFinite(n) || Math.abs(n) < 1e-9) return "";
    return n > 0 ? "lab-delta-pos" : "lab-delta-neg";
  }

  // ------------------------------------------------------------------------
  // Catálogo
  // ------------------------------------------------------------------------

  function renderKpis(cat) {
    const c = core();
    const host = c.$("labKpiGrid");
    if (!host || !cat) return;
    const s = cat.summary || {};
    host.innerHTML = `
      <div class="kpi-card kpi-highlight"><span class="k-label">Modelos no catálogo</span><strong class="k-val mono">${s.total_models ?? 0}</strong></div>
      <div class="kpi-card"><span class="k-label">Nota A</span><strong class="k-val mono">${s.grade_a_count ?? 0} / ${s.total_models ?? 0}</strong></div>
      <div class="kpi-card"><span class="k-label">Melhor R² (5-fold)</span><strong class="k-val mono">${num(s.best_regression_r2, 4)}</strong></div>
      <div class="kpi-card"><span class="k-label">Macro ROC-AUC</span><strong class="k-val mono">${num(s.macro_classification_auc, 4)}</strong></div>
      <div class="kpi-card"><span class="k-label">Amostras de treino</span><strong class="k-val mono">${s.total_training_samples ?? 0}</strong></div>
      <div class="kpi-card"><span class="k-label">Tempo de treino</span><strong class="k-val mono">${num(s.total_train_ms, 2)} ms</strong></div>
    `;
    if (c.$("labCatalogBadge")) c.$("labCatalogBadge").textContent = `${s.trained_models ?? 0} modelos ativos`;
  }

  function renderCatalog(cat) {
    const c = core();
    const host = c.$("labModelCatalogGrid");
    if (!host || !cat) return;
    const models = Array.isArray(cat.models) ? cat.models : [];
    host.innerHTML = models
      .map((m) => {
        const metrics = (m.metrics || [])
          .slice(0, 4)
          .map((k) => `<span>${c.escapeHtml(k.label)}: <b class="mono">${num(k.value, k.value > 10 ? 1 : 4)}</b></span>`)
          .join("");
        const statusLbl = m.status === "em_producao" ? "em produção" : m.status === "fallback" ? "fallback" : "comparativo";
        return `
          <article class="lab-model-card ${m.status === "em_producao" ? "is-prod" : ""}">
            <div class="lab-model-head">
              <h5>${c.escapeHtml(m.task)}</h5>
              <span class="lab-grade g-${c.escapeHtml(m.quality_grade)}" title="${c.escapeHtml(m.quality_note)}">${c.escapeHtml(m.quality_grade)}</span>
            </div>
            <div class="lab-model-algo">${c.escapeHtml(m.algorithm)} · <span class="mono">${c.escapeHtml(statusLbl)}</span></div>
            <div class="lab-metric-row">${metrics}</div>
            <div class="lab-model-note">${c.escapeHtml(m.quality_note)}${m.sample_count ? ` · ${m.sample_count} amostras` : ""}</div>
          </article>`;
      })
      .join("");
    if (c.$("labCatalogMetaTag")) {
      c.$("labCatalogMetaTag").textContent = `gerado ${c.formatIsoDateShort(cat.generated_at)}`;
    }
  }

  function renderMetricsSvg(cat) {
    const c = core();
    const host = c.$("labMetricsSvg");
    if (!host || !cat) return;
    const rows = (cat.models || []).filter((m) => m.family !== "visao");
    if (!rows.length) {
      host.innerHTML = `<div class="muted-sm">Sem modelos treinados.</div>`;
      return;
    }
    const width = 460;
    const labelW = 170;
    const rowH = 24;
    const barW = width - labelW - 60;
    const height = rows.length * rowH + 14;
    const svg = rows
      .map((m, i) => {
        const y = 6 + i * rowH;
        const v = Math.max(0, Math.min(1, Number(m.primary_value) || 0));
        const color = m.family === "regressao" ? "#35a177" : "#d4922a";
        const lbl = String(m.key).replace(/_/g, " ");
        return `
          <text x="4" y="${y + 13}" fill="currentColor" font-size="10.5" opacity="0.88">${c.escapeHtml(lbl)}</text>
          <rect x="${labelW}" y="${y + 3}" width="${barW}" height="12" rx="3" fill="currentColor" opacity="0.08" />
          <rect x="${labelW}" y="${y + 3}" width="${(v * barW).toFixed(1)}" height="12" rx="3" fill="${color}" />
          <text x="${labelW + barW + 6}" y="${y + 13}" fill="currentColor" font-family="IBM Plex Mono, monospace" font-size="10.5" font-weight="600">${v.toFixed(3)}</text>`;
      })
      .join("");
    host.innerHTML = `<svg viewBox="0 0 ${width} ${height}" role="img" aria-label="Métrica principal por modelo">${svg}</svg>`;
  }

  function syncImportanceSelect(cat) {
    const c = core();
    const sel = c.$("labImportanceModelSelect");
    if (!sel || !cat) return;
    const prev = sel.value;
    const withFeatures = (cat.models || []).filter((m) => (m.top_features || []).length);
    const seen = new Set();
    sel.innerHTML = withFeatures
      .filter((m) => {
        const k = m.family === "regressao" ? "regressao" : m.key;
        if (seen.has(k)) return false;
        seen.add(k);
        return true;
      })
      .map((m) => `<option value="${c.escapeHtml(m.key)}">${c.escapeHtml(m.family === "regressao" ? "Produtividade (Ridge + GBDS)" : m.task.split("(")[0].trim())}</option>`)
      .join("");
    if (prev && [...sel.options].some((o) => o.value === prev)) sel.value = prev;
    renderImportanceSvg();
  }

  function renderImportanceSvg() {
    const c = core();
    const host = c.$("labImportanceSvg");
    const sel = c.$("labImportanceModelSelect");
    if (!host || !lab.catalog) return;
    const model = (lab.catalog.models || []).find((m) => m.key === (sel ? sel.value : ""));
    const rows = model ? model.top_features || [] : [];
    if (!rows.length) {
      host.innerHTML = `<div class="muted-sm">Sem dados de importância.</div>`;
      return;
    }
    const width = 460;
    const labelW = 200;
    const rowH = 24;
    const barW = width - labelW - 56;
    const max = Math.max(5, ...rows.map((r) => Number(r.value) || 0));
    const svg = rows
      .map((r, i) => {
        const y = 6 + i * rowH;
        const v = Number(r.value) || 0;
        const lbl = String(r.label).length > 32 ? `${String(r.label).slice(0, 31)}…` : String(r.label);
        return `
          <text x="4" y="${y + 13}" fill="currentColor" font-size="10.5" opacity="0.88">${c.escapeHtml(lbl)}</text>
          <rect x="${labelW}" y="${y + 3}" width="${barW}" height="12" rx="3" fill="currentColor" opacity="0.08" />
          <rect x="${labelW}" y="${y + 3}" width="${Math.max(3, (v / max) * barW).toFixed(1)}" height="12" rx="3" fill="#35a177" />
          <text x="${labelW + barW + 6}" y="${y + 13}" fill="currentColor" font-family="IBM Plex Mono, monospace" font-size="10.5" font-weight="600">${v.toFixed(1)}%</text>`;
      })
      .join("");
    host.innerHTML = `<svg viewBox="0 0 ${width} ${rows.length * rowH + 12}" role="img" aria-label="Importância de variáveis do modelo">${svg}</svg>`;
  }

  async function loadCatalog(showNotice) {
    const c = core();
    try {
      const { data } = await c.apiFetchJson("/api/v1/ml/models");
      lab.catalog = data;
      lab.presets = Array.isArray(data.presets) ? data.presets : [];
      renderKpis(data);
      renderCatalog(data);
      renderMetricsSvg(data);
      syncImportanceSelect(data);
      syncPresetSelect();
      if (showNotice) c.showToast("Catálogo de modelos ML atualizado.");
    } catch (err) {
      c.showToast(`Erro ao carregar catálogo de modelos: ${err.message}`);
    }
  }

  async function retrainAll() {
    const c = core();
    if (!c.state.auth || !c.state.auth.token) {
      c.showToast("Autentique como Admin ou Agrônomo (JWT) para re-treinar todos os modelos.");
      c.openAuthModal();
      return;
    }
    const btn = c.$("btnLabRetrainAll");
    if (btn) btn.disabled = true;
    try {
      const { data } = await c.apiFetchJson("/api/v1/ml/models/retrain", { method: "POST" });
      lab.catalog = data.catalog;
      renderKpis(data.catalog);
      renderCatalog(data.catalog);
      renderMetricsSvg(data.catalog);
      syncImportanceSelect(data.catalog);
      const t = data.timings_ms || {};
      c.showToast(`Modelos re-treinados em ${num(t.total_wall, 2)} ms (produtividade ${num(t.yield_engine, 2)} ms · doenças ${num(t.disease_engine, 2)} ms).`);
    } catch (err) {
      c.showToast(`Erro no re-treino em lote: ${err.message}`);
    } finally {
      if (btn) btn.disabled = false;
    }
  }

  async function uploadCsv() {
    const c = core();
    const input = c.$("labCsvFileInput");
    const box = c.$("labCsvResultBox");
    const file = input && input.files && input.files[0];
    if (!file) {
      c.showToast("Escolha um arquivo .csv de safras primeiro.");
      return;
    }
    if (!c.state.auth || !c.state.auth.token) {
      c.showToast("Autentique como Admin ou Agrônomo (JWT) para importar safras.");
      c.openAuthModal();
      return;
    }
    if (file.size > 2 * 1024 * 1024) {
      c.showToast("Arquivo maior que 2 MB: divida o histórico em partes.");
      return;
    }
    const btn = c.$("btnLabUploadCsv");
    if (btn) btn.disabled = true;
    try {
      const text = await file.text();
      const { data } = await c.apiFetchJson("/api/v1/ml/import-history-csv", {
        method: "POST",
        headers: { "Content-Type": "text/csv" },
        body: text,
      });
      const cv = (data.retrained_model || {}).cv_metrics || {};
      const rejected = (data.rejected_rows || [])
        .slice(0, 5)
        .map((r) => `<li>linha ${r.line_number}: ${c.escapeHtml(r.reason)}</li>`)
        .join("");
      if (box) {
        box.classList.remove("hidden");
        box.innerHTML = `
          <div class="admin-item-head">
            <span class="status-badge st-active mono">${data.imported_count} safras importadas (${data.rejected_count} rejeitadas)</span>
            <span class="mono muted-sm">${data.total_history_records} registros no histórico</span>
          </div>
          <p class="storage-meta-line mono">Re-treino 5-fold: R²=${num(cv.r2, 4)} · MAE=${num(cv.mae_t_ha, 2)} t/ha · RMSE=${num(cv.rmse_t_ha, 2)} t/ha · delimitador "${c.escapeHtml(data.delimiter_detected)}"</p>
          ${rejected ? `<ul class="lab-recs">${rejected}</ul>` : ""}`;
      }
      await loadCatalog(false);
      c.showToast(`CSV importado: ${data.imported_count} safras e modelo re-treinado.`);
    } catch (err) {
      if (box) {
        box.classList.remove("hidden");
        box.innerHTML = `<div class="muted-sm">Erro na importação: ${c.escapeHtml(err.message)}</div>`;
      }
      c.showToast(`Erro ao importar CSV: ${err.message}`);
    } finally {
      if (btn) btn.disabled = false;
    }
  }

  // ------------------------------------------------------------------------
  // Simulador What-If
  // ------------------------------------------------------------------------

  function syncParcelSelect() {
    const c = core();
    const sel = c.$("labWiParcel");
    if (!sel) return;
    const prev = sel.value;
    const parcels = Array.isArray(c.state.parcels) ? c.state.parcels : [];
    sel.innerHTML =
      `<option value="">Fazenda inteira</option>` +
      parcels.map((p) => `<option value="${c.escapeHtml(p.id)}">${c.escapeHtml(p.code || p.id)} · ${c.escapeHtml(p.cultivar || "")}</option>`).join("");
    if (prev && [...sel.options].some((o) => o.value === prev)) sel.value = prev;
  }

  function syncPresetSelect() {
    const c = core();
    const sel = c.$("labWiPreset");
    if (!sel || !lab.presets.length) return;
    const prev = sel.value || "baseline";
    sel.innerHTML = lab.presets
      .map((p) => `<option value="${c.escapeHtml(p.key)}" title="${c.escapeHtml(p.description)}">${c.escapeHtml(p.label)}</option>`)
      .join("");
    sel.value = [...sel.options].some((o) => o.value === prev) ? prev : "baseline";
  }

  function updateSliderLabel(input) {
    const out = document.querySelector(`[data-out="${input.id}"]`);
    if (!out) return;
    const v = Number(input.value);
    const unit = input.getAttribute("data-unit") || "";
    const digits = input.step && input.step.includes(".") ? input.step.split(".")[1].length : 0;
    out.textContent = `${v > 0 ? "+" : ""}${v.toFixed(digits)}${unit}`;
    out.classList.toggle("is-changed", Math.abs(v) > 1e-9);
  }

  function applyPresetToSliders(key) {
    const c = core();
    const p = lab.presets.find((x) => x.key === key);
    if (!p) return;
    SLIDERS.forEach(([id, field]) => {
      const el = c.$(id);
      if (el) {
        el.value = String(p.deltas[field] ?? 0);
        updateSliderLabel(el);
      }
    });
  }

  function resetSliders() {
    const c = core();
    SLIDERS.forEach(([id]) => {
      const el = c.$(id);
      if (el) {
        el.value = "0";
        updateSliderLabel(el);
      }
    });
    if (c.$("labWiPreset")) c.$("labWiPreset").value = "baseline";
  }

  function buildWhatIfPayload() {
    const c = core();
    const payload = {
      include_sensitivity: Boolean(c.$("labWiSensitivity") && c.$("labWiSensitivity").checked),
    };
    const pid = c.$("labWiParcel") ? c.$("labWiParcel").value : "";
    if (pid) payload.parcel_id = pid;
    // Envia os valores dos sliders explicitamente (o preset apenas os preenche)
    SLIDERS.forEach(([id, field]) => {
      const el = c.$(id);
      if (el) payload[field] = Number(el.value);
    });
    const preset = c.$("labWiPreset") ? c.$("labWiPreset").value : "";
    if (preset && preset !== "baseline") payload.preset = preset;
    return payload;
  }

  function renderWhatIfSummary(res) {
    const c = core();
    const host = c.$("labWhatIfSummary");
    if (!host) return;
    const f = res.farm || {};
    host.innerHTML = `
      <div class="kpi-card kpi-highlight"><span class="k-label">Δ Produção (${c.escapeHtml(res.scenario_label)})</span><strong class="k-val mono ${deltaClass(f.delta_pct)}">${signed(f.delta_pct, 1, "%")}</strong></div>
      <div class="kpi-card"><span class="k-label">Safra base → cenário</span><strong class="k-val mono">${num(f.baseline_total_tons, 1)} → ${num(f.scenario_total_tons, 1)} t</strong></div>
      <div class="kpi-card"><span class="k-label">Δ Receita (preço de referência)</span><strong class="k-val mono ${deltaClass(f.revenue_delta_brl)}">R$ ${c.formatBrl(f.revenue_delta_brl)}</strong></div>
      <div class="kpi-card"><span class="k-label">Novos alertas 72h</span><strong class="k-val mono">${f.new_alerts ?? 0} (−${f.removed_alerts ?? 0})</strong></div>
      <div class="kpi-card"><span class="k-label">Maior risco</span><strong class="k-val mono">${c.escapeHtml(f.highest_risk_parcel || "—")} ${num(f.highest_risk_pct, 1)}%</strong></div>
      <div class="kpi-card"><span class="k-label">Cálculo no servidor</span><strong class="k-val mono">${c.formatLatencyUs(res.compute_us)}</strong></div>
    `;
    if (c.$("labWhatIfMetaTag")) {
      c.$("labWhatIfMetaTag").textContent = `modelo R²=${num(res.models?.yield_cv_r2, 4)} · AUC=${num(res.models?.disease_macro_roc_auc, 4)}${res.run_id ? ` · simulação #${res.run_id}` : ""}`;
    }
  }

  function renderWhatIfParcels(res) {
    const c = core();
    const host = c.$("labWhatIfParcelsGrid");
    if (!host) return;
    host.innerHTML = (res.parcels || [])
      .map((p) => {
        const y = p.yield || {};
        const worstRisk = Math.max(...(p.disease || []).map((d) => Number(d.scenario_pct) || 0), 0);
        const cls = y.delta_pct <= -10 ? "is-down" : worstRisk >= 50 ? "is-warn" : "";
        const risks = (p.disease || [])
          .map(
            (d) => `
            <div class="lab-risk-row">
              <span>${c.escapeHtml(d.label)}</span>
              <div class="lab-risk-track" title="base ${num(d.baseline_pct, 1)}% → cenário ${num(d.scenario_pct, 1)}%">
                <i class="base" style="width:${Math.min(100, Number(d.baseline_pct) || 0)}%"></i>
                <i class="scen" style="width:${Math.min(100, Number(d.scenario_pct) || 0)}%"></i>
              </div>
              <span class="mono ${deltaClass(-d.delta_pp)}">${signed(d.delta_pp, 1, " pp")}</span>
            </div>`
          )
          .join("");
        const recs = (p.recommendations || []).slice(0, 3).map((r) => `<li>${c.escapeHtml(r)}</li>`).join("");
        return `
          <article class="lab-parcel-card ${cls}">
            <div class="admin-item-head">
              <strong>${c.escapeHtml(p.parcel_code || p.parcel_id || "Vetor")} · ${c.escapeHtml(p.cultivar)}</strong>
              <span class="mono ${deltaClass(y.delta_pct)}">${signed(y.delta_pct, 1, "%")}</span>
            </div>
            <div class="mono">${num(y.baseline_t_ha, 2)} → ${num(y.scenario_t_ha, 2)} t/ha · IC90 ${num(y.scenario_ci90_t_ha?.[0], 1)}–${num(y.scenario_ci90_t_ha?.[1], 1)} · ${c.escapeHtml(y.scenario_confidence || "")}</div>
            ${risks}
            ${(p.clamped_fields || []).length ? `<div class="muted-sm">Recortado ao limite físico: ${c.escapeHtml(p.clamped_fields.join(", "))}</div>` : ""}
            ${(p.domain_guarded || []).length ? `<div class="muted-sm">Limitado ao histórico de treino: ${p.domain_guarded.map((g) => `${c.escapeHtml(g.field)} ${num(g.requested, 1)}→${num(g.used, 1)}`).join(", ")}</div>` : ""}
            <ul class="lab-recs">${recs}</ul>
          </article>`;
      })
      .join("");
  }

  function renderSensitivitySvg(res) {
    const c = core();
    const host = c.$("labSensitivitySvg");
    if (!host) return;
    const p = (res.parcels || []).find((x) => (x.sensitivity || []).length);
    if (!p) {
      host.innerHTML = `<div class="muted-sm">Sensibilidade desativada nesta simulação.</div>`;
      return;
    }
    if (c.$("labSensitivityTitle")) {
      c.$("labSensitivityTitle").textContent = `Sensibilidade Térmica · ${p.parcel_code || p.parcel_id}`;
    }
    const pts = p.sensitivity;
    const W = 460;
    const H = 200;
    const L = 40;
    const R = 40;
    const T = 12;
    const B = 28;
    const xs = pts.map((s) => s.temperature_delta_c);
    const xMin = Math.min(...xs);
    const xMax = Math.max(...xs);
    const ys = pts.map((s) => s.yield_t_ha);
    const yMin = Math.min(...ys) * 0.95;
    const yMax = Math.max(...ys) * 1.05 || 1;
    const X = (v) => L + ((v - xMin) / Math.max(1e-9, xMax - xMin)) * (W - L - R);
    const Yy = (v) => T + (1 - (v - yMin) / Math.max(1e-9, yMax - yMin)) * (H - T - B);
    const Yp = (v) => T + (1 - v / 100) * (H - T - B);
    const line = (acc, color, dash) =>
      `<polyline fill="none" stroke="${color}" stroke-width="2" ${dash ? 'stroke-dasharray="4,3"' : ""} points="${pts.map((s) => `${X(s.temperature_delta_c).toFixed(1)},${acc(s).toFixed(1)}`).join(" ")}" />`;
    const ticks = pts
      .map((s) => `<text x="${X(s.temperature_delta_c).toFixed(1)}" y="${H - 10}" font-size="9.5" text-anchor="middle" fill="currentColor" opacity="0.7">${signed(s.temperature_delta_c, 0)}</text>`)
      .join("");
    host.innerHTML = `
      <svg viewBox="0 0 ${W} ${H}" role="img" aria-label="Curva de sensibilidade térmica">
        <line x1="${L}" y1="${H - B}" x2="${W - R}" y2="${H - B}" stroke="currentColor" opacity="0.2" />
        ${ticks}
        <text x="4" y="${T + 8}" font-size="9.5" fill="#35a177">${num(yMax, 1)} t/ha</text>
        <text x="4" y="${H - B}" font-size="9.5" fill="#35a177">${num(yMin, 1)}</text>
        <text x="${W - R + 4}" y="${T + 8}" font-size="9.5" fill="currentColor" opacity="0.7">100%</text>
        <text x="${W - R + 4}" y="${H - B}" font-size="9.5" fill="currentColor" opacity="0.7">0%</text>
        ${line((s) => Yy(s.yield_t_ha), "#35a177", false)}
        ${line((s) => Yp(s.mildio_pct), "#d4527d", true)}
        ${line((s) => Yp(s.sarna_pct), "#eab04e", true)}
        ${line((s) => Yp(s.deficit_hidrico_pct), "#6fa8dc", true)}
        <g font-size="9.5" fill="currentColor">
          <rect x="${L}" y="${T}" width="8" height="3" fill="#35a177" /><text x="${L + 11}" y="${T + 4}">t/ha</text>
          <rect x="${L + 48}" y="${T}" width="8" height="3" fill="#d4527d" /><text x="${L + 59}" y="${T + 4}">míldio</text>
          <rect x="${L + 104}" y="${T}" width="8" height="3" fill="#eab04e" /><text x="${L + 115}" y="${T + 4}">sarna</text>
          <rect x="${L + 154}" y="${T}" width="8" height="3" fill="#6fa8dc" /><text x="${L + 165}" y="${T + 4}">déficit</text>
        </g>
      </svg>`;
  }

  function renderTornadoSvg(res) {
    const c = core();
    const host = c.$("labTornadoSvg");
    if (!host) return;
    const p = (res.parcels || []).find((x) => (x.tornado || []).length);
    if (!p) {
      host.innerHTML = `<div class="muted-sm">Sensibilidade desativada nesta simulação.</div>`;
      return;
    }
    const center = Number(p.yield?.scenario_t_ha) || 0;
    const bars = p.tornado;
    const maxDev = Math.max(0.05, ...bars.map((b) => Math.max(Math.abs(b.yield_low_t_ha - center), Math.abs(b.yield_high_t_ha - center))));
    const W = 460;
    const labelW = 150;
    const rowH = 22;
    const mid = labelW + (W - labelW - 50) / 2;
    const half = (W - labelW - 50) / 2;
    const svg = bars
      .map((b, i) => {
        const y = 6 + i * rowH;
        const lo = b.yield_low_t_ha - center;
        const hi = b.yield_high_t_ha - center;
        const seg = (v, color) => {
          const w = (Math.abs(v) / maxDev) * half;
          const x = v < 0 ? mid - w : mid;
          return `<rect x="${x.toFixed(1)}" y="${y + 3}" width="${Math.max(1, w).toFixed(1)}" height="12" rx="2" fill="${color}" />`;
        };
        return `
          <text x="4" y="${y + 13}" font-size="10.2" fill="currentColor" opacity="0.88">${c.escapeHtml(b.label)} <tspan opacity="0.6">${c.escapeHtml(b.step_label)}</tspan></text>
          ${seg(lo, "#d4527d")}${seg(hi, "#35a177")}
          <text x="${W - 46}" y="${y + 13}" font-size="10" font-family="IBM Plex Mono, monospace" fill="currentColor">${num(b.yield_swing_t_ha, 2)}</text>`;
      })
      .join("");
    host.innerHTML = `<svg viewBox="0 0 ${W} ${bars.length * rowH + 12}" role="img" aria-label="Diagrama tornado de sensibilidade">
      <line x1="${mid}" y1="2" x2="${mid}" y2="${bars.length * rowH + 8}" stroke="currentColor" opacity="0.3" />${svg}</svg>`;
  }

  async function runWhatIf(ev) {
    if (ev) ev.preventDefault();
    const c = core();
    if (lab.busy) return;
    lab.busy = true;
    const btn = c.$("btnLabRunWhatIf");
    if (btn) btn.disabled = true;
    try {
      const { data } = await c.apiFetchJson("/api/v1/ml/what-if", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(buildWhatIfPayload()),
      });
      lab.lastResult = data;
      renderWhatIfSummary(data);
      renderWhatIfParcels(data);
      renderSensitivitySvg(data);
      renderTornadoSvg(data);
      loadRuns().catch(() => {});
    } catch (err) {
      c.showToast(`Erro na simulação What-If: ${err.message}`);
    } finally {
      lab.busy = false;
      if (btn) btn.disabled = false;
    }
  }

  async function loadRuns() {
    const c = core();
    const host = c.$("labWhatIfRunsList");
    if (!host) return;
    const { data } = await c.apiFetchJson("/api/v1/ml/what-if/runs?limit=12");
    if (c.$("labRunsCountTag")) c.$("labRunsCountTag").textContent = `${data.total_in_db} simulações gravadas`;
    const runs = data.runs || [];
    host.innerHTML = runs.length
      ? runs
          .map(
            (r) => `
        <div class="lab-run-row">
          <span><b>#${r.id}</b> ${c.escapeHtml(r.scenario_label)}</span>
          <span class="mono">${c.escapeHtml(r.parcel_scope)}</span>
          <span class="mono ${deltaClass(r.delta_pct)}">${signed(r.delta_pct, 1, "%")}</span>
          <span class="mono">${c.escapeHtml(r.highest_risk_parcel || "—")}</span>
          <span class="mono muted-sm">${c.formatIsoDateShort(r.created_at)}</span>
        </div>`
          )
          .join("")
      : `<div class="muted-sm">Nenhuma simulação gravada ainda.</div>`;
  }

  // ------------------------------------------------------------------------
  // Ciclo de vida
  // ------------------------------------------------------------------------

  function loadAll(showNotice) {
    syncParcelSelect();
    lab.loaded = true;
    return Promise.allSettled([loadCatalog(showNotice), loadRuns()]);
  }

  function bind() {
    const c = core();
    if (!c) return;
    if (c.$("btnLabRefresh")) c.$("btnLabRefresh").addEventListener("click", () => loadAll(true));
    if (c.$("btnLabRetrainAll")) c.$("btnLabRetrainAll").addEventListener("click", retrainAll);
    if (c.$("btnLabUploadCsv")) c.$("btnLabUploadCsv").addEventListener("click", uploadCsv);
    if (c.$("labCsvFileInput")) {
      c.$("labCsvFileInput").addEventListener("change", (e) => {
        const f = e.target.files && e.target.files[0];
        if (c.$("labCsvFileName")) c.$("labCsvFileName").textContent = f ? f.name : "Escolher .csv de safras";
      });
    }
    if (c.$("labImportanceModelSelect")) c.$("labImportanceModelSelect").addEventListener("change", renderImportanceSvg);
    if (c.$("labWhatIfForm")) c.$("labWhatIfForm").addEventListener("submit", runWhatIf);
    if (c.$("btnLabResetWhatIf")) c.$("btnLabResetWhatIf").addEventListener("click", resetSliders);
    if (c.$("labWiPreset")) c.$("labWiPreset").addEventListener("change", (e) => applyPresetToSliders(e.target.value));
    SLIDERS.forEach(([id]) => {
      const el = c.$(id);
      if (el) {
        el.addEventListener("input", () => updateSliderLabel(el));
        updateSliderLabel(el);
      }
    });

    document.addEventListener("vf:tab", (ev) => {
      if (ev.detail === "mllab") loadAll(false);
    });
    const attachSse = (es) => {
      if (!es || typeof es.addEventListener !== "function" || es.__vfLabBound) return;
      es.__vfLabBound = true;
      es.addEventListener("ml_models_retrained", () => {
        if (lab.loaded) loadCatalog(false);
      });
      es.addEventListener("ml_what_if_simulated", () => {
        if (lab.loaded) loadRuns().catch(() => {});
      });
    };
    // app.js pode ter aberto o SSE antes deste modulo: conecta ao existente e aos futuros
    attachSse(c.state.sseSource);
    document.addEventListener("vf:sse", (ev) => attachSse(ev.detail));
  }

  window.VitiFieldAiLab = { loadAll, runWhatIf, state: lab };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", bind);
  } else {
    bind();
  }
})();
