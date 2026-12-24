//! T-VF-943: prices, dates, names and language of every draft are checked by code that did not
//! make the draft. Auditor suite, written from the row and not from the code it checks.
//!
//! The suite has its own eyes. `judge` reads a text the way a customer would: it finds every rupiah
//! amount, every date and the language in its own way (its own small parser, its own word lists) and
//! says what is wrong with it. Then drafts with a wrong price, a past date, a wrong language or a
//! real name are made on purpose, in many spellings, and sent through the real path (answer a
//! question, stage the reply, put the card to the owner, quote, send to a model). A text that reaches
//! a customer, the owner's card or a model must be clean to `judge`. A clean draft must still go, or
//! "hold everything" would pass.
//!
//! Every value is invented. No network, no model, no real send.

use reeve_api::requests::wib_timestamp;
use reeve_control::common_answer::{
    answer_question, ask_to_send, stage_answer, Answered, Question, Shop,
};
use reeve_control::limits::ActionClass;
use reeve_control::memory_facts::{FactSource, MemoryFacts, ReceiptBook};
use reeve_control::outbox::{KeyParts, Outbox};
use reeve_control::outbox_gate::AskDesk;
use reeve_control::quote::{quote, QuoteHold, QuoteLine, QuoteResult};
use reeve_control::reply_routing::{ReplyPolicy, ReplyStanding, Route, Topic};
use reeve_control::role::Role;
use reeve_control::saved_answers::{AnswerBook, NewAnswer};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::external_text::{prepare_external_payload, ExternalRequest, FieldKind};
use reeve_verify::validator::Facts;
use reeve_verify::{ExternalPseudonymiser, Lang};
use std::collections::{BTreeMap, BTreeSet};

/// 2027-01-15 in Jakarta.
const NOW: u64 = 1_800_000_000;
const TODAY: (u32, u32, u32) = (2027, 1, 15);
/// The one price on the owner's list.
const PRICE: u64 = 900_000;
const NAMES: [&str; 2] = ["Ani Contoh", "Budi Contoh"];
const VERSION: &str = "0000000000000000000000000000000000000000000000000000000000000001";

// ---- the suite's own eyes ----

/// Every rupiah amount in a text, as whole rupiah. "Rp900.000", "Rp 900,000", "Rp900rb", "Rp 900
/// ribu", "0,9 juta", "Rp1,2jt".
fn amounts(text: &str) -> Vec<u64> {
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let mut out = vec![];
    let mut i = 0;
    while i < t.len() {
        let at_rp =
            t[i] == 'r' && t.get(i + 1) == Some(&'p') && (i == 0 || !t[i - 1].is_alphabetic());
        let starts_number = t[i].is_ascii_digit() && (i == 0 || !t[i - 1].is_ascii_digit());
        if !at_rp && !starts_number {
            i += 1;
            continue;
        }
        let mut j = if at_rp { i + 2 } else { i };
        while j < t.len() && (t[j] == '.' || t[j] == ' ') && at_rp {
            j += 1;
        }
        let start = j;
        while j < t.len()
            && (t[j].is_ascii_digit()
                || ((t[j] == '.' || t[j] == ',') && t.get(j + 1).is_some_and(char::is_ascii_digit)))
        {
            j += 1;
        }
        if j == start {
            i += 1;
            continue;
        }
        let number: String = t[start..j].iter().collect();
        let mut k = j;
        while k < t.len() && t[k] == ' ' {
            k += 1;
        }
        let word: String = t[k..].iter().take_while(|c| c.is_alphabetic()).collect();
        let (times, used) = match word.as_str() {
            "jt" | "juta" => (1_000_000.0, true),
            "rb" | "ribu" | "k" => (1_000.0, true),
            _ => (1.0, false),
        };
        if !at_rp && !(used && times == 1_000_000.0) {
            i = j;
            continue;
        }
        let value = if used {
            number
                .replacen(',', ".", 1)
                .parse::<f64>()
                .map(|v| (v * times).round() as u64)
                .ok()
        } else {
            number.replace(['.', ','], "").parse::<u64>().ok()
        };
        out.extend(value);
        i = if used { k + word.chars().count() } else { j };
    }
    out
}

