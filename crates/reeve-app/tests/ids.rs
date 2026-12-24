//! Ids in the receipts are made from hashes. Some of those are digits and nothing else, and a receipt
//! may not hold what looks like a phone, identity or card number (BR-014).

mod common;

use common::Program;
use reeve_app::owner_code::OwnerCode;
use reeve_receipts::PiiScanner;
use serde_json::json;

/// The id of a question is made from the number of its chat line. The id of line 375 is sixteen digits
/// and nothing else, which is what an identity number looks like, so its receipt was refused and Reeve
/// stopped for good.
#[test]
fn no_line_of_the_chat_can_stop_the_program() {
    let mut p = Program::new(true);
    p.approved(&[("Sari Contoh", 20, 5)]);
    for _ in 0..375 {
        p.says("K01", "ok");
    }
    p.says("K01", "is parking included?");
    assert_eq!(p.get("/status")["mode"], "running");
    let card = p.only("customer_asks");
    p.decide(&card, json!({"answer": "own_words", "text": "Yes, it is."}));
    p.wait(601);
    let said = p.thread("K01");
    assert!(said.last().unwrap().1.starts_with("Yes, it is."));
    assert_eq!(p.get("/receipts")["adds_up"], true);
}

/// The id of the owner code is made by chance, once, at the first start. With one that looked like a
/// phone number the owner could never approve anything.
#[test]
fn the_id_of_an_owner_code_never_looks_like_a_phone_number() {
    let mut random = [7; 32];
    random[16..22].copy_from_slice(&[0x08, 0x12, 0x34, 0x56, 0x78, 0x90]);
    let mut code = OwnerCode::choose("482915", random, 2).unwrap();
    let there = code.check("482915", 1_800_000_000).unwrap();
    let id = there.credential_id();
    assert_eq!(id, "owner-code-g81234567890");
    let nobody = PiiScanner::new(Vec::<String>::new());
    assert!(nobody.scan_str(id).is_empty());
    assert!(!nobody.scan_str("owner-code-081234567890").is_empty());
}
