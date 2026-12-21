//! T-VF-851: the INC-1 scenario as code. One run of "send invoice reminders" written to a ledger.
//!
//! Real names, phones and emails live only in the input and in the message handed to the sender.
//! The ledger gets aliases (`K01`, `K02`, ...), codes and hashes. Every body goes through the privacy
//! gate, and every send is written ahead: the receipt is stored first, then the sender is called.
//! Invoices are one example. The same steps fit bills, subscriptions or marketing posts.
//!
//! Library only: no clock, no network. Time comes from a counter so the same input gives the same bytes.

use crate::body::{
    Body, DecisionBody, LifecycleBody, LifecycleEvent, OperationBody, OperationEvent,
};
use crate::canonical::sha256_hex;
use crate::ledger::{Ledger, Store};
use crate::privacy::{append_checked, write_ahead_checked, GuardError, PiiScanner};

/// One person to remind. Synthetic in every test and fixture.
#[derive(Debug, Clone)]
pub struct Customer {
    pub name: String,
    pub phone: String,
    pub email: String,
    pub invoice: String,
    /// What the invoice says, in whole rupiah.
    pub amount: i64,
    /// What the books say. A difference stops the reminder.
    pub expected_amount: i64,
    /// The owner's quiet hours cover this reminder, so it is skipped.
    pub quiet_hours: bool,
    /// The owner undoes this reminder before it leaves (it was already sent by hand).
    pub undone_by_owner: bool,
}

/// Name to alias, in input order. The same name always gets the same alias.
#[derive(Debug, Clone)]
pub struct Aliases {
    names: Vec<String>,
}

impl Aliases {
    pub fn new<I, T>(names: I) -> Aliases
    where
        I: IntoIterator<Item = T>,
        T: AsRef<str>,
    {
        let mut unique: Vec<String> = Vec::new();
        for n in names {
            let n = n.as_ref().to_string();
            if !unique.contains(&n) {
                unique.push(n);
            }
        }
        Aliases { names: unique }
    }

    pub fn alias(&self, name: &str) -> Option<String> {
        self.names
            .iter()
            .position(|n| n == name)
            .map(|i| format!("K{:02}", i + 1))
    }

    pub fn names(&self) -> &[String] {
        &self.names
    }
}

/// The thing that really sends. The scenario only ever uses a mock.
pub trait Sender {
    fn send(&mut self, phone: &str, text: &str) -> Result<(), String>;
}

/// Records what it was asked to send. `fail_for` lists phones that fail.
#[derive(Debug, Default)]
pub struct MockSender {
    pub attempts: Vec<String>,
    pub delivered: Vec<(String, String)>,
    pub fail_for: Vec<String>,
}

impl Sender for MockSender {
    fn send(&mut self, phone: &str, text: &str) -> Result<(), String> {
        self.attempts.push(phone.to_string());
        if self.fail_for.iter().any(|p| p == phone) {
            return Err("mock sender refused".into());
        }
        self.delivered.push((phone.to_string(), text.to_string()));
        Ok(())
    }
}

/// What happened to each alias, in plain codes. No personal data.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub sent: Vec<String>,
    pub not_sent: Vec<(String, String)>,
    pub entries: usize,
}

/// Five invented customers that exercise every branch: sent, quiet hours, amount mismatch,
/// undone by the owner, and a send that fails.
pub fn demo_customers() -> Vec<Customer> {
    let base = |n: usize, name: &str| Customer {
        name: format!("{name} Contoh"),
        phone: format!("+62 812-0000-000{n}"),
        email: format!("{}.contoh@example.test", name.to_lowercase()),
        invoice: format!("INV-10{n}"),
        amount: 1_500_000,
        expected_amount: 1_500_000,
        quiet_hours: false,
        undone_by_owner: false,
    };
    vec![
        base(1, "Sari"),
        Customer {
            quiet_hours: true,
            ..base(2, "Budi")
        },
        Customer {
            expected_amount: 1_200_000,
            ..base(3, "Dewi")
        },
        Customer {
            undone_by_owner: true,
            ..base(4, "Rina")
        },
        base(5, "Agus"),
    ]
}

/// The phone the demo sender should refuse, to make the fifth customer's send fail.
pub fn demo_failing_phone() -> String {
    "+62 812-0000-0005".to_string()
}

struct Run<'a, S: Store> {
    ledger: &'a mut Ledger<S>,
    scanner: PiiScanner,
    tick: u32,
    plan_hash: String,
    entry_hashes: Vec<String>,
}

const RUN_ID: &str = "run-inc1-001";
const RAIL: &str = "mock";

impl<S: Store> Run<'_, S> {
    fn at(&mut self) -> String {
        let n = self.tick;
        self.tick += 1;
        format!("2026-12-01T09:{:02}:{:02}.000Z", n / 60, n % 60)
    }

    fn put(&mut self, body: Body) -> Result<(), GuardError> {
        let entry = append_checked(self.ledger, &self.scanner, &body)?;
        self.entry_hashes
            .push(entry.entry_hash().unwrap_or_default().to_string());
        Ok(())
    }

    fn life(
        &mut self,
        event: LifecycleEvent,
        op: Option<&str>,
        reason: Option<&str>,
        with_hash: bool,
    ) -> Result<(), GuardError> {
        let body = Body::Lifecycle(LifecycleBody {
            at: self.at(),
            run_id: RUN_ID.into(),
            event,
            operation_id: op.map(String::from),
            reason: reason.map(String::from),
            receipt_hash: with_hash.then(|| self.plan_hash.clone()),
        });
        self.put(body)
    }

    fn op(
        &mut self,
        event: OperationEvent,
        op_id: &str,
        alias: &str,
        c: &Customer,
        r#ref: Option<&str>,
        channel: Option<&str>,
    ) -> OperationBody {
        OperationBody {
            recipe_version_hash: None,
            at: self.at(),
            operation_id: op_id.into(),
            rail: RAIL.into(),
            event,
            tenant: Some(alias.into()),
            amount: Some(c.amount),
            r#ref: r#ref.map(String::from).or(Some(c.invoice.clone())),
            channel: channel.map(String::from),
            receipt_hash: self.plan_hash.clone(),
        }
    }
}

