//! Finance examples as synthetic data (T-DP-921, F-DP-02, SEQ-DP-02, BP-11.2).
//!
//! Bills, reminders, late fees, refunds and instalments, written in the neutral pack format of
//! [`crate::format`]. This is a worked example, not a preset: Reeve starts empty (KEP-17), nothing
//! here is installed by itself and every record is synthetic.
//!
//! **Money rules this module follows.**
//! - BR-004: amounts and dates come from code, never from a model. All money is a whole number of
//!   rupiah (`i64`), so there is no floating point and no hidden cent.
//! - BR-006: the late fee is 5% of the rent (500 basis points), once per bill, from 7 days after the
//!   due date (3 extra days for a tenant of 12 months or more). A fraction of a rupiah rounds half up
//!   (Rp0.50 becomes Rp1).
//! - BR-007: at most 2 instalments, all paid by day 25 of the due month, so the last one may fall
//!   on day 25 and day 26 is late (the TypeScript reference sets `finish_by_day` 25 and flags only
//!   a day after 25; the rule text still says "before day 25" until Hans confirms). A split that does not divide evenly puts the remainder on the last
//!   instalment, so the parts always add up to exactly what is owed. Anything outside this goes to
//!   the owner.
//! - BR-005: reminders 3 days before the due date and 3 and 10 days after it.
//! - BR-009: test mode only. [`LIVE_MONEY_ALLOWED`] is `false` and nothing here can move money.
//!
//! **Approval.** Every money action is a [`Proposal`] with [`Approval::Ask`]: it can be described
//! and checked but never carried out here, because this crate has no way to reach a bank, a card
//! rail or the network. KEP-21 (Hans, 2026-12-21): after 50 clean runs a money class rises at most to
//! "ask only if unusual"; refunds and late fees never rise above "ask" ([`MoneyKind::highest`]).
//! The run counts and the policy live in `reeve-control` (`autonomy.rs`); this module only says how
//! high each kind may ever go, and a test in `reeve-builder` checks it against that policy.
//!
//! Plain code only: no model, no network, no clock (the caller passes today's date).

use crate::boarding_house::Day;
use crate::format::{Bound, PackDef, ValidPack, Words};
use serde_json::{json, Value};

/// The id of the example pack.
pub const PACK_ID: &str = "finance_example";
/// Payments run in test mode only (BR-009). Never `true` in this crate.
pub const LIVE_MONEY_ALLOWED: bool = false;
/// Late fee: 5% of the rent, in basis points (hundredths of a percent).
pub const LATE_FEE_BP: i64 = 500;
/// Days after the due date before a late fee may be proposed.
pub const LATE_FEE_FROM_DAYS: i64 = 7;
/// Extra days for a tenant who stayed at least [`LONG_STAY_MONTHS`] months.
pub const LONG_STAY_EXTRA_DAYS: i64 = 3;
pub const LONG_STAY_MONTHS: u32 = 12;
/// At most this many instalments (BR-007).
pub const MAX_INSTALMENTS: usize = 2;
/// The last instalment falls on this day of the due month at the latest (finished by day 25).
pub const LAST_INSTALMENT_DAY: u32 = 25;
/// Reminder days relative to the due date: 3 before, 3 and 10 after (BR-005).
pub const REMINDER_OFFSETS: [i64; 3] = [-3, 3, 10];
/// The biggest bill the example pack accepts, in rupiah.
pub const MAX_BILL_RUPIAH: i64 = 50_000_000;
/// The biggest late fee the example pack accepts: 5% of the biggest bill.
pub const MAX_LATE_FEE_RUPIAH: i64 = MAX_BILL_RUPIAH * LATE_FEE_BP / 10_000;

/// `amount * bp / 10_000`, rounded half up to whole rupiah. `None` for a negative amount or an overflow.
pub fn percent_bp(amount: i64, bp: i64) -> Option<i64> {
    if amount < 0 || bp < 0 {
        return None;
    }
    let scaled = amount.checked_mul(bp)?.checked_add(5_000)?;
    Some(scaled / 10_000)
}

