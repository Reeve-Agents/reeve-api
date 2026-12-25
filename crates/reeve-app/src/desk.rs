//! T-UX-751 (INC-10): the desk, first form. The three things that need the owner most, always in
//! the same order, and a number for the rest. It decides nothing and changes nothing: each thing
//! leads to its own screen or its own decision message.
//!
//! Order (`docs/06-design/engine/book-and-trials.md`): money first, the highest amount on top, then
//! what ends today, then something that may be wrong, then one proposal. Equal things go by day and
//! then by id, so the same data always gives the same desk.

use crate::api::{DecisionKind, Desk, DeskKind, DeskThing, HandState, Tongue};
use crate::core::Core;
use crate::words::{clock, day, lang, moment, pick};
use reeve_control::cost_card::rupiah;
use reeve_control::schedule::{days_from_civil, wib_day};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;

const SHOWN: usize = 3;
/// So many whole days without a look, and it is said that nobody looked.
const AWAY: i64 = 2;

/// When Reeve ran, so that it can say that it did not.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Ran {
    /// Unix seconds of the first look of the last day on which it ran.
    pub until: Option<u64>,
    /// The last long time without a look: from, and back since.
    pub away: Option<(u64, u64)>,
}

/// Where a thing stands in the order. The derived order of the fields is the order of the desk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    Money,
    EndsToday,
    MayBeWrong,
    Proposal,
}

/// One thing before it is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thing {
    pub rank: Rank,
    /// Whole rupiah, 0 when it is not about an amount.
    pub amount: u64,
    /// Unix seconds of the day it ends on.
    pub by: u64,
    pub shown: DeskThing,
}

/// The order of the desk, whatever order the things came in.
pub fn in_order(mut things: Vec<Thing>) -> Vec<Thing> {
    things.sort_by(|a, b| {
        let key = |t: &Thing| (t.rank, Reverse(t.amount), t.by);
        key(a)
            .cmp(&key(b))
            .then_with(|| a.shown.id.cmp(&b.shown.id))
    });
    things
}

impl Core {
    /// Called at each look at the clock.
    pub(crate) fn note_running(&mut self) {
        let Some(real) = self.real_now() else { return };
        let ran = &mut self.state.ran;
        let Some(until) = ran.until else {
            ran.until = Some(real);
            return;
        };
        let day = |at: u64| days_from_civil(wib_day(at).0);
        // The days between the last one and today. Written once a day, also when the clock was
        // set back.
        if day(real) - day(until) > AWAY {
            ran.away = Some((until, real));
        }
        if day(real) != day(until) {
            ran.until = Some(real);
        }
    }

    /// The money that is not in yet, as one thing, when the owner can do something about it now.
    fn money_thing(&self, now: u64, t: Tongue) -> Option<Thing> {
        let today = wib_day(now).0;
        let ask = self.came_in_question(now, t);
        let ready = self.promise_texts(now, t).people;
        if ask.is_none() && ready.is_empty() {
            return None;
        }
        let due = self.due_now(today);
        let all = || due.iter().flat_map(|(_, of)| of);
        let amount: u64 = all().map(|p| p.open()).sum();
        let oldest = all().map(|p| p.due).min()?;
        let late = days_from_civil(today) - days_from_civil(oldest);
        let (people, sum) = (due.len(), rupiah(amount, lang(t)));
        let line = match t {
            Tongue::En => format!(
                "{sum} from {people} {}. The oldest is {late} {} late.",
                if people == 1 { "person" } else { "people" },
                if late == 1 { "day" } else { "days" }
            ),
            Tongue::Id => format!("{sum} dari {people} orang. Paling lama telat {late} hari."),
        };
        let next = match ask {
            Some(ask) => ask.question,
            None => match t {
                Tongue::En => format!("A text can be prepared for {}.", ready.len()),
                Tongue::Id => format!("Teks bisa disiapkan untuk {} orang.", ready.len()),
            },
        };
        Some(Thing {
            rank: Rank::Money,
            amount,
            by: now,
            shown: DeskThing {
                id: "promises".into(),
                kind: DeskKind::Promises,
                title: pick(t, "Money that is not in yet", "Uang yang belum masuk").into(),
                line: format!("{line} {next}"),
            },
        })
    }

