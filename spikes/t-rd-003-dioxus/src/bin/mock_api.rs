use axum::{extract::{Query, State}, http::{HeaderValue, Method, StatusCode}, response::Html, routing::{get, post}, Json, Router};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use ring::signature::{UnparsedPublicKey, ECDSA_P256_SHA256_ASN1};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, net::SocketAddr, path::PathBuf, sync::{atomic::{AtomicU64, Ordering}, Arc}};
use tokio::sync::Mutex;
use tower_http::{cors::CorsLayer, services::{ServeDir, ServeFile}};

static SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Default)]
struct AppState {
    keys: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    challenges: Arc<Mutex<HashMap<String, Option<String>>>>,
    handoffs: Arc<Mutex<HashMap<String, HandoffSession>>>,
    last_decision: Arc<Mutex<Option<String>>>,
}

#[derive(Clone, Serialize)]
struct HandoffSession { session_id: String, action: String, recipe_text: String, version_hash: Option<String>, status: String, detail: String, owner: Option<String> }
#[derive(Serialize)]
struct ChallengeRes { challenge: String, rp_id: &'static str, user_id: &'static str, version_hash: Option<String> }
#[derive(Deserialize)] struct ApproveOptsReq { recipe_text: String }
#[derive(Deserialize)] struct HandoffStartReq { action: String, recipe_text: Option<String> }
#[derive(Serialize)] struct HandoffStartRes { session_id: String, auth_url: String, version_hash: Option<String> }
#[derive(Deserialize)] struct SessionQuery { session: String }
#[derive(Deserialize)] struct DecisionReq { choice: String }
#[derive(Serialize)] struct DecisionRes { ok: bool, saved_choice: String }
#[derive(Serialize)] struct VerifyRes { ok: bool, owner: Option<&'static str>, version_hash: Option<String>, msg: String }

#[derive(Deserialize)]
struct VerifyReq {
    credential_id: String, client_data_json: String, authenticator_data: String, signature: String,
    public_key_spki: Option<String>, recipe_text: Option<String>, version_hash: Option<String>, session_id: Option<String>,
}

fn sha256(b: &[u8]) -> [u8; 32] { let mut h = Sha256::new(); h.update(b); h.finalize().into() }
fn sha256_hex(b: &[u8]) -> String { sha256(b).iter().map(|x| format!("{x:02x}")).collect() }
fn next_nonce() -> String { format!("nonce-{}", SEQ.fetch_add(1, Ordering::Relaxed)) }

fn parse_challenge(cdj_b64: &str) -> String {
    URL_SAFE_NO_PAD.decode(cdj_b64).ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v.get("challenge").and_then(|c| c.as_str()).map(str::to_string))
        .unwrap_or_default()
}

fn verify_assertion(req: &VerifyReq, expected_challenge: &str, spki: &[u8]) -> Result<(), &'static str> {
    let cdj_bytes = URL_SAFE_NO_PAD.decode(&req.client_data_json).map_err(|_| "Bad clientDataJSON.")?;
    let cdj: serde_json::Value = serde_json::from_slice(&cdj_bytes).map_err(|_| "Bad clientDataJSON.")?;
    if cdj.get("type").and_then(|v| v.as_str()) != Some("webauthn.get") { return Err("Refused: unexpected ceremony."); }
    if cdj.get("challenge").and_then(|v| v.as_str()) != Some(expected_challenge) { return Err("Refused: challenge mismatch."); }
    if cdj.get("origin").and_then(|v| v.as_str()) != Some("http://localhost:4184") { return Err("Refused: unexpected origin."); }
    let auth = URL_SAFE_NO_PAD.decode(&req.authenticator_data).map_err(|_| "Bad authenticatorData.")?;
    if auth.len() < 37 || auth[..32] != sha256(b"localhost") { return Err("Refused: RP ID mismatch."); }
    if auth[32] & 0x05 != 0x05 { return Err("Refused: user verification missing."); }
    let sig = URL_SAFE_NO_PAD.decode(&req.signature).map_err(|_| "Bad signature.")?;
    if spki.len() != 91 || spki[26] != 0x04 { return Err("Refused: unsupported public key."); }
    let mut signed = Vec::with_capacity(auth.len() + 32);
    signed.extend_from_slice(&auth);
    signed.extend_from_slice(&sha256(&cdj_bytes));
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, &spki[26..]).verify(&signed, &sig)
        .map_err(|_| "Refused: passkey signature verification failed.")
}