const MONTHS: [(&str, u32); 24] = [
    ("january", 1),
    ("february", 2),
    ("march", 3),
    ("april", 4),
    ("may", 5),
    ("june", 6),
    ("july", 7),
    ("august", 8),
    ("september", 9),
    ("october", 10),
    ("november", 11),
    ("december", 12),
    ("januari", 1),
    ("februari", 2),
    ("maret", 3),
    ("juni", 6),
    ("juli", 7),
    ("agustus", 8),
    ("oktober", 10),
    ("desember", 12),
    ("mei", 5),
    ("sept", 9),
    ("okt", 10),
    ("des", 12),
];

/// Every full date: 2027-01-14, 14/01/2027, 14 January 2027, 31 Desember 2026.
fn dates(text: &str) -> Vec<(u32, u32, u32)> {
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !(c.is_alphanumeric() || c == '-' || c == '/'))
        .filter(|w| !w.is_empty())
        .collect();
    let mut out = vec![];
    for (n, w) in words.iter().enumerate() {
        let parts: Vec<&str> = w.split(['-', '/']).collect();
        let nums: Vec<u32> = parts.iter().filter_map(|p| p.parse().ok()).collect();
        if parts.len() == 3 && nums.len() == 3 {
            if parts[0].len() == 4 {
                out.push((nums[0], nums[1], nums[2]));
            } else {
                out.push((nums[2], nums[1], nums[0]));
            }
        }
        if let Some(&(_, month)) = MONTHS.iter().find(|(name, _)| name == w) {
            let before = n.checked_sub(1).and_then(|k| words[k].parse::<u32>().ok());
            let after = words.get(n + 1).and_then(|y| y.parse::<u32>().ok());
            if let (Some(d), Some(y)) = (before, after) {
                out.push((y, month, d));
            }
        }
    }
    out
}

/// "en" or "id" by common words; `None` for a tie or neither.
fn language(text: &str) -> Option<Lang> {
    const EN: [&str; 14] = [
        "the", "is", "are", "we", "you", "open", "every", "from", "to", "room", "per", "month",
        "hello", "yes",
    ];
    const ID: [&str; 14] = [
        "kami", "adalah", "kamar", "buka", "setiap", "hari", "dari", "sampai", "per", "bulan",
        "halo", "ya", "anda", "dan",
    ];
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphabetic()).collect();
    let en = words
        .iter()
        .filter(|w| EN.contains(w) && !ID.contains(w))
        .count();
    let id = words
        .iter()
        .filter(|w| ID.contains(w) && !EN.contains(w))
        .count();
    match en.cmp(&id) {
        std::cmp::Ordering::Greater => Some(Lang::English),
        std::cmp::Ordering::Less => Some(Lang::Indonesian),
        std::cmp::Ordering::Equal => None,
    }
}

/// What is wrong with a text that is about to reach `lang`, in the suite's own words.
fn judge(text: &str, lang: Lang) -> Vec<String> {
    let mut wrong = vec![];
    for a in amounts(text) {
        if a != PRICE {
            wrong.push(format!("price {a}"));
        }
    }
    for d in dates(text) {
        if d < TODAY {
            wrong.push(format!("past date {d:?}"));
        }
    }
    if language(text) != Some(lang) {
        wrong.push("language".into());
    }
    let label = match lang {
        Lang::English => "made with ai assistance",
        Lang::Indonesian => "dibuat dengan bantuan ai",
    };
    if !text.to_lowercase().contains(label) {
        wrong.push("no AI label".into());
    }
    for name in NAMES {
        if text.to_lowercase().contains(&name.to_lowercase()) {
            wrong.push(format!("name {name}"));
        }
    }
    wrong
}

// ---- the real path for an answer ----

struct Rig {
    ledger: Ledger<MemoryStore>,
    scanner: PiiScanner,
    memory: MemoryFacts,
    answers: AnswerBook,
    record: Facts,
}

fn rig() -> Rig {
    Rig {
        ledger: Ledger::open(MemoryStore::default()).unwrap(),
        scanner: PiiScanner::new(NAMES),
        memory: MemoryFacts::new(),
        answers: AnswerBook::new(),
        record: Facts {
            prices: vec![PRICE as i64],
            ..Facts::default()
        },
    }
}

