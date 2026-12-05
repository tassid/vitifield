/* ==========================================================================
   VitiField Pro v6.9 — RAG Agronômico Local (BM25) no WebGIS
   - Busca: POST /api/v1/rag/search (base técnica + registros vivos + documentos)
   - Índice: GET /api/v1/rag/index
   - Documentos: GET/POST /api/v1/rag/documents · DELETE /api/v1/rag/documents/{id} (admin)
   Usa a ponte window.VitiFieldCore exposta por app.js.
   ========================================================================== */

(function () {
  "use strict";

  const rag = { loaded: false, busy: false };
  const SOURCE_TXT = { base: "Base técnica", fazenda: "Fazenda", documento: "Documento" };

  function core() {
    return window.VitiFieldCore || null;
  }

  function fold(s) {
    return String(s || "")
      .normalize("NFD")
      .replace(/[̀-ͯ]/g, "")
      .toLowerCase();
  }

  /** Destaca no trecho as palavras cujo radical coincide com os termos casados pelo BM25. */
  function highlight(c, text, terms) {
    const safe = c.escapeHtml(text || "");
    if (!Array.isArray(terms) || !terms.length) return safe;
    return safe.replace(/[\p{L}\p{N}]+/gu, (w) => {
      const f = fold(w);
      return terms.some((t) => t.length >= 3 && f.startsWith(t)) ? `<mark class="lab-rag-mark">${w}</mark>` : w;
    });
  }

  async function loadIndex() {
    const c = core();
    try {
      const { data } = await c.apiFetchJson("/api/v1/rag/index");
      const ix = data.index || {};
      const bs = ix.by_source || {};
      const tag = c.$("labRagIndexTag");
      if (tag) {
        tag.textContent = `${ix.documents} docs (${bs.base || 0} base · ${bs.fazenda || 0} fazenda · ${bs.documento || 0} seus) · ${ix.chunks} fragmentos · ${ix.vocabulary} termos · índice ${(ix.built_us / 1000).toFixed(2)} ms`;
      }
    } catch (_) {
      /* silencioso: painel continua utilizável */
    }
  }

  async function search(ev) {
    if (ev) ev.preventDefault();
    const c = core();
    const q = (c.$("labRagQuery") || {}).value || "";
    if (q.trim().length < 2) {
      c.showToast("Digite uma pergunta com pelo menos 2 caracteres.");
      return;
    }
    const body = { query: q.trim(), top_k: 6 };
    const crop = (c.$("labRagCrop") || {}).value;
    const src = (c.$("labRagSource") || {}).value;
    if (crop) body.crop = crop;
    if (src) body.sources = [src];
    const host = c.$("labRagResults");
    try {
      const { data } = await c.apiFetchJson("/api/v1/rag/search", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(body),
      });
      const res = data.results || [];
      if (!host) return;
      host.innerHTML = res.length
        ? `<div class="muted-sm mono">${res.length} resultado(s) · busca ${data.search_us} µs · termos: ${c.escapeHtml((data.query_terms || []).join(", "))}</div>` +
          res
            .map(
              (h) => `
          <article class="lab-rag-hit">
            <header>
              <span class="mono lab-rag-rank">[${h.rank}]</span>
              <b>${c.escapeHtml(h.title)}</b>
              <span class="lab-rag-src lab-rag-src-${c.escapeHtml(h.source_type)}">${SOURCE_TXT[h.source_type] || c.escapeHtml(h.source_type)}</span>
              <span class="mono muted-sm">BM25 ${Number(h.score).toFixed(2)}</span>
            </header>
            <p>${highlight(c, h.snippet, h.matched_terms)}</p>
            <footer class="muted-sm">${c.escapeHtml(h.source_label)}${h.parcel_id ? ` · talhão ${c.escapeHtml(h.parcel_id)}` : ""}</footer>
          </article>`
            )
            .join("")
        : `<div class="muted-sm">Nenhum trecho relevante. Tente outros termos ou adicione um documento.</div>`;
    } catch (e) {
      c.showToast(`Busca RAG falhou: ${e.message || e}`);
    }
  }

  async function loadDocs() {
    const c = core();
    const host = c.$("labRagDocList");
    if (!host) return;
    try {
      const { data } = await c.apiFetchJson("/api/v1/rag/documents?limit=30");
      const docs = data.documents || [];
      const isAdmin = c.state.auth && c.state.auth.user && c.state.auth.user.role === "admin";
      host.innerHTML = docs.length
        ? docs
            .map(
              (d) => `
          <div class="lab-run-row">
            <span><b>#${d.id}</b> ${c.escapeHtml(d.title)}</span>
            <span class="mono">${c.escapeHtml(d.crop)} · ${d.chunks} frag.</span>
            <span class="mono muted-sm">${c.escapeHtml(d.created_by)}</span>
            <span class="mono muted-sm">${c.formatIsoDateShort(d.created_at)}</span>
            ${isAdmin ? `<button type="button" class="btn-secondary lab-rag-del" data-id="${d.id}">Remover</button>` : ""}
          </div>`
            )
            .join("")
        : `<div class="muted-sm">Nenhum documento próprio indexado ainda.</div>`;
      host.querySelectorAll(".lab-rag-del").forEach((b) =>
        b.addEventListener("click", () => removeDoc(Number(b.dataset.id)))
      );
    } catch (_) {
      host.innerHTML = `<div class="muted-sm">Não foi possível listar os documentos.</div>`;
    }
  }

  async function addDoc(ev) {
    ev.preventDefault();
    const c = core();
    if (!c.state.auth || !c.state.auth.token) {
      c.showToast("Entre como admin ou agrônomo para indexar documentos.");
      c.openAuthModal();
      return;
    }
    if (rag.busy) return;
    rag.busy = true;
    try {
      const body = {
        title: c.$("labRagDocTitle").value.trim(),
        body: c.$("labRagDocBody").value.trim(),
        crop: c.$("labRagDocCrop").value,
        tags: c.$("labRagDocTags").value.trim(),
        source: "WebGIS",
      };
      const { data } = await c.apiFetchJson("/api/v1/rag/documents", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(body),
      });
      c.showToast(`Documento #${data.id} indexado em ${data.chunks} fragmento(s).`);
      c.$("labRagDocForm").reset();
      await Promise.allSettled([loadDocs(), loadIndex()]);
    } catch (e) {
      c.showToast(`Documento recusado: ${e.message || e}`);
    } finally {
      rag.busy = false;
    }
  }

  async function removeDoc(id) {
    const c = core();
    if (!window.confirm(`Remover o documento #${id} da base de conhecimento?`)) return;
    try {
      await c.apiFetchJson(`/api/v1/rag/documents/${id}`, { method: "DELETE" });
      c.showToast(`Documento #${id} removido do índice.`);
      await Promise.allSettled([loadDocs(), loadIndex()]);
    } catch (e) {
      c.showToast(`Remoção recusada: ${e.message || e}`);
    }
  }

  function loadAll() {
    rag.loaded = true;
    return Promise.allSettled([loadIndex(), loadDocs()]);
  }

  function bind() {
    const c = core();
    if (!c) return;
    if (c.$("labRagForm")) c.$("labRagForm").addEventListener("submit", search);
    if (c.$("labRagDocForm")) c.$("labRagDocForm").addEventListener("submit", addDoc);
    document.addEventListener("vf:tab", (ev) => {
      if (ev.detail === "mllab") loadAll();
    });
    const attachSse = (es) => {
      if (!es || typeof es.addEventListener !== "function" || es.__vfRagBound) return;
      es.__vfRagBound = true;
      es.addEventListener("rag_document_added", () => {
        if (rag.loaded) loadAll();
      });
    };
    attachSse(c.state.sseSource);
    document.addEventListener("vf:sse", (ev) => attachSse(ev.detail));
  }

  window.VitiFieldRag = { search, loadAll, state: rag };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", bind);
  } else {
    bind();
  }
})();
