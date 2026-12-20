use dioxus::prelude::*;

const CSS: &str = r#"
:root { color-scheme: light; font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif; }
* { box-sizing: border-box; }
body { margin: 0; background: #f6f7f9; color: #111827; line-height: 1.5; }
.wrap { max-width: 680px; margin: 0 auto; padding: 16px 16px 88px; }
header { display: flex; justify-content: space-between; align-items: center; gap: 12px; margin-bottom: 16px; }
h1 { font-size: 1.25rem; margin: 0; }
h2 { font-size: 1.05rem; margin: 0 0 8px; }
.muted { color: #4b5563; font-size: 0.9rem; margin: 0; }
.card { background: #fff; border: 1px solid #e5e7eb; border-radius: 12px; padding: 16px; margin-bottom: 14px; }
.row { display: flex; justify-content: space-between; align-items: flex-start; gap: 12px; padding: 10px 0; border-top: 1px solid #f3f4f6; }
.row:first-of-type { border-top: 0; padding-top: 4px; }
.badge { display: inline-block; padding: 2px 10px; border-radius: 999px; font-size: 0.8rem; background: #eef2ff; color: #1e40af; white-space: nowrap; }
.badge.ok { background: #ecfdf5; color: #065f46; }
.badge.pause { background: #f3f4f6; color: #374151; }
.actions { display: flex; flex-wrap: wrap; gap: 8px; margin: 12px 0; }
button { min-height: 44px; padding: 10px 14px; border-radius: 10px; border: 1px solid #d1d5db; background: #fff; color: #111827; font-size: 0.95rem; cursor: pointer; font-weight: 500; }
button.primary { background: #1d4ed8; color: #fff; border-color: #1d4ed8; }
button:focus-visible { outline: 3px solid #1d4ed8; outline-offset: 2px; }
.explain { background: #f8fafc; border-left: 3px solid #1d4ed8; padding: 10px 12px; margin: 10px 0; font-size: 0.92rem; }
nav.tabbar { position: fixed; bottom: 0; left: 0; right: 0; background: #fff; border-top: 1px solid #e5e7eb; display: grid; grid-template-columns: repeat(4, 1fr); gap: 4px; padding: 6px 8px; }
nav.tabbar button { border: 0; background: transparent; font-size: 0.88rem; min-height: 44px; }
nav.tabbar button[aria-current="page"] { color: #1d4ed8; font-weight: 700; background: #eff6ff; }
"#;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Today,
    Recipes,
    Decisions,
    Receipts,
}

#[derive(Clone, Copy)]
struct RecipeItem {
    name: &'static str,
    summary: &'static str,
    status: &'static str,
    kind: &'static str,
}

const RECIPES: [RecipeItem; 4] = [
    RecipeItem {
        name: "Due-date reminder (example: rent)",
        summary: "Three days before a due date, Reeve prepares a polite reminder for customers or tenants, and asks you before sending.",
        status: "Active",
        kind: "ok",
    },
    RecipeItem {
        name: "Unpaid invoice follow-up",
        summary: "Five days after a bill or invoice is due, Reeve checks unpaid orders and prepares a gentle follow-up.",
        status: "Needs approval",
        kind: "wait",
    },
    RecipeItem {
        name: "Weekly marketing post",
        summary: "Every Monday at 09:00, Reeve drafts a short product post from your catalog and asks before publishing.",
        status: "Active",
        kind: "ok",
    },
    RecipeItem {
        name: "Daily cash summary",
        summary: "Every evening at 19:00, Reeve totals today's money in and money out into one plain note.",
        status: "Paused",
        kind: "pause",
    },
];

fn main() {
    dioxus::launch(App);
}

#[component]
fn App() -> Element {
    let mut tab = use_signal(|| Tab::Today);
    let mut signed_in = use_signal(|| Option::<String>::None);
    let mut auth_msg = use_signal(|| "Not signed in yet.".to_string());
    let mut show_explain = use_signal(|| false);
    let mut decision_reply = use_signal(|| Option::<String>::None);

    let on_passkey = move |_| {
        auth_msg.set("Checking passkey...".to_string());
        spawn(async move {
            let js = r#"
                return await (async () => {
                  try {
                    if (!window.PublicKeyCredential || !navigator.credentials) {
                      return { ok: false, msg: "Passkey is not available in this window." };
                    }
                    const base = location.protocol === "http:" ? "" : "http://localhost:4184";
                    const optRes = await fetch(base + "/api/passkey/options", { method: "POST" });
                    const opts = await optRes.json();
                    const dec = (s) => Uint8Array.from(atob(s), c => c.charCodeAt(0));
                    const cred = await navigator.credentials.create({
                      publicKey: {
                        challenge: dec(opts.challenge),
                        rp: { id: opts.rp_id, name: "Reeve" },
                        user: { id: dec(opts.user_id), name: "kost-melati", displayName: "Kost Melati Owner" },
                        pubKeyCredParams: [{ type: "public-key", alg: -7 }],
                        authenticatorSelection: { userVerification: "preferred" },
                        timeout: 15000
                      }
                    });
                    await navigator.credentials.get({
                      publicKey: {
                        challenge: dec(opts.challenge),
                        rpId: opts.rp_id,
                        allowCredentials: [{ type: "public-key", id: cred.rawId }],
                        userVerification: "preferred",
                        timeout: 15000
                      }
                    });
                    const verRes = await fetch(base + "/api/passkey/verify", {
                      method: "POST",
                      headers: { "content-type": "application/json" },
                      body: JSON.stringify({ credential_id: cred.id, mode: "virtual" })
                    });
                    const ver = await verRes.json();
                    return ver.ok
                      ? { ok: true, owner: ver.owner, msg: "Signed in with passkey for " + ver.owner + "." }
                      : { ok: false, msg: "Passkey check failed." };
                  } catch (e) {
                    return { ok: false, msg: "Passkey unavailable: " + (e && e.message ? e.message : String(e)) };
                  }
                })();
            "#;
            match document::eval(js).await {
                Ok(val) => {
                    let ok = val.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
                    let msg = val.get("msg").and_then(|v| v.as_str()).unwrap_or("Passkey check done.").to_string();
                    if ok {
                        let owner = val.get("owner").and_then(|v| v.as_str()).unwrap_or("Owner").to_string();
                        signed_in.set(Some(owner));
                    }
                    auth_msg.set(msg);
                }
                Err(e) => auth_msg.set(format!("Passkey error: {e}")),
            }
        });
    };

    let mut choose = move |label: &'static str| {
        decision_reply.set(Some(format!("Saved choice: {label}. You can undo for 10 minutes.")));
        spawn(async move {
            let js = format!(
                r#"const base = location.protocol === "http:" ? "" : "http://localhost:4184";
                   fetch(base + "/api/decision", {{ method: "POST", headers: {{ "content-type": "application/json" }}, body: JSON.stringify({{ choice: {:?} }}) }}).catch(() => {{}}); return true;"#,
                label
            );
            let _ = document::eval(&js).await;
        });
    };

    let show_decision = matches!(tab(), Tab::Today | Tab::Decisions);
    let show_recipes = matches!(tab(), Tab::Today | Tab::Recipes);
    let show_receipts = tab() == Tab::Receipts;

    rsx! {
        style { "{CSS}" }
        div { class: "wrap",
            header {
                div {
                    h1 { "Kost Melati" }
                    p { class: "muted", "{auth_msg}" }
                }
                button {
                    r#type: "button",
                    class: "primary",
                    id: "passkey-signin",
                    onclick: on_passkey,
                    if signed_in().is_some() { "Signed in" } else { "Sign in with passkey" }
                }
            }

            main {
                if show_decision {
                    section { class: "card", "aria-label": "Pending decision",
                        h2 { "Reeve wants to remind 3 tenants whose rent is due in 3 days. Send now?" }
                        div { class: "actions",
                            button { r#type: "button", class: "primary", onclick: move |_| choose("Send reminders now"),
                                "Send reminders now (Recommended)"
                            }
                            button { r#type: "button", onclick: move |_| choose("Wait until Monday"),
                                "Wait until Monday"
                            }
                            button { r#type: "button", onclick: move |_| choose("Let me edit the message"),
                                "Let me edit the message"
                            }
                            button { r#type: "button", "aria-expanded": "{show_explain}", onclick: move |_| show_explain.toggle(),
                                "Explain first"
                            }
                        }
                        if show_explain() {
                            div { class: "explain", role: "region", "aria-label": "Plain explanation",
                                "Reeve checked rooms T01, T02 and T03. None are marked paid for this period. Choosing Send reminders now queues polite WhatsApp reminders with a 10-minute undo window before any message leaves."
                            }
                        }
                        p { class: "muted", "Recommended because polite wording passed checks and includes a 10-minute undo window." }
                        p { class: "muted", "Impact: 3 tenants get a reminder for Rp4.500.000 of upcoming rent. Risk: someone who paid in cash today can be marked paid during the 10-minute undo window. Cost: Free (Rp0). If unanswered by 18:00: waits until Monday." }
                        if let Some(reply) = decision_reply() {
                            p { role: "status", "aria-live": "polite", strong { "{reply}" } }
                        }
                    }
                }

                if show_recipes {
                    section { class: "card", "aria-label": "Your recipes",
                        h2 { "Recipes" }
                        for item in RECIPES {
                            div { class: "row",
                                div {
                                    strong { "{item.name}" }
                                    p { class: "muted", "{item.summary}" }
                                }
                                span { class: if item.kind == "ok" { "badge ok" } else if item.kind == "pause" { "badge pause" } else { "badge" }, "{item.status}" }
                            }
                        }
                    }
                }

                if show_receipts {
                    section { class: "card", "aria-label": "Recent receipts",
                        h2 { "Recent receipts" }
                        div { class: "row", div { strong { "R-0102" } p { class: "muted", "Prepared 3 rent reminders for review." } } span { class: "badge ok", "Verified" } }
                        div { class: "row", div { strong { "R-0101" } p { class: "muted", "Saved daily cash summary for Kost Melati." } } span { class: "badge ok", "Verified" } }
                        div { class: "row", div { strong { "R-0100" } p { class: "muted", "Checked unpaid rooms at 08:00." } } span { class: "badge ok", "Verified" } }
                    }
                }
            }
        }

        nav { class: "tabbar", "aria-label": "Main sections",
            button { r#type: "button", "aria-current": if tab() == Tab::Today { "page" } else { "false" }, onclick: move |_| tab.set(Tab::Today), "Today" }
            button { r#type: "button", "aria-current": if tab() == Tab::Recipes { "page" } else { "false" }, onclick: move |_| tab.set(Tab::Recipes), "Recipes" }
            button { r#type: "button", "aria-current": if tab() == Tab::Decisions { "page" } else { "false" }, onclick: move |_| tab.set(Tab::Decisions), "Decisions" }
            button { r#type: "button", "aria-current": if tab() == Tab::Receipts { "page" } else { "false" }, onclick: move |_| tab.set(Tab::Receipts), "Receipts" }
        }
    }
}