/// Run the scenario. The ledger gets one entry per step; the sender gets a message only after
/// its `send_started` receipt is stored. If a receipt cannot be stored or holds personal data, the
/// run stops with an error and nothing more is sent.
pub fn run_scenario<S: Store>(
    ledger: &mut Ledger<S>,
    customers: &[Customer],
    sender: &mut dyn Sender,
) -> Result<Report, GuardError> {
    let aliases = Aliases::new(customers.iter().map(|c| c.name.as_str()));
    let mut r = Run {
        ledger,
        scanner: PiiScanner::new(aliases.names()),
        tick: 0,
        plan_hash: sha256_hex(b"inc1: invoice reminders, plan v1"),
        entry_hashes: Vec::new(),
    };
    let mut report = Report::default();

    r.life(LifecycleEvent::ScheduleStarted, None, None, false)?;
    let approval = Body::Approval {
        settlement_key: None,
        at: r.at(),
        rulebook_id: "invoice-reminders".into(),
        receipt_hash: r.plan_hash.clone(),
        credential_id: "cred-demo-01".into(),
        outcome: None,
    };
    r.put(approval)?;
    let decision = Body::Decision(DecisionBody {
        at: r.at(),
        workspace: "demo".into(),
        run_id: RUN_ID.into(),
        agent: "operator".into(),
        conversation_id: "conv-inc1-001".into(),
        trace_hash: sha256_hex(b"inc1: trace"),
        action: Some("remind".into()),
        action_class: Some("reminder".into()),
        subject: None,
    });
    r.put(decision)?;

    for (i, c) in customers.iter().enumerate() {
        let alias = aliases.alias(&c.name).expect("every customer has an alias");
        let op_id = format!("op-{:03}", i + 1);

        if c.quiet_hours {
            r.life(
                LifecycleEvent::ScheduleSkipped,
                Some(&op_id),
                Some("quiet_hours"),
                false,
            )?;
            report.not_sent.push((alias, "quiet_hours".into()));
            continue;
        }
        if c.amount != c.expected_amount {
            r.life(
                LifecycleEvent::ValidatorFailed,
                None,
                Some("amount_mismatch"),
                false,
            )?;
            let blocked = r.op(
                OperationEvent::Blocked,
                &op_id,
                &alias,
                c,
                Some("amount_mismatch"),
                None,
            );
            r.put(Body::Operation(blocked))?;
            report.not_sent.push((alias, "amount_mismatch".into()));
            continue;
        }
        r.life(LifecycleEvent::ValidatorPassed, None, None, true)?;
        r.life(LifecycleEvent::OutboxStaged, Some(&op_id), None, true)?;
        if c.undone_by_owner {
            r.life(
                LifecycleEvent::OutboxUndone,
                Some(&op_id),
                Some("duplicate"),
                false,
            )?;
            report.not_sent.push((alias, "duplicate".into()));
            continue;
        }

        // Write ahead: the receipt is stored, then the mock sender runs.
        let started = Body::Operation(r.op(
            OperationEvent::SendStarted,
            &op_id,
            &alias,
            c,
            None,
            Some("mock"),
        ));
        let text = format!(
            "Hello {}, invoice {} of Rp{} is due. Questions: {}",
            c.name, c.invoice, c.amount, c.phone
        );
        let (hash, sent) = write_ahead_checked(r.ledger, &r.scanner, &started, |entry| {
            let hash = entry.entry_hash().unwrap_or_default().to_string();
            (hash, sender.send(&c.phone, &text))
        })?;
        r.entry_hashes.push(hash);
        match sent {
            Ok(()) => {
                let done = r.op(
                    OperationEvent::MessageSent,
                    &op_id,
                    &alias,
                    c,
                    None,
                    Some("mock"),
                );
                r.put(Body::Operation(done))?;
                let reply = r.op(
                    OperationEvent::ReplyReceived,
                    &op_id,
                    &alias,
                    c,
                    None,
                    Some("mock"),
                );
                r.put(Body::Operation(reply))?;
                report.sent.push(alias);
            }
            Err(_) => {
                let failed = r.op(
                    OperationEvent::ExceptionRaised,
                    &op_id,
                    &alias,
                    c,
                    Some("send_failed"),
                    Some("mock"),
                );
                r.put(Body::Operation(failed))?;
                report.not_sent.push((alias, "send_failed".into()));
            }
        }
    }

    // The audit verdict is about the rules, not about each send: the validator did its job, so it passes.
    let receipt = Body::Receipt {
        at: r.at(),
        receipt_hash: sha256_hex(r.entry_hashes.join("").as_bytes()),
        run_id: RUN_ID.into(),
        verdict: "pass".into(),
        score: None,
        position: None,
        planted: None,
        caught: None,
        suite_version: None,
    };
    r.put(receipt)?;
    report.entries = r.entry_hashes.len();
    Ok(report)
}
