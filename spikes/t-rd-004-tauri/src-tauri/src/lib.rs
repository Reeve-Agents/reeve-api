use axum::{extract::{Query, Request, State}, http::{header, Method, StatusCode}, middleware::{self, Next}, response::{Html, IntoResponse, Response}, routing::{get, post}, Json, Router};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use ring::signature::{UnparsedPublicKey, ECDSA_P256_SHA256_ASN1};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, sync::{atomic::{AtomicU64, Ordering}, Arc, Mutex}};
use tauri::{WebviewUrl, WebviewWindowBuilder};

const INDEX_HTML: &str = include_str!("../../frontend/index.html");
static SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Default, Clone)]
struct AppState { inner: Arc<Mutex<InnerState>> }

#[derive(Default)]
struct InnerState {
    tap_ms: Vec<f64>, passkey_mode: String, passkey_error: Option<String>,
    keys: HashMap<String, Vec<u8>>, challenges: HashMap<String, Option<String>>, handoffs: HashMap<String, HandoffSession>,
}

#[derive(Clone, Serialize)]
struct HandoffSession { session_id: String, action: String, recipe_text: String, version_hash: Option<String>, status: String, detail: String }
#[derive(Deserialize)] struct TapReq { #[serde(rename = "tapMs")] tap_ms: f64 }
#[derive(Deserialize)] struct ApproveOptsReq { recipe_text: String }
#[derive(Deserialize)] struct HandoffStartReq { action: String, recipe_text: Option<String> }
#[derive(Deserialize)] struct SessionQuery { session: String }
#[derive(Deserialize)] struct DecisionReq { choice: String }
#[derive(Serialize)] struct ChallengeResp { challenge: String, rp_id: &'static str, version_hash: Option<String> }
#[derive(Serialize)] struct VerifyResp { #[serde(rename = "signedIn")] signed_in: bool, mode: String, version_hash: Option<String>, error: Option<String> }
#[derive(Serialize)] struct HandoffStartRes { session_id: String, auth_url: String, version_hash: Option<String> }
#[derive(Serialize)] struct RecipeItem { sentence: &'static str, status: &'static str }
#[derive(Serialize)] struct DecisionPrompt { question: &'static str }
#[derive(Serialize)] struct OwnerStateResp { recipes: Vec<RecipeItem>, decision: DecisionPrompt }
#[derive(Serialize)] struct DecisionResp { message: &'static str }

#[derive(Deserialize)]
struct VerifyReq {
    #[serde(rename = "credentialId")] credential_id: String, #[serde(rename = "clientDataJson")] client_data_json: String,
    #[serde(rename = "authenticatorData")] authenticator_data: String, signature: String,
    #[serde(rename = "publicKeySpki")] public_key_spki: Option<String>,
    recipe_text: Option<String>, version_hash: Option<String>, session_id: Option<String>,
}

fn sha256(b: &[u8]) -> [u8; 32] { let mut h = Sha256::new(); h.update(b); h.finalize().into() }
fn sha256_hex(b: &[u8]) -> String { sha256(b).iter().map(|x| format!("{x:02x}")).collect() }
fn next_nonce() -> String { format!("tauri-{}", SEQ.fetch_add(1, Ordering::Relaxed)) }
fn parse_challenge(b64: &str) -> String {
    URL_SAFE_NO_PAD.decode(b64).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v.get("challenge").and_then(|c| c.as_str()).map(str::to_string)).unwrap_or_default()
}

fn verify_assertion(req: &VerifyReq, exp_ch: &str, spki: &[u8]) -> Result<(), &'static str> {
    let cdj_bytes = URL_SAFE_NO_PAD.decode(&req.client_data_json).map_err(|_| "Bad clientDataJSON.")?;
    let cdj: serde_json::Value = serde_json::from_slice(&cdj_bytes).map_err(|_| "Bad clientDataJSON.")?;
    if cdj.get("type").and_then(|v| v.as_str()) != Some("webauthn.get") { return Err("Refused: unexpected ceremony."); }
    if cdj.get("challenge").and_then(|v| v.as_str()) != Some(exp_ch) { return Err("Refused: challenge mismatch."); }
    if !cdj.get("origin").and_then(|v| v.as_str()).unwrap_or("").starts_with("http://localhost:") { return Err("Refused: unexpected origin."); }
    let auth = URL_SAFE_NO_PAD.decode(&req.authenticator_data).map_err(|_| "Bad authenticatorData.")?;
    if auth.len() < 37 || auth[..32] != sha256(b"localhost") { return Err("Refused: RP ID mismatch."); }
    if auth[32] & 0x05 != 0x05 { return Err("Refused: user verification missing."); }
    let sig = URL_SAFE_NO_PAD.decode(&req.signature).map_err(|_| "Bad signature.")?;
    if spki.len() != 91 || spki[26] != 0x04 { return Err("Refused: unsupported public key."); }
    let mut signed = Vec::with_capacity(auth.len() + 32);
    signed.extend_from_slice(&auth); signed.extend_from_slice(&sha256(&cdj_bytes));
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, &spki[26..]).verify(&signed, &sig)
        .map_err(|_| "Refused: passkey signature verification failed.")
}

