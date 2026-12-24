//! T-VF-816: the Rust Validator gives the same rule ids and messages as the TypeScript Validator on
//! every draft in `validator-parity/cases.json` (written by `packages/crew/test/validator-parity.test.ts`).
//! Every planted bad draft is blocked and every passing draft passes. Synthetic text only.

use reeve_verify::validator::{rupiah_in, validate, Facts, RULES};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;

fn load() -> (BTreeMap<String, Facts>, Vec<Value>) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/06-design/rnd/fixtures/validator-parity/cases.json");
    let v: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let facts = serde_json::from_value(v["facts"].clone()).unwrap();
    (facts, v["cases"].as_array().unwrap().clone())
}

#[test]
fn same_hits_as_typescript_on_every_case() {
    let (facts, cases) = load();
    assert!(cases.len() >= 60, "fixture shrank to {} cases", cases.len());
    for c in &cases {
        let name = c["name"].as_str().unwrap();
        let f = &facts[c["facts"].as_str().unwrap()];
        let checks: Option<Vec<&str>> = c.get("checks").map(|a| {
            a.as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_str().unwrap())
                .collect()
        });
        let got: Vec<(String, String)> =
            validate(c["text"].as_str().unwrap(), f, checks.as_deref())
                .into_iter()
                .map(|h| (h.rule.to_string(), h.message))
                .collect();
        let want: Vec<(String, String)> = c["hits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| {
                (
                    h["rule"].as_str().unwrap().into(),
                    h["message"].as_str().unwrap().into(),
                )
            })
            .collect();
        assert_eq!(got, want, "case: {name}");
    }
}

#[test]
fn planted_bad_drafts_are_blocked_and_the_good_one_passes() {
    let (facts, cases) = load();
    let kos = &facts["kos"];
    let good = &cases[0];
    assert!(validate(good["text"].as_str().unwrap(), kos, None).is_empty());
    let planted: Vec<&Value> = cases
        .iter()
        .filter(|c| c["name"].as_str().unwrap().starts_with("planted"))
        .collect();
    assert_eq!(planted.len(), 12);
    for c in planted {
        let name = c["name"].as_str().unwrap();
        let rule = &name[name.find('(').unwrap() + 1..name.find(')').unwrap()];
        let hits = validate(c["text"].as_str().unwrap(), kos, None);
        assert!(
            hits.iter().any(|h| h.rule == rule),
            "{name} was not blocked on {rule}"
        );
    }
}

#[test]
fn every_rule_is_exercised_by_the_fixture() {
    let (_, cases) = load();
    for rule in RULES {
        let seen = cases.iter().any(|c| {
            c["hits"]
                .as_array()
                .unwrap()
                .iter()
                .any(|h| h["rule"] == rule)
        });
        assert!(seen, "no fixture case trips {rule}");
    }
}

#[test]
fn rupiah_shapes_are_read_like_typescript() {
    assert_eq!(
        rupiah_in("Rp1.500.000 dan Rp 1,5 jt dan 2 juta dan Rp500 ribu"),
        vec![1_500_000.0, 1_500_000.0, 2_000_000.0, 500_000.0]
    );
    // Zero is an amount; digits without "Rp" or a unit are not.
    assert_eq!(rupiah_in("Rp0 dan Kamar 12345"), vec![0.0]);
    assert_eq!(rupiah_in("0 juta dan Rp 0,0 jt"), vec![0.0, 0.0]);
}

#[test]
fn drafts_for_other_kinds_of_text_use_the_same_rules() {
    // A made-up invoice reminder and a made-up subscription notice, not tied to boarding houses.
    let facts = Facts {
        prices: vec![2_400_000, 99_000],
        allowed_domains: vec!["example.test".into()],
        max_length: 300,
        ..Facts::default()
    };
    let invoice = "Invoice INV-0042 sebesar Rp2.400.000 jatuh tempo Jumat. Bayar di https://pay.example.test/inv-42 (dibuat dengan bantuan AI)";
    assert!(validate(invoice, &facts, None).is_empty());
    let bad = "Langganan Rp129.000, paling murah, hubungi 081200000001";
    let rules: Vec<_> = validate(bad, &facts, None)
        .into_iter()
        .map(|h| h.rule)
        .collect();
    assert_eq!(rules, vec!["R03", "R10", "R15", "R24"]);
}
