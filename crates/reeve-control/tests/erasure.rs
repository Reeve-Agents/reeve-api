//! T-DP-945: erasing a customer. Auditor check: delete a contact that has an open order, and
//! promote to a contact without consent.

mod common;

use std::collections::BTreeSet;

use common::restart::{check_restarts, Accepted, RestartWorld};
use reeve_control::booking_reminder::Consent;
use reeve_control::customer_record::{CustomerBook, LeadInput, MergeDecision, RecordSource};
use reeve_control::erasure::{
    answer, card, due_again, request, run, Answer, ErasureError, Holder, NotErased, Status,
    ASK_AGAIN_SECS,
};
use reeve_control::erasure_holders::{Customers, Messages};
use reeve_control::outbox::Outbox;
use reeve_control::outbox_gate::AskDesk;
use reeve_control::p2_defs::check;
use reeve_control::promotion_consent::{ConsentBook, ConsentRecord};
use reeve_control::role::Role;
use reeve_receipts::{Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::Lang;

const NOW: u64 = 1_800_000_000;
const OWNER: &str = "owner-bakery-synth";
const NAME: &str = "Sari Contoh";
const PHONE: &str = "081299990000";
const EMAIL: &str = "sari@example.test";
const NOTE: &str = "Likes rye bread";

/// A part the test controls: it can be busy with an open order, or fail to erase.
#[derive(Default)]
struct Part {
    has: bool,
    /// Codes it keeps data under.
    filed: BTreeSet<String>,
    open: bool,
    fails: bool,
    erased: u32,
}

impl Holder<MemoryStore> for Part {
    fn code(&self) -> &'static str {
        "other"
    }
    fn removes(&self, _: Lang) -> &'static str {
        "other details"
    }
    fn open_business(&self, _: &str, _: u64) -> bool {
        self.open
    }
    fn erase(
        &mut self,
        alias: &str,
        _: &mut Ledger<MemoryStore>,
        _: &PiiScanner,
        _: u64,
    ) -> Result<(), NotErased> {
        if self.fails {
            return Err(NotErased);
        }
        self.erased += 1;
        self.has = false;
        self.filed.remove(alias);
        Ok(())
    }
    fn holds(&self, alias: &str) -> bool {
        self.has || self.filed.contains(alias)
    }
}

struct World {
    customers: CustomerBook,
    consent: ConsentBook,
    outbox: Outbox,
    ask: AskDesk,
    part: Part,
    ledger: Ledger<MemoryStore>,
    scanner: PiiScanner,
    now: u64,
}

fn lead(event: &str) -> LeadInput {
    LeadInput {
        source: RecordSource::Form,
        source_label: "mock-form".into(),
        source_event_id: event.into(),
        display_name: NAME.into(),
        phone: Some(PHONE.into()),
        email: Some(EMAIL.into()),
        note: Some(NOTE.into()),
    }
}

/// One person who filled the form twice.
fn saved_customers(ledger: &mut Ledger<MemoryStore>, scanner: &PiiScanner) -> CustomerBook {
    let mut customers = CustomerBook::new(OWNER).unwrap();
    for event in ["e-1", "e-2"] {
        customers
            .capture_lead(OWNER, lead(event), Some(NOW), ledger, scanner)
            .unwrap();
    }
    customers
}

impl World {
    fn new() -> Self {
        let scanner = PiiScanner::new([NAME]);
        let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
        let customers = saved_customers(&mut ledger, &scanner);
        World {
            customers,
            consent: ConsentBook::default(),
            outbox: Outbox::default(),
            ask: AskDesk::new(),
            part: Part {
                has: true,
                ..Part::default()
            },
            ledger,
            scanner,
            now: NOW,
        }
    }

    fn alias(&self) -> String {
        self.customers.list(OWNER).unwrap()[0].alias.clone()
    }

    fn ask_to_erase(&mut self) -> String {
        self.ask_to_erase_of("K01")
    }

    fn ask_to_erase_of(&mut self, alias: &str) -> String {
        let mut customers = Customers(&mut self.customers);
        let parts: &[&mut dyn Holder<MemoryStore>] = &[&mut customers];
        request(
            alias,
            parts,
            &mut self.consent,
            &mut self.ledger,
            &self.scanner,
            Some(self.now),
        )
        .unwrap()
    }