    /// Everything that needs the owner now, in no order.
    fn desk_things(&self, now: u64, t: Tongue) -> Vec<Thing> {
        let mut out: Vec<Thing> = self.money_thing(now, t).into_iter().collect();
        for m in &self.state.hand.messages {
            if m.state != HandState::Opened {
                continue;
            }
            let name = self.name_of(&m.person);
            out.push(Thing {
                rank: Rank::Money,
                amount: m.amount,
                by: m.opened_at.unwrap_or(now),
                shown: DeskThing {
                    id: m.id.clone(),
                    kind: DeskKind::Hand,
                    title: match t {
                        Tongue::En => format!("Did you send the text to {name}?"),
                        Tongue::Id => format!("Teks untuk {name} sudah Anda kirim?"),
                    },
                    line: match t {
                        Tongue::En => format!(
                            "You opened it on {}. Reeve cannot see it.",
                            day(m.opened_at.unwrap_or(now), t).text
                        ),
                        Tongue::Id => format!(
                            "Anda membukanya {}. Reeve tidak bisa melihatnya.",
                            day(m.opened_at.unwrap_or(now), t).text
                        ),
                    },
                },
            });
        }
        if let Some(bills) = self.bills_due_card(t) {
            out.push(Thing {
                rank: Rank::EndsToday,
                amount: 0,
                by: now,
                shown: DeskThing {
                    id: "bills".into(),
                    kind: DeskKind::Bills,
                    title: pick(t, "Bills to pay", "Tagihan yang harus dibayar").into(),
                    line: bills.text,
                },
            });
        }
        out.extend(self.decisions(t).open.into_iter().map(|d| Thing {
            rank: match d.kind {
                DecisionKind::WhoPaid => Rank::Money,
                DecisionKind::SendMessages
                | DecisionKind::CustomerAsks
                | DecisionKind::NotSureItArrived => Rank::EndsToday,
                DecisionKind::ForYou | DecisionKind::LookAtAnswer => Rank::MayBeWrong,
                DecisionKind::ApproveAutomation | DecisionKind::MoreTrust => Rank::Proposal,
            },
            amount: 0,
            by: d.deadline.at,
            shown: DeskThing {
                id: d.id,
                kind: DeskKind::Decision,
                title: d.question,
                line: d.reason,
            },
        }));
        out
    }

    /// `GET /desk`.
    pub fn desk_view(&self, t: Tongue) -> Desk {
        let now = self.now().unwrap_or_default();
        let things = in_order(self.desk_things(now, t));
        let more = things.len().saturating_sub(SHOWN) as u32;
        let looked = clock(now);
        let away = self.state.ran.away.filter(|(_, back)| {
            let real = self.real_now().unwrap_or_default();
            wib_day(*back).0 == wib_day(real).0
        });
        let after = self.came_after_view(t);
        Desk {
            revision: self.state.revision,
            looked: moment(now, t),
            away: away.map(|(from, _)| {
                let on = day(from, t).text;
                match t {
                    Tongue::En => {
                        format!("Reeve was off and has not looked since {on}. It looks again now.")
                    }
                    Tongue::Id => format!(
                        "Reeve mati dan belum mengecek sejak {on}. Sekarang sudah mengecek lagi."
                    ),
                }
            }),
            paused: self.paused().then(|| {
                pick(
                    t,
                    "Everything is paused. Nothing leaves.",
                    "Semua dijeda. Tidak ada yang keluar.",
                )
                .into()
            }),
            nothing: things.is_empty().then(|| match t {
                Tongue::En => format!("Nothing needs you. Looked at {looked}."),
                Tongue::Id => format!("Tidak ada yang perlu Anda putuskan. Dicek {looked}."),
            }),
            things: things.into_iter().take(SHOWN).map(|x| x.shown).collect(),
            more,
            more_text: (more > 0).then(|| match t {
                Tongue::En => format!("{more} more can wait"),
                Tongue::Id => format!("{more} hal lain bisa menunggu"),
            }),
            after: after.after,
            after_text: (after.texts.sent > 0).then_some(after.after_text),
        }
    }
}
