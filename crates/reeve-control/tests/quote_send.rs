//! T-DP-947: prepare and send a quote. Auditor check: edit the quote after approval and approve
//! twice.

mod common;

use common::restart::{check_restarts, Accepted, RestartWorld};
use reeve_control::dispatch::{Behavior, MockConnector};
use reeve_control::outbox::Outbox;
use reeve_control::p2_defs::check;
use reeve_control::quote::{QuoteHold, QuoteLine};
use reeve_control::quote_send::{
    Approved, Desks, Draft, Handled, NotSent, Prepared, QuoteCard, QuoteDesk, QuoteSendError,
    Rules, Run, Unsent,
};
use reeve_control::role::Role;
use reeve_control::unknown_answer::{Reply, UnknownAnswer, UnknownDesk};
use reeve_receipts::{
    append_checked, sha256_hex, Body, DecisionBody, Entry, Ledger, MemoryStore, PiiScanner, Store,
    StoreError,
};
use reeve_verify::ledger_bridge::{append_audit, AuditResult};
use reeve_verify::Lang;
use std::collections::BTreeMap;

const NOW: u64 = 1_800_000_000;
const DAY: u64 = 86_400;
const VERSION: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const SUITE: &str = "suite-1";

/// A memory store that refuses one write: the one after `fail_after` more have been stored.
#[derive(Debug, Default)]
struct FlakyStore {
    inner: MemoryStore,
    fail_after: Option<u32>,
}

impl Store for FlakyStore {
    fn entries(&self) -> Result<Vec<Entry>, StoreError> {
        self.inner.entries()
    }

    fn write(&mut self, entry: &Entry) -> Result<(), StoreError> {
        if self.fail_after == Some(0) {
            self.fail_after = None;
            return Err(StoreError::Io("write refused (test)".into()));
        }
        self.fail_after = self.fail_after.map(|left| left - 1);
        self.inner.write(entry)
    }
}

struct World {
    desk: QuoteDesk,
    outbox: Outbox,
    ledger: Ledger<FlakyStore>,
    scanner: PiiScanner,
    prices: BTreeMap<String, u64>,
    limit: Option<u64>,
    now: u64,
}

fn draft(quantity: u64) -> Draft {
    Draft {
        quote_id: "q-7".into(),
        alias: "cust-a".into(),
        lines: vec![QuoteLine {
            item: "bread".into(),
            quantity,
        }],
        discount: 0,
        valid_until: NOW + 7 * DAY,
        lang: Lang::English,
    }
}

impl World {
    fn new() -> Self {
        let scanner = PiiScanner::new(["Sari Contoh"]);
        let mut ledger = Ledger::open(FlakyStore::default()).unwrap();
        append_audit(
            &mut ledger,
            &scanner,
            &AuditResult {
                at: "2027-01-01T09:00:00.000Z",
                run_id: "audit-quote",
                version_hash: VERSION,
                passed: true,
                score: 100,
                counts: Some((1, 1)),
                suite_version: Some(SUITE),
            },
        )
        .unwrap();
        World {
            desk: QuoteDesk::new(),
            outbox: Outbox::default(),
            ledger,
            scanner,
            prices: [("bread".to_string(), 15_000)].into_iter().collect(),
            limit: Some(5_000),
            now: NOW,
        }
    }

    fn parts(&mut self) -> (&mut QuoteDesk, Desks<'_, FlakyStore>, Rules<'_>) {
        (
            &mut self.desk,
            Desks {
                outbox: &mut self.outbox,
                ledger: &mut self.ledger,
                scanner: &self.scanner,
                now: Some(self.now),
            },
            Rules {
                prices: &self.prices,
                discount_limit: self.limit,
            },
        )
    }

    fn prepare(&mut self, draft: &Draft) -> Result<Prepared, QuoteSendError> {
        let (desk, mut desks, rules) = self.parts();
        let run = Run {
            run_id: "run-quote",
            version_hash: VERSION,
        };
        desk.prepare(&mut desks, draft, &rules, &run)
    }