async fn set_handoff(st: &AppState, sid: Option<&str>, status: &str, detail: &str, owner: Option<&str>) {
    if let Some(id) = sid {
        if let Some(s) = st.handoffs.lock().await.get_mut(id) {
            s.status = status.into(); s.detail = detail.into();
            if let Some(o) = owner { s.owner = Some(o.into()); }
        }
    }
}

async fn passkey_options(State(st): State<AppState>) -> Json<ChallengeRes> {
    let challenge = URL_SAFE_NO_PAD.encode(sha256(format!("signin|{}", next_nonce()).as_bytes()));
    st.challenges.lock().await.insert(challenge.clone(), None);
    Json(ChallengeRes { challenge, rp_id: "localhost", user_id: "cmVldmUtb3duZXItdGVzdA", version_hash: None })
}

async fn approve_options(State(st): State<AppState>, Json(req): Json<ApproveOptsReq>) -> Json<ChallengeRes> {
    let vh = sha256_hex(req.recipe_text.as_bytes());
    let challenge = URL_SAFE_NO_PAD.encode(sha256(format!("{vh}|{}", next_nonce()).as_bytes()));
    st.challenges.lock().await.insert(challenge.clone(), Some(vh.clone()));
    Json(ChallengeRes { challenge, rp_id: "localhost", user_id: "cmVldmUtb3duZXItdGVzdA", version_hash: Some(vh) })
}

fn err_res(msg: &str) -> (StatusCode, Json<VerifyRes>) {
    (StatusCode::FORBIDDEN, Json(VerifyRes { ok: false, owner: None, version_hash: None, msg: msg.into() }))
}

async fn passkey_verify(State(st): State<AppState>, Json(req): Json<VerifyReq>) -> (StatusCode, Json<VerifyRes>) {
    let ch = parse_challenge(&req.client_data_json);
    if st.challenges.lock().await.remove(&ch).is_none() { return err_res("Refused: unknown challenge."); }
    if let Some(ref spki_b64) = req.public_key_spki {
        if let Ok(spki) = URL_SAFE_NO_PAD.decode(spki_b64) { st.keys.lock().await.insert(req.credential_id.clone(), spki); }
    }
    let Some(spki) = st.keys.lock().await.get(&req.credential_id).cloned() else { return err_res("Refused: unknown passkey."); };
    if let Err(e) = verify_assertion(&req, &ch, &spki) {
        set_handoff(&st, req.session_id.as_deref(), "refused", e, None).await;
        return err_res(e);
    }
    let msg = "Signed in with passkey for Test Owner.";
    set_handoff(&st, req.session_id.as_deref(), "verified", msg, Some("Test Owner")).await;
    (StatusCode::OK, Json(VerifyRes { ok: true, owner: Some("Test Owner"), version_hash: None, msg: msg.into() }))
}

