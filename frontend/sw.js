/* ==========================================================================
   VitiField Pro v6.11 — Service Worker PWA (Offline no Vinhedo / Pomar)
   - Cache-first para casca estática (/, /styles.css, /app.js, /ai_lab.js, /ai_anomaly.js, /ai_rag.js, /ai_status.js, /manifest.json, /icon.svg)
   - Network-first com fallback em cache para /api/v1/properties, /api/v1/parcels, /api/v1/meteo/season-chill, /api/v1/spray/windows, /api/v1/iot/edge/nodes, /api/v1/vision/history e /api/v1/ml/what-if/presets (presets do Laboratório de IA)
   - Nunca intercepta ou armazena em cache /api/v1/events/stream (SSE), /metrics, /api/v1/copilot/*, /api/v1/ai/*, /api/v1/vision/onnx/*, /api/v1/ml/* ou /api/v1/admin/*
   ========================================================================== */

"use strict";

const STATIC_CACHE = "vitifield-shell-v6.11";
const DATA_CACHE = "vitifield-data-v6.11";
const STATIC_ASSETS = [
  "/",
  "/index.html",
  "/styles.css",
  "/app.js",
  "/ai_lab.js",
  "/ai_anomaly.js",
  "/ai_rag.js",
  "/ai_status.js",
  "/manifest.json",
  "/icon.svg",
];

self.addEventListener("install", (event) => {
  event.waitUntil(
    caches
      .open(STATIC_CACHE)
      .then((cache) => cache.addAll(STATIC_ASSETS))
      .then(() => self.skipWaiting())
  );
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) =>
        Promise.all(
          keys
            .filter((k) => k !== STATIC_CACHE && k !== DATA_CACHE)
            .map((k) => caches.delete(k))
        )
      )
      .then(() => self.clients.claim())
  );
});

self.addEventListener("fetch", (event) => {
  const req = event.request;
  if (req.method !== "GET") return;

  const url = new URL(req.url);
  if (url.origin !== self.location.origin) return;

  // Presets do simulador What-If sao estaveis: network-first com cache para uso offline no campo
  const OFFLINE_ML_PATHS = ["/api/v1/ml/what-if/presets"];

  // Nunca interceptar stream SSE, métricas Prometheus ou rotas ao vivo do Copiloto IA
  if (
    url.pathname === "/api/v1/events/stream" ||
    url.pathname === "/metrics" ||
    url.pathname.startsWith("/api/v1/copilot/") ||
    url.pathname.startsWith("/api/v1/ai/") ||
    url.pathname.startsWith("/api/v1/vision/onnx/") ||
    (url.pathname.startsWith("/api/v1/ml/") && !OFFLINE_ML_PATHS.includes(url.pathname))
  ) {
    return;
  }

  // Network-first com fallback em cache para propriedades, parcelas e frio sazonal (uso offline no campo)
  if (
    url.pathname === "/api/v1/properties" ||
    url.pathname === "/api/v1/parcels" ||
    url.pathname === "/api/v1/meteo/season-chill" ||
    url.pathname === "/api/v1/spray/windows" ||
    url.pathname === "/api/v1/iot/edge/nodes" ||
    url.pathname === "/api/v1/vision/history" ||
    OFFLINE_ML_PATHS.includes(url.pathname)
  ) {
    event.respondWith(
      fetch(req)
        .then((networkResp) => {
          if (networkResp && networkResp.ok) {
            const copy = networkResp.clone();
            caches.open(DATA_CACHE).then((cache) => cache.put(req, copy)).catch(() => {});
          }
          return networkResp;
        })
        .catch(() =>
          caches.match(req).then(
            (cached) =>
              cached ||
              new Response("[]", {
                status: 200,
                headers: { "Content-Type": "application/json", "X-VitiField-Offline": "true" },
              })
          )
        )
    );
    return;
  }

  // Cache-first para casca estática do PWA
  if (STATIC_ASSETS.includes(url.pathname)) {
    event.respondWith(
      caches.match(req).then((cached) => {
        if (cached) {
          fetch(req)
            .then((fresh) => {
              if (fresh && fresh.ok) {
                caches.open(STATIC_CACHE).then((cache) => cache.put(req, fresh)).catch(() => {});
              }
            })
            .catch(() => {});
          return cached;
        }
        return fetch(req).then((networkResp) => {
          if (networkResp && networkResp.ok) {
            const copy = networkResp.clone();
            caches.open(STATIC_CACHE).then((cache) => cache.put(req, copy)).catch(() => {});
          }
          return networkResp;
        });
      })
    );
  }
});
