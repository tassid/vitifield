//! Sprint AI-11 (v6.11.0): Suite Cientifica de Verificacao da IA do VitiField Pro.
//!
//! Cada teste confronta um motor com uma verdade matematica conhecida (gabarito analitico ou
//! dado sintetico com falha injetada), em vez de apenas checar que "responde 200":
//! 1. Regressao: R² = 1 para predicao perfeita, R² = 0 para a media, MAE/RMSE exatos e o
//!    modelo de produtividade treinado com R² validado em 5 dobras acima de 0,95.
//! 2. Classificacao: ROC-AUC calculada a mao (0,75), separacao perfeita (1), inversa (0),
//!    empates (0,5), Brier e log-loss exatos, e a suite de doencas com ROC-AUC macro acima de 0,90.
//! 3. Anomalias IoT: 7 estacoes, 5 falhas injetadas de tipos diferentes + 2 estacoes limpas:
//!    revocacao 100% por tipo e zero falso positivo nas limpas.
//! 4. RAG BM25: dobra de acentos, stopwords, IDF (termo raro vence termo comum) e filtros.
//! 5. Decodificador YOLOv8: tensor [1,5,8400] e transposto [1,8400,5] com reversao exata do
//!    letterbox (erro <= 1 px), NMS por IoU, NaN ignorado e formatos invalidos rejeitados.
//! 6. Copiloto multi-ferramenta e 7. carga concorrente de 24 workers nas rotas de IA.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use chrono::{DateTime, Duration, Utc};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

use vitifield_rs::build_app;
use vitifield_rs::config::AppConfig;
use vitifield_rs::db::Database;
use vitifield_rs::models::IoTReadingOut;
use vitifield_rs::services::{ml_anomaly, ml_disease, ml_lab, ml_yield, onnx_engine, rag};

fn test_app() -> axum::Router {
    build_app(Database::open_in_memory().unwrap(), AppConfig::from_env())
}

async fn call(app: &axum::Router, method: &str, uri: &str, body: Option<Value>, ip: &str) -> (StatusCode, Value) {
    let mut b = Request::builder().method(method).uri(uri).header("x-forwarded-for", ip);
    if body.is_some() {
        b = b.header("content-type", "application/json");
    }
    let req = b.body(body.map(|v| Body::from(v.to_string())).unwrap_or_else(Body::empty)).unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let val = serde_json::from_slice(&bytes).unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).to_string()));
    (status, val)
}

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

// ---------------------------------------------------------------------------
// 1. Regressao
// ---------------------------------------------------------------------------

#[test]
fn sci_regression_metrics_match_analytic_values() {
    let y = [10.0, 12.0, 14.0, 16.0, 18.0];
    let perfect = ml_yield::compute_regression_metrics(&y, &y);
    assert!(close(perfect.r2, 1.0, 1e-12), "{perfect:?}");
    assert!(close(perfect.mae_t_ha, 0.0, 1e-12) && close(perfect.rmse_t_ha, 0.0, 1e-12));

    // Predizer sempre a media => R² = 0; MAE = media dos |desvios| = 2,4; RMSE = sqrt(8) = 2,828
    // (o motor publica as metricas arredondadas em 2 casas => tolerancia 0,005)
    let mean = [14.0; 5];
    let m = ml_yield::compute_regression_metrics(&y, &mean);
    assert!(close(m.r2, 0.0, 1e-9), "{m:?}");
    assert!(close(m.mae_t_ha, 2.4, 0.005), "{m:?}");
    assert!(close(m.rmse_t_ha, 8f64.sqrt(), 0.005), "{m:?}");

    // Erro constante de +1 => MAE = RMSE = 1 e R² = 1 - 5/40 = 0,875
    let shifted: Vec<f64> = y.iter().map(|v| v + 1.0).collect();
    let s = ml_yield::compute_regression_metrics(&y, &shifted);
    assert!(close(s.mae_t_ha, 1.0, 1e-3) && close(s.rmse_t_ha, 1.0, 1e-3), "{s:?}");
    assert!(close(s.r2, 0.875, 1e-3), "{s:?}");
}

