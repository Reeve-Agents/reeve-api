//! T-DP-751 (INC-10): what came in within 14 days after a text the owner sent, so that a business
//! can see whether this step is worth its work. The words are "after a text" and nothing more:
//! some of it would have come in without one, and Reeve does not know how much.
//!
//! Rule (`docs/06-design/engine/book-and-trials.md`): a part that came counts when its day is 0 to
//! 14 days after the last text about it that the owner says was sent, once for each part, however
//! many texts there were. A second computation in another language checks it
//! (`scripts/checks/came-after.py`).

use crate::api::{CameAfter, CameDays, CameTexts, CameWeek, HandState, Tongue};
use crate::core::Core;
use crate::hand::FOLLOW_DAYS;
use crate::promises::{part_figures, Part, Promise, PromiseBook};
use crate::words::{day, lang, pick, start_of};
use reeve_control::cost_card::rupiah;
use reeve_control::schedule::{civil_from_days, days_from_civil, wib_day, Date};
use reeve_receipts::sha256_hex;
use serde_json::Value;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

/// How many weeks the view shows, the newest last.
const WEEKS: usize = 12;

/// A text the owner says was sent: the day, and the promises it was about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sent {
    pub day: Date,
    pub about: Vec<String>,
}

/// One week, from Monday to Sunday.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Week {
    pub came: u64,
    /// The part of `came` that came after a text.
    pub after: u64,
    pub sent: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Figures {
    pub came: u64,
    pub after: u64,
    /// By the number of the week's Monday, counted in days.
    pub weeks: BTreeMap<i64, Week>,
    /// Days between the due day and the last part, for everything that is paid: before the first
    /// text went out, and since.
    pub before: Vec<i64>,
    pub since: Vec<i64>,
}

/// 1 January 1970 was a Thursday.
fn monday(day: i64) -> i64 {
    day - (day + 3).rem_euclid(7)
}

/// The middle one. Of an even number the lower of the two in the middle, so that it is a number of
/// days that really happened.
pub fn middle(days: &[i64]) -> Option<i64> {
    let mut days = days.to_vec();
    days.sort_unstable();
    days.get(days.len().checked_sub(1)? / 2).copied()
}

/// The days from the due day to this one, without the days on which it was disputed.
fn days_open(p: &Promise, paid: i64) -> i64 {
    let disputed = |day: i64| {
        p.disputes.iter().any(|(from, until)| {
            let until = until.map_or(i64::MAX, days_from_civil);
            (days_from_civil(*from)..until).contains(&day)
        })
    };
    let days = days_from_civil(p.due)..paid;
    days.filter(|day| !disputed(*day)).count() as i64
}

/// The figures, from the promises and the texts. `counts`: whether a part has its receipt.
pub fn figures(
    book: &PromiseBook,
    sent: &[Sent],
    counts: impl Fn(&Promise, &Part) -> bool,
) -> Figures {
    let mut out = Figures::default();
    let first = sent.iter().map(|s| days_from_civil(s.day)).min();
    for s in sent {
        let week = monday(days_from_civil(s.day));
        out.weeks.entry(week).or_default().sent += 1;
    }
    for p in &book.promises {
        let texts: Vec<i64> = sent
            .iter()
            .filter(|s| s.about.contains(&p.id))
            .map(|s| days_from_civil(s.day))
            .collect();
        let (mut last_part, mut paid) = (None, 0);
        for part in p.parts.iter().filter(|x| !x.taken_back && counts(p, x)) {
            let day = days_from_civil(part.day);
            last_part = last_part.max(Some(day));
            paid += part.amount;
            let last_text = texts.iter().copied().filter(|t| *t <= day).max();
            let after = last_text.is_some_and(|t| day - t <= i64::from(FOLLOW_DAYS));
            let week = out.weeks.entry(monday(day)).or_default();
            week.came += part.amount;
            out.came += part.amount;
            if after {
                week.after += part.amount;
                out.after += part.amount;
            }
        }
        if let (true, Some(day)) = (paid >= p.amount, last_part) {
            let late = days_open(p, day);
            if first.is_some_and(|f| day >= f) {
                out.since.push(late);
            } else {
                out.before.push(late);
            }
        }
    }
    out
}

impl Core {
    /// The hash of every part that came, as the receipts hold it.
    fn parts_in_receipts(&self) -> BTreeSet<&str> {
        let known = self.ledger.as_ref().map_or(&[][..], |l| l.store().known());
        known
            .iter()
            .map(|e| |field: &str| e.fields().get(field).and_then(Value::as_str))
            .filter(|text| text("action") == Some("money_came"))
            .filter_map(|text| text("trace_hash"))
            .collect()
    }

    /// `GET /came-after`. A part without its receipt is not counted, and the answer says so.
    pub fn came_after_view(&self, t: Tongue) -> CameAfter {
        let money = |n: u64| rupiah(n, lang(t));
        let texts = || {
            let all = self.state.hand.messages.iter();
            all.filter(|m| !m.about.is_empty())
        };
        let sent: Vec<Sent> = texts()
            .flat_map(|m| {
                m.sends().map(|at| Sent {
                    day: wib_day(at).0,
                    about: m.about.clone(),
                })
            })
            .collect();
        let receipts = self.parts_in_receipts();
        let missing = Cell::new(0);
        let f = figures(&self.state.promises, &sent, |p, part| {
            let there = receipts.contains(sha256_hex(part_figures(p, part).as_bytes()).as_str());
            missing.set(missing.get() + u32::from(!there));
            there
        });
        let count = |state| texts().filter(|m| m.state == state).count() as u32;
        let days = |days: &[i64]| {
            middle(days).map(|middle| CameDays {
                middle: middle as u32,
                things: days.len() as u32,
            })
        };
        let after_text = match (sent.is_empty(), t) {
            (true, _) => pick(
                t,
                "You have not sent a message about money yet.",
                "Anda belum mengirim pesan soal uang.",
            )
            .into(),
            (_, Tongue::En) => format!(
                "{} came in within {FOLLOW_DAYS} days after a message you sent.",
                money(f.after)
            ),
            (_, Tongue::Id) => format!(
                "{} masuk dalam {FOLLOW_DAYS} hari setelah pesan yang Anda kirim.",
                money(f.after)
            ),
        };
        let skip = f.weeks.len().saturating_sub(WEEKS);
        let weeks = f.weeks.iter().skip(skip).map(|(monday, w)| CameWeek {
            from: civil_from_days(*monday).to_string(),
            from_text: day(start_of(civil_from_days(*monday)), t).text,
            came: w.came,
            came_text: money(w.came),
            after: w.after,
            after_text: money(w.after),
            sent: w.sent,
        });
        CameAfter {
            revision: self.state.revision,
            window_days: FOLLOW_DAYS,
            came: f.came,
            came_text: money(f.came),
            after: f.after,
            after_text,
            texts: CameTexts {
                sent: sent.len() as u32,
                ready: texts()
                    .filter(|m| m.closed.is_none())
                    .filter(|m| matches!(m.state, HandState::Ready | HandState::Later))
                    .count() as u32,
                not_sent: count(HandState::NotSent),
                not_known: count(HandState::Opened),
            },
            before_first_text: days(&f.before),
            since_first_text: days(&f.since),
            weeks: weeks.collect(),
            without_receipt: missing.get(),
            says: pick(
                t,
                "This counts what came in after a message. Some of it would have come in without one, and Reeve does not know how much.",
                "Ini menghitung uang yang masuk setelah pesan. Sebagian mungkin tetap masuk tanpa pesan, dan Reeve tidak tahu berapa.",
            )
            .into(),
        }
    }
}