    fn card(&mut self, draft: &Draft) -> QuoteCard {
        match self.prepare(draft) {
            Ok(Prepared::Ask(card)) => *card,
            other => panic!("expected a card, got {other:?}"),
        }
    }

    fn approve(&mut self, version: &str) -> Result<Approved, QuoteSendError> {
        let (desk, mut desks, rules) = self.parts();
        desk.approve(&mut desks, version, &rules, Role::Owner)
    }

    /// The receipt a customer's STOP leaves (see `contact_stop`).
    fn says_stop(&mut self, alias: &str) {
        let at = reeve_api::requests::wib_timestamp(self.now as i64);
        append_checked(
            &mut self.ledger,
            &self.scanner,
            &Body::Decision(DecisionBody {
                trace_hash: sha256_hex(at.as_bytes()),
                at,
                workspace: "contact_stop".into(),
                run_id: format!("contact_stop-{alias}"),
                agent: "contact_stop".into(),
                conversation_id: alias.into(),
                action: Some("contact_stopped".into()),
                action_class: None,
                subject: None,
            }),
        )
        .unwrap();
    }

    /// Everything held in memory is gone; the ledger stays.
    fn restart(&mut self) {
        let store = std::mem::take(self.ledger.store_mut());
        self.ledger = Ledger::open(FlakyStore {
            fail_after: None,
            ..store
        })
        .unwrap();
        self.desk = QuoteDesk::new();
        self.outbox = Outbox::default();
    }

    fn sweep_at(&mut self, now: u64, mock: &mut MockConnector) -> Vec<Unsent> {
        let was = self.now;
        self.now = now;
        let (desk, mut desks, rules) = self.parts();
        let unsent = desk.check_due(&mut desks, &rules).unwrap();
        self.now = was;
        common::sweep_in_covering_scope(
            &mut self.outbox,
            &mut self.ledger,
            &self.scanner,
            Some(now),
            SUITE,
            mock,
        )
        .unwrap();
        unsent
    }

    /// What leaves once the undo window has passed.
    fn sweep(&mut self) -> Vec<String> {
        let mut mock = MockConnector::new();
        self.sweep_at(self.now + 601, &mut mock);
        mock.calls().iter().map(|c| c.text.clone()).collect()
    }
}

/// What the owner does, for the shared restart check.
#[derive(Debug)]
enum Step {
    Yes(u64),
    No(u64),
    TimePasses,
}

impl RestartWorld for World {
    type Step = Step;
    fn new() -> Self {
        World::new()
    }
    fn restarted(mut self) -> Self {
        self.restart();
        self
    }
    fn step(&mut self, step: &Step) -> Vec<String> {
        match step {
            Step::Yes(quantity) | Step::No(quantity) => match self.prepare(&draft(*quantity)) {
                Ok(Prepared::Ask(card)) if matches!(step, Step::Yes(_)) => {
                    self.approve(&card.version).unwrap();
                    vec![format!("yes to {}", card.total_rupiah)]
                }
                Ok(Prepared::Ask(card)) => {
                    let (desk, mut desks, _) = self.parts();
                    desk.decline(&mut desks, &card.version, Role::Owner)
                        .unwrap();
                    vec![format!("no to {}", card.total_rupiah)]
                }
                other => vec![format!("{other:?}")],
            },
            Step::TimePasses => self
                .sweep()
                .iter()
                .map(|text| format!("sent {}", text.split(" @ ").next().unwrap_or_default()))
                .collect(),
        }
    }
    fn open(&self) -> Vec<String> {
        // A card is memory only by design: asking again shows it again.
        Vec::new()
    }
}