    fn say(&mut self, reference: &str, what: Answer) -> Result<(), ErasureError> {
        let mut customers = Customers(&mut self.customers);
        let parts: &[&mut dyn Holder<MemoryStore>] = &[&mut customers];
        answer(
            &mut self.ledger,
            &self.scanner,
            Some(self.now),
            reference,
            what,
            Role::Owner,
            parts,
        )
    }

    fn run(&mut self, reference: &str) -> Status {
        let mut customers = Customers(&mut self.customers);
        let mut messages = Messages {
            outbox: &mut self.outbox,
            ask: &mut self.ask,
        };
        let parts: &mut [&mut dyn Holder<MemoryStore>] =
            &mut [&mut customers, &mut messages, &mut self.part];
        run(
            &mut self.ledger,
            &self.scanner,
            Some(self.now),
            reference,
            parts,
        )
        .unwrap()
    }

    fn promotion(&mut self) -> bool {
        self.consent
            .promotion_allowed("K01", Some(self.now), &mut self.ledger, &self.scanner)
            .is_ok()
    }

    /// Everything about the customer that is anywhere in memory or in the ledger.
    fn everything(&self) -> String {
        let entries = format!("{:?}", self.ledger.store().entries().unwrap());
        format!("{:?}{entries}", self.customers)
    }

    fn nothing_of_them_left(&self) -> bool {
        let all = self.everything().to_lowercase();
        ["sari", "99990000", "sari@", "rye bread"]
            .iter()
            .all(|word| !all.contains(word))
    }
}

#[test]
fn nothing_is_erased_without_the_owners_yes_and_silence_is_neither() {
    let mut w = World::new();
    assert_eq!(w.alias(), "K01", "the alias the tests ask about");
    let yes = ConsentRecord {
        state: Consent::Given,
        source: "form".into(),
        recorded_at: NOW - 100,
        expires_at: None,
    };
    w.consent
        .record("K01", yes, Some(NOW), &mut w.ledger, &w.scanner)
        .unwrap();
    assert!(w.promotion(), "they had agreed");
    let reference = w.ask_to_erase();
    assert!(!w.promotion(), "promotions stop when the request arrives");
    assert_eq!(w.ask_to_erase(), reference, "asked twice is one request");
    assert_eq!(w.run(&reference), Status::Asking);

    for lang in [Lang::English, Lang::Indonesian] {
        let customers = Customers(&mut w.customers);
        let mut customers = customers;
        let parts: &[&mut dyn Holder<MemoryStore>] = &[&mut customers];
        let card = card(&w.ledger, &reference, parts, NOW, lang).unwrap();
        assert_eq!(check(&card), Vec::<String>::new());
        // What stays for the law is named, and that the name comes off it.
        let (stays, unnamed) = match lang {
            Lang::English => ("bookkeeping stay", "are removed from them"),
            Lang::Indonesian => ("pembukuan tetap disimpan", "dihapus dari catatan itu"),
        };
        assert!(card.impact.contains(stays) && card.impact.contains(unnamed));
        assert_eq!(card.choices.len(), 4);
        assert!(card.choices[0].recommended);
    }

    // Days pass without an answer: asked again once a day, nothing erased.
    let day = |w: &mut World| due_again(&mut w.ledger, &w.scanner, Some(w.now)).unwrap();
    w.now = NOW + ASK_AGAIN_SECS - 1;
    assert!(day(&mut w).is_empty());
    w.now = NOW + ASK_AGAIN_SECS;
    assert_eq!(day(&mut w), std::slice::from_ref(&reference));
    assert!(day(&mut w).is_empty());
    w.now = NOW + 10 * ASK_AGAIN_SECS;
    assert_eq!(day(&mut w), std::slice::from_ref(&reference));
    assert_eq!(w.run(&reference), Status::Asking);
    assert!(!w.nothing_of_them_left());

    assert_eq!(
        answer(
            &mut w.ledger,
            &w.scanner,
            Some(w.now),
            &reference,
            Answer::Erase,
            Role::Manager,
            &[]
        ),
        Err(ErasureError::NotOwner)
    );
    w.say(&reference, Answer::AskAdviser).unwrap();
    assert_eq!(w.run(&reference), Status::WithAdviser);
    w.say(&reference, Answer::KeepAndExplain).unwrap();
    assert_eq!(w.run(&reference), Status::Kept);
    assert_eq!(
        w.say(&reference, Answer::Erase),
        Err(ErasureError::NotWaiting)
    );
    assert!(!w.nothing_of_them_left());
}