#[test]
fn sci_trained_models_reach_published_accuracy() {
    let db = Database::open_in_memory().unwrap();
    let (ym, ds) = ml_lab::train_models_from_db(&db).unwrap();
    // Validacao cruzada em 5 dobras (fora da amostra)
    assert!(ym.cv_metrics.r2 > 0.95, "R² CV {}", ym.cv_metrics.r2);
    assert!(ym.cv_metrics.mae_t_ha < 1.5, "MAE {}", ym.cv_metrics.mae_t_ha);
    assert!(ym.sample_count >= 30);
    assert!(ds.macro_roc_auc > 0.90, "ROC-AUC macro {}", ds.macro_roc_auc);
    // Treino deterministico: mesmo banco => mesmas metricas
    let (ym2, ds2) = ml_lab::train_models_from_db(&db).unwrap();
    assert_eq!(ym.cv_metrics.r2, ym2.cv_metrics.r2);
    assert_eq!(ds.macro_roc_auc, ds2.macro_roc_auc);
    let cat = ml_lab::build_model_catalog(&ym, &ds, None);
    assert!(cat.summary.grade_a_count >= 4, "{} modelos nota A", cat.summary.grade_a_count);
}

// ---------------------------------------------------------------------------
// 2. Classificacao
// ---------------------------------------------------------------------------

#[test]
fn sci_roc_auc_brier_logloss_exact() {
    // Pares (positivo, negativo): 0,35>0,1 ok; 0,35<0,4 erro; 0,8 vence ambos => 3/4
    let (auc, curve) = ml_disease::compute_roc_auc_and_curve(&[0.1, 0.4, 0.35, 0.8], &[0.0, 0.0, 1.0, 1.0]);
    assert!(close(auc, 0.75, 1e-9), "AUC {auc}");
    assert!(!curve.is_empty());
    let (perfect, _) = ml_disease::compute_roc_auc_and_curve(&[0.1, 0.2, 0.8, 0.9], &[0.0, 0.0, 1.0, 1.0]);
    assert!(close(perfect, 1.0, 1e-9));
    let (inverse, _) = ml_disease::compute_roc_auc_and_curve(&[0.9, 0.8, 0.2, 0.1], &[0.0, 0.0, 1.0, 1.0]);
    assert!(close(inverse, 0.0, 1e-9));
    let (ties, _) = ml_disease::compute_roc_auc_and_curve(&[0.5; 6], &[0.0, 1.0, 0.0, 1.0, 0.0, 1.0]);
    assert!(close(ties, 0.5, 1e-9), "empates {ties}");

    assert!(close(ml_disease::compute_brier_score(&[1.0, 0.0], &[1.0, 0.0]), 0.0, 1e-12));
    assert!(close(ml_disease::compute_brier_score(&[0.5; 4], &[0.0, 1.0, 0.0, 1.0]), 0.25, 1e-12));
    // log-loss de p = 0,5 em todos = ln 2
    assert!(close(ml_disease::compute_log_loss(&[0.5; 4], &[0.0, 1.0, 0.0, 1.0]), std::f64::consts::LN_2, 1e-6));
    let ece = ml_disease::compute_ece(&[0.1, 0.4, 0.35, 0.8], &[0.0, 0.0, 1.0, 1.0], 10);
    assert!((0.0..=1.0).contains(&ece));
    assert!(close(ml_disease::sigmoid(0.0), 0.5, 1e-12));
}

// ---------------------------------------------------------------------------
// 3. Anomalias IoT com falhas injetadas
// ---------------------------------------------------------------------------

fn reading(parcel: &str, h: i64, t: f64, rh: f64, soil: f64) -> IoTReadingOut {
    let base = DateTime::parse_from_rfc3339("2026-11-01T00:00:00Z").unwrap().with_timezone(&Utc);
    IoTReadingOut {
        id: h + 1,
        parcel_id: parcel.into(),
        recorded_at: (base + Duration::hours(h)).to_rfc3339(),
        temperature_c: t,
        relative_humidity_pct: rh,
        soil_moisture_pct: soil,
        leaf_wetness_hours: 0.0,
        precipitation_mm: 0.0,
        source: "esp32".into(),
    }
}

fn diurnal(parcel: &str, hours: i64, offset: f64) -> Vec<IoTReadingOut> {
    (0..hours)
        .map(|h| {
            let ang = (h % 24) as f64 / 24.0 * std::f64::consts::TAU;
            let t = 18.0 + offset + 6.0 * ang.sin() + ((h * 7) % 5) as f64 * 0.05;
            let rh = 70.0 - 15.0 * ang.sin() + ((h * 3) % 7) as f64 * 0.1;
            let soil = 30.0 - h as f64 * 0.02 + ((h * 5) % 3) as f64 * 0.05;
            reading(parcel, h, t, rh, soil)
        })
        .collect()
}