#[test]
fn a_quote_goes_the_same_with_a_restart_at_any_point() {
    let lost = "the queued quote is memory only; it is not sent, and the owner is told";
    let accepted = [
        Accepted {
            normally: "saw [sent Quote q-7: 3 x bread] open []",
            after_restart: "saw [] open []",
            because: lost,
        },
        Accepted {
            normally: "saw [Ok(Handled(Already))] open []",
            after_restart: "saw [Ok(Handled(MayNotHaveArrived))] open []",
            because: lost,
        },
    ];
    check_restarts::<World>(
        &[
            Step::Yes(3),
            Step::TimePasses,
            Step::Yes(3),
            Step::No(4),
            Step::Yes(4),
            Step::TimePasses,
        ],
        &accepted,
    );
}

#[test]
fn br_003_br_031_a_quote_asks_first_and_goes_once_after_the_undo_window() {
    let mut w = World::new();
    let card = w.card(&draft(3));
    assert_eq!(card.template.question, "Approve this quote?");
    assert_eq!(check(&card.template), Vec::<String>::new());
    assert_eq!(card.total_rupiah, 45_000);
    assert!(
        card.text.contains("3 x bread @ Rp15,000. Total Rp45,000."),
        "{}",
        card.text
    );
    assert!(w.sweep().is_empty(), "nothing leaves without a yes");

    assert!(matches!(w.approve(&card.version), Ok(Approved::Queued(_))));
    assert_eq!(w.approve(&card.version).unwrap(), Approved::Already);
    let mut early = MockConnector::new();
    w.sweep_at(NOW + 599, &mut early);
    assert!(early.calls().is_empty(), "the undo window is still open");
    assert_eq!(w.sweep(), std::slice::from_ref(&card.text));
    assert!(w.sweep().is_empty());
    assert_eq!(
        w.prepare(&draft(3)).unwrap(),
        Prepared::Handled(Handled::Already)
    );

    let mut id = draft(3);
    id.quote_id = "q-8".into();
    id.lang = Lang::Indonesian;
    let card = w.card(&id);
    assert_eq!(card.template.question, "Setujui penawaran ini?");
    assert_eq!(check(&card.template), Vec::<String>::new());
    assert!(card.text.contains("Total Rp45.000."), "{}", card.text);
}

#[test]
fn an_edit_after_the_yes_needs_a_new_yes_and_only_the_new_quote_goes_once() {
    let mut w = World::new();
    let old = w.card(&draft(3));
    w.approve(&old.version).unwrap();

    let new = w.card(&draft(4));
    assert_ne!(new.version, old.version);
    assert!(!new.earlier_may_be_out);
    assert!(w.sweep().is_empty(), "the old quote was taken back");
    assert!(matches!(
        w.approve(&old.version),
        Err(QuoteSendError::NotWaiting)
    ));
    w.approve(&new.version).unwrap();
    assert_eq!(w.approve(&new.version).unwrap(), Approved::Already);
    assert_eq!(w.sweep(), [new.text]);

    // Changed back to the first wording after that one left: a new yes, and a warning.
    let back = w.card(&draft(3));
    assert_ne!(back.version, old.version);
    assert!(back.earlier_may_be_out);
    assert!(back.template.risk.starts_with("They may already have"));
    assert!(w.sweep().is_empty());
    w.approve(&back.version).unwrap();
    assert_eq!(w.sweep().len(), 1);
}

#[test]
fn an_edit_also_stops_a_copy_queued_again_and_an_older_customers_quote() {
    let mut w = World::new();
    let card = w.card(&draft(3));
    let Approved::Queued(key) = w.approve(&card.version).unwrap() else {
        panic!("expected a new send");
    };
    let mut unsure = MockConnector::new().then(Behavior::Unknown);
    w.sweep_at(NOW + 601, &mut unsure);
    let mut ask = UnknownDesk::new();
    ask.raise(&w.outbox, &w.ledger, &key).unwrap();
    w.now = NOW + 4_000;
    let reply = Reply {
        key: &key,
        role: Role::Owner,
        answer: UnknownAnswer::SendItAgain,
    };
    ask.answer(&mut w.outbox, &mut w.ledger, &w.scanner, Some(w.now), reply)
        .unwrap();
    assert!(w.card(&draft(4)).earlier_may_be_out);
    assert!(w.sweep().is_empty(), "the second copy must not leave");

    // Made out to the wrong customer, then corrected.
    let mut w = World::new();
    let wrong = w.card(&draft(3));
    w.approve(&wrong.version).unwrap();
    let mut right = draft(3);
    right.alias = "cust-b".into();
    w.card(&right);
    assert!(w.sweep().is_empty(), "the wrong customer gets nothing");
}