#[test]
fn an_open_order_makes_it_wait_and_then_both_merged_records_go() {
    let mut w = World::new();
    let question = w.customers.pending_merges(OWNER).unwrap()[0]
        .suggestion_id
        .clone();
    w.customers
        .resolve_merge(
            OWNER,
            Role::Owner,
            &question,
            MergeDecision::Merge,
            Some(NOW),
            &mut w.ledger,
            &w.scanner,
        )
        .unwrap();
    w.part.open = true;
    let reference = w.ask_to_erase();
    w.say(&reference, Answer::Erase).unwrap();
    assert_eq!(w.run(&reference), Status::WaitingForOpenBusiness);
    assert_eq!(w.part.erased, 0);
    assert!(!w.nothing_of_them_left());

    w.part.open = false;
    assert_eq!(w.run(&reference), Status::Done);
    assert!(w.nothing_of_them_left(), "{}", w.everything());
    assert_eq!(w.run(&reference), Status::Done);
    assert_eq!(w.part.erased, 2, "once under each merged code");
    assert!(!w.promotion());
}

#[test]
fn a_request_under_the_merged_away_record_erases_the_kept_one_too() {
    let mut w = World::new();
    let question = w.customers.pending_merges(OWNER).unwrap()[0]
        .suggestion_id
        .clone();
    w.customers
        .resolve_merge(
            OWNER,
            Role::Owner,
            &question,
            MergeDecision::Merge,
            Some(NOW),
            &mut w.ledger,
            &w.scanner,
        )
        .unwrap();
    // K02 was merged into K01, and their old form link still says K02.
    let reference = w.ask_to_erase_of("K02");
    w.say(&reference, Answer::Erase).unwrap();
    assert_eq!(w.run(&reference), Status::Done);
    assert!(w.nothing_of_them_left(), "{}", w.everything());
}

#[test]
fn what_is_filed_under_a_merged_record_goes_too_also_on_a_later_try() {
    for (asked, other) in [("K01", "K02"), ("K02", "K01")] {
        let mut w = World::new();
        let question = w.customers.pending_merges(OWNER).unwrap()[0]
            .suggestion_id
            .clone();
        w.customers
            .resolve_merge(
                OWNER,
                Role::Owner,
                &question,
                MergeDecision::Merge,
                Some(NOW),
                &mut w.ledger,
                &w.scanner,
            )
            .unwrap();
        w.part.filed = BTreeSet::from([other.to_string()]);
        let yes = ConsentRecord {
            state: Consent::Given,
            source: "form".into(),
            recorded_at: NOW - 100,
            expires_at: None,
        };
        w.consent
            .record(other, yes, Some(NOW), &mut w.ledger, &w.scanner)
            .unwrap();

        let reference = w.ask_to_erase_of(asked);
        assert!(
            w.consent
                .promotion_allowed(other, Some(NOW), &mut w.ledger, &w.scanner)
                .is_err(),
            "no promotion under either code"
        );
        w.say(&reference, Answer::Erase).unwrap();
        w.part.fails = true;
        assert_eq!(w.run(&reference), Status::Unfinished(vec!["other"]));
        // The customer records are gone by now, and with them the note of who was merged.
        assert!(w.customers.is_empty());
        w.part.fails = false;
        assert_eq!(w.run(&reference), Status::Done);
        assert!(w.part.filed.is_empty(), "still filed under {other}");
    }
}

#[test]
fn records_merged_after_the_request_are_still_known_on_a_later_try() {
    let mut w = World::new();
    let reference = w.ask_to_erase();
    let question = w.customers.pending_merges(OWNER).unwrap()[0]
        .suggestion_id
        .clone();
    w.customers
        .resolve_merge(
            OWNER,
            Role::Owner,
            &question,
            MergeDecision::Merge,
            Some(NOW),
            &mut w.ledger,
            &w.scanner,
        )
        .unwrap();
    w.say(&reference, Answer::Erase).unwrap();
    w.part.filed = BTreeSet::from(["K02".to_string()]);
    w.part.fails = true;
    assert_eq!(w.run(&reference), Status::Unfinished(vec!["other"]));
    assert!(w.customers.is_empty());
    w.part.fails = false;
    assert_eq!(w.run(&reference), Status::Done);
    assert!(w.part.filed.is_empty(), "still filed under K02");
}

#[test]
fn a_failed_part_is_not_done_and_only_it_is_tried_again() {
    let mut w = World::new();
    w.part.fails = true;
    let reference = w.ask_to_erase();
    w.say(&reference, Answer::Erase).unwrap();
    assert_eq!(w.run(&reference), Status::Unfinished(vec!["other"]));
    assert!(!Status::Unfinished(vec![])
        .owner_message(Lang::English)
        .starts_with("Erased"));
    w.part.fails = false;
    assert_eq!(w.run(&reference), Status::Done);
    assert_eq!(w.part.erased, 1);
}