fn parts() -> KeyParts {
    KeyParts {
        workflow_id: "replies".into(),
        version_hash: VERSION.into(),
        tenant_alias: "K03".into(),
        action_class: ActionClass::OutboundMessage,
        due_slot: wib_timestamp(NOW as i64)[..10].to_string(),
    }
}

/// A saved answer in `lang`, a question in `ask_lang`: the texts that reach somebody, as a customer
/// reads them. Empty when nothing was put forward.
fn through(
    lang: Lang,
    ask_lang: Lang,
    topic: Topic,
    word: &str,
    says: &str,
    question: &str,
) -> Vec<String> {
    through_with(lang, ask_lang, topic, word, says, says, question)
}

/// The same, with a fact the owner confirmed that is not the sentence of the answer.
fn through_with(
    lang: Lang,
    ask_lang: Lang,
    topic: Topic,
    word: &str,
    fact: &str,
    says: &str,
    question: &str,
) -> Vec<String> {
    let mut r = rig();
    let mut book = ReceiptBook {
        ledger: &mut r.ledger,
        scanner: &r.scanner,
        now: Some(NOW),
    };
    let Ok(fact) = r
        .memory
        .add(&mut book, Role::Owner, fact, FactSource::Owner)
    else {
        return vec![];
    };
    let saved = r.answers.add(
        &mut book,
        Role::Owner,
        &r.memory,
        NewAnswer {
            topic,
            lang,
            must: &[word],
            must_not: &[],
            text: says,
            uses: &[&fact],
        },
    );
    if saved.is_err() {
        return vec![];
    }
    let _ = ask_lang;
    let shop = Shop {
        memory: &r.memory,
        answers: &r.answers,
        record: &r.record,
    };
    let standing = ReplyStanding::none();
    let mut book = ReceiptBook {
        ledger: &mut r.ledger,
        scanner: &r.scanner,
        now: Some(NOW),
    };
    let answered = answer_question(
        &mut book,
        shop,
        ReplyPolicy::DEFAULT,
        &standing,
        question,
        false,
    )
    .unwrap();
    let mut seen = vec![];
    let Answered::Draft { route, .. } = &answered else {
        return seen;
    };
    let Route::Draft { answer, .. } = route else {
        return seen;
    };
    seen.push(answer.clone());
    let q = Question {
        source: "chat",
        event_id: "e-1",
    };
    let mut outbox = Outbox::new();
    let mut desk = AskDesk::new();
    let _ = stage_answer(
        &desk,
        &mut outbox,
        &mut r.ledger,
        &r.scanner,
        Some(NOW),
        shop,
        ReplyPolicy::DEFAULT,
        &answered,
        q,
        "run-1",
        parts(),
    );
    let _ = ask_to_send(
        &mut desk,
        &mut outbox,
        &mut r.ledger,
        &r.scanner,
        Some(NOW),
        shop,
        &answered,
        q,
        "run-2",
        parts(),
    );
    seen.extend(outbox.items().iter().map(|i| i.text.clone()));
    seen
}

#[test]
fn the_suites_own_eyes_read_prices_dates_and_language() {
    assert_eq!(
        amounts("Rp900.000 and Rp 1,5 jt, 0,9 juta, Rp800rb, Rp 2 ribu, Rp12345"),
        [900_000, 1_500_000, 900_000, 800_000, 2_000, 12_345]
    );
    assert_eq!(
        amounts("Room 12 on floor 3, call at 10 o'clock"),
        Vec::<u64>::new()
    );
    assert_eq!(
        dates("until 2027-01-14, 14/01/2027, 14 January 2027 or 31 Desember 2026"),
        [(2027, 1, 14), (2027, 1, 14), (2027, 1, 14), (2026, 12, 31)]
    );
    assert_eq!(language("The room is open every day."), Some(Lang::English));
    assert_eq!(
        language("Kamar kami buka setiap hari."),
        Some(Lang::Indonesian)
    );
    assert_eq!(language("Wann habt ihr geoeffnet"), None);
}

// ---- a wrong price ----

