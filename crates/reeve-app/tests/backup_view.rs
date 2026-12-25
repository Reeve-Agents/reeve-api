//! T-PL-964, the first step: the shapes of the backup are fixed and read right (`GET /backup`), and
//! what is not switched on yet (a new code, the check of the code, the way back) says so in words. The day asks for a copy once the first automation
//! is approved, and not before. All names are invented.

mod common;

use common::Program;
use serde_json::json;

#[test]
fn nothing_is_set_up_and_the_day_asks_only_after_the_first_approval() {
    let p = Program::new(true);
    p.set_up();
    let v = p.get("/backup");
    assert_eq!(v["mode"], "off");
    assert_eq!(v["asks"], false);
    assert!(v["folder"].is_null() && v["copies"].as_array().unwrap().is_empty());
    assert!(v["lost_code"].as_str().unwrap().contains("nobody can open"));
    assert_eq!(v["check_due"], false);
    drop(p);
    let p = Program::new(true);
    p.approved(&[("Sari Contoh", 1, 1_500_000)]);
    let v = p.get("/backup");
    assert_eq!(v["mode"], "off");
    assert_eq!(v["asks"], true, "{v:#}");
    // Survives a restart, and is the same read twice.
    let mut p = p;
    p.restart();
    assert_eq!(p.get("/backup"), v);
}

#[test]
fn what_is_not_switched_on_yet_says_so_and_changes_nothing() {
    let p = Program::new(true);
    p.set_up();
    let before = p.get("/backup");
    for (path, body) in [
        ("/backup", json!({"new_code": true, "owner_code": "482915"})),
        (
            "/backup",
            json!({"check_code": "AAAA-AAAA-AAAA-AAAA-AAAA-AAAA"}),
        ),
        (
            "/recover",
            json!({"recovery_code": "AAAA-AAAA-AAAA-AAAA-AAAA-AAAA", "new_owner_code": "739104"}),
        ),
    ] {
        let (status, said) = p.refused(path, body);
        assert_eq!(status, 422);
        assert!(said.contains("not switched on"), "{said}");
    }
    assert_eq!(p.get("/backup"), before);
    // A call with a field nobody knows is not read at all.
    let (status, _) = p.refused("/backup", json!({"copy_everything": true}));
    assert_eq!(status, 400);
}