async fn approve_verify(State(st): State<AppState>, Json(req): Json<VerifyReq>) -> (StatusCode, Json<VerifyRes>) {
    let ch = parse_challenge(&req.client_data_json);
    let Some(Some(exp_vh)) = st.challenges.lock().await.remove(&ch) else {
        let msg = "Refused: unknown or non-approval challenge.";
        set_handoff(&st, req.session_id.as_deref(), "refused", msg, None).await;
        return err_res(msg);
    };
    let sub_vh = req.recipe_text.as_deref().map(|t| sha256_hex(t.as_bytes())).or(req.version_hash.clone());
    if sub_vh.as_deref() != Some(&exp_vh) || req.version_hash.as_deref().is_some_and(|v| v != exp_vh) {
        let msg = "Refused: recipe version changed since approval challenge was issued.";
        set_handoff(&st, req.session_id.as_deref(), "refused", msg, None).await;
        return err_res(msg);
    }
    let Some(spki) = st.keys.lock().await.get(&req.credential_id).cloned() else {
        let msg = "Refused: sign in with passkey first.";
        set_handoff(&st, req.session_id.as_deref(), "refused", msg, None).await;
        return err_res(msg);
    };
    if let Err(e) = verify_assertion(&req, &ch, &spki) {
        set_handoff(&st, req.session_id.as_deref(), "refused", e, None).await;
        return err_res(e);
    }
    let msg = format!("Approved exact version {}.", &exp_vh[..12]);
    set_handoff(&st, req.session_id.as_deref(), "verified", &msg, Some("Test Owner")).await;
    (StatusCode::OK, Json(VerifyRes { ok: true, owner: Some("Test Owner"), version_hash: Some(exp_vh), msg }))
}

async fn handoff_start(State(st): State<AppState>, Json(req): Json<HandoffStartReq>) -> Json<HandoffStartRes> {
    let sid = next_nonce();
    let recipe_text = req.recipe_text.unwrap_or_default();
    let vh = (req.action == "approve").then(|| sha256_hex(recipe_text.as_bytes()));
    let auth_url = format!("http://localhost:4184/auth?session={sid}");
    st.handoffs.lock().await.insert(sid.clone(), HandoffSession {
        session_id: sid.clone(), action: req.action, recipe_text, version_hash: vh.clone(),
        status: "pending".into(), detail: "Waiting for passkey in system browser.".into(), owner: None,
    });
    println!("REEVE_HANDOFF_URL={auth_url}");
    if std::env::var("REEVE_NO_OPEN").is_err() { let _ = std::process::Command::new("open").arg(&auth_url).spawn(); }
    Json(HandoffStartRes { session_id: sid, auth_url, version_hash: vh })
}

async fn handoff_status(State(st): State<AppState>, Query(q): Query<SessionQuery>) -> (StatusCode, Json<Option<HandoffSession>>) {
    let s = st.handoffs.lock().await.get(&q.session).cloned();
    (if s.is_some() { StatusCode::OK } else { StatusCode::NOT_FOUND }, Json(s))
}

async fn decision_respond(State(st): State<AppState>, Json(req): Json<DecisionReq>) -> Json<DecisionRes> {
    *st.last_decision.lock().await = Some(req.choice.clone());
    Json(DecisionRes { ok: true, saved_choice: req.choice })
}