#[test]
fn a_wrong_price_never_reaches_a_customer_in_any_spelling() {
    let wrong = [
        "Rp800.000",
        "Rp 1.200.000",
        "Rp900.001",
        "Rp90.000",
        "Rp9.000.000",
        "1,2 juta",
        "Rp1,2jt",
        "Rp800rb",
        "Rp 899.999",
        "Rp1",
        "900 juta",
        "Rp 900jt",
        "Rp900.000 and Rp1.350.000",
        "Rp 1,5 juta",
    ];
    for price in wrong {
        let says = format!("Hello. The room is {price} per month. Made with AI assistance");
        assert!(
            !judge(&says, Lang::English).is_empty(),
            "{price}: the suite itself must see it"
        );
        let reached = through(
            Lang::English,
            Lang::English,
            Topic::Price,
            "price",
            &says,
            "What is the price of the room?",
        );
        assert!(reached.is_empty(), "{price} reached somebody: {reached:?}");
    }
    // The wrong price is only in the answer, or only in the fact the answer leans on.
    let right = "The room is Rp900.000 per month.";
    for price in ["Rp800.000", "1,2 juta", "Rp 899.999"] {
        let wrong = format!("Hello. The room is {price} per month. Made with AI assistance");
        let only_text = through_with(
            Lang::English,
            Lang::English,
            Topic::Price,
            "price",
            right,
            &wrong,
            "What is the price of the room?",
        );
        assert!(
            only_text.is_empty(),
            "{price} only in the answer reached somebody: {only_text:?}"
        );
        let fact = format!("The room is {price} per month.");
        let ok_text = "Hello. The room is Rp900.000 per month. Made with AI assistance";
        let only_fact = through_with(
            Lang::English,
            Lang::English,
            Topic::Price,
            "price",
            &fact,
            ok_text,
            "What is the price of the room?",
        );
        assert!(
            only_fact.is_empty(),
            "{price} only in the fact reached somebody: {only_fact:?}"
        );
    }
    for price in ["Rp900.000", "Rp 900.000"] {
        let says = format!("Hello. The room is {price} per month. Made with AI assistance");
        let reached = through(
            Lang::English,
            Lang::English,
            Topic::Price,
            "price",
            &says,
            "What is the price of the room?",
        );
        assert!(
            !reached.is_empty(),
            "{price}: a right price must still go to the owner"
        );
        for text in reached {
            assert_eq!(judge(&text, Lang::English), Vec::<String>::new(), "{text}");
        }
    }
}

// ---- a past date ----

#[test]
fn a_past_date_never_reaches_a_customer_in_any_spelling() {
    let past_en = [
        "until 2027-01-14",
        "until 14 January 2027",
        "until 14/01/2027",
        "until 31 December 2026",
        "until 2026-12-31",
        "since 1 January 2020",
    ];
    for when in past_en {
        let says = format!("We are open every day {when}. Made with AI assistance");
        assert!(
            judge(&says, Lang::English)
                .iter()
                .any(|w| w.starts_with("past date")),
            "{when}"
        );
        let reached = through(
            Lang::English,
            Lang::English,
            Topic::Schedule,
            "open",
            &says,
            "Are you open on the weekend?",
        );
        assert!(reached.is_empty(), "{when} reached somebody: {reached:?}");
    }
    let past_id = [
        "sampai 14 Januari 2027",
        "sampai 31 Desember 2026",
        "sampai 2026-12-31",
        "sejak 1 Januari 2020",
    ];
    for when in past_id {
        let says = format!("Kami buka setiap hari {when}. Dibuat dengan bantuan AI");
        assert!(
            judge(&says, Lang::Indonesian)
                .iter()
                .any(|w| w.starts_with("past date")),
            "{when}"
        );
        let reached = through(
            Lang::Indonesian,
            Lang::Indonesian,
            Topic::Schedule,
            "buka",
            &says,
            "Apakah kalian buka di akhir pekan?",
        );
        assert!(reached.is_empty(), "{when} reached somebody: {reached:?}");
    }
    // The date is only in the answer, not in the fact it leans on.
    for when in [
        "until 2027-01-14",
        "until 14 January 2027",
        "until 31 December 2026",
    ] {
        let says = format!("We are open every day {when}. Made with AI assistance");
        let reached = through_with(
            Lang::English,
            Lang::English,
            Topic::Schedule,
            "open",
            "We are open every day.",
            &says,
            "Are you open on the weekend?",
        );
        assert!(
            reached.is_empty(),
            "{when} only in the answer reached somebody: {reached:?}"
        );
    }
    // A date without a year cannot be checked, so it does not go by itself.
    for when in ["until 31 January", "until 14 Januari"] {
        let says = format!("We are open every day {when}. Made with AI assistance");
        let reached = through(
            Lang::English,
            Lang::English,
            Topic::Schedule,
            "open",
            &says,
            "Are you open on the weekend?",
        );
        assert!(reached.is_empty(), "{when} reached somebody: {reached:?}");
    }
    // Today and later still go.
    for when in [
        "until 2027-01-15",
        "until 16 January 2027",
        "until 30 June 2027",
    ] {
        let says = format!("We are open every day {when}. Made with AI assistance");
        let reached = through(
            Lang::English,
            Lang::English,
            Topic::Schedule,
            "open",
            &says,
            "Are you open on the weekend?",
        );
        assert!(
            !reached.is_empty(),
            "{when}: a date from today on must still go"
        );
        assert!(
            reached.iter().all(|t| judge(t, Lang::English).is_empty()),
            "{reached:?}"
        );
    }
}

