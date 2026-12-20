//! T-DC-803: the approval notice holds only an expiring link. Every person and amount is invented.

use reeve_connectors::{
    notice, tool, Issued, LinkBook, LinkError, LINK_TTL_SECS, MIN_SEED_LEN, WRITE_TOOL,
};
use reeve_receipts::PiiScanner;
use reeve_workflow::copy::{contains_jargon, Locale};
use serde_json::Value;

const T: u64 = 1_800_000_000;
const VERSION: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90";
const OWNER: &str = "owner-1";

fn seed(n: u8) -> Vec<u8> {
    (0..32u8)
        .map(|i| i.wrapping_mul(n).wrapping_add(n))
        .collect()
}

fn issue(book: &mut LinkBook) -> Issued {
    book.issue(&seed(7), VERSION, OWNER, Some(T), LINK_TTL_SECS)
        .expect("issued")
}

fn every_string(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => out.push(s.clone()),
        Value::Array(a) => a.iter().for_each(|x| every_string(x, out)),
        Value::Object(o) => o.values().for_each(|x| every_string(x, out)),
        _ => {}
    }
}

#[test]
fn the_chat_holds_a_link_and_no_private_field() {
    let scanner = PiiScanner::new(["Ani Contoh", "Budi Contoh"]);
    for locale in [Locale::En, Locale::Id] {
        let mut book = LinkBook::default();
        let n = notice(&issue(&mut book), "owner", locale).unwrap();
        assert!(scanner.scan(&n.payload).is_empty(), "{:?}", n.payload);
        assert!(scanner.scan_str(&n.text).is_empty());
        let lower = n.text.to_lowercase();
        for banned in [
            "rp", "rent", "sewa", "ani", "budi", "k01", "room", "kamar", "@",
        ] {
            assert!(
                !lower
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|w| w == banned),
                "{banned} in {}",
                n.text
            );
        }
        assert!(!n.text.chars().any(|c| c == '+'), "{}", n.text);
        assert_eq!(n.text.matches("https://").count(), 1, "one link only");
    }
}

#[test]
fn the_payload_matches_the_one_approved_write_tool() {
    let mut book = LinkBook::default();
    let n = notice(&issue(&mut book), "owner", Locale::En).unwrap();
    let spec = tool(WRITE_TOOL).unwrap();
    let mut keys: Vec<&str> = n
        .payload
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(keys, ["idempotency_key", "text", "to_alias"]);
    let max = spec.input_schema["properties"]["text"]["maxLength"]
        .as_u64()
        .unwrap();
    assert!((n.text.chars().count() as u64) <= max);
    let mut strings = Vec::new();
    every_string(&n.payload, &mut strings);
    assert!(
        strings.iter().all(|s| !s.contains(VERSION)),
        "no change id in chat"
    );
}

#[test]
fn the_wording_is_plain_and_labelled() {
    let mut book = LinkBook::default();
    for locale in [Locale::En, Locale::Id] {
        let n = notice(&issue(&mut book), "owner", locale).unwrap();
        assert_eq!(
            contains_jargon(&n.text.replace(&issue(&mut book).url, "")),
            None
        );
        assert!(n.text.contains("AI"), "{}", n.text);
    }
}

#[test]
fn a_link_scans_clean_across_many_seeds() {
    let scanner = PiiScanner::new(["Ani Contoh"]);
    let mut book = LinkBook::default();
    for n in 1..=200u8 {
        let issued = book
            .issue(
                &seed(n),
                VERSION,
                OWNER,
                Some(T + u64::from(n)),
                LINK_TTL_SECS,
            )
            .unwrap();
        let msg = notice(&issued, "owner", Locale::En).unwrap();
        assert!(
            scanner.scan(&msg.payload).is_empty(),
            "seed {n}: {}",
            msg.text
        );
        assert_eq!(issued.token.len(), 26);
    }
}

#[test]
fn the_link_opens_until_the_last_second() {
    let mut book = LinkBook::default();
    let i = issue(&mut book);
    assert_eq!(i.expires_at, T + 86_400);
    assert_eq!(book.open(&i.token, OWNER, Some(T)), Ok(VERSION));
    assert_eq!(book.open(&i.token, OWNER, Some(T + 86_399)), Ok(VERSION));
    assert_eq!(
        book.open(&i.token, OWNER, Some(T + 86_400)),
        Err(LinkError::Expired)
    );
    assert_eq!(
        book.open(&i.token, OWNER, Some(T + 999_999)),
        Err(LinkError::Expired)
    );
}

