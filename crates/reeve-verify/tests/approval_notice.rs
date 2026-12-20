//! T-DC-803: the approval notice goes out through the same gate as every other chat message.
//! Every value is invented.

use reeve_connectors::{notice, LinkBook, LINK_TTL_SECS};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner};
use reeve_verify::validator::Facts;
use reeve_verify::{Gate, MockChat};
use reeve_workflow::copy::Locale;

const T: u64 = 1_800_000_000;
const VERSION: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90";

fn facts() -> Facts {
    Facts {
        max_length: 300,
        allowed_domains: vec!["reeve.example".into()],
        ..Facts::default()
    }
}

#[test]
fn the_notice_passes_the_gate_and_reaches_the_mock_chat_with_only_the_link() {
    let (f, scanner) = (facts(), PiiScanner::new(["Ani Contoh"]));
    for (i, locale) in [Locale::En, Locale::Id].into_iter().enumerate() {
        let mut book = LinkBook::default();
        let issued = book
            .issue(&[9u8; 32], VERSION, "owner-1", Some(T), LINK_TTL_SECS)
            .unwrap();
        let n = notice(&issued, "owner", locale).unwrap();
        let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
        let run = format!("run-{i}");
        Gate::new(&f)
            .check(
                &mut ledger,
                &scanner,
                "2026-12-21T09:00:00.000Z",
                &run,
                &n.text,
            )
            .unwrap_or_else(|e| panic!("{e}: {}", n.text));
        let mut chat = MockChat::default();
        chat.deliver(&ledger, &run, &n.text).unwrap();
        assert_eq!(chat.delivered(), [n.text.as_str()]);
        assert!(scanner.scan_str(&chat.delivered()[0]).is_empty());
    }
}

#[test]
fn a_link_to_a_stranger_domain_is_stopped_at_the_gate() {
    let (f, scanner) = (facts(), PiiScanner::new(["Ani Contoh"]));
    let mut book = LinkBook::default();
    let issued = book
        .issue(&[9u8; 32], VERSION, "owner-1", Some(T), LINK_TTL_SECS)
        .unwrap();
    let n = notice(&issued, "owner", Locale::En).unwrap();
    let bad = n.text.replace("app.reeve.example", "evil.example.net");
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    assert!(Gate::new(&f)
        .check(
            &mut ledger,
            &scanner,
            "2026-12-21T09:00:00.000Z",
            "run-x",
            &bad
        )
        .is_err());
    assert!(MockChat::default().deliver(&ledger, "run-x", &bad).is_err());
}