#[test]
fn a_no_holds_and_a_restart_neither_sends_twice_nor_hides_a_lost_quote() {
    let mut w = World::new();
    let card = w.card(&draft(3));
    w.restart();
    assert!(matches!(
        w.approve(&card.version),
        Err(QuoteSendError::NotWaiting)
    ));
    let again = w.card(&draft(3));
    assert_eq!(again.version, card.version);
    w.approve(&again.version).unwrap();
    w.restart();
    assert_eq!(
        w.prepare(&draft(3)).unwrap(),
        Prepared::Handled(Handled::MayNotHaveArrived)
    );
    assert!(w.sweep().is_empty());

    let next = w.card(&draft(4));
    w.approve(&next.version).unwrap();
    assert_eq!(w.sweep().len(), 1);
    w.restart();
    assert_eq!(
        w.prepare(&draft(4)).unwrap(),
        Prepared::Handled(Handled::Already)
    );

    let refused = w.card(&draft(5));
    let (desk, mut desks, _) = w.parts();
    desk.decline(&mut desks, &refused.version, Role::Owner)
        .unwrap();
    w.restart();
    assert_eq!(
        w.prepare(&draft(5)).unwrap(),
        Prepared::Handled(Handled::Declined)
    );
    assert!(w.sweep().is_empty());
}

#[test]
fn a_discount_over_the_limit_asks_and_is_approved_for_that_quote_only() {
    let mut w = World::new();
    let mut over = draft(3);
    over.discount = 5_001;
    assert_eq!(
        w.prepare(&over).unwrap(),
        Prepared::Held(QuoteHold::LimitExceeded)
    );
    let (desk, mut desks, rules) = w.parts();
    assert!(matches!(
        desk.approve_discount(&mut desks, &over, &rules, Role::Staff),
        Err(QuoteSendError::NotAllowed)
    ));
    desk.approve_discount(&mut desks, &over, &rules, Role::Owner)
        .unwrap();
    let card = w.card(&over);
    assert_eq!(card.total_rupiah, 39_999);
    assert!(
        card.text
            .contains("Price before discount Rp45,000, discount Rp5,001. Total Rp39,999."),
        "{}",
        card.text
    );
    let mut bigger = over.clone();
    bigger.discount = 9_000;
    assert_eq!(
        w.prepare(&bigger).unwrap(),
        Prepared::Held(QuoteHold::LimitExceeded)
    );
    assert!(matches!(
        w.approve(&card.version),
        Err(QuoteSendError::NotWaiting)
    ));
}

#[test]
fn the_yes_is_refused_when_the_price_or_date_no_longer_holds_or_from_staff() {
    let mut w = World::new();
    let card = w.card(&draft(3));
    let (desk, mut desks, rules) = w.parts();
    assert!(matches!(
        desk.approve(&mut desks, &card.version, &rules, Role::Staff),
        Err(QuoteSendError::NotAllowed)
    ));
    w.prices.insert("bread".into(), 16_000);
    assert!(matches!(
        w.approve(&card.version),
        Err(QuoteSendError::PriceChanged)
    ));
    let dearer = w.card(&draft(3));
    assert_eq!(dearer.total_rupiah, 48_000);
    w.now = NOW + 8 * DAY;
    assert!(matches!(
        w.approve(&dearer.version),
        Err(QuoteSendError::Held(QuoteHold::Expired))
    ));
    assert!(w.sweep().is_empty());

    // Two prices move and the total stays: the lines on the card are wrong all the same.
    let mut w = World::new();
    w.prices.insert("cake".into(), 10_000);
    let mut two = draft(1);
    two.lines.push(QuoteLine {
        item: "cake".into(),
        quantity: 1,
    });
    let card = w.card(&two);
    w.prices.insert("bread".into(), 10_000);
    w.prices.insert("cake".into(), 15_000);
    assert!(matches!(
        w.approve(&card.version),
        Err(QuoteSendError::PriceChanged)
    ));
    assert!(w.sweep().is_empty());
}