#[test]
fn a_shorter_time_is_honoured_and_a_longer_one_is_capped() {
    let mut book = LinkBook::default();
    let short = book.issue(&seed(3), VERSION, OWNER, Some(T), 600).unwrap();
    assert_eq!(short.expires_at, T + 600);
    assert_eq!(
        book.open(&short.token, OWNER, Some(T + 600)),
        Err(LinkError::Expired)
    );
    assert!(notice(&short, "owner", Locale::En)
        .unwrap()
        .text
        .contains("10 minutes"));
    let long = book
        .issue(&seed(4), VERSION, OWNER, Some(T), u64::MAX)
        .unwrap();
    assert_eq!(long.expires_at, T + LINK_TTL_SECS);
    assert!(notice(&long, "owner", Locale::En)
        .unwrap()
        .text
        .contains("24 hours"));
}

#[test]
fn another_person_or_a_made_up_link_opens_nothing() {
    let mut book = LinkBook::default();
    let i = issue(&mut book);
    assert_eq!(
        book.open(&i.token, "someone-else", Some(T)),
        Err(LinkError::WrongPerson)
    );
    assert_eq!(
        book.open("abcdefghijklmnopqrstuvwxyz", OWNER, Some(T)),
        Err(LinkError::Unknown)
    );
    assert_eq!(book.open("", OWNER, Some(T)), Err(LinkError::Unknown));
}

#[test]
fn no_clock_means_nothing_is_issued_or_opened() {
    let mut book = LinkBook::default();
    assert_eq!(
        book.issue(&seed(1), VERSION, OWNER, None, 60).unwrap_err(),
        LinkError::NoClock
    );
    let i = issue(&mut book);
    assert_eq!(book.open(&i.token, OWNER, None), Err(LinkError::NoClock));
}

#[test]
fn weak_or_incomplete_input_issues_nothing() {
    let mut book = LinkBook::default();
    let weak = vec![1u8; MIN_SEED_LEN - 1];
    assert_eq!(
        book.issue(&weak, VERSION, OWNER, Some(T), 60).unwrap_err(),
        LinkError::WeakSeed
    );
    assert_eq!(
        book.issue(&seed(1), "", OWNER, Some(T), 60).unwrap_err(),
        LinkError::Incomplete
    );
    assert_eq!(
        book.issue(&seed(1), VERSION, "", Some(T), 60).unwrap_err(),
        LinkError::Incomplete
    );
    let i = issue(&mut book);
    assert_eq!(
        notice(&i, "", Locale::En).unwrap_err(),
        LinkError::Incomplete
    );
}

#[test]
fn an_answered_or_replaced_change_withdraws_its_links() {
    let mut book = LinkBook::default();
    let i = issue(&mut book);
    let other = book
        .issue(&seed(9), "f".repeat(64).as_str(), OWNER, Some(T), 600)
        .unwrap();
    assert_eq!(book.withdraw(VERSION), 1);
    assert_eq!(book.withdraw(VERSION), 0);
    assert_eq!(
        book.open(&i.token, OWNER, Some(T + 1)),
        Err(LinkError::Withdrawn)
    );
    assert!(
        book.open(&other.token, OWNER, Some(T + 1)).is_ok(),
        "other change untouched"
    );
}

#[test]
fn the_book_never_keeps_the_link_itself() {
    let mut book = LinkBook::default();
    let i = issue(&mut book);
    let dump = format!("{book:?}");
    assert!(
        !dump.contains(&i.token),
        "token must not be stored in clear"
    );
    assert!(
        !dump.contains(OWNER),
        "person reference must not be stored in clear"
    );
}

#[test]
fn different_changes_and_seeds_give_different_links() {
    let mut book = LinkBook::default();
    let a = book.issue(&seed(1), VERSION, OWNER, Some(T), 600).unwrap();
    let b = book.issue(&seed(2), VERSION, OWNER, Some(T), 600).unwrap();
    let c = book
        .issue(&seed(1), &"0".repeat(64), OWNER, Some(T), 600)
        .unwrap();
    assert!(a.token != b.token && a.token != c.token && b.token != c.token);
}

#[test]
fn every_owner_message_is_plain_and_private() {
    for e in [
        LinkError::NoClock,
        LinkError::WeakSeed,
        LinkError::Incomplete,
        LinkError::Unknown,
        LinkError::WrongPerson,
        LinkError::Withdrawn,
        LinkError::Expired,
    ] {
        assert_eq!(contains_jargon(e.owner_message()), None, "{e:?}");
    }
}
