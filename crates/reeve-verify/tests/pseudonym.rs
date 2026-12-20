use reeve_verify::{Kind, Pseudonymizer};

// Synthetic people only.
const NAMES: [&str; 10] = [
    "Ani Contoh",
    "Budi Contoh",
    "Citra Contoh",
    "Dewi Contoh",
    "Eko Contoh",
    "Fitri Contoh",
    "Gita Contoh",
    "Hadi Contoh",
    "Indra Contoh",
    "Joko Contoh",
];

fn book() -> Pseudonymizer {
    let mut p = Pseudonymizer::new("Penghuni");
    for (i, n) in NAMES.iter().enumerate() {
        p.register(Kind::Name, n);
        p.register(Kind::Phone, &format!("+62 812-0000-00{i:02}"));
    }
    p.register(Kind::Room, "K03");
    p
}

#[test]
fn aliases_are_stable_and_in_order() {
    let mut p = Pseudonymizer::new("Penghuni");
    assert_eq!(p.register(Kind::Name, "X Contoh"), "Penghuni A");
    assert_eq!(p.register(Kind::Name, "Y Contoh"), "Penghuni B");
    assert_eq!(p.register(Kind::Name, "x contoh"), "Penghuni A");
    assert_eq!(p.register(Kind::Phone, "+62 812-0000-0001"), "[phone A]");
    assert_eq!(p.register(Kind::Phone, "0812 0000 0001"), "[phone A]");
}

#[test]
fn prompt_gets_the_alias_and_the_recipient_gets_the_name() {
    let p = book();
    let prompt = p.redact("Remind Budi Contoh (+62 812-0000-0001) in K03 about the bill.");
    assert_eq!(
        prompt,
        "Remind Penghuni B ([phone B]) in [unit A] about the bill."
    );
    assert!(p.guard_prompt(&prompt).is_ok());
    let reply = p.restore(
        "Hello Penghuni B, the bill for Penghuni C is open.",
        "Budi Contoh",
    );
    assert_eq!(reply, "Hello Budi Contoh, the bill for Penghuni C is open.");
    // The recipient's own name is fine, anyone else's is not.
    assert!(p.scan(&reply, Some("Budi Contoh")).is_empty());
    assert!(!p.scan("Hello Budi Contoh", Some("Ani Contoh")).is_empty());
}

#[test]
fn longest_name_wins_and_words_are_whole() {
    let mut p = Pseudonymizer::new("Person");
    p.register(Kind::Name, "Budi");
    p.register(Kind::Name, "Budi Contoh");
    assert_eq!(
        p.redact("Budi Contoh and Budi, not Budiman"),
        "Person B and Person A, not Budiman"
    );
}

#[test]
fn leak_test_ten_planted_values_across_twenty_prompts() {
    let p = book();
    let mut blocked = 0;
    for i in 0..20 {
        let name = NAMES[i % 10];
        let text = if i % 2 == 0 {
            format!("Please remind {name} about the invoice.")
        } else {
            format!("Call +62 812-0000-00{:02} about invoice {i}.", i % 10)
        };
        let leaks = p.guard_prompt(&text).unwrap_err();
        assert!(leaks.iter().all(|l| l.start < l.end && l.end <= text.len()));
        blocked += 1;
        // The same prompt after redaction passes.
        assert!(p.guard_prompt(&p.redact(&text)).is_ok());
    }
    assert_eq!(blocked, 20);
}

#[test]
fn phone_spelling_variants_are_caught() {
    let p = book();
    for v in [
        "0812-0000-0003",
        "6281200000003",
        "+62 812 0000 0003",
        "(0812) 0000.0003",
    ] {
        assert!(
            !p.scan(&format!("call {v} now"), None).is_empty(),
            "missed: {v}"
        );
    }
    assert!(p.scan("order 12345 total 99", None).is_empty());
}

#[test]
fn leaks_do_not_contain_the_matched_text() {
    let leaks = book().scan("Ani Contoh", None);
    assert_eq!(
        format!("{leaks:?}"),
        "[Leak { kind: Name, start: 0, end: 10 }]"
    );
}
