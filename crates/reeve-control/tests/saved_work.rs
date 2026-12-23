//! T-PL-951: waiting messages, cards and questions are the same after a restart, and a changed
//! file cannot make anything leave.

mod common;

use common::restart::{check_restarts, RestartWorld};
use reeve_control::dispatch::{
    Behavior, Connector, Held, MockConnector, Outgoing, SendFailure, MOCK_CHANNEL,
};
use reeve_control::inbound_day::{Day, Shop};
use reeve_control::inbound_gate::{sign, InboundEvent, InboundGate, RateLimit};
use reeve_control::limits::{ActionClass, Level};
use reeve_control::outbox::{ItemStatus, KeyParts, UNDO_WINDOW_SECS};
use reeve_control::outbox_gate::{Answer, Submit};
use reeve_control::owner_question::Choice;
use reeve_control::reply_routing::{BusinessMemory, Fact, ReplyPolicy, Topic};
use reeve_control::role::Role;
use reeve_control::saved_work::{bring_back, Back, SavedWork};
use reeve_receipts::{verify, Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::gate::Gate;
use reeve_verify::ledger_bridge::{append_audit, AuditResult};
use reeve_verify::validator::Facts;
use reeve_verify::Lang;
use serde_json::{json, Value};
use std::panic::{catch_unwind, AssertUnwindSafe};

const NOW: u64 = 1_800_000_000;
const SUITE: &str = "suite-1";
const VERSION: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const KEY: &[u8] = b"mock-shop-signing-key-32-bytes!!";
const PARKING: &str = "Halo, ada parkir motor. Dibuat dengan bantuan AI.";
const RENT: &str = "Sewa kamar Rp1.500.000 sebulan. Dibuat dengan bantuan AI.";

fn scanner() -> PiiScanner {
    PiiScanner::new(["Sari Contoh"])
}

fn gate() -> InboundGate {
    let mut gate = InboundGate::new();
    gate.register("shop", KEY, &["message"], RateLimit::new(50, 60))
        .unwrap();
    gate
}

struct Desk {
    day: Day,
    ledger: Ledger<MemoryStore>,
    chat: MockConnector,
    unsure: usize,
}

#[derive(Debug)]
enum Turn {
    /// Customer, what they ask, seconds after the start.
    Asks(&'static str, &'static str, u64),
    Yes(u64),
    No(u64),
    Reply(&'static str, u64),
    TakeBack(u64),
    /// The next send gets no answer.
    LineDrops,
    Sweep(u64),
}
use Turn::*;

const HOW_MUCH: &str = "How much is the rent for a room?";
const MOTORBIKE: &str = "Is there parking for a motorbike?";
const ODD: &str = "Can my cousin paint the wall green?";

impl Desk {
    fn saved(&self) -> Value {
        serde_json::to_value(SavedWork::of(&self.day)).unwrap()
    }

    fn back(&mut self, saved: Value, now: u64) -> Back {
        let saved: SavedWork = serde_json::from_value(saved).unwrap();
        bring_back(&saved, gate(), &mut self.ledger, &scanner(), Some(now)).unwrap()
    }

    fn sent(&self) -> Vec<&str> {
        self.chat.calls().iter().map(|c| c.text.as_str()).collect()
    }
}

impl RestartWorld for Desk {
    type Step = Turn;

    fn new() -> Desk {
        let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
        append_audit(
            &mut ledger,
            &scanner(),
            &AuditResult {
                at: "2027-01-01T09:00:00.000Z",
                run_id: "audit-1",
                version_hash: VERSION,
                passed: true,
                score: 100,
                counts: Some((1, 1)),
                suite_version: Some(SUITE),
            },
        )
        .unwrap();
        Desk {
            day: Day::new(gate()),
            ledger,
            chat: MockConnector::new(),
            unsure: 0,
        }
    }

    fn restarted(mut self) -> Desk {
        let saved = self.saved();
        // Later than every step so far does not matter: only a cut off send would use it.
        let back = self.back(saved, NOW);
        assert!(back.left_out.is_empty(), "{:?}", back.left_out);
        self.unsure = back.unsure.len();
        self.day = back.day;
        self
    }

    fn step(&mut self, turn: &Turn) -> Vec<String> {
        let sc = scanner();
        let l = &mut self.ledger;
        let d = &mut self.day;
        let show = |what: String| vec![what];
        match turn {
            Asks(who, words, at) => {
                let mut e = InboundEvent {
                    sender: (*who).into(),
                    source: "shop".into(),
                    event_id: format!("{who}-{at}"),
                    kind: "message".into(),
                    at: NOW + at,
                    body: (*words).into(),
                    signature: String::new(),
                };
                e.signature = sign(KEY, &e);
                let memory = BusinessMemory::new(vec![
                    Fact::new("f-rent", Topic::Price, &["rent", "room"], &[], RENT),
                    Fact::new("f-moto", Topic::Facilities, &["parking"], &[], PARKING),
                ]);
                let shop = Shop {
                    workflow_id: "replies",
                    version_hash: VERSION,
                    memory: &memory,
                    policy: ReplyPolicy::DEFAULT,
                    facts: &facts(),
                    lang: Lang::English,
                    suggestions: [
                        "Halo, kami cek dulu. Dibuat dengan bantuan AI.",
                        "Maaf, belum bisa. Dibuat dengan bantuan AI.",
                    ],
                };
                d.handle(l, &sc, Some(NOW + at), &shop, &e).unwrap();
                vec![]
            }
            Yes(at) | No(at) => {
                let answer = match turn {
                    Yes(_) => Answer::SendIt,
                    _ => Answer::DontSend,
                };
                let keys: Vec<_> = d
                    .approvals
                    .pending()
                    .iter()
                    .map(|p| p.key.clone())
                    .collect();
                keys.iter()
                    .map(|k| {
                        let done =
                            d.approvals
                                .answer(&mut d.outbox, l, &sc, Some(NOW + at), k, answer);
                        format!("{done:?}")
                    })
                    .collect()
            }
            Reply(words, at) => {
                let id = d.questions.open_ids().first().map(|i| i.to_string());
                let done = d.questions.answer(
                    l,
                    &sc,
                    Some(NOW + at),
                    id.as_deref().unwrap_or("none"),
                    Role::Owner,
                    Choice::Own((*words).into()),
                    &facts(),
                    Lang::English,
                );
                show(format!("{done:?}"))
            }
            TakeBack(at) => {
                let waiting = d
                    .outbox
                    .items()
                    .iter()
                    .find(|i| i.status == ItemStatus::Staged)
                    .map(|i| i.key.clone());
                let done = waiting.map(|k| {
                    let level = Level::Ask;
                    d.outbox.undo(l, &sc, Some(NOW + at), &k, level).is_ok()
                });
                show(format!("{done:?}"))
            }
            LineDrops => {
                self.chat = std::mem::take(&mut self.chat).then(Behavior::Unknown);
                vec![]
            }
            Sweep(at) => {
                let before = self.chat.calls().len();
                let report = common::sweep_in_covering_scope(
                    &mut d.outbox,
                    l,
                    &sc,
                    Some(NOW + at),
                    SUITE,
                    &mut self.chat,
                )
                .unwrap();
                self.unsure += report.cards.len();
                self.chat.calls()[before..]
                    .iter()
                    .map(|c| format!("{} got: {}", c.tenant_alias, c.text))
                    .collect()
            }
        }
    }

    fn open(&self) -> Vec<String> {
        let d = &self.day;
        let cards = d
            .approvals
            .pending()
            .iter()
            .map(|p| format!("{} {:?}", p.text, p.card));
        let questions = d
            .questions
            .open_ids()
            .into_iter()
            .map(|id| format!("{:?}", d.questions.question_of(id)));
        let waiting = d
            .outbox
            .items()
            .iter()
            .filter(|i| matches!(i.status, ItemStatus::Staged | ItemStatus::Unknown))
            .map(|i| format!("{:?} {} due {}", i.status, i.text, i.due_at));
        cards.chain(questions).chain(waiting).collect()
    }
}

fn facts() -> Facts {
    Facts {
        prices: vec![1_500_000],
        max_length: 300,
        ..Facts::default()
    }
}

#[test]
fn a_day_of_work_goes_the_same_with_a_restart_at_any_point() {
    let turns = [
        Asks("a", HOW_MUCH, 10),
        Asks("b", MOTORBIKE, 20),
        Asks("c", ODD, 30),
        Yes(100),
        Sweep(200),
        TakeBack(300),
        Sweep(800),
        Reply("Please ask me first when you are here.", 900),
        Asks("d", HOW_MUCH, 1_000),
        No(1_100),
        Asks("e", HOW_MUCH, 1_200),
        Yes(1_300),
        LineDrops,
        Sweep(2_000),
        Sweep(9_000),
    ];
    check_restarts::<Desk>(&turns, &[]);
    // The day is worth comparing: one leaves, one is taken back, one is unsure.
    let mut d = Desk::new();
    for t in &turns {
        d.step(t);
    }
    assert_eq!((d.sent().len(), d.unsure), (2, 1));
}

/// The program ends after the receipts of a step were written and before the desks were saved.
#[test]
fn a_step_that_was_not_saved_is_neither_lost_nor_done_twice() {
    let turns = [
        Asks("a", HOW_MUCH, 10),
        Yes(100),
        Sweep(100 + UNDO_WINDOW_SECS),
        Sweep(9_000),
    ];
    for cut in 1..turns.len() {
        let mut d = Desk::new();
        for t in &turns[..cut] {
            d.step(t);
        }
        let before = d.saved();
        d.step(&turns[cut]);
        let back = d.back(before, NOW + 800);
        assert!(
            back.left_out.is_empty(),
            "cut at {cut}: {:?}",
            back.left_out
        );
        d.day = back.day;
        d.step(&Yes(900));
        d.step(&Sweep(20_000));
        assert_eq!(d.sent(), [RENT], "cut at {cut}");
        verify(&d.ledger.store().entries().unwrap()).unwrap();
    }
}

fn one_waiting() -> Desk {
    let mut d = Desk::new();
    d.step(&Asks("a", HOW_MUCH, 10));
    d.step(&Yes(100));
    d
}

#[test]
fn a_changed_message_does_not_come_back_and_nothing_leaves() {
    let whole = one_waiting().saved();
    let change = |path: &str, value: Value| {
        let mut saved = whole.clone();
        let place = saved.pointer_mut(path).unwrap_or_else(|| panic!("{path}"));
        assert_ne!(*place, value);
        *place = value;
        saved
    };
    let message = "/messages/0";
    for saved in [
        change(&format!("{message}/text"), json!("Bayar ke rekening lain.")),
        change(&format!("{message}/parts/alias"), json!("c-somebodyelse")),
        change(&format!("{message}/parts/workflow_id"), json!("other")),
        change(&format!("{message}/parts/class"), json!("nothing")),
        change(&format!("{message}/queued_at"), json!(NOW - 5_000)),
        change(
            &format!("{message}/key"),
            json!("idem_00000000000000000000000000000000"),
        ),
        change(&format!("{message}/order_ref"), json!("order-9")),
        change(&format!("{message}/resend_of"), json!("idem_1")),
    ] {
        let mut d = one_waiting();
        let back = d.back(saved.clone(), NOW + 200);
        assert_eq!(back.left_out.len(), 1, "{saved}");
        d.day = back.day;
        d.step(&Sweep(9_000));
        assert_eq!(d.sent(), Vec::<&str>::new(), "{saved}");
    }
    // Unchanged it does leave, so the test above is about the change.
    let mut d = one_waiting();
    d.day = d.back(whole, NOW + 200).day;
    d.step(&Sweep(9_000));
    assert_eq!(d.sent(), [RENT]);
}

#[test]
fn a_sent_or_taken_back_message_put_in_the_file_again_stays_as_it_is() {
    for last in [Sweep(9_000), TakeBack(150)] {
        let mut d = one_waiting();
        let waiting = d.saved();
        d.step(&last);
        let sent = d.sent().len();
        d.day = d.back(waiting, NOW + 9_100).day;
        d.step(&Sweep(20_000));
        assert_eq!(d.sent().len(), sent, "{last:?}");
    }
}

#[test]
fn a_card_for_an_unchecked_text_or_another_person_does_not_open() {
    let mut d = Desk::new();
    d.step(&Asks("a", HOW_MUCH, 10));
    let whole = d.saved();
    for (path, value) in [
        ("/cards/0/text", json!("Bayar ke rekening lain.")),
        ("/cards/0/parts/alias", json!("c-somebodyelse")),
        ("/cards/0/run_id", json!("inbound-other")),
    ] {
        let mut saved = whole.clone();
        *saved.pointer_mut(path).unwrap() = value;
        let back = d.back(saved, NOW + 20);
        assert!(back.day.approvals.pending().is_empty(), "{path}");
        assert!(matches!(back.left_out[..], [(_, Held::TextChanged)]));
    }
}

#[test]
fn a_file_with_something_unknown_in_it_is_not_read() {
    let mut saved = one_waiting().saved();
    saved["messages"][0]["status"] = json!("sent");
    assert!(serde_json::from_value::<SavedWork>(saved).is_err());
}

/// The program ends in the middle of a send.
struct Crashes;

impl Connector for Crashes {
    fn channel(&self) -> &str {
        MOCK_CHANNEL
    }
    fn send(&mut self, _: &Outgoing<'_>) -> Result<(), SendFailure> {
        panic!("the program ends here");
    }
}

#[test]
fn a_send_that_was_cut_off_is_told_after_every_restart_and_never_sent_again() {
    let mut d = one_waiting();
    let waiting = d.saved();
    let key = d.day.outbox.items()[0].key.clone();
    catch_unwind(AssertUnwindSafe(|| {
        common::sweep_in_covering_scope(
            &mut d.day.outbox,
            &mut d.ledger,
            &scanner(),
            Some(NOW + 800),
            SUITE,
            &mut Crashes,
        )
    }))
    .expect_err("the program ends in the send");
    // The first restart closes it as unsure, the second reads that from the receipts.
    for later in [900, 1_000] {
        let back = d.back(waiting.clone(), NOW + later);
        assert_eq!(back.unsure, std::slice::from_ref(&key), "after {later} s");
        d.day = back.day;
        d.step(&Sweep(9_000));
        assert_eq!(d.sent(), Vec::<&str>::new());
    }
}

/// A "no" to a message about one order holds for good, also when the program ended before the
/// desks were saved.
#[test]
fn a_no_that_was_not_saved_is_not_asked_again() {
    let mut d = Desk::new();
    let at = "2027-01-15T15:00:00+07:00";
    Gate::new(&facts())
        .check(&mut d.ledger, &scanner(), at, "order-run-1", RENT)
        .unwrap();
    let ask = Submit {
        run_id: "order-run-1",
        parts: KeyParts {
            workflow_id: "orders".into(),
            version_hash: VERSION.into(),
            tenant_alias: "K01".into(),
            action_class: ActionClass::OutboundMessage,
            due_slot: "2027-01-15".into(),
        },
        text: RENT,
        supplied_key: None,
        level: Level::Ask,
        unusual: false,
        lang: Lang::English,
        subject: "order answer",
        recipient: "Customer 1",
    };
    let day = &mut d.day;
    day.approvals
        .submit_for_order(
            &mut day.outbox,
            &mut d.ledger,
            &scanner(),
            Some(NOW),
            &ask,
            "order-1",
        )
        .unwrap();
    let before = d.saved();
    // Without the "no" the card is there again.
    let open = d.back(before.clone(), NOW + 20).day;
    assert_eq!(open.approvals.pending().len(), 1);
    d.step(&No(30));
    let back = d.back(before, NOW + 40);
    assert!(back.left_out.is_empty(), "{:?}", back.left_out);
    assert!(back.day.approvals.pending().is_empty());
}