#[test]
fn sci_anomaly_detection_recall_and_specificity() {
    let mut s1 = diurnal("p1", 96, 0.0);
    s1[40].temperature_c += 15.0; // pico irreal
    let mut s2 = diurnal("p2", 96, 1.0);
    for r in s2.iter_mut().skip(30).take(12) {
        r.relative_humidity_pct = 61.7; // congelado
    }
    let mut s3 = diurnal("p3", 96, -1.0);
    for (i, r) in s3.iter_mut().enumerate() {
        r.temperature_c += i as f64 * 0.06; // deriva ~5,7 C em 96 h
    }
    let mut s4 = diurnal("p4", 96, 0.5);
    s4[60].soil_moisture_pct = 97.0; // fora da faixa
    let mut s5 = diurnal("p5", 96, -0.5);
    s5.drain(50..62); // lacuna de 12 h
    let clean_a = diurnal("p6", 96, 0.3);
    let clean_b = diurnal("p7", 96, -0.3);

    let mut all = Vec::new();
    for s in [s1, s2, s3, s4, s5, clean_a, clean_b] {
        all.extend(s);
    }
    let rep = ml_anomaly::scan_readings(&all, &ml_anomaly::ScanConfig::default());
    assert_eq!(rep.summary.stations, 7);

    let has = |station: &str, kinds: &[&str]| rep.anomalies.iter().any(|a| a.parcel_id == station && kinds.contains(&a.kind.as_str()));
    let expected: [(&str, &[&str]); 5] = [
        ("p1", &["pico_irreal", "outlier_mad"]),
        ("p2", &["sensor_congelado"]),
        ("p3", &["deriva"]),
        ("p4", &["fora_faixa_plausivel"]),
        ("p5", &["lacuna_transmissao"]),
    ];
    let detected = expected.iter().filter(|(s, k)| has(s, k)).count();
    assert_eq!(detected, 5, "revocacao {detected}/5: {:#?}", rep.anomalies.iter().map(|a| (&a.parcel_id, &a.kind)).collect::<Vec<_>>());

    // Especificidade: estacoes limpas sem nenhuma anomalia e com confiabilidade alta
    for clean in ["p6", "p7"] {
        let fp: Vec<_> = rep.anomalies.iter().filter(|a| a.parcel_id == clean).map(|a| a.kind.clone()).collect();
        assert!(fp.is_empty(), "falso positivo em {clean}: {fp:?}");
        let st = rep.stations.iter().find(|s| s.parcel_id == clean).unwrap();
        assert!(st.reliability_score >= 90.0, "{clean} {}", st.reliability_score);
    }
    // Cada estacao com falha perde confiabilidade em relacao as limpas
    let min_clean = rep.stations.iter().filter(|s| s.parcel_id == "p6" || s.parcel_id == "p7").map(|s| s.reliability_score).fold(f64::MAX, f64::min);
    for faulty in ["p1", "p2", "p3", "p4", "p5"] {
        let st = rep.stations.iter().find(|s| s.parcel_id == faulty).unwrap();
        assert!(st.reliability_score < min_clean, "{faulty} {} >= {min_clean}", st.reliability_score);
    }
    // Estatistica robusta de base
    assert_eq!(ml_anomaly::median(&[5.0, 1.0, 3.0]), 3.0);
    let t: Vec<f64> = (0..30).map(f64::from).collect();
    let y: Vec<f64> = t.iter().map(|x| -0.5 * x + 3.0).collect();
    assert!(close(ml_anomaly::theil_sen_slope(&t, &y).unwrap(), -0.5, 1e-9));
    assert!(close(ml_anomaly::kendall_tau(&t, &y), -1.0, 1e-9));
}

// ---------------------------------------------------------------------------
// 4. RAG BM25
// ---------------------------------------------------------------------------

fn doc(id: &str, title: &str, body: &str, crop: &str) -> rag::RagDoc {
    rag::RagDoc {
        doc_id: id.into(),
        title: title.into(),
        body: body.into(),
        source_type: "base".into(),
        source_label: "Teste".into(),
        crop: crop.into(),
        parcel_id: None,
        tags: String::new(),
        reference: String::new(),
        date: None,
    }
}

fn q(text: &str, crop: Option<&str>) -> rag::SearchQuery {
    rag::SearchQuery { query: text.into(), top_k: 3, sources: None, crop: crop.map(Into::into), parcel_id: None }
}

