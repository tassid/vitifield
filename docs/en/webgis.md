---
title: WebGIS
parent: English
nav_order: 9
---

> Versão em português: [WebGIS](../pt-br/webgis.md)

# WebGIS (the map)

The WebGIS is the interface for growers and agronomists. It sits at the server root (`http://127.0.0.1:8080/`), is served by the binary itself from `frontend/` and works as an installable app (PWA): on a phone, use "Add to home screen". The interface text is in Portuguese; tab names are given below with a translation.

## Fixed areas

- **Parcel map**, with geometry, vigor (NDVI/NDRE) and alerts per parcel; filter by farm.
- **Spatial studio**: import parcels from GeoJSON (including Brazilian CAR files), KML (Google Earth) or WKT, with computed area and perimeter.
- **Parcel registration** (requires login).
- **Live alerts** received over SSE, without reloading the page.
- **Login** with the admin, agronomist or grower roles.

## The 12 tabs

| Tab | What it has |
|---|---|
| Clima & Alertas (weather & alerts) | Live weather with chill hours, Utah, degree days, frost, downy mildew and scab; alert center; temperature and rain series; seasonal chill and dormancy tracker per cultivar; CSV import from your own station |
| Copiloto IA (AI Copilot) | Chat with real-time answers, executed tools, evidence cards and sources (see [Copilot](copilot.md)) |
| Satélite STAC | Cloud-free Sentinel-2 scenes from the Copernicus Data Space and a helper script for Google Earth Engine |
| Visão IA (AI vision) | Photo analysis (ONNX/CoreML or fallback engine), cultivar-calibrated yield, Horsfall-Barratt severity, comparative history between parcels and detected boxes |
| ML Preditivo (predictive ML) | Cross-validated comparison of yield models, per-parcel prediction with 90% interval and explanation; 72 h disease classifier with per-target metrics and per-prediction factors |
| IA & Modelos ML (AI & ML models) | Model catalog and retraining; harvest CSV upload; what-if simulator; station anomalies and reliability; knowledge base (search and documents); local AI diagnostic |
| Otimizador (optimizer) | Operation schedule per team (First Fit + local search) |
| Calda & Deriva (tank mix & drift) | Spraying windows for the next 72 h in green, yellow and red; tank-mix, tank count and mixing-order calculator; saved plans |
| Hardware Edge | LoRaWAN nodes and gateways with signal and battery; 10-byte packet codec with radio and battery calculator; provisioning kit |
| MCP JSON-RPC | Playground to call the 44 MCP tools and see the response |
| Caderno & ROI (field log & ROI) | Field log with pre-harvest interval control; economics and return-on-investment simulator |
| Admin & Gov | Farms, per-station IoT keys, audit trail, SQLite/PostGIS storage and JSON export, security audit |

## Offline use

`sw.js` keeps the app and the latest data (farms, parcels, seasonal chill, 72 h windows, edge nodes) in the browser cache. Without a network the map opens with the most recent data; actions that write data need a connection.

## Themes

Dark cartographic theme and a light stone theme, switchable in the interface.

## Files

| File | Role |
|---|---|
| `index.html` | Tab and panel structure |
| `styles.css` | Styles and themes |
| `app.js` | Map, tabs, API calls, SSE and the `window.VitiFieldCore` bridge used by the modules |
| `ai_lab.js` | ML lab and what-if |
| `ai_anomaly.js` | Station reliability |
| `ai_rag.js` | Knowledge-base search and documents |
| `ai_status.js` | Local AI diagnostic |
| `sw.js` | Offline cache |
| `manifest.json`, `icon.svg` | Installation as an app |