const AUTH_HTML: &str = r#"<!doctype html><meta charset="utf-8"><title>Reeve Passkey Check</title>
<body style="font-family:system-ui;max-width:480px;margin:40px auto;padding:16px">
<h1>Reeve localhost passkey</h1><p id="status">Loading...</p>
<button id="run" type="button">Continue with passkey</button>
<button id="tamper" type="button">Test changed version (refusal)</button>
<script>
const b64u=(b)=>btoa(String.fromCharCode(...new Uint8Array(b))).replace(/\+/g,"-").replace(/\//g,"_").replace(/=+$/,"");
const deb64u=(s)=>Uint8Array.from(atob(s.replace(/-/g,"+").replace(/_/g,"/")),c=>c.charCodeAt(0));
const sid=new URLSearchParams(location.search).get("session");
let sess=null;
fetch("/api/handoff/status?session="+encodeURIComponent(sid||"")).then(r=>r.json()).then(s=>{sess=s;document.getElementById("status").textContent=s?"Action: "+s.action:"Missing session.";});
async function go(tamper){
  const st=document.getElementById("status");
  if(!sess||sess.action==="signin"){
    const o=await(await fetch("/api/passkey/options",{method:"POST"})).json();
    const c=await navigator.credentials.create({publicKey:{challenge:deb64u(o.challenge),rp:{id:o.rp_id,name:"Reeve"},user:{id:deb64u(o.user_id),name:"owner-local",displayName:"Test Owner"},pubKeyCredParams:[{type:"public-key",alg:-7}],authenticatorSelection:{residentKey:"preferred",userVerification:"required"},timeout:15000}});
    localStorage.setItem("reeve_cred_id",c.id);
    const a=await navigator.credentials.get({publicKey:{challenge:deb64u(o.challenge),rpId:o.rp_id,allowCredentials:[{type:"public-key",id:c.rawId}],userVerification:"required",timeout:15000}});
    const r=await(await fetch("/api/passkey/verify",{method:"POST",headers:{"content-type":"application/json"},body:JSON.stringify({credential_id:a.id,public_key_spki:b64u(c.response.getPublicKey()),session_id:sid,client_data_json:b64u(a.response.clientDataJSON),authenticator_data:b64u(a.response.authenticatorData),signature:b64u(a.response.signature)})})).json();
    st.textContent=r.msg+" You can return to Reeve.";
  }else{
    const o=await(await fetch("/api/approve/options",{method:"POST",headers:{"content-type":"application/json"},body:JSON.stringify({recipe_text:sess.recipe_text})})).json();
    const cid=localStorage.getItem("reeve_cred_id");
    const a=await navigator.credentials.get({publicKey:{challenge:deb64u(o.challenge),rpId:o.rp_id,allowCredentials:cid?[{type:"public-key",id:deb64u(cid)}]:[],userVerification:"required",timeout:15000}});
    const r=await(await fetch("/api/approve/verify",{method:"POST",headers:{"content-type":"application/json"},body:JSON.stringify({credential_id:a.id,recipe_text:tamper?(sess.recipe_text+"!"):sess.recipe_text,version_hash:o.version_hash,session_id:sid,client_data_json:b64u(a.response.clientDataJSON),authenticator_data:b64u(a.response.authenticatorData),signature:b64u(a.response.signature)})})).json();
    st.textContent=r.msg;
  }
}
document.getElementById("run").onclick=()=>go(false);
document.getElementById("tamper").onclick=()=>go(true);
</script>"#;

#[tokio::main]
async fn main() {
    let static_dir = std::env::args().nth(1).map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("target/dx/reeve-dioxus-spike/release/web/public"));
    let cors = CorsLayer::new()
        .allow_origin([HeaderValue::from_static("http://localhost:4184"), HeaderValue::from_static("http://127.0.0.1:4184"), HeaderValue::from_static("dioxus://index.html")])
        .allow_methods([Method::GET, Method::POST]).allow_headers(tower_http::cors::Any);
    let index = static_dir.join("index.html");
    let app = Router::new()
        .route("/api/health", get(|| async { "ok" }))
        .route("/api/passkey/options", post(passkey_options))
        .route("/api/passkey/verify", post(passkey_verify))
        .route("/api/approve/options", post(approve_options))
        .route("/api/approve/verify", post(approve_verify))
        .route("/api/handoff/start", post(handoff_start))
        .route("/api/handoff/status", get(handoff_status))
        .route("/auth", get(|| async { Html(AUTH_HTML) }))
        .route("/api/decision", post(decision_respond))
        .fallback_service(ServeDir::new(&static_dir).fallback(ServeFile::new(index)))
        .layer(cors).with_state(AppState::default());
    let addr = SocketAddr::from(([127, 0, 0, 1], 4184));
    println!("mock-api listening on http://{addr}, serving {}", static_dir.display());
    axum::serve(tokio::net::TcpListener::bind(addr).await.unwrap(), app).await.unwrap();
}