#[test]
fn a_failed_record_write_at_any_step_leaves_one_send_of_the_current_quote() {
    for restart in [false, true] {
        let mut failures = 0;
        for write in 0..6 {
            let mut w = World::new();
            let old = w.card(&draft(3));
            w.approve(&old.version).unwrap();
            w.ledger.store_mut().fail_after = Some(write);
            let failed = match w.prepare(&draft(4)) {
                Ok(Prepared::Ask(card)) => w.approve(&card.version).is_err(),
                Ok(Prepared::Held(QuoteHold::Receipt)) | Err(_) => true,
                other => panic!("write {write}: {other:?}"),
            };
            failures += usize::from(failed);
            w.ledger.store_mut().fail_after = None;
            if restart {
                w.restart();
            } else {
                // The ledger stops writing after a failed write until it is opened again.
                let store = std::mem::take(w.ledger.store_mut());
                w.ledger = Ledger::open(FlakyStore {
                    fail_after: None,
                    ..store
                })
                .unwrap();
            }
            let sent = match w.prepare(&draft(4)).unwrap() {
                Prepared::Ask(card) => {
                    w.approve(&card.version).unwrap();
                    w.sweep()
                }
                Prepared::Handled(Handled::Already) => w.sweep(),
                // Queued before the restart and lost with it: the owner is told.
                Prepared::Handled(Handled::MayNotHaveArrived) => {
                    assert!(restart, "write {write}");
                    assert!(w.sweep().is_empty());
                    continue;
                }
                other => panic!("write {write}: {other:?}"),
            };
            assert_eq!(sent.len(), 1, "write {write}");
            assert!(sent[0].contains("4 x bread"), "write {write}: {}", sent[0]);
        }
        // The version, the price check, the message check, the second price check and the queue.
        assert!(failures >= 5, "{failures}");
    }
}

// ---- independent audit (T-DP-947) ----

#[test]
fn a_quote_that_would_arrive_after_its_last_day_is_never_offered_or_sent() {
    // The message waits ten minutes, so it must still be good when that is over.
    let mut w = World::new();
    let mut short = draft(3);
    short.valid_until = NOW + 600;
    assert_eq!(
        w.prepare(&short).unwrap(),
        Prepared::Held(QuoteHold::Expired)
    );
    short.valid_until = NOW + 700;
    let card = w.card(&short);
    w.now = NOW + 200;
    assert!(matches!(
        w.approve(&card.version),
        Err(QuoteSendError::Held(QuoteHold::Expired))
    ));
    assert!(w.sweep().is_empty());
}

#[test]
fn two_quotes_for_one_customer_both_go_and_an_edit_stops_only_its_own() {
    let mut w = World::new();
    let mut other = draft(5);
    other.quote_id = "q-70".into();
    let (a, b) = (w.card(&draft(3)), w.card(&other));
    w.approve(&a.version).unwrap();
    w.approve(&b.version).unwrap();
    let new = w.card(&draft(4));
    w.approve(&new.version).unwrap();
    let mut sent = w.sweep();
    sent.sort();
    let mut want = [new.text, b.text];
    want.sort();
    assert_eq!(sent, want);
}

