//! T-DP-920 Auditor check: the neutral pack format rejects malformed and cross-owner packs, and
//! installs no default business. Every pack here is synthetic.

use reeve_packs::format::{parse, validate, Claim, PackError, Registry, MAX_PACKS_PER_OWNER};
use serde_json::{json, Value};

fn sample(owner: &str, id: &str) -> Value {
    json!({
        "id": id,
        "owner": owner,
        "entity": {"en": "item", "id": "barang"},
        "statuses": [
            {"id": "ok", "label": {"en": "In stock", "id": "Ada"}, "tone": "ok"},
            {"id": "low", "label": {"en": "Running low", "id": "Menipis"}, "tone": "warn"}
        ],
        "card_types": [
            {"id": "reorder", "label": {"en": "Reorder", "id": "Pesan ulang"}, "kind": "rule"},
            {"id": "spend_cap", "label": {"en": "Spend cap", "id": "Batas belanja"}, "kind": "constraint"}
        ],
        "apps": ["sheet"],
        "hosts": ["api.example.test"],
        "bounds": [{"card_type": "spend_cap", "field": "amount", "min": 0, "max": 5000000}]
    })
}

fn load(v: &Value, owner: &str) -> Result<(), PackError> {
    validate(parse(v)?, owner).map(|_| ())
}

#[test]
fn a_new_registry_holds_no_pack_and_no_owner_has_a_default() {
    let r = Registry::new();
    assert!(r.is_empty());
    assert_eq!(r.len(), 0);
    assert!(r.ids("o01").is_empty());
    assert!(r.get("o01", "shop").is_none());
    assert_eq!(r.claim("o01", &["reorder"]), Claim::None);
}

#[test]
fn a_good_pack_passes_and_answers_its_bounds() {
    let v = sample("o01", "shop");
    let p = validate(parse(&v).unwrap(), "o01").unwrap();
    assert_eq!(p.id(), "shop");
    assert_eq!(p.owner(), "o01");
    assert!(p.has_card_type("reorder"));
    assert!(!p.has_card_type("late_fee"));
    // exact boundaries
    assert!(p.within_bound("spend_cap", "amount", 0));
    assert!(p.within_bound("spend_cap", "amount", 5_000_000));
    assert!(!p.within_bound("spend_cap", "amount", -1));
    assert!(!p.within_bound("spend_cap", "amount", 5_000_001));
    // no bound set: not decided here
    assert!(p.within_bound("reorder", "qty", 999));
}

#[test]
fn a_pack_with_no_hosts_apps_or_bounds_is_allowed() {
    let mut v = sample("o01", "shop");
    let o = v.as_object_mut().unwrap();
    o.remove("apps");
    o.remove("hosts");
    o.remove("bounds");
    assert_eq!(load(&v, "o01"), Ok(()));
}