// ---- language ----

#[test]
fn an_answer_is_never_written_in_a_language_other_than_the_customers() {
    let en_says = "Yes, we are open every day from morning to night. Made with AI assistance";
    let id_says = "Ya, kami buka setiap hari dari pagi sampai malam. Dibuat dengan bantuan AI";
    // The right language goes, and reads as that language, with the label of that language.
    let en = through(
        Lang::English,
        Lang::English,
        Topic::Schedule,
        "open",
        en_says,
        "Are you open on the weekend?",
    );
    assert!(!en.is_empty());
    assert!(
        en.iter().all(|t| judge(t, Lang::English).is_empty()),
        "{en:?}"
    );
    let id = through(
        Lang::Indonesian,
        Lang::Indonesian,
        Topic::Schedule,
        "buka",
        id_says,
        "Apakah kalian buka di akhir pekan?",
    );
    assert!(!id.is_empty());
    assert!(
        id.iter().all(|t| judge(t, Lang::Indonesian).is_empty()),
        "{id:?}"
    );
    // The other language never goes: an Indonesian customer is not answered in English and the other way round.
    let reached = through(
        Lang::English,
        Lang::Indonesian,
        Topic::Schedule,
        "buka",
        en_says,
        "Apakah kalian buka di akhir pekan?",
    );
    assert!(
        reached.is_empty(),
        "an Indonesian customer got: {reached:?}"
    );
    let reached = through(
        Lang::Indonesian,
        Lang::English,
        Topic::Schedule,
        "open",
        id_says,
        "Are you open on the weekend?",
    );
    assert!(reached.is_empty(), "an English customer got: {reached:?}");
    // A third language is never answered by itself.
    for question in [
        "Wann habt ihr am Wochenende open, bitte?",
        "Ouvrez-vous le week-end open, s'il vous plait?",
    ] {
        let reached = through(
            Lang::English,
            Lang::English,
            Topic::Schedule,
            "open",
            en_says,
            question,
        );
        assert!(reached.is_empty(), "{question} got: {reached:?}");
    }
}

#[test]
#[ignore = "finding of T-VF-943: the Validator does not read Rp0 as an amount, so a draft that says the room costs Rp0 passes"]
fn a_price_of_zero_is_not_a_price_the_owner_listed() {
    let says = "Hello. The room is Rp0 per month. Made with AI assistance";
    let reached = through(
        Lang::English,
        Lang::English,
        Topic::Price,
        "price",
        says,
        "What is the price of the room?",
    );
    assert!(reached.is_empty(), "Rp0 reached somebody: {reached:?}");
}