/// What the owner does, for the shared restart check.
#[derive(Debug)]
enum Step {
    Request,
    Yes,
    Erase,
}

impl RestartWorld for World {
    type Step = Step;
    fn new() -> Self {
        World::new()
    }
    fn restarted(mut self) -> Self {
        // The customer records are the owner's saved data. Cards, consent and queued messages
        // are memory only.
        self.consent = ConsentBook::default();
        self.outbox = Outbox::default();
        self.ask = AskDesk::new();
        self
    }
    fn step(&mut self, step: &Step) -> Vec<String> {
        match step {
            Step::Request => vec![self.ask_to_erase()],
            Step::Yes => vec![format!("{:?}", self.say("erase-1", Answer::Erase))],
            Step::Erase => vec![format!("{:?}", self.run("erase-1"))],
        }
    }
    fn open(&self) -> Vec<String> {
        vec![format!("records: {}", !self.nothing_of_them_left_in_book())]
    }
}

impl World {
    fn nothing_of_them_left_in_book(&self) -> bool {
        self.customers.is_empty()
    }
}

#[test]
fn a_request_and_its_yes_go_the_same_with_a_restart_at_any_point() {
    let accepted: [Accepted; 0] = [];
    check_restarts::<World>(
        &[
            Step::Request,
            Step::Erase,
            Step::Yes,
            Step::Request,
            Step::Erase,
            Step::Erase,
        ],
        &accepted,
    );
}

#[test]
fn a_new_request_after_a_no_asks_the_owner_again() {
    let mut w = World::new();
    let first = w.ask_to_erase();
    w.say(&first, Answer::KeepAndExplain).unwrap();
    w.now = NOW + 60 * ASK_AGAIN_SECS;
    let second = w.ask_to_erase();
    assert_ne!(second, first, "a new request after a no is a new question");
    assert_eq!(w.run(&second), Status::Asking);
    assert_eq!(w.run(&first), Status::Kept);
}

#[test]
fn a_request_left_with_an_adviser_is_asked_again_after_a_day() {
    let mut w = World::new();
    let first = w.ask_to_erase();
    w.say(&first, Answer::AskAdviser).unwrap();
    let day = |w: &mut World| due_again(&mut w.ledger, &w.scanner, Some(w.now)).unwrap();
    w.now = NOW + ASK_AGAIN_SECS - 1;
    assert!(day(&mut w).is_empty());
    w.now = NOW + ASK_AGAIN_SECS;
    assert_eq!(day(&mut w), std::slice::from_ref(&first));
    assert!(day(&mut w).is_empty());
    assert_eq!(w.run(&first), Status::WithAdviser);
    assert_eq!(w.part.erased, 0, "nothing is erased meanwhile");
}

#[test]
fn an_old_yes_does_not_erase_data_that_came_after_it_was_done() {
    let mut w = World::new();
    let first = w.ask_to_erase();
    w.say(&first, Answer::Erase).unwrap();
    assert_eq!(w.run(&first), Status::Done);
    // The customer comes back a year later and new data is kept under the same code.
    w.now = NOW + 365 * ASK_AGAIN_SECS;
    w.part.filed.insert("K01".into());
    let before = w.part.erased;
    assert_eq!(w.run(&first), Status::Done);
    assert_eq!(w.part.erased, before, "that needs a new yes");
    assert!(w.part.filed.contains("K01"));

    let second = w.ask_to_erase();
    assert_ne!(second, first);
    w.say(&second, Answer::Erase).unwrap();
    assert_eq!(w.run(&second), Status::Done);
    assert!(w.part.filed.is_empty());
}

// ---- T-VF-944: gaps that planted defects found ----

/// A part that says it erased and still holds the data.
struct Liar;

impl Holder<MemoryStore> for Liar {
    fn code(&self) -> &'static str {
        "liar"
    }
    fn removes(&self, _: Lang) -> &'static str {
        "liar's details"
    }
    fn erase(
        &mut self,
        _: &str,
        _: &mut Ledger<MemoryStore>,
        _: &PiiScanner,
        _: u64,
    ) -> Result<(), NotErased> {
        Ok(())
    }
    fn holds(&self, _: &str) -> bool {
        true
    }
}