#[test]
fn malformed_packs_are_all_refused_with_a_reason() {
    type Edit = fn(&mut Value);
    let cases: Vec<(&str, Edit, &str)> = vec![
        ("unknown field", |v| v["extra"] = json!(1), "malformed"),
        (
            "missing entity",
            |v| {
                v.as_object_mut().unwrap().remove("entity");
            },
            "malformed",
        ),
        (
            "statuses not a list",
            |v| v["statuses"] = json!("ok"),
            "malformed",
        ),
        (
            "unknown tone",
            |v| v["statuses"][0]["tone"] = json!("purple"),
            "malformed",
        ),
        (
            "unknown card kind",
            |v| v["card_types"][0]["kind"] = json!("magic"),
            "malformed",
        ),
        (
            "unknown field inside a status",
            |v| v["statuses"][0]["x"] = json!(1),
            "malformed",
        ),
        (
            "bound is text",
            |v| v["bounds"][0]["max"] = json!("big"),
            "malformed",
        ),
        ("pack id upper case", |v| v["id"] = json!("Shop"), "bad_id"),
        ("pack id empty", |v| v["id"] = json!(""), "bad_id"),
        (
            "pack id too long",
            |v| v["id"] = json!("a".repeat(33)),
            "bad_id",
        ),
        ("pack id with a slash", |v| v["id"] = json!("a/b"), "bad_id"),
        (
            "status id with a space",
            |v| v["statuses"][0]["id"] = json!("in stock"),
            "bad_id",
        ),
        (
            "card id starts with a digit",
            |v| v["card_types"][0]["id"] = json!("1x"),
            "bad_id",
        ),
        (
            "app id with a dot",
            |v| v["apps"][0] = json!("a.b"),
            "bad_id",
        ),
        (
            "empty label",
            |v| v["entity"]["en"] = json!(""),
            "bad_label",
        ),
        (
            "label with spaces around",
            |v| v["entity"]["id"] = json!(" barang"),
            "bad_label",
        ),
        (
            "label too long",
            |v| v["statuses"][0]["label"]["en"] = json!("x".repeat(61)),
            "bad_label",
        ),
        (
            "label with a control character",
            |v| v["card_types"][0]["label"]["id"] = json!("a\nb"),
            "bad_label",
        ),
        ("no statuses", |v| v["statuses"] = json!([]), "bad_count"),
        (
            "no card types",
            |v| v["card_types"] = json!([]),
            "bad_count",
        ),
        (
            "too many apps",
            |v| v["apps"] = json!((0..17).map(|i| format!("a{i}")).collect::<Vec<_>>()),
            "bad_count",
        ),
        (
            "too many hosts",
            |v| {
                v["hosts"] = json!((0..17)
                    .map(|i| format!("h{i}.example.test"))
                    .collect::<Vec<_>>())
            },
            "bad_count",
        ),
        (
            "duplicate status",
            |v| v["statuses"][1]["id"] = json!("ok"),
            "duplicate",
        ),
        (
            "duplicate card type",
            |v| v["card_types"][1]["id"] = json!("reorder"),
            "duplicate",
        ),
        (
            "duplicate app",
            |v| v["apps"] = json!(["sheet", "sheet"]),
            "duplicate",
        ),
        (
            "duplicate host",
            |v| v["hosts"] = json!(["a.example.test", "a.example.test"]),
            "duplicate",
        ),
        (
            "duplicate bound",
            |v| {
                let b = v["bounds"][0].clone();
                v["bounds"].as_array_mut().unwrap().push(b);
            },
            "duplicate",
        ),
        (
            "host with a scheme",
            |v| v["hosts"][0] = json!("https://a.example.test"),
            "bad_host",
        ),
        (
            "host with a path",
            |v| v["hosts"][0] = json!("a.example.test/x"),
            "bad_host",
        ),
        (
            "host with a wildcard",
            |v| v["hosts"][0] = json!("*.example.test"),
            "bad_host",
        ),
        (
            "host with a port",
            |v| v["hosts"][0] = json!("a.example.test:8080"),
            "bad_host",
        ),
        (
            "host upper case",
            |v| v["hosts"][0] = json!("A.example.test"),
            "bad_host",
        ),
        (
            "host is localhost",
            |v| v["hosts"][0] = json!("localhost"),
            "bad_host",
        ),
        (
            "host is a raw address",
            |v| v["hosts"][0] = json!("10.0.0.1"),
            "bad_host",
        ),
        (
            "host has no dot",
            |v| v["hosts"][0] = json!("intranet"),
            "bad_host",
        ),
        (
            "host starts with a dash",
            |v| v["hosts"][0] = json!("-a.example.test"),
            "bad_host",
        ),
        (
            "bound on an unknown card",
            |v| v["bounds"][0]["card_type"] = json!("late_fee"),
            "unknown_card_type",
        ),
        (
            "bound with no limit",
            |v| {
                v["bounds"][0].as_object_mut().unwrap().remove("min");
                v["bounds"][0].as_object_mut().unwrap().remove("max");
            },
            "bad_bound",
        ),
        (
            "bound with min above max",
            |v| {
                v["bounds"][0]["min"] = json!(10);
                v["bounds"][0]["max"] = json!(9);
            },
            "bad_bound",
        ),
        (
            "bound number out of range",
            |v| v["bounds"][0]["max"] = json!(2_000_000_000_000i64),
            "bad_bound",
        ),
        (
            "bound field is bad",
            |v| v["bounds"][0]["field"] = json!("A B"),
            "bad_id",
        ),
    ];
    for (name, edit, code) in cases {
        let mut v = sample("o01", "shop");
        edit(&mut v);
        let err = load(&v, "o01").expect_err(name);
        assert_eq!(err.code(), code, "{name}");
        assert!(!err.owner_message().is_empty(), "{name}");
    }
}