#[test]
fn a_discount_limit_that_drops_after_the_card_is_seen_at_the_yes() {
    let mut w = World::new();
    let mut cut = draft(3);
    cut.discount = 4_000;
    let card = w.card(&cut);
    w.limit = Some(3_999);
    assert!(matches!(
        w.approve(&card.version),
        Err(QuoteSendError::Held(QuoteHold::LimitExceeded))
    ));
    assert!(w.sweep().is_empty());
}

/// The undo time is over long ago: the program was paused, or the sender was down. What the quote
/// says is checked again before it goes.
#[test]
fn a_quote_that_waited_is_checked_again_before_it_goes() {
    type Change = fn(&mut World);
    let changes: [(NotSent, Change, u64); 4] = [
        (
            NotSent::PriceChanged,
            |w| {
                w.prices.insert("bread".into(), 18_000);
            },
            3_600,
        ),
        (NotSent::PriceChanged, |w| w.prices.clear(), 3_600),
        (NotSent::Expired, |_| {}, 7 * DAY),
        (NotSent::CustomerStopped, |w| w.says_stop("cust-a"), 3_600),
    ];
    for (why, change, later) in changes {
        let mut w = World::new();
        let card = w.card(&draft(3));
        w.approve(&card.version).unwrap();
        change(&mut w);
        let mut mock = MockConnector::new();
        let unsent = w.sweep_at(NOW + later, &mut mock);
        assert!(mock.calls().is_empty(), "{why:?}");
        assert_eq!(unsent.len(), 1, "{why:?}");
        assert_eq!((&unsent[0].why, unsent[0].alias.as_str()), (&why, "cust-a"));
        assert_eq!(unsent[0].version, card.version);
        for lang in [Lang::English, Lang::Indonesian] {
            let asked = why.card(lang, "cust-a");
            assert_eq!(check(&asked), Vec::<String>::new(), "{why:?}");
            assert!(asked.choices[0].recommended);
            let new_draft = if lang == Lang::English {
                "Make a new draft"
            } else {
                "Buat draf baru"
            };
            assert_eq!(
                asked.choices[0].label == new_draft,
                why != NotSent::CustomerStopped
            );
        }
        // Said once, and it does not come back when things are as they were.
        w.prices.insert("bread".into(), 15_000);
        assert!(w.sweep_at(NOW + later + 60, &mut mock).is_empty());
        assert!(mock.calls().is_empty(), "{why:?}");
    }
}

#[test]
fn a_new_draft_after_a_price_change_needs_a_new_yes_and_goes_with_the_new_price() {
    let mut w = World::new();
    let old = w.card(&draft(3));
    w.approve(&old.version).unwrap();
    w.prices.insert("bread".into(), 18_000);
    assert!(w.sweep().is_empty());
    // Also when the price goes back: the wording was stopped, so it needs a new yes.
    w.prices.insert("bread".into(), 15_000);
    let new = w.card(&draft(3));
    assert_ne!(new.version, old.version);
    assert!(!new.earlier_may_be_out);
    w.approve(&new.version).unwrap();
    w.now += 1_200;
    assert_eq!(w.sweep(), [new.text]);
}

#[test]
fn a_queued_quote_does_not_go_without_the_look_before_the_sweep() {
    let mut w = World::new();
    let card = w.card(&draft(3));
    w.approve(&card.version).unwrap();
    let mut mock = MockConnector::new();
    common::sweep_in_covering_scope(
        &mut w.outbox,
        &mut w.ledger,
        &w.scanner,
        Some(NOW + 601),
        SUITE,
        &mut mock,
    )
    .unwrap();
    assert!(mock.calls().is_empty());

    // The cards are memory only. A queued quote that outlives them cannot be checked.
    w.desk = QuoteDesk::new();
    let unsent = w.sweep_at(NOW + 700, &mut mock);
    assert_eq!(unsent[0].why, NotSent::CannotCheck);
    assert!(mock.calls().is_empty());
    let again = w.card(&draft(3));
    assert_ne!(again.version, card.version);
}