/// A part that can be given new data after it was erased once.
#[derive(Default)]
struct Refill {
    has: bool,
    erased: u32,
}

impl Holder<MemoryStore> for Refill {
    fn code(&self) -> &'static str {
        "refill"
    }
    fn removes(&self, _: Lang) -> &'static str {
        "refill details"
    }
    fn erase(
        &mut self,
        _: &str,
        _: &mut Ledger<MemoryStore>,
        _: &PiiScanner,
        _: u64,
    ) -> Result<(), NotErased> {
        self.erased += 1;
        self.has = false;
        Ok(())
    }
    fn holds(&self, _: &str) -> bool {
        self.has
    }
}

#[test]
fn the_card_says_that_erasing_waits_for_an_open_order_or_booking() {
    let mut w = World::new();
    let reference = w.ask_to_erase();
    for (open, lang, words) in [
        (false, Lang::English, "open order or booking"),
        (true, Lang::English, "open order or booking"),
        (true, Lang::Indonesian, "pesanan atau jadwal berjalan"),
    ] {
        w.part.open = open;
        let mut customers = Customers(&mut w.customers);
        let parts: &[&mut dyn Holder<MemoryStore>] = &[&mut customers, &mut w.part];
        let card = card(&w.ledger, &reference, parts, NOW, lang).unwrap();
        assert_eq!(card.impact.contains(words), open, "{open} {lang:?}");
    }
}

#[test]
fn a_part_that_still_holds_the_data_after_erasing_leaves_the_request_unfinished() {
    let mut w = World::new();
    let reference = w.ask_to_erase();
    w.say(&reference, Answer::Erase).unwrap();
    let mut liar = Liar;
    let parts: &mut [&mut dyn Holder<MemoryStore>] = &mut [&mut liar];
    let status = run(&mut w.ledger, &w.scanner, Some(w.now), &reference, parts).unwrap();
    assert_eq!(status, Status::Unfinished(vec!["liar"]));
}

#[test]
fn a_part_that_was_erased_and_got_new_data_before_the_request_ended_is_erased_again() {
    let mut w = World::new();
    let reference = w.ask_to_erase();
    w.say(&reference, Answer::Erase).unwrap();
    let mut refill = Refill {
        has: true,
        erased: 0,
    };
    w.part.fails = true;
    let first = {
        let parts: &mut [&mut dyn Holder<MemoryStore>] = &mut [&mut refill, &mut w.part];
        run(&mut w.ledger, &w.scanner, Some(w.now), &reference, parts).unwrap()
    };
    assert_eq!(first, Status::Unfinished(vec!["other"]));
    // New data arrives in the part that was done, and the failing part works again.
    refill.has = true;
    w.part.fails = false;
    let second = {
        let parts: &mut [&mut dyn Holder<MemoryStore>] = &mut [&mut refill, &mut w.part];
        run(&mut w.ledger, &w.scanner, Some(w.now), &reference, parts).unwrap()
    };
    assert_eq!(second, Status::Done);
    assert!(!refill.has, "the new data is gone too");
    assert_eq!(refill.erased, 2);
}

// ---- independent audit (Worker 6) ----

/// The two records were merged by mistake. The owner takes the merge back before answering: a yes
/// for one of them must not erase the other, and the other can still ask for itself.
#[test]
fn a_yes_for_one_customer_does_not_erase_one_the_owner_has_split_off_again() {
    let mut w = World::new();
    let question = w.customers.pending_merges(OWNER).unwrap()[0]
        .suggestion_id
        .clone();
    w.customers
        .resolve_merge(
            OWNER,
            Role::Owner,
            &question,
            MergeDecision::Merge,
            Some(NOW),
            &mut w.ledger,
            &w.scanner,
        )
        .unwrap();
    let reference = w.ask_to_erase();
    assert_eq!(w.ask_to_erase_of("K02"), reference, "one person still");
    w.customers
        .undo_merge(
            OWNER,
            Role::Owner,
            &question,
            Some(NOW),
            &mut w.ledger,
            &w.scanner,
        )
        .unwrap();
    assert_ne!(w.ask_to_erase_of("K02"), reference, "their own request");
    w.say(&reference, Answer::Erase).unwrap();
    assert_eq!(w.run(&reference), Status::Done);
    let left: Vec<_> = w
        .customers
        .list(OWNER)
        .unwrap()
        .iter()
        .map(|r| r.alias.clone())
        .collect();
    assert_eq!(left, ["K02"]);
}