/// Split `total` into `parts` instalments. Every part but the last is `total / parts` (rounded
/// down); the last takes the remainder, so the sum is always exactly `total`.
pub fn split_exact(total: i64, parts: usize) -> Option<Vec<i64>> {
    if total <= 0 || parts == 0 {
        return None;
    }
    let n = i64::try_from(parts).ok()?;
    let share = total / n;
    let mut out = vec![share; parts - 1];
    out.push(total - share * (n - 1));
    Some(out)
}

/// A rupiah amount for an owner: `Rp1,500,000` in English, `Rp1.500.000` in Indonesian.
pub fn rupiah(amount: i64, sep: char) -> String {
    let digits = amount.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && matches!((digits.len() - i) % 3, 0) {
            out.push(sep);
        }
        out.push(c);
    }
    format!("{}Rp{out}", if amount < 0 { "-" } else { "" })
}

/// One synthetic bill. `tenant` is an alias, never a real name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bill {
    pub id: String,
    pub tenant: String,
    /// What is owed, in whole rupiah.
    pub amount: i64,
    /// What has been paid so far, in whole rupiah.
    pub paid: i64,
    pub due: Day,
    /// Months the tenant has stayed.
    pub months: u32,
    /// A late fee was already proposed or charged for this bill (once per bill).
    pub fee_charged: bool,
}

impl Bill {
    pub fn owed(&self) -> i64 {
        (self.amount - self.paid).max(0)
    }
}

/// Four synthetic bills, due 2027-01-01. `B-K03` does not split evenly; `B-K04` is a long stay.
pub fn fixture_bills() -> Vec<Bill> {
    let due = Day::new(2027, 1, 1).expect("fixed valid date");
    let make = |id: &str, n: u32, amount: i64, paid: i64, months: u32, fee: bool| Bill {
        id: id.to_string(),
        tenant: format!("Penghuni Contoh {n:02}"),
        amount,
        paid,
        due,
        months,
        fee_charged: fee,
    };
    vec![
        make("B-K01", 1, 1_500_000, 0, 3, false),
        make("B-K02", 2, 1_500_000, 1_500_000, 8, false),
        make("B-K03", 3, 1_333_333, 0, 5, false),
        make("B-K04", 4, 1_200_000, 0, 14, false),
    ]
}

/// A reminder that is not money: a message the owner may still hold back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reminder {
    BeforeDue,
    Late3,
    Late10,
}

/// The reminder due today for an unpaid bill, if any (BR-005). A paid bill never gets one.
pub fn reminder_for(bill: &Bill, today: Day) -> Option<Reminder> {
    if bill.owed() == 0 {
        return None;
    }
    match today.days_from(bill.due) {
        d if d == REMINDER_OFFSETS[0] => Some(Reminder::BeforeDue),
        d if d == REMINDER_OFFSETS[1] => Some(Reminder::Late3),
        d if d == REMINDER_OFFSETS[2] => Some(Reminder::Late10),
        _ => None,
    }
}

/// The kinds of money action in this pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoneyKind {
    LateFee,
    Refund,
    Instalment,
}

/// The highest autonomy level a kind can ever reach. It never says a kind is allowed to act alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Highest {
    /// Asks the owner every time.
    Ask,
    /// Acts alone unless the case looks unusual (KEP-21 ceiling for money, after 50 clean runs).
    AskIfUnusual,
}

impl MoneyKind {
    pub const ALL: [MoneyKind; 3] = [MoneyKind::LateFee, MoneyKind::Refund, MoneyKind::Instalment];

