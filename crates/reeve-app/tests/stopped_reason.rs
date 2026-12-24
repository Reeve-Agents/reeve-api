//! When Reeve says "could not write its records", a developer can tell which write failed and why:
//! the refusal holds a reason made of a file, a line and the name of what failed. It never holds a
//! name or a text of the owner. A refused receipt, a failed write and a full disk are different
//! words. All names are invented.

mod common;

use common::{Program, CODE};
use reeve_app::api::Tongue;
use reeve_app::web::Method;
use reeve_receipts::sha256_hex;
use serde_json::{json, Value};

/// Sets up, adds two people, and makes the proposal. Only the approval is left.
fn ready(p: &Program) -> Value {
    p.set_up();
    p.add("Sari Contoh", 1, 1_500_000);
    p.add("Budi Contoh", 1, 800_000);
    let words = "remind my tenants three days before the rent is due";
    let told = p.post("/tell", json!({"words": words, "pasted": null}));
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    p.post(&path, json!({"this_is_it": true}));
    p.only("approve_automation")
}

fn approve(p: &Program, card: &Value) -> (u16, Value) {
    let path = format!("/decisions/{}", card["id"].as_str().unwrap());
    p.call(
        Method::Post,
        &path,
        Tongue::En,
        json!({"answer": "approve", "owner_code": CODE}),
    )
}

/// The reason is a file and a line and the name of what failed: no word of the owner.
fn plain(reason: &str) {
    let (place, _) = reason.split_once(' ').unwrap_or((reason, ""));
    let (file, line) = place.split_once(':').expect(reason);
    assert!(file.ends_with(".rs"), "{reason}");
    assert!(line.parse::<u32>().is_ok(), "{reason}");
    for word in ["Sari", "Budi", "Contoh", "Kost", "482915"] {
        assert!(!reason.contains(word), "{reason}");
    }
}

/// The owner code id of a state written before ids were made safe: digits and nothing else, as a
/// phone number looks. The receipt of the approval was refused each time, and Reeve stopped.
fn old_owner_code_id(p: &mut Program, id: &str) {
    p.off();
    let path = p.folder.join("state.json");
    let text = std::fs::read_to_string(&path).unwrap();
    let (_, state) = text.split_once('\n').unwrap();
    let state = state.trim_end();
    let at = state.find("owner-code-").unwrap() + "owner-code-".len();
    let state = format!("{}{id}{}", &state[..at], &state[at + id.len()..]);
    let label: Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
    let label = json!({
        "format": label["format"],
        "receipts": label["receipts"],
        "last_receipt": label["last_receipt"],
        "sha256": sha256_hex(state.as_bytes()),
    });
    std::fs::write(&path, format!("{label}\n{state}\n")).unwrap();
    p.restart();
}

/// The failure of the red run of main, made to happen every time: an owner code id that looks like
/// a phone number. It is the only thing in an approval that is made by chance, and by chance it is
/// that about once in thirty thousand set-ups.
#[test]
fn an_owner_code_id_that_looks_like_a_phone_number_does_not_stop_an_approval() {
    let mut p = Program::new(true);
    p.set_up();
    old_owner_code_id(&mut p, "081234567890");
    let card = {
        p.add("Sari Contoh", 1, 1_500_000);
        let words = "remind my tenants three days before the rent is due";
        let told = p.post("/tell", json!({"words": words, "pasted": null}));
        let path = format!("/tell/{}", told["id"].as_str().unwrap());
        p.post(&path, json!({"this_is_it": true}));
        p.only("approve_automation")
    };
    let (status, body) = approve(&p, &card);
    assert_eq!(status, 200, "{body}");
    assert_eq!(p.get("/status")["mode"], "running");
    assert_eq!(p.get("/receipts")["adds_up"], true);
    // Twice, and after a restart: the same.
    p.restart();
    assert_eq!(p.get("/status")["mode"], "running");
}

/// A write that fails says where, and what failed. When it works again, Reeve goes on by itself.
#[test]
#[cfg(unix)]
fn a_failed_write_says_which_one_and_why_and_heals() {
    use std::os::unix::fs::PermissionsExt;
    let p = Program::new(true);
    let card = ready(&p);
    let folder = p.folder.clone();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o500)).unwrap();
    // The user of the tests may be allowed anyway (root): then nothing can be shown here.
    if std::fs::File::create(folder.join("probe")).is_ok() {
        let _ = std::fs::remove_file(folder.join("probe"));
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).unwrap();
        return;
    }
    let (status, body) = approve(&p, &card);
    let reason = body["error"]["reason"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(status, 503, "{body}");
    assert_eq!(body["error"]["code"], "stopped", "{body}");
    plain(&reason);
    assert!(reason.contains("PermissionDenied"), "{reason}");
    // The owner reads the same words as before: the reason is not for the screen.
    assert_eq!(
        body["error"]["message"],
        "Reeve could not write its records, so it did nothing."
    );
    // While it lasts, the next refusal says what failed first.
    // The folder is open again: the next call writes, and Reeve is running.
    let card = p.only("approve_automation");
    let (status, body) = approve(&p, &card);
    assert_eq!(status, 200, "{body}");
    assert_eq!(p.get("/status")["mode"], "running");
}

/// While it lasts, every refusal says what failed first.
#[test]
#[cfg(unix)]
fn the_next_refusal_names_the_first_failure() {
    use std::os::unix::fs::PermissionsExt;
    let p = Program::new(true);
    let card = ready(&p);
    let folder = p.folder.clone();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o500)).unwrap();
    if std::fs::File::create(folder.join("probe")).is_ok() {
        let _ = std::fs::remove_file(folder.join("probe"));
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).unwrap();
        return;
    }
    let first = approve(&p, &card).1;
    let second = approve(&p, &card).1;
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).unwrap();
    let (first, second) = (
        first["error"]["reason"].as_str().unwrap().to_string(),
        second["error"]["reason"].as_str().unwrap().to_string(),
    );
    plain(&first);
    assert!(second.starts_with("still stopped after "), "{second}");
    assert!(second.contains("PermissionDenied"), "{second}");
}