#[test]
fn sci_rag_bm25_properties() {
    // Dobra de acentos e caixa: mesma sequencia de termos
    assert_eq!(rag::tokenize("Míldio na VIDEIRA após chuva"), rag::tokenize("mildio na videira apos chuva"));
    // Somente stopwords => nenhum termo
    assert!(rag::tokenize("o que é a de").is_empty());

    let docs = vec![
        doc("a", "Videira e chuva", "A videira recebe chuva frequente no verão e a chuva molha as folhas.", "uva"),
        doc("b", "Oídio", "O oídio da videira forma pó branco e é favorecido por tempo seco e sombra.", "uva"),
        doc("c", "Sarna da macieira", "A sarna da macieira depende de molhamento foliar e temperatura amena após chuva.", "maca"),
        doc("d", "Geada", "Geada tardia na floração queima flores abertas em noites limpas.", "geral"),
    ];
    let ix = rag::RagIndex::build(docs, "teste".into());
    let st = ix.stats();
    assert_eq!(st.documents, 4);

    // IDF: "oidio" aparece em 1 documento, "videira" em 2 => termo raro decide
    let hits = ix.search(&q("videira oídio", None));
    assert_eq!(hits[0].doc_id, "b", "{hits:?}");
    // Titulo pesa mais: "geada" no titulo
    assert_eq!(ix.search(&q("geada floração", None))[0].doc_id, "d");
    // Filtro de cultura exclui documentos de outra cultura
    let only_maca = ix.search(&q("chuva molhamento", Some("maca")));
    assert!(only_maca.iter().all(|h| h.crop != "uva"), "{only_maca:?}");
    assert_eq!(only_maca[0].doc_id, "c");
    // Pontuacoes estritamente ordenadas, ranks consecutivos e citacao numerada
    let h = ix.search(&q("chuva", None));
    assert!(h.windows(2).all(|w| w[0].score >= w[1].score));
    assert!(h.iter().enumerate().all(|(i, x)| x.rank == i + 1 && x.citation.starts_with(&format!("[{}]", i + 1))));
    // Termo inexistente => nenhum resultado
    assert!(ix.search(&q("xyzzy quux", None)).is_empty());
}

// ---------------------------------------------------------------------------
// 5. Decodificador YOLOv8
// ---------------------------------------------------------------------------

/// Escreve uma caixa (espaco 640) em tensor channels-first [5, N].
fn put(t: &mut [f32], n: usize, anchor: usize, b: [f32; 5]) {
    for (ch, v) in b.iter().enumerate() {
        t[ch * n + anchor] = *v;
    }
}

#[test]
fn sci_yolov8_decoder_letterbox_nms_layouts() {
    // Imagem 1280x720 => escala 0,5, 640x360 com pad vertical de 140 px
    let meta = onnx_engine::compute_letterbox_meta(1280, 720, 640).unwrap();
    assert!(close(meta.scale as f64, 0.5, 1e-6));
    assert_eq!((meta.pad_x, meta.pad_y), (0, 140));

    let n = 8400;
    let mut t = vec![0f32; 5 * n];
    // Caixa real em pixels originais [200,100,400,300] => espaco 640: cx 150, cy 240, w 100, h 100
    put(&mut t, n, 10, [150.0, 240.0, 100.0, 100.0, 0.92]);
    put(&mut t, n, 11, [155.0, 240.0, 100.0, 100.0, 0.80]); // duplicata IoU 0,905 => suprimida
    put(&mut t, n, 500, [500.0, 300.0, 80.0, 60.0, 0.70]); // segunda caixa distinta
    put(&mut t, n, 900, [300.0, 300.0, 50.0, 50.0, 0.10]); // abaixo do limiar
    put(&mut t, n, 901, [320.0, 320.0, 50.0, 50.0, f32::NAN]); // NaN ignorado
    let cfg = onnx_engine::OnnxDecodeConfig::default();
    let out = onnx_engine::decode_yolov8_tensor(&t, &[1, 5, n], &meta, &cfg, "p2").unwrap();
    assert_eq!(out.candidates_before_nms, 3, "{out:?}");
    assert_eq!(out.suppressed_by_nms, 1);
    assert_eq!(out.detections.len(), 2);
    assert_eq!(out.num_anchors, n);
    let d0 = &out.detections[0];
    assert!(close(d0.confidence, 0.92, 1e-3));
    for (got, want) in d0.bbox_px.iter().zip([200u32, 100, 400, 300]) {
        assert!((*got as i64 - want as i64).abs() <= 1, "bbox {:?}", d0.bbox_px);
    }
    // Segunda caixa: cx 500, cy 300, 80x60 => centro original (1000, (300-140)/0,5 = 320), meia-altura 60 => [920,260,1080,380]
    let d1 = &out.detections[1];
    for (got, want) in d1.bbox_px.iter().zip([920u32, 260, 1080, 380]) {
        assert!((*got as i64 - want as i64).abs() <= 1, "bbox {:?}", d1.bbox_px);
    }

    // Layout transposto [1, N, 5] produz exatamente as mesmas deteccoes
    let mut tt = vec![0f32; 5 * n];
    for a in 0..n {
        for ch in 0..5 {
            tt[a * 5 + ch] = t[ch * n + a];
        }
    }
    let out_t = onnx_engine::decode_yolov8_tensor(&tt, &[1, n, 5], &meta, &cfg, "p2").unwrap();
    assert_eq!(out_t.detections.len(), 2);
    assert_eq!(out_t.detections[0].bbox_px, d0.bbox_px);
    assert_eq!(out_t.detections[1].bbox_px, d1.bbox_px);

    // Formatos invalidos
    assert!(onnx_engine::decode_yolov8_tensor(&t[..100], &[1, 5, n], &meta, &cfg, "p2").is_err());
    assert!(onnx_engine::decode_yolov8_tensor(&t, &[2, 5, n / 2], &meta, &cfg, "p2").is_err());
    assert!(onnx_engine::decode_yolov8_tensor(&vec![0f32; 3 * n], &[1, 3, n], &meta, &cfg, "p2").is_err());
    assert!(onnx_engine::decode_yolov8_tensor(&t, &[5 * n], &meta, &cfg, "p2").is_err());
    assert!(onnx_engine::compute_letterbox_meta(0, 720, 640).is_err());
    assert!(onnx_engine::compute_letterbox_meta(1280, 720, 8).is_err());
}