    pub fn code(self) -> &'static str {
        match self {
            MoneyKind::LateFee => "late_fee",
            MoneyKind::Refund => "refund",
            MoneyKind::Instalment => "instalment",
        }
    }

    /// Words the control crate's step classifier reads as a money change.
    pub fn step_words(self) -> &'static str {
        match self {
            MoneyKind::LateFee => "charge a late fee",
            MoneyKind::Refund => "refund a payment",
            MoneyKind::Instalment => "agree to pay in two instalments",
        }
    }

    /// Refunds and late fees never rise above "ask", whatever the count (KEP-21, BR-001).
    pub fn never_rises(self) -> bool {
        matches!(self, MoneyKind::LateFee | MoneyKind::Refund)
    }

    /// The most this kind may ever reach (KEP-21): `Ask` for fees and refunds, `AskIfUnusual` for
    /// the rest, and only after 50 clean runs counted by `reeve-control`.
    pub fn highest(self) -> Highest {
        if self.never_rises() {
            Highest::Ask
        } else {
            Highest::AskIfUnusual
        }
    }
}

/// How a money action is approved. There is one answer: the owner is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Approval {
    Ask,
}

/// A money action that is described and checked but never carried out here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    pub kind: MoneyKind,
    pub bill: String,
    /// Whole rupiah.
    pub amount: i64,
    /// For an instalment, the day it falls due.
    pub on: Option<Day>,
    pub approval: Approval,
}

impl Proposal {
    /// A proposal never moves money. Always `false`.
    pub fn executes(&self) -> bool {
        false
    }

    /// One plain sentence for the owner, English and Indonesian.
    pub fn owner_text(&self) -> Words {
        let (en_amt, id_amt) = (rupiah(self.amount, ','), rupiah(self.amount, '.'));
        let (en, id) = match self.kind {
            MoneyKind::LateFee => (
                format!(
                    "Late fee of {en_amt} for bill {}. Waiting for your approval.",
                    self.bill
                ),
                format!(
                    "Denda keterlambatan {id_amt} untuk tagihan {}. Menunggu persetujuan Anda.",
                    self.bill
                ),
            ),
            MoneyKind::Refund => (
                format!(
                    "Refund of {en_amt} for bill {}. Waiting for your approval.",
                    self.bill
                ),
                format!(
                    "Pengembalian dana {id_amt} untuk tagihan {}. Menunggu persetujuan Anda.",
                    self.bill
                ),
            ),
            MoneyKind::Instalment => {
                let day = self
                    .on
                    .map(|d| format!("{:04}-{:02}-{:02}", d.year, d.month, d.day))
                    .unwrap_or_default();
                (
                    format!(
                        "Instalment of {en_amt} for bill {} on {day}. Waiting for your approval.",
                        self.bill
                    ),
                    format!(
                        "Cicilan {id_amt} untuk tagihan {} pada {day}. Menunggu persetujuan Anda.",
                        self.bill
                    ),
                )
            }
        };
        Words { en, id }
    }
}

/// Why no proposal was made. Each reason is plain and the owner decides what happens next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    /// Nothing is owed.
    Paid,
    /// Too early for a late fee; `days_left` more days to wait.
    TooEarly { days_left: i64 },
    /// A late fee was already proposed for this bill (once per bill).
    AlreadyCharged,
    /// The amount is zero, negative or too big for the pack.
    OutOfBounds,
    /// A refund cannot be more than what was paid.
    MoreThanPaid,
    /// Outside the instalment rule (more than 2 parts, after day 25, or days not in order): the
    /// owner decides (BR-007).
    OwnerDecides,
}