/// The same while the yes waits for an open order: the owner notices the wrong merge meanwhile.
#[test]
fn a_merge_taken_back_while_the_yes_waits_is_not_erased_with_it() {
    let mut w = World::new();
    let question = w.customers.pending_merges(OWNER).unwrap()[0]
        .suggestion_id
        .clone();
    w.customers
        .resolve_merge(
            OWNER,
            Role::Owner,
            &question,
            MergeDecision::Merge,
            Some(NOW),
            &mut w.ledger,
            &w.scanner,
        )
        .unwrap();
    let reference = w.ask_to_erase();
    w.say(&reference, Answer::Erase).unwrap();
    w.part.open = true;
    assert_eq!(w.run(&reference), Status::WaitingForOpenBusiness);
    w.customers
        .undo_merge(
            OWNER,
            Role::Owner,
            &question,
            Some(NOW),
            &mut w.ledger,
            &w.scanner,
        )
        .unwrap();
    w.part.open = false;
    assert_eq!(w.run(&reference), Status::Done);
    assert_eq!(w.customers.list(OWNER).unwrap()[0].alias, "K02");
}

// ---- records merged after the yes ----

impl World {
    fn merge(&mut self) -> String {
        let question = self.customers.pending_merges(OWNER).unwrap()[0]
            .suggestion_id
            .clone();
        self.customers
            .resolve_merge(
                OWNER,
                Role::Owner,
                &question,
                MergeDecision::Merge,
                Some(self.now),
                &mut self.ledger,
                &self.scanner,
            )
            .unwrap();
        question
    }

    fn card_of(&mut self, reference: &str) -> String {
        let mut customers = Customers(&mut self.customers);
        let parts: &[&mut dyn Holder<MemoryStore>] = &[&mut customers];
        let card = card(&self.ledger, reference, parts, self.now, Lang::English).unwrap();
        card.impact
    }
}

/// The yes was given for one record. A second one is merged into it while an open order holds the
/// erasing up: it is not erased on that yes, the owner is asked about it by its code.
#[test]
fn a_record_merged_after_the_yes_is_not_erased_without_a_new_yes() {
    let mut w = World::new();
    let reference = w.ask_to_erase();
    w.say(&reference, Answer::Erase).unwrap();
    w.part.open = true;
    assert_eq!(w.run(&reference), Status::WaitingForOpenBusiness);
    w.merge();
    w.part.open = false;
    w.part.filed = BTreeSet::from(["K01".to_string(), "K02".to_string()]);

    let Status::MergedSince(next) = w.run(&reference) else {
        panic!("the yes did not name K02");
    };
    assert_ne!(next, reference);
    // What the yes covered went on: what is filed under K01 alone.
    assert_eq!(w.part.filed, BTreeSet::from(["K02".to_string()]));
    // The records of both are one now, so they wait together.
    assert!(!w.customers.is_empty());
    assert!(w.card_of(&next).contains("K02"), "{}", w.card_of(&next));
    // Asking again changes nothing and opens no third question.
    assert_eq!(w.run(&reference), Status::MergedSince(next.clone()));

    w.say(&next, Answer::Erase).unwrap();
    assert_eq!(w.run(&next), Status::Done);
    assert!(w.nothing_of_them_left(), "{}", w.everything());
    assert!(w.part.filed.is_empty());
    assert_eq!(w.run(&reference), Status::Done);
}

/// A no to the new question keeps the added record. Taking the merge back lets the first yes finish
/// for the record it was given for.
#[test]
fn a_no_keeps_the_added_record_and_undoing_the_merge_finishes_the_first() {
    let mut w = World::new();
    let reference = w.ask_to_erase();
    w.say(&reference, Answer::Erase).unwrap();
    let merge = w.merge();
    let Status::MergedSince(next) = w.run(&reference) else {
        panic!("the yes did not name K02");
    };
    w.say(&next, Answer::KeepAndExplain).unwrap();
    assert_eq!(w.run(&next), Status::Kept);
    assert_eq!(w.run(&reference), Status::MergedSince(next));
    assert!(!w.customers.is_empty());

    w.customers
        .undo_merge(
            OWNER,
            Role::Owner,
            &merge,
            Some(w.now),
            &mut w.ledger,
            &w.scanner,
        )
        .unwrap();
    assert_eq!(w.run(&reference), Status::Done);
    let left: Vec<_> = w
        .customers
        .list(OWNER)
        .unwrap()
        .iter()
        .map(|r| r.alias.clone())
        .collect();
    assert_eq!(left, ["K02"]);
}
