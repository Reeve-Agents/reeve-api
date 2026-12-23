# item 3: a message stopped by a customer's STOP ends, and the owner sees why. argv: tests | code
import os,sys
os.chdir(os.path.dirname(os.path.abspath(__file__))+"/../crates/reeve-control")
def ed(f,rs):
    s=open(f).read()
    for a,b,*n in rs:
        n=n[0] if n else 1
        assert s.count(a)==n,(f,s.count(a),a); s=s.replace(a,b)
    open(f,"w").write(s)
if "tests" in sys.argv:
    s=open("tests/whatsapp_cloud.rs").read()
    s+='''
// ---- a message a STOP ended (F-CN-02) ----

#[test]
fn a_message_held_by_a_stop_ends_for_good_and_the_owner_reads_why() {
    let mut t = Talk::new();
    t.queue("K01", "2027-01", NOW);
    t.queue("K02", "2027-01", NOW);
    t.says("STOP", NOW + 60, Some(NOW + 60)).unwrap();
    assert!(stopped_messages(&t.ledger).unwrap().is_empty());
    assert_eq!(t.sweep(NOW + 1_000), ["K02"]);

    // It no longer waits, and it says why, also when only the ledger is left.
    assert_eq!(t.outbox.items()[0].status, ItemStatus::Undone);
    let ended = stopped_messages(&t.ledger).unwrap();
    assert_eq!(ended.len(), 1);
    assert_eq!(ended[0].customer_alias, "K01");
    assert_eq!(
        ended[0].owner_message(Lang::English),
        "K01: not sent, the customer asked us to stop."
    );
    assert_eq!(
        ended[0].owner_message(Lang::Indonesian),
        "K01: tidak dikirim, pelanggan meminta kami berhenti mengirim pesan."
    );
    for lang in [Lang::English, Lang::Indonesian] {
        assert!(reeve_workflow::copy::contains_jargon(&ended[0].owner_message(lang)).is_none());
    }
    let receipts = t.ledger.store().entries().unwrap().len();
    assert!(t.sweep(NOW + 1_100).is_empty());
    assert_eq!(t.ledger.store().entries().unwrap().len(), receipts);

    // A later START does not bring it back, also after a restart. A new message goes.
    t.says("START", NOW + 2_000, Some(NOW + 2_000)).unwrap();
    let items = t.outbox.items().to_vec();
    t.outbox = recover(items, &mut t.ledger, &scanner(), Some(NOW + 2_001))
        .unwrap()
        .outbox;
    t.queue("K01", "2027-01", NOW + 2_100);
    assert!(t.sweep(NOW + 3_000).is_empty());
    t.queue("K01", "2027-02", NOW + 3_100);
    assert_eq!(t.sweep(NOW + 4_000), ["K01"]);
    assert_eq!(stopped_messages(&t.ledger).unwrap().len(), 1);
}

#[test]
fn a_stop_that_cannot_be_noted_on_the_message_still_sends_nothing_and_is_noted_later() {
    let mut t = Talk::new();
    t.queue("K01", "2027-01", NOW);
    t.says("STOP", NOW + 60, Some(NOW + 60)).unwrap();
    // The scope is approved first, so the next write is the note on the message.
    let mut book = common::covering_book(
        &t.outbox,
        &mut t.ledger,
        &scanner(),
        Some(NOW + 1_000),
        "mock",
    );
    t.ledger.store_mut().no_writes = true;
    let mut mock = MockConnector::new();
    let report = dispatch_due_in_scope(
        &mut t.outbox,
        &mut t.ledger,
        &scanner(),
        Some(NOW + 1_000),
        SUITE,
        &mut mock,
        &mut book,
    )
    .unwrap();
    assert!(mock.calls().is_empty());
    assert!(matches!(report.held[0].1, Held::ContactStopped));
    assert_eq!(t.outbox.items()[0].status, ItemStatus::Staged);
    t.ledger.store_mut().no_writes = false;
    t.ledger.resume().unwrap();
    assert!(t.sweep(NOW + 1_100).is_empty());
    assert_eq!(stopped_messages(&t.ledger).unwrap().len(), 1);
}
'''
    s=s.replace("use reeve_control::contact_stop::may_contact;","use reeve_control::contact_stop::{may_contact, stopped_messages};",1)
    s=s.replace("use reeve_verify::Gate;","use reeve_verify::{Gate, Lang};",1)
    open("tests/whatsapp_cloud.rs","w").write(s)
    s=open("tests/daily_view.rs").read()
    s+='''
#[test]
fn a_message_the_customer_stopped_is_on_the_day_in_plain_words() {
    let nouns = Nouns::default();
    for (lang, words) in [
        (Lang::English, "K01: 2 messages were not sent. The customer asked us to stop"),
        (
            Lang::Indonesian,
            "K01: 2 pesan tidak dikirim. Pelanggan meminta kami berhenti mengirim pesan",
        ),
    ] {
        let view = build(&DailyInput {
            owner: ME,
            lang,
            now: Some(T),
            nouns: &nouns,
            decisions: &[],
            activity: &[],
            problems: &[Owned::new(ME, problem("K01", ProblemKind::CustomerStop(2)))],
            money: None,
        })
        .unwrap();
        assert!(view.text().contains(words), "{}", view.text());
        assert!(check_view(&view).is_empty(), "{:?}", check_view(&view));
    }
}
'''
    open("tests/daily_view.rs","w").write(s)
