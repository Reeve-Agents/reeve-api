use axum::{
    extract::{Request, State},
    http::{header, Method, StatusCode},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use tauri::{WebviewUrl, WebviewWindowBuilder};

const INDEX_HTML: &str = include_str!("../../frontend/index.html");

#[derive(Default, Clone, Serialize)]
struct Metrics {
    tap_ms: Vec<f64>,
    passkey_mode: String,
    passkey_error: Option<String>,
}

#[derive(Deserialize)]
struct TapReq {
    #[serde(rename = "tapMs")]
    tap_ms: f64,
}

#[derive(Serialize)]
struct ChallengeResp {
    challenge: &'static str,
}

#[derive(Deserialize)]
struct VerifyReq {
    mode: String,
    #[serde(rename = "credentialId")]
    credential_id: String,
    error: Option<String>,
}

#[derive(Serialize)]
struct VerifyResp {
    #[serde(rename = "signedIn")]
    signed_in: bool,
    mode: String,
    #[serde(rename = "credentialId")]
    credential_id: String,
    error: Option<String>,
}

#[derive(Serialize)]
struct RecipeItem {
    sentence: &'static str,
    status: &'static str,
}

#[derive(Serialize)]
struct DecisionPrompt {
    question: &'static str,
}

#[derive(Serialize)]
struct OwnerStateResp {
    recipes: Vec<RecipeItem>,
    decision: DecisionPrompt,
}

#[derive(Deserialize)]
struct DecisionReq {
    choice: String,
}

#[derive(Serialize)]
struct DecisionResp {
    message: &'static str,
}

async fn cors(req: Request, next: Next) -> Response {
    if req.method() == Method::OPTIONS {
        return (
            StatusCode::NO_CONTENT,
            [
                (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
                (header::ACCESS_CONTROL_ALLOW_METHODS, "GET, POST, OPTIONS"),
                (header::ACCESS_CONTROL_ALLOW_HEADERS, "Content-Type"),
            ],
        )
            .into_response();
    }
    let mut res = next.run(req).await;
    let headers = res.headers_mut();
    headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*".parse().unwrap());
    headers.insert(header::ACCESS_CONTROL_ALLOW_METHODS, "GET, POST, OPTIONS".parse().unwrap());
    headers.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, "Content-Type".parse().unwrap());
    res
}

fn api_router(serve_web: bool) -> Router {
    let metrics = Arc::new(Mutex::new(Metrics::default()));
    let router = Router::new()
        .route("/api/health", get(|| async { Json(serde_json::json!({ "status": "ok" })) }))
        .route("/api/passkey/challenge", post(|| async {
            Json(ChallengeResp { challenge: "cmVldmUtbG9jYWwtdGVzdC1jaGFsbGVuZ2U" })
        }))
        .route("/api/passkey/verify", post(|State(m): State<Arc<Mutex<Metrics>>>, Json(req): Json<VerifyReq>| async move {
            if let Ok(mut g) = m.lock() {
                g.passkey_mode = req.mode.clone();
                g.passkey_error = req.error.clone();
            }
            Json(VerifyResp {
                signed_in: true,
                mode: req.mode,
                credential_id: req.credential_id,
                error: req.error,
            })
        }))
        .route("/api/owner/state", get(|| async {
            Json(OwnerStateResp {
                recipes: vec![
                    RecipeItem { sentence: "When a bill is due in 3 days (for example, rent), Reeve drafts a polite reminder, and asks you before sending.", status: "Active" },
                    RecipeItem { sentence: "Every morning at 08:00, Reeve prepares your daily summary of unpaid invoices and subscriptions.", status: "Active" },
                    RecipeItem { sentence: "When an invoice or bill is 5 days late, Reeve drafts a follow-up, and asks you before any fee.", status: "Waiting for approval" },
                ],
                decision: DecisionPrompt { question: "Send 3 due-date reminders to customers now?" },
            })
        }))
        .route("/api/decision", post(|Json(req): Json<DecisionReq>| async move {
            let message = match req.choice.as_str() {
                "send_now" => "Scheduled: 3 reminders queued with a 10-minute undo window.",
                "wait_monday" => "Waiting until Monday. Nothing was sent.",
                _ => "No change recorded.",
            };
            Json(DecisionResp { message })
        }))
        .route("/api/metrics", post(|State(m): State<Arc<Mutex<Metrics>>>, Json(req): Json<TapReq>| async move {
            if let Ok(mut g) = m.lock() { g.tap_ms.push(req.tap_ms); }
            StatusCode::NO_CONTENT
        }).get(|State(m): State<Arc<Mutex<Metrics>>>| async move {
            Json(m.lock().unwrap().clone())
        }))
        .with_state(metrics)
        .layer(middleware::from_fn(cors));

    if serve_web {
        router.route("/", get(|| async { Html(INDEX_HTML) }))
    } else {
        router
    }
}

pub async fn run_web(port: u16) {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await.expect("bind web port");
    println!("REEVE_WEB_READY http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    axum::serve(listener, api_router(true)).await.expect("serve web");
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
    let listener = rt.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).expect("bind mock api");
    let port = listener.local_addr().unwrap().port();
    println!("REEVE_API_PORT={port}");
    std::thread::spawn(move || {
        rt.block_on(async move {
            axum::serve(listener, api_router(false)).await.expect("serve mock api");
        });
    });

    tauri::Builder::default()
        .setup(move |app| {
            let script = format!(
                "window.__REEVE_API__ = 'http://127.0.0.1:{port}'; window.__REEVE_DESKTOP_INIT__ = performance.now();"
            );
            WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("Reeve")
                .inner_size(480.0, 760.0)
                .initialization_script(&script)
                .build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