async fn cors(req: Request, next: Next) -> Response {
    if req.method() == Method::OPTIONS {
        return (StatusCode::NO_CONTENT, [(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"), (header::ACCESS_CONTROL_ALLOW_METHODS, "GET, POST, OPTIONS"), (header::ACCESS_CONTROL_ALLOW_HEADERS, "Content-Type")]).into_response();
    }
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*".parse().unwrap());
    h.insert(header::ACCESS_CONTROL_ALLOW_METHODS, "GET, POST, OPTIONS".parse().unwrap());
    h.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, "Content-Type".parse().unwrap());
    res
}

fn set_handoff(g: &mut InnerState, sid: Option<&str>, status: &str, detail: &str) {
    if let Some(id) = sid { if let Some(s) = g.handoffs.get_mut(id) { s.status = status.into(); s.detail = detail.into(); } }
}

fn err_resp(msg: &str) -> (StatusCode, Json<VerifyResp>) {
    (StatusCode::FORBIDDEN, Json(VerifyResp { signed_in: false, mode: "refused".into(), version_hash: None, error: Some(msg.into()) }))
}

fn api_router(serve_web: bool, base_port: u16) -> Router {
    let mut router = Router::new()
        .route("/api/health", get(|| async { Json(serde_json::json!({ "status": "ok" })) }))
        .route("/api/passkey/challenge", post(|State(st): State<AppState>| async move {
            let ch = URL_SAFE_NO_PAD.encode(sha256(format!("signin|{}", next_nonce()).as_bytes()));
            st.inner.lock().unwrap().challenges.insert(ch.clone(), None);
            Json(ChallengeResp { challenge: ch, rp_id: "localhost", version_hash: None })
        }))
        .route("/api/approve/options", post(|State(st): State<AppState>, Json(req): Json<ApproveOptsReq>| async move {
            let vh = sha256_hex(req.recipe_text.as_bytes());
            let ch = URL_SAFE_NO_PAD.encode(sha256(format!("{vh}|{}", next_nonce()).as_bytes()));
            st.inner.lock().unwrap().challenges.insert(ch.clone(), Some(vh.clone()));
            Json(ChallengeResp { challenge: ch, rp_id: "localhost", version_hash: Some(vh) })
        }))
        .route("/api/passkey/verify", post(|State(st): State<AppState>, Json(req): Json<VerifyReq>| async move {
            let ch = parse_challenge(&req.client_data_json);
            let mut g = st.inner.lock().unwrap();
            if g.challenges.remove(&ch).is_none() { set_handoff(&mut g, req.session_id.as_deref(), "refused", "Refused: unknown challenge."); return err_resp("Refused: unknown challenge."); }
            if let Some(ref s) = req.public_key_spki { if let Ok(k) = URL_SAFE_NO_PAD.decode(s) { g.keys.insert(req.credential_id.clone(), k); } }
            let Some(spki) = g.keys.get(&req.credential_id).cloned() else { return err_resp("Refused: unknown key."); };
            if let Err(e) = verify_assertion(&req, &ch, &spki) { set_handoff(&mut g, req.session_id.as_deref(), "refused", e); return err_resp(e); }
            g.passkey_mode = "webauthn-virtual".into(); g.passkey_error = None;
            set_handoff(&mut g, req.session_id.as_deref(), "verified", "Signed in with local test passkey.");
            (StatusCode::OK, Json(VerifyResp { signed_in: true, mode: "webauthn-virtual".into(), version_hash: None, error: None }))
        }))
        .route("/api/approve/verify", post(|State(st): State<AppState>, Json(req): Json<VerifyReq>| async move {
            let ch = parse_challenge(&req.client_data_json);
            let mut g = st.inner.lock().unwrap();
            let Some(Some(exp_vh)) = g.challenges.remove(&ch) else {
                let m = "Refused: unknown or non-approval challenge."; set_handoff(&mut g, req.session_id.as_deref(), "refused", m); return err_resp(m);
            };
            let sub_vh = req.recipe_text.as_deref().map(|t| sha256_hex(t.as_bytes())).or(req.version_hash.clone());
            if sub_vh.as_deref() != Some(&exp_vh) || req.version_hash.as_deref().is_some_and(|v| v != exp_vh) {
                let m = "Refused: recipe version changed since approval challenge was issued."; set_handoff(&mut g, req.session_id.as_deref(), "refused", m); return err_resp(m);
            }
            let Some(spki) = g.keys.get(&req.credential_id).cloned() else {
                let m = "Refused: sign in with passkey first."; set_handoff(&mut g, req.session_id.as_deref(), "refused", m); return err_resp(m);
            };
            if let Err(e) = verify_assertion(&req, &ch, &spki) { set_handoff(&mut g, req.session_id.as_deref(), "refused", e); return err_resp(e); }
            let m = format!("Approved exact version {}.", &exp_vh[..12]);
            set_handoff(&mut g, req.session_id.as_deref(), "verified", &m);
            (StatusCode::OK, Json(VerifyResp { signed_in: true, mode: "approved".into(), version_hash: Some(exp_vh), error: None }))
        }))
        .route("/api/handoff/start", post(move |State(st): State<AppState>, Json(req): Json<HandoffStartReq>| async move {
            let sid = next_nonce(); let recipe_text = req.recipe_text.unwrap_or_default();
            let vh = (req.action == "approve").then(|| sha256_hex(recipe_text.as_bytes()));
            let auth_url = format!("http://localhost:{base_port}/?session={sid}");
            st.inner.lock().unwrap().handoffs.insert(sid.clone(), HandoffSession {
                session_id: sid.clone(), action: req.action, recipe_text, version_hash: vh.clone(), status: "pending".into(), detail: "Waiting for passkey in system browser.".into(),
            });
            println!("REEVE_HANDOFF_URL={auth_url}");
            if std::env::var("REEVE_NO_OPEN").is_err() { let _ = std::process::Command::new("open").arg(&auth_url).spawn(); }
            Json(HandoffStartRes { session_id: sid, auth_url, version_hash: vh })
        }))
        .route("/api/handoff/status", get(|State(st): State<AppState>, Query(q): Query<SessionQuery>| async move {
            let s = st.inner.lock().unwrap().handoffs.get(&q.session).cloned();
            (if s.is_some() { StatusCode::OK } else { StatusCode::NOT_FOUND }, Json(s))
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
            let message = match req.choice.as_str() { "send_now" => "Scheduled: 3 reminders queued with a 10-minute undo window.", "wait_monday" => "Waiting until Monday. Nothing was sent.", _ => "No change recorded." };
            Json(DecisionResp { message })
        }))
        .route("/api/log", post(|body: String| async move { println!("{body}"); StatusCode::NO_CONTENT }))
        .route("/api/metrics", post(|State(st): State<AppState>, Json(req): Json<TapReq>| async move {
            st.inner.lock().unwrap().tap_ms.push(req.tap_ms); StatusCode::NO_CONTENT
        }).get(|State(st): State<AppState>| async move {
            let g = st.inner.lock().unwrap();
            Json(serde_json::json!({ "tap_ms": g.tap_ms, "passkey_mode": g.passkey_mode, "passkey_error": g.passkey_error }))
        }))
        .with_state(AppState::default()).layer(middleware::from_fn(cors));
    if serve_web { router = router.route("/", get(|| async { Html(INDEX_HTML) })); }
    router
}

pub async fn run_web(port: u16) {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await.expect("bind web port");
    let bound = listener.local_addr().unwrap().port();
    println!("REEVE_WEB_READY http://localhost:{bound}");
    axum::serve(listener, api_router(true, bound)).await.expect("serve web");
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
    let listener = rt.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).expect("bind mock api");
    let port = listener.local_addr().unwrap().port();
    println!("REEVE_API_PORT={port}");
    std::thread::spawn(move || { rt.block_on(async move { axum::serve(listener, api_router(true, port)).await.expect("serve mock api"); }); });
    tauri::Builder::default()
        .setup(move |app| {
            let script = format!("window.__REEVE_API__ = 'http://localhost:{port}'; window.__REEVE_DESKTOP_INIT__ = performance.now();");
            WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into())).title("Reeve").inner_size(480.0, 760.0).initialization_script(&script).build()?;
            Ok(())
        })
        .run(tauri::generate_context!()).expect("error while running tauri application");
}