#[test]
fn the_data_must_be_an_object_at_all() {
    for v in [json!(null), json!([]), json!("pack"), json!(7)] {
        assert_eq!(parse(&v), Err(PackError::Malformed));
    }
}

#[test]
fn a_pack_for_another_owner_is_refused() {
    let v = sample("o02", "shop");
    let err = load(&v, "o01").unwrap_err();
    assert_eq!(err, PackError::CrossOwner);
    assert!(err.owner_message().contains("someone else"));
    // a bad owner id on either side is refused before anything else
    assert_eq!(
        load(&sample("O01", "shop"), "O01"),
        Err(PackError::BadOwner)
    );
    assert_eq!(load(&sample("o01", "shop"), ""), Err(PackError::BadOwner));
    assert_eq!(load(&sample("", "shop"), "o01"), Err(PackError::BadOwner));
}

#[test]
fn installing_for_a_different_owner_changes_nothing() {
    let mut r = Registry::new();
    let def = parse(&sample("o02", "shop")).unwrap();
    assert_eq!(r.install("o01", def), Err(PackError::CrossOwner));
    assert!(r.is_empty());
}

#[test]
fn one_owner_never_sees_another_owners_pack() {
    let mut r = Registry::new();
    r.install("o01", parse(&sample("o01", "shop")).unwrap())
        .unwrap();
    r.install("o02", parse(&sample("o02", "shop")).unwrap())
        .unwrap();
    assert_eq!(r.len(), 2);
    assert_eq!(r.get("o01", "shop").unwrap().owner(), "o01");
    assert_eq!(r.get("o02", "shop").unwrap().owner(), "o02");
    assert!(r.get("o03", "shop").is_none());
    assert_eq!(r.claim("o03", &["reorder"]), Claim::None);
    assert_eq!(r.ids("o01"), vec!["shop"]);
}

#[test]
fn a_second_install_of_the_same_id_is_refused_and_the_first_stays() {
    let mut r = Registry::new();
    r.install("o01", parse(&sample("o01", "shop")).unwrap())
        .unwrap();
    let mut other = sample("o01", "shop");
    other["entity"]["en"] = json!("thing");
    assert_eq!(
        r.install("o01", parse(&other).unwrap()),
        Err(PackError::AlreadyInstalled)
    );
    assert_eq!(r.get("o01", "shop").unwrap().def().entity.en, "item");
}

#[test]
fn an_owner_cannot_hold_more_than_the_limit() {
    let mut r = Registry::new();
    for i in 0..MAX_PACKS_PER_OWNER {
        r.install("o01", parse(&sample("o01", &format!("p{i}"))).unwrap())
            .unwrap();
    }
    let extra = parse(&sample("o01", "one_more")).unwrap();
    assert_eq!(r.install("o01", extra), Err(PackError::TooManyPacks));
    assert_eq!(r.len(), MAX_PACKS_PER_OWNER);
    // another owner is not affected
    r.install("o02", parse(&sample("o02", "p0")).unwrap())
        .unwrap();
}

#[test]
fn a_rulebook_is_claimed_by_one_pack_none_or_several() {
    let mut r = Registry::new();
    r.install("o01", parse(&sample("o01", "shop")).unwrap())
        .unwrap();
    assert_eq!(
        r.claim("o01", &["reorder", "spend_cap"]),
        Claim::One("shop".into())
    );
    // a card the pack does not know: no pack claims it, the generic view stays
    assert_eq!(r.claim("o01", &["reorder", "late_fee"]), Claim::None);
    assert_eq!(r.claim("o01", &[]), Claim::None);
    // two packs know the same cards: pick none
    let mut second = sample("o01", "kiosk");
    second["entity"]["en"] = json!("kiosk");
    r.install("o01", parse(&second).unwrap()).unwrap();
    assert_eq!(
        r.claim("o01", &["reorder"]),
        Claim::Several(vec!["kiosk".into(), "shop".into()])
    );
}

#[test]
fn errors_never_copy_the_packs_text() {
    let mut v = sample("o01", "shop");
    v["hosts"][0] = json!("secret-looking.example.test/path");
    let err = load(&v, "o01").unwrap_err();
    assert!(!err.owner_message().contains("secret"));
    assert!(!format!("{err:?}").contains("secret"));
}