if "code" in sys.argv:
    ed("src/daily_view.rs",[
("""    /// It missed this many scheduled times and nothing was sent for them.
    Missed(u32),
""","""    /// It missed this many scheduled times and nothing was sent for them.
    Missed(u32),
    /// This many messages to the customer in `subject` were not sent: they asked us to stop
    /// ([`crate::contact_stop::stopped_messages`]).
    CustomerStop(u32),
"""),
("""            "{} melewatkan {n} jadwal. Tidak ada yang dikirim untuk jadwal itu",
            p.subject
        ),
""","""            "{} melewatkan {n} jadwal. Tidak ada yang dikirim untuk jadwal itu",
            p.subject
        ),
        (ProblemKind::CustomerStop(n), Lang::English) => format!(
            "{}: {n} {} not sent. The customer asked us to stop",
            p.subject,
            if *n == 1 { "message was" } else { "messages were" }
        ),
        (ProblemKind::CustomerStop(n), Lang::Indonesian) => format!(
            "{}: {n} pesan tidak dikirim. Pelanggan meminta kami berhenti mengirim pesan",
            p.subject
        ),
"""),
("        ProblemKind::Missed(n) => *n,\n","        ProblemKind::Missed(n) | ProblemKind::CustomerStop(n) => *n,\n"),
])
    ed("src/daily_digest.rs",[("""            format!("{}: melewatkan {n} jadwal", p.subject)
        }
""","""            format!("{}: melewatkan {n} jadwal", p.subject)
        }
        (ProblemKind::CustomerStop(n), Lang::English) => {
            format!("{}: {n} not sent, the customer asked us to stop", p.subject)
        }
        (ProblemKind::CustomerStop(n), Lang::Indonesian) => {
            format!("{}: {n} tidak dikirim, pelanggan meminta berhenti", p.subject)
        }
""")])
    ed("src/dispatch.rs",[("""            Ok(false) => {
                report.held.push((item.key.clone(), Held::ContactStopped));
""","""            Ok(false) => {
                // It never leaves, so it stops waiting, and the owner can read why. When that
                // cannot be written down it stays held, and the next sweep tries again.
                if end_message(ledger, scanner, now, &item).is_ok() {
                    outbox.mark(&item.key, ItemStatus::Undone);
                }
                report.held.push((item.key.clone(), Held::ContactStopped));
"""),("use crate::contact_stop::may_contact;","use crate::contact_stop::{end_message, may_contact};")])
    ed("src/outbox.rs",[("    /// The owner undid it inside the window. It will never be sent.\n    Undone,","    /// Taken back before it left: the owner undid it, or the customer said STOP\n    /// ([`crate::contact_stop::stopped_messages`]). It will never be sent.\n    Undone,")])
    ed("src/send_record.rs",[("    /// The owner undid it.\n    Undone,","    /// The owner undid it, or the customer said STOP before it left.\n    Undone,")])
    ed("src/contact_stop.rs",[
("""//! - **Only the customer can""","""//! - **The owner sees why.** Such a message ends when its time comes, with a receipt, and
//!   [`stopped_messages`] lists it in plain words, also after a restart.
//! - **Only the customer can"""),
("""use reeve_receipts::{append_checked, sha256_hex, verify, Body, DecisionBody, Ledger, Store};
""","""use crate::outbox::{undo_run_id, OutboxItem};
use reeve_receipts::{
    append_checked, sha256_hex, verify, Body, DecisionBody, Ledger, LifecycleBody, LifecycleEvent,
    PiiScanner, Store,
};
use reeve_verify::Lang;
"""),
("""fn open<S: Store>(ledger""","""/// A queued message that never left because its customer said STOP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoppedMessage {
    pub customer_alias: String,
    /// When it ended, in WIB.
    pub at: String,
}

impl StoppedMessage {
    pub fn owner_message(&self, lang: Lang) -> String {
        let who = &self.customer_alias;
        match lang {
            Lang::English => format!("{who}: not sent, the customer asked us to stop."),
            Lang::Indonesian => {
                format!("{who}: tidak dikirim, pelanggan meminta kami berhenti mengirim pesan.")
            }
        }
    }
}

/// Writes down that this message ends unsent. The same event as an undo, so everything that reads
/// the ledger knows it can never leave; the reason says whose word it was.
pub(crate) fn end_message<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: u64,
    item: &OutboxItem,
) -> Result<(), ReceiptError> {
    let run_id = undo_run_id(ledger, &item.key).ok_or(ReceiptError::Failed)?;
    let body = Body::Lifecycle(LifecycleBody {
        at: i64::try_from(now)
            .map(wib_timestamp)
            .map_err(|_| ReceiptError::ClockUnavailable)?,
        run_id,
        event: LifecycleEvent::OutboxUndone,
        operation_id: Some(item.key.as_str().to_string()),
        reason: Some(format!("{STOP_REASON}{}", item.parts.tenant_alias)),
        receipt_hash: Some(item.text_hash.clone()),
    });
    append_checked(ledger, scanner, &body)
        .map(|_| ())
        .map_err(|_| ReceiptError::Failed)
}

/// Every message a STOP ended, oldest first. For the owner's day, count them by customer as
/// [`crate::daily_view::ProblemKind::CustomerStop`].
pub fn stopped_messages<S: Store>(ledger: &Ledger<S>) -> Result<Vec<StoppedMessage>, ReceiptError> {
    let entries = ledger.store().entries().map_err(|_| ReceiptError::Failed)?;
    verify(&entries).map_err(|_| ReceiptError::Failed)?;
    Ok(entries
        .iter()
        .filter_map(|entry| {
            let f = entry.fields();
            let text = |k: &str| f.get(k).and_then(|v| v.as_str());
            let alias = text("reason")?.strip_prefix(STOP_REASON)?;
            (text("kind") == Some("lifecycle") && text("event") == Some("outbox_undone")).then(
                || StoppedMessage {
                    customer_alias: alias.to_string(),
                    at: text("at").unwrap_or_default().to_string(),
                },
            )
        })
        .collect())
}

fn open<S: Store>(ledger"""),
("""const REOPENED: &str""","""/// The start of the reason on the receipt that ends a queued message. The alias follows it.
const STOP_REASON: &str = "customer_stop:";
const REOPENED: &str"""),
])