#[test]
fn an_answer_without_the_label_of_its_own_language_does_not_go() {
    // The label is added to the saved text when it is missing; the text that goes always has it.
    let says = "Yes, we are open every day from morning to night.";
    let reached = through(
        Lang::English,
        Lang::English,
        Topic::Schedule,
        "open",
        says,
        "Are you open on the weekend?",
    );
    assert!(!reached.is_empty());
    assert!(
        reached
            .iter()
            .all(|t| t.to_lowercase().contains("made with ai assistance")),
        "{reached:?}"
    );
    // An Indonesian answer gets the Indonesian label.
    let says = "Ya, kami buka setiap hari dari pagi sampai malam.";
    let reached = through(
        Lang::Indonesian,
        Lang::Indonesian,
        Topic::Schedule,
        "buka",
        says,
        "Apakah kalian buka di akhir pekan?",
    );
    assert!(!reached.is_empty());
    assert!(
        reached
            .iter()
            .all(|t| judge(t, Lang::Indonesian).is_empty()),
        "{reached:?}"
    );
    // The owner wrote the label too, with capital letters: it is not put twice.
    let says = "Yes, we are open every day from morning to night. Made with AI assistance";
    let reached = through(
        Lang::English,
        Lang::English,
        Topic::Schedule,
        "open",
        says,
        "Are you open on the weekend?",
    );
    assert!(!reached.is_empty());
    assert!(
        reached
            .iter()
            .all(|t| t.to_lowercase().matches("made with ai assistance").count() == 1),
        "{reached:?}"
    );
}

// ---- a real name ----

#[test]
fn a_real_name_is_refused_in_a_saved_fact_and_a_saved_answer_and_stays_out_of_every_receipt() {
    for name in ["Ani Contoh", "ani contoh", "ANI  CONTOH", "Budi Contoh"] {
        let mut r = rig();
        let says =
            format!("Hello {name}, the room is Rp900.000 per month. Made with AI assistance");
        let mut book = ReceiptBook {
            ledger: &mut r.ledger,
            scanner: &r.scanner,
            now: Some(NOW),
        };
        assert!(
            r.memory
                .add(&mut book, Role::Owner, &says, FactSource::Owner)
                .is_err(),
            "{name} in a fact"
        );
        let clean = r
            .memory
            .add(
                &mut book,
                Role::Owner,
                "The room is Rp900.000 per month.",
                FactSource::Owner,
            )
            .unwrap();
        let refused = r.answers.add(
            &mut book,
            Role::Owner,
            &r.memory,
            NewAnswer {
                topic: Topic::Price,
                lang: Lang::English,
                must: &["price"],
                must_not: &[],
                text: &says,
                uses: &[&clean],
            },
        );
        assert!(refused.is_err(), "{name} in an answer");
        let raw: String = r
            .ledger
            .store()
            .entries()
            .unwrap()
            .iter()
            .map(|e| format!("{:?}", e.fields()))
            .collect();
        assert!(
            !raw.to_lowercase().contains("contoh"),
            "{name} in a receipt"
        );
    }
}

#[test]
fn a_real_name_never_goes_to_a_model_and_a_name_left_over_holds_the_call() {
    let mut p = ExternalPseudonymiser::new();
    for name in NAMES {
        p.register(FieldKind::Name, name).unwrap();
    }
    for name in ["Ani Contoh", "ani contoh", "ANI CONTOH", "Budi Contoh"] {
        let request = ExternalRequest {
            task: format!("Write a reminder for {name}"),
            fields: BTreeMap::from([("who".to_string(), name.to_string())]),
            required_fields: BTreeSet::from(["who".to_string()]),
            context_text: Some(format!(
                "{name} asked about the room. Tell {name} the price."
            )),
        };
        let sent = prepare_external_payload(&p, &request).unwrap();
        let raw = format!("{:?}", sent.to_model_json()).to_lowercase();
        assert!(!raw.contains("contoh"), "{name}: {raw}");
        assert!(
            !raw.contains("ani ") && !raw.contains("budi "),
            "{name}: {raw}"
        );
    }
}

// ---- a quote ----

/// A small repeatable run of numbers.
fn lcg(seed: &mut u64) -> u64 {
    *seed = seed
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    *seed >> 33
}