impl Hold {
    pub fn owner_text(self) -> Words {
        let (en, id) = match self {
            Hold::Paid => (
                "Nothing is owed on this bill.",
                "Tidak ada yang terutang pada tagihan ini.",
            ),
            Hold::TooEarly { .. } => (
                "It is too early for a late fee on this bill.",
                "Belum waktunya denda untuk tagihan ini.",
            ),
            Hold::AlreadyCharged => (
                "A late fee was already asked for on this bill. It is charged once.",
                "Denda sudah pernah diajukan untuk tagihan ini. Dikenakan sekali.",
            ),
            Hold::OutOfBounds => (
                "This amount is outside the limits. Nothing was proposed.",
                "Jumlah ini di luar batas. Tidak ada yang diajukan.",
            ),
            Hold::MoreThanPaid => (
                "A refund cannot be more than what was paid. Nothing was proposed.",
                "Pengembalian tidak boleh lebih dari yang dibayar. Tidak ada yang diajukan.",
            ),
            Hold::OwnerDecides => (
                "This payment plan is outside the usual rule. You decide.",
                "Rencana pembayaran ini di luar aturan biasa. Anda yang memutuskan.",
            ),
        };
        Words {
            en: en.into(),
            id: id.into(),
        }
    }
}

fn in_pack(pack: &ValidPack, card: &str, field: &str, value: i64) -> bool {
    pack.has_card_type(card) && pack.within_bound(card, field, value)
}

/// Propose the late fee for a bill (BR-006). It still needs the owner's yes.
pub fn propose_late_fee(pack: &ValidPack, bill: &Bill, today: Day) -> Result<Proposal, Hold> {
    if bill.owed() == 0 {
        return Err(Hold::Paid);
    }
    if bill.fee_charged {
        return Err(Hold::AlreadyCharged);
    }
    let wait = LATE_FEE_FROM_DAYS
        + if bill.months >= LONG_STAY_MONTHS {
            LONG_STAY_EXTRA_DAYS
        } else {
            0
        };
    let late = today.days_from(bill.due);
    if late < wait {
        return Err(Hold::TooEarly {
            days_left: wait - late,
        });
    }
    if !in_pack(pack, "bill", "amount", bill.amount) {
        return Err(Hold::OutOfBounds);
    }
    let fee = percent_bp(bill.amount, LATE_FEE_BP).ok_or(Hold::OutOfBounds)?;
    if fee == 0
        || !in_pack(pack, "late_fee", "amount", fee)
        || !in_pack(pack, "late_fee", "percent_bp", LATE_FEE_BP)
    {
        return Err(Hold::OutOfBounds);
    }
    Ok(Proposal {
        kind: MoneyKind::LateFee,
        bill: bill.id.clone(),
        amount: fee,
        on: None,
        approval: Approval::Ask,
    })
}

/// Propose a refund of part or all of what was paid. It still needs the owner's yes.
pub fn propose_refund(pack: &ValidPack, bill: &Bill, amount: i64) -> Result<Proposal, Hold> {
    if amount > bill.paid {
        return Err(Hold::MoreThanPaid);
    }
    if amount <= 0 || !in_pack(pack, "refund", "amount", amount) {
        return Err(Hold::OutOfBounds);
    }
    Ok(Proposal {
        kind: MoneyKind::Refund,
        bill: bill.id.clone(),
        amount,
        on: None,
        approval: Approval::Ask,
    })
}

/// Propose a plan to pay what is still owed in 1 or 2 instalments on the given days of the due month
/// (BR-007). The parts add up to exactly what is owed. Outside the rule, the owner decides.
pub fn propose_instalments(
    pack: &ValidPack,
    bill: &Bill,
    days: &[u32],
) -> Result<Vec<Proposal>, Hold> {
    let owed = bill.owed();
    if owed == 0 {
        return Err(Hold::Paid);
    }
    if days.is_empty() || days.len() > MAX_INSTALMENTS {
        return Err(Hold::OwnerDecides);
    }
    if !in_pack(
        pack,
        "instalment",
        "parts",
        i64::try_from(days.len()).unwrap_or(i64::MAX),
    ) {
        return Err(Hold::OwnerDecides);
    }
    let ordered = days.windows(2).all(|w| w[0] < w[1]);
    let last_ok = days
        .iter()
        .all(|d| *d >= 1 && in_pack(pack, "instalment", "day", i64::from(*d)));
    if !ordered || !last_ok || days.iter().any(|d| *d > LAST_INSTALMENT_DAY) {
        return Err(Hold::OwnerDecides);
    }
    if !in_pack(pack, "bill", "amount", bill.amount) {
        return Err(Hold::OutOfBounds);
    }
    let parts = split_exact(owed, days.len()).ok_or(Hold::OutOfBounds)?;
    days.iter()
        .zip(parts)
        .map(|(d, amount)| {
            let on = Day::new(bill.due.year, bill.due.month, *d).ok_or(Hold::OwnerDecides)?;
            Ok(Proposal {
                kind: MoneyKind::Instalment,
                bill: bill.id.clone(),
                amount,
                on: Some(on),
                approval: Approval::Ask,
            })
        })
        .collect()
}

