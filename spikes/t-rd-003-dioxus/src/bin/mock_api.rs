use axum::{
    extract::State,
    http::{HeaderValue, Method},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::{net::SocketAddr, path::PathBuf, sync::Arc};
use tokio::sync::Mutex;
use tower_http::{
    cors::CorsLayer,
    services::{ServeDir, ServeFile},
};

#[derive(Clone, Default)]
struct AppState {
    last_decision: Arc<Mutex<Option<String>>>,
    passkey_ok: Arc<Mutex<bool>>,
}

#[derive(Serialize)]
struct ChallengeRes {
    challenge: &'static str,
    rp_id: &'static str,
    user_id: &'static str,
}

#[derive(Deserialize)]
struct VerifyReq {
    credential_id: String,
    mode: String,
}

#[derive(Serialize)]
struct VerifyRes {
    ok: bool,
    owner: &'static str,
    mode: String,
    credential_id: String,
}

#[derive(Deserialize)]
struct DecisionReq {
    choice: String,
}

#[derive(Serialize)]
struct DecisionRes {
    ok: bool,
    saved_choice: String,
}

async fn passkey_options() -> Json<ChallengeRes> {
    Json(ChallengeRes {
        challenge: "cmVldmUtbG9jYWxob3N0LXNwaWtlLTAx",
        rp_id: "localhost",
        user_id: "a29zdC1tZWxhdGktb3duZXI=",
    })
}

async fn passkey_verify(
    State(state): State<AppState>,
    Json(req): Json<VerifyReq>,
) -> Json<VerifyRes> {
    *state.passkey_ok.lock().await = !req.credential_id.is_empty();
    Json(VerifyRes {
        ok: !req.credential_id.is_empty(),
        owner: "Kost Melati",
        mode: req.mode,
        credential_id: req.credential_id,
    })
}

async fn decision_respond(
    State(state): State<AppState>,
    Json(req): Json<DecisionReq>,
) -> Json<DecisionRes> {
    *state.last_decision.lock().await = Some(req.choice.clone());
    Json(DecisionRes {
        ok: true,
        saved_choice: req.choice,
    })
}

async fn health() -> &'static str {
    "ok"
}

#[tokio::main]
async fn main() {
    let static_dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("target/dx/reeve-dioxus-spike/release/web/public"));

    let cors = CorsLayer::new()
        .allow_origin([
            HeaderValue::from_static("http://localhost:4184"),
            HeaderValue::from_static("http://127.0.0.1:4184"),
            HeaderValue::from_static("dioxus://index.html"),
        ])
        .allow_methods([Method::GET, Method::POST])
        .allow_headers(tower_http::cors::Any);

    let index = static_dir.join("index.html");
    let app = Router::new()
        .route("/api/health", get(health))
        .route("/api/passkey/options", post(passkey_options))
        .route("/api/passkey/verify", post(passkey_verify))
        .route("/api/decision", post(decision_respond))
        .fallback_service(ServeDir::new(&static_dir).fallback(ServeFile::new(index)))
        .layer(cors)
        .with_state(AppState::default());

    let addr = SocketAddr::from(([127, 0, 0, 1], 4184));
    println!("mock-api listening on http://{addr}, serving {}", static_dir.display());
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}