// ---------------------------------------------------------------------------
// 6. Copiloto multi-ferramenta e 7. carga concorrente
// ---------------------------------------------------------------------------

#[tokio::test]
async fn sci_copilot_multi_tool_grounding() {
    let app = test_app();
    let (st, cop) = call(&app, "POST", "/api/v1/copilot/chat", Some(json!({
        "message": "Para a P3: qual o risco de míldio, a previsão de produtividade e os sensores estão confiáveis?",
        "parcel_id": "p3", "provider": "local_router", "offline": true
    })), "10.111.0.1").await;
    assert_eq!(st, StatusCode::OK, "{cop}");
    let tools: Vec<String> = cop["tools_executed"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
    let mut uniq = tools.clone();
    uniq.sort();
    uniq.dedup();
    assert!(uniq.len() >= 3, "ferramentas distintas {tools:?}");
    assert!(!cop["reply"].as_str().unwrap().trim().is_empty());
    assert!(cop["citations"].as_array().map(|c| !c.is_empty()).unwrap_or(false), "{}", cop["citations"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn sci_concurrent_ai_routes_24_workers() {
    let app = test_app();
    // Aquece modelos/indice para medir concorrencia de leitura, nao o primeiro treino
    let (st, _) = call(&app, "GET", "/api/v1/ml/models", None, "10.112.0.250").await;
    assert_eq!(st, StatusCode::OK);

    let decode = json!({"orig_w": 1280, "orig_h": 720, "boxes": [{"cx": 150.0, "cy": 240.0, "w": 100.0, "h": 100.0, "confidence": 0.9}]});
    let mut handles = Vec::new();
    for w in 0..24usize {
        let app = app.clone();
        let decode = decode.clone();
        handles.push(tokio::spawn(async move {
            let ip = format!("10.112.0.{}", w + 1);
            let mut codes = Vec::new();
            for i in 0..6usize {
                let (m, uri, body): (&str, &str, Option<Value>) = match (w + i) % 6 {
                    0 => ("POST", "/api/v1/rag/search", Some(json!({"query": "míldio chuva molhamento foliar", "top_k": 3}))),
                    1 => ("GET", "/api/v1/ai/status?probe=false", None),
                    2 => ("GET", "/api/v1/ml/models", None),
                    3 => ("POST", "/api/v1/ml/what-if", Some(json!({"parcel_id": "p1", "temperature_delta_c": 2.0}))),
                    4 => ("GET", "/api/v1/ml/anomalies", None),
                    _ => ("POST", "/api/v1/vision/onnx/decode-test", Some(decode.clone())),
                };
                let (st, v) = call(&app, m, uri, body, &ip).await;
                codes.push((uri.to_string(), st, v));
            }
            codes
        }));
    }
    let mut total = 0;
    for h in handles {
        for (uri, st, v) in h.await.unwrap() {
            assert_eq!(st, StatusCode::OK, "{uri}: {v}");
            total += 1;
        }
    }
    assert_eq!(total, 144);
    // O banco continua integro e consistente depois da carga
    let (_, s) = call(&app, "GET", "/api/v1/ai/status?probe=false", None, "10.112.0.251").await;
    assert!(s["rag"]["index"]["documents"].as_u64().unwrap() >= 30);
}