fn bound(card: &str, field: &str, min: Option<i64>, max: Option<i64>) -> Bound {
    Bound {
        card_type: card.into(),
        field: field.into(),
        min,
        max,
    }
}

/// The limits of the example pack, as the neutral format states them.
pub fn bounds() -> Vec<Bound> {
    vec![
        bound("bill", "amount", Some(1), Some(MAX_BILL_RUPIAH)),
        bound("late_fee", "amount", Some(1), Some(MAX_LATE_FEE_RUPIAH)),
        bound("late_fee", "percent_bp", Some(0), Some(LATE_FEE_BP)),
        bound("refund", "amount", Some(1), Some(MAX_BILL_RUPIAH)),
        bound("instalment", "parts", Some(1), Some(MAX_INSTALMENTS as i64)),
        bound(
            "instalment",
            "day",
            Some(1),
            Some(i64::from(LAST_INSTALMENT_DAY)),
        ),
    ]
}

/// The example pack as plain data for `owner` (a pseudonymous id). It is a worked example: pass it
/// to [`crate::format::parse`] and [`crate::format::validate`] like any other pack. Nothing installs it.
pub fn example_pack_json(owner: &str) -> Value {
    let words = |en: &str, id: &str| json!({"en": en, "id": id});
    let bounds: Vec<Value> = bounds()
        .into_iter()
        .map(|b| json!({"card_type": b.card_type, "field": b.field, "min": b.min, "max": b.max}))
        .collect();
    json!({
        "id": PACK_ID,
        "owner": owner,
        "entity": words("bill", "tagihan"),
        "statuses": [
            {"id": "open", "label": words("Open", "Terbuka"), "tone": "idle"},
            {"id": "reminded", "label": words("Reminded", "Sudah diingatkan"), "tone": "warn"},
            {"id": "on_plan", "label": words("On a payment plan", "Dalam rencana cicilan"), "tone": "warn"},
            {"id": "late", "label": words("Late", "Terlambat"), "tone": "bad"},
            {"id": "paid", "label": words("Paid", "Lunas"), "tone": "ok"}
        ],
        "card_types": [
            {"id": "bill", "label": words("Bill", "Tagihan"), "kind": "rule"},
            {"id": "reminder", "label": words("Reminder", "Pengingat"), "kind": "rule"},
            {"id": "late_fee", "label": words("Late fee", "Denda keterlambatan"), "kind": "rule"},
            {"id": "refund", "label": words("Refund", "Pengembalian dana"), "kind": "rule"},
            {"id": "instalment", "label": words("Instalment", "Cicilan"), "kind": "rule"},
            {"id": "money_limit", "label": words("Money limit", "Batas uang"), "kind": "constraint"}
        ],
        "apps": [],
        "hosts": [],
        "bounds": bounds
    })
}

/// The example pack, parsed but not yet checked for an owner.
pub fn example_pack(owner: &str) -> PackDef {
    crate::format::parse(&example_pack_json(owner)).expect("the example pack is well formed")
}