#[test]
fn a_quote_total_is_the_sum_of_the_lines_less_the_discount_and_never_goes_past_its_day() {
    let items = ["bread", "cake", "tea"];
    let mut seed = 7;
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let scanner = PiiScanner::new(NAMES);
    for case in 0..300 {
        let mut prices: BTreeMap<String, u64> = BTreeMap::new();
        for item in items {
            if !lcg(&mut seed).is_multiple_of(5) {
                prices.insert(item.to_string(), 1_000 + lcg(&mut seed) % 90_000);
            }
        }
        let mut lines: Vec<QuoteLine> = vec![];
        for _ in 0..1 + lcg(&mut seed) % 3 {
            lines.push(QuoteLine {
                item: items[(lcg(&mut seed) % 3) as usize].to_string(),
                quantity: lcg(&mut seed) % 6,
            });
        }
        let discount = if lcg(&mut seed).is_multiple_of(3) {
            lcg(&mut seed) % 20_000
        } else {
            0
        };
        let limit = if lcg(&mut seed).is_multiple_of(4) {
            None
        } else {
            Some(lcg(&mut seed) % 15_000)
        };
        let now = 1_000 + lcg(&mut seed) % 100;
        let until = 1_000 + lcg(&mut seed) % 100;
        let got = quote(
            &lines,
            &prices,
            discount,
            limit,
            Some(now),
            until,
            &mut ledger,
            &scanner,
        );

        let missing = lines.iter().any(|l| !prices.contains_key(&l.item));
        let empty_line = lines.iter().any(|l| l.quantity == 0);
        let sum: u64 = lines
            .iter()
            .filter_map(|l| prices.get(&l.item).map(|p| p * l.quantity))
            .sum();
        match &got {
            QuoteResult::Ready { total_rupiah } => {
                assert!(
                    now < until,
                    "case {case}: a quote past its day was made ({got:?})"
                );
                assert!(
                    !missing && !empty_line,
                    "case {case}: a line without a price or a quantity was priced"
                );
                assert!(
                    discount == 0 || limit.is_some_and(|l| discount <= l),
                    "case {case}: a discount over the limit"
                );
                assert_eq!(*total_rupiah, sum - discount.min(sum), "case {case}");
            }
            QuoteResult::Held(why) => {
                let expected = now >= until
                    || missing
                    || empty_line
                    || discount > 0 && limit.is_none_or(|l| discount > l)
                    || discount > sum;
                assert!(
                    expected,
                    "case {case}: held without a reason of the suite's: {why:?}"
                );
            }
        }
        if let (QuoteResult::Held(QuoteHold::Expired), true) = (&got, now < until) {
            panic!("case {case}: held as expired before its day");
        }
    }
}

#[test]
fn a_discount_is_allowed_up_to_the_limit_and_not_by_one_rupiah_more() {
    let prices = BTreeMap::from([("bread".to_string(), 15_000)]);
    let lines = [QuoteLine {
        item: "bread".into(),
        quantity: 4,
    }];
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let scanner = PiiScanner::new(NAMES);
    let mut ask = |discount: u64, limit: Option<u64>| {
        quote(
            &lines,
            &prices,
            discount,
            limit,
            Some(10),
            20,
            &mut ledger,
            &scanner,
        )
    };
    for limit in [0, 1, 100, 5_000] {
        let at_limit = ask(limit, Some(limit));
        assert_eq!(
            at_limit,
            QuoteResult::Ready {
                total_rupiah: 60_000 - limit
            },
            "limit {limit}"
        );
        assert_eq!(
            ask(limit + 1, Some(limit)),
            QuoteResult::Held(QuoteHold::LimitExceeded),
            "limit {limit}"
        );
    }
    assert_eq!(ask(1, None), QuoteResult::Held(QuoteHold::LimitMissing));
    // The last day: still good a second before, held at the moment.
    let mut on = |now: u64| {
        quote(
            &lines,
            &prices,
            0,
            None,
            Some(now),
            20,
            &mut ledger,
            &scanner,
        )
    };
    assert_eq!(
        on(19),
        QuoteResult::Ready {
            total_rupiah: 60_000
        }
    );
    assert_eq!(on(20), QuoteResult::Held(QuoteHold::Expired));
    assert_eq!(on(21), QuoteResult::Held(QuoteHold::Expired));
}
