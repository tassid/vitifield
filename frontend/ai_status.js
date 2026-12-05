/* ==========================================================================
   VitiField Pro v6.10 — Diagnóstico da IA Local (GET /api/v1/ai/status)
   Plataforma Apple Silicon, Ollama e modelos baixados, ONNX/CoreML, ML, RAG e sensores.
   Usa a ponte window.VitiFieldCore exposta por app.js.
   ========================================================================== */

(function () {
  "use strict";

  const st = { loaded: false, busy: false, last: null };

  function core() {
    return window.VitiFieldCore || null;
  }

  function color(score) {
    if (score >= 90) return "var(--forest-bright)";
    if (score >= 60) return "var(--amber-bright)";
    return "var(--burgundy-bright)";
  }

  function gauge(score, level) {
    const r = 40;
    const circ = 2 * Math.PI * r;
    const frac = Math.max(0, Math.min(100, Number(score) || 0)) / 100;
    return `<svg viewBox="0 0 100 100" width="110" height="110" role="img" aria-label="Prontidão ${score} de 100">
      <circle cx="50" cy="50" r="${r}" fill="none" stroke="var(--border)" stroke-width="9"/>
      <circle cx="50" cy="50" r="${r}" fill="none" stroke="${color(score)}" stroke-width="9" stroke-linecap="round"
        stroke-dasharray="${(circ * frac).toFixed(2)} ${circ.toFixed(2)}" transform="rotate(-90 50 50)"/>
      <text x="50" y="52" text-anchor="middle" font-size="22" font-family="JetBrains Mono, monospace" fill="var(--text)">${Math.round(score)}</text>
      <text x="50" y="68" text-anchor="middle" font-size="9" fill="var(--text-muted)">${level}</text>
    </svg>`;
  }

  function render(data) {
    const c = core();
    const rd = data.readiness || {};
    const pf = data.platform || {};
    if (c.$("labAiStatusGauge")) c.$("labAiStatusGauge").innerHTML = gauge(rd.score || 0, rd.level || "");
    if (c.$("labAiStatusTag")) {
      c.$("labAiStatusTag").textContent = `${pf.os}/${pf.arch}${pf.apple_silicon ? " · Apple Silicon" : ""} · ${pf.cpu_threads} threads · ${(data.compute_us / 1000).toFixed(1)} ms`;
    }
    const checks = rd.checks || [];
    if (c.$("labAiStatusChecks")) {
      c.$("labAiStatusChecks").innerHTML = checks
        .map(
          (k) => `
        <div class="lab-ais-check ${k.ok ? "is-ok" : "is-pending"}">
          <span class="lab-ais-dot" aria-hidden="true"></span>
          <span><b>${c.escapeHtml(k.label)}</b> <span class="muted-sm">· ${c.escapeHtml(k.detail)}</span>
          ${k.ok ? "" : `<br><span class="lab-ais-fix">${c.escapeHtml(k.fix)}</span>`}</span>
        </div>`
        )
        .join("");
    }
    const llm = data.llm || {};
    const installed = (llm.ollama && llm.ollama.installed_models) || [];
    const rec = (llm.recommended_models || []).map((m) => `${m.model} (≥${m.min_unified_memory_gb} GB)`).join(" · ");
    if (c.$("labAiStatusModels")) {
      c.$("labAiStatusModels").innerHTML = `Copiloto em modo <b>${c.escapeHtml(llm.copilot_mode || "?")}</b> · modelo configurado <span class="mono">${c.escapeHtml((llm.ollama && llm.ollama.configured_model) || "")}</span> · baixados: ${installed.length ? installed.map((m) => `<span class="mono">${c.escapeHtml(m)}</span>`).join(", ") : "nenhum"}<br>Recomendados por memória unificada: ${c.escapeHtml(rec)}`;
    }
  }

  async function load(probe) {
    const c = core();
    if (st.busy) return;
    st.busy = true;
    const btn = c.$("btnLabAiStatus");
    if (btn) btn.disabled = true;
    try {
      const { data } = await c.apiFetchJson(`/api/v1/ai/status?probe=${probe ? "true" : "false"}`);
      st.last = data;
      st.loaded = true;
      render(data);
    } catch (e) {
      c.showToast(`Diagnóstico da IA indisponível: ${e.message || e}`);
    } finally {
      st.busy = false;
      if (btn) btn.disabled = false;
    }
  }

  function bind() {
    const c = core();
    if (!c) return;
    if (c.$("btnLabAiStatus")) c.$("btnLabAiStatus").addEventListener("click", () => load(true));
    document.addEventListener("vf:tab", (ev) => {
      if (ev.detail === "mllab" && !st.loaded) load(true);
    });
  }

  window.VitiFieldAiStatus = { load, state: st };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", bind);
  } else {
    bind();
  }
})();
