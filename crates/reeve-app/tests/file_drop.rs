//! T-UX-755: a file on the window. Synthetic files only: the invented ones of the cards.

mod common;

use common::Program;
use reeve_app::api::Tongue;
use serde_json::Value;

const ORDERS: &[u8] = include_bytes!("../../reeve-connectors/cards/tiktok-order-file/good-1.csv");
const NAMED: &str = "file/look/pesanan%20Desember.csv";
const KEEP: &str = "file/keep/tiktok-order-file/orders/ask/pesanan%20Desember.csv";

fn program() -> Program {
    let p = Program::new(false);
    p.set_up();
    p
}

fn look(p: &Program, path: &str, bytes: &[u8]) -> Value {
    let (status, seen) = p.file(&format!("/{path}"), bytes, Tongue::En);
    assert_eq!(status, 200, "{seen}");
    seen
}

fn refused(p: &Program, path: &str, bytes: &[u8]) -> String {
    let (status, body) = p.file(&format!("/{path}"), bytes, Tongue::En);
    assert_ne!(status, 200, "{body}");
    body["error"]["message"].as_str().unwrap().into()
}

fn state(p: &Program) -> String {
    std::fs::read_to_string(p.folder.join("state.json")).unwrap()
}

#[test]
fn looking_says_what_it_is_and_keeps_nothing() {
    let p = program();
    let before = state(&p);
    let seen = look(&p, NAMED, ORDERS);
    assert_eq!(seen["name"], "pesanan Desember.csv");
    assert_eq!(seen["what"], "card", "{seen}");
    assert_eq!(seen["words"], "TikTok Shop and Tokopedia: your orders");
    let card = &seen["cards"][0];
    assert_eq!((&card["id"], &card["thing"]), (&"tiktok-order-file".into(), &"orders".into()));
    assert!(card["lines"].as_u64().unwrap() > 0, "{card}");
    assert!(card["days"]["words"].as_str().unwrap().contains("December 2026"), "{card}");
    assert_eq!(card["why_not"], Value::Null);
    assert_eq!(seen["already"], Value::Null);
    // Nothing of the file, not even that it was looked at.
    assert_eq!(state(&p), before);
    assert!(!p.folder.join("book").exists());
    // A buyer of the file is nowhere in the answer.
    assert!(!seen.to_string().contains("Pembeli"), "{seen}");
}

#[test]
fn keeping_is_the_owners_press_and_the_same_file_is_said_to_be_read() {
    let p = program();
    let (status, kept) = p.file(&format!("/{KEEP}"), ORDERS, Tongue::Id);
    assert_eq!(status, 200, "{kept}");
    assert!(kept["message"].as_str().unwrap().starts_with("Disimpan di buku: "), "{kept}");
    assert_eq!(std::fs::read_dir(p.folder.join("book")).unwrap().count(), 1);
    let seen = look(&p, NAMED, ORDERS);
    assert!(seen["already"].as_str().unwrap().starts_with("You already read this file, on "), "{seen}");
    let no = refused(&p, KEEP, ORDERS);
    assert!(no.starts_with("You already read this file"), "{no}");
    assert_eq!(std::fs::read_dir(p.folder.join("book")).unwrap().count(), 1);
}

#[test]
fn a_file_that_no_card_knows_shows_the_names_of_its_columns_only() {
    let p = program();
    let seen = look(&p, "file/look/catatan.csv", b"Tanggal,Uang Masuk,Siapa\n2026-12-01,150000,Rina Contoh\n");
    assert_eq!(seen["what"], "unknown", "{seen}");
    assert_eq!(seen["words"], "Reeve does not know this file yet.");
    assert_eq!(seen["headings"], serde_json::json!(["Tanggal", "Uang Masuk", "Siapa"]));
    assert_eq!(seen["cards"], serde_json::json!([]));
    assert!(!seen.to_string().contains("Rina"), "{seen}");
}

#[test]
fn what_is_not_a_sheet_or_too_large_is_refused_in_words() {
    let p = program();
    for (name, bytes, says) in [
        ("kosong.csv", &b""[..], "This file has nothing in it."),
        ("foto.xlsx", &b"\x89PNG\r\n"[..], "This file is not what its name says"),
    ] {
        let no = refused(&p, &format!("file/look/{name}"), bytes);
        assert!(no.starts_with(says), "{name}: {no}");
    }
    let large = vec![b'a'; reeve_app::file_drop::MAX_FILE + 1];
    let no = refused(&p, "file/look/besar.csv", &large);
    assert!(no.starts_with("This file is larger than 50 MB."), "{no}");
    // 40 MB of rows: more than a file may have, and said so.
    let rows = "2026-12-01,150000\n".repeat(40 * 1024 * 1024 / 18);
    let no = refused(&p, "file/look/besar.csv", rows.as_bytes());
    assert!(no.starts_with("This file has more than 100,000 rows."), "{no}");
    assert!(!p.folder.join("book").exists());
}

#[test]
fn every_accepted_card_that_reads_a_file_is_one_the_program_knows() {
    let accepted: Value = serde_json::from_str(include_str!("../../reeve-connectors/cards/accepted.json")).unwrap();
    for card in accepted["cards"].as_array().unwrap() {
        let id = card["id"].as_str().unwrap();
        assert!(reeve_app::file_drop::card_ids().contains(&id), "{id} is accepted and not known to the screen");
    }
}

#[test]
fn a_statement_of_an_account_is_known_and_keeps_its_lines() {
    let p = program();
    for (card, bytes) in [
        ("bri-statement-file", &include_bytes!("../../reeve-connectors/cards/bri-statement-file/good-1.csv")[..]),
        ("mandiri-statement-file", &include_bytes!("../../reeve-connectors/cards/mandiri-statement-file/good-1.csv")[..]),
    ] {
        let seen = look(&p, "file/look/mutasi.csv", bytes);
        assert_eq!(seen["cards"][0]["id"], card, "{seen}");
        let (status, kept) = p.file(&format!("/file/keep/{card}/lines/ask/mutasi.csv"), bytes, Tongue::En);
        assert_eq!(status, 200, "{kept}");
    }
}
