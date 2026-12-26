//! T-UX-751 (INC-10): the desk, first form. The three things that need the owner most, always in
//! the same order, and a number for the rest. It decides nothing and changes nothing: each thing
//! leads to its own screen or its own decision message.
//!
//! Order (`docs/06-design/engine/book-and-trials.md`): money that is not in yet, then "did you send
//! it?", then what ends today with the earliest first, then what ends later, then something that may
//! be wrong, then a proposal. Money and "did you send it?" are one thing each, and what ends today
//! always has a place: it is never behind "can wait". Equal things go by day and then by id, so the
//! same data always gives the same desk.

use crate::api::{
    DecisionKind, Desk, DeskKind, DeskStart, DeskThing, HandState, StartKind, Tongue,
};
use crate::core::Core;
use crate::words::{clock, day, lang, moment, pick, start_of};
use reeve_control::cost_card::rupiah;
use reeve_control::schedule::{days_from_civil, wib_day};
use serde::{Deserialize, Serialize};

const SHOWN: usize = 3;
const DAY: u64 = 86_400;
/// So long after the press the owner is asked here if the text went out.
const ASKED_FOR: u64 = 3 * DAY;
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
    /// "Did you send it?"
    Sent,
    EndsToday,
    /// It has a last day, and that is not today.
    EndsLater,
    MayBeWrong,
    Proposal,
}

/// One thing before it is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thing {
    pub rank: Rank,
    /// Unix seconds of the moment it ends.
    pub by: u64,
    pub shown: DeskThing,
}

/// What is on the desk, and what is behind the number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Laid {
    pub shown: Vec<Thing>,
    /// Hidden, and it ends today.
    pub today: usize,
    /// Hidden, and nothing ends before tomorrow.
    pub can_wait: usize,
}

/// The desk, whatever order the things came in. One place each for money, for "did you send it?" and
/// for what ends first today; what is free goes to the next ones in the order.
pub fn lay(mut things: Vec<Thing>) -> Laid {
    things.sort_by(|a, b| (a.rank, a.by, &a.shown.id).cmp(&(b.rank, b.by, &b.shown.id)));
    let first = |rank| things.iter().position(|t| t.rank == rank);
    let mut places: Vec<usize> = [Rank::Money, Rank::Sent, Rank::EndsToday]
        .into_iter()
        .filter_map(first)
        .collect();
    let rest = (0..things.len()).filter(|n| things[*n].rank >= Rank::EndsToday);
    for n in rest {
        if places.len() < SHOWN && !places.contains(&n) {
            places.push(n);
        }
    }
    let mut laid = Laid {
        shown: Vec::new(),
        today: 0,
        can_wait: 0,
    };
    for (n, thing) in things.into_iter().enumerate() {
        if places.contains(&n) {
            laid.shown.push(thing);
        } else if thing.rank == Rank::EndsToday {
            laid.today += 1;
        } else {
            laid.can_wait += 1;
        }
    }
    laid
}

/// The ways to start (T-UX-751): each opens a screen that is built. `tests/desk.rs` reads each one.
const STARTS: [(StartKind, [&str; 2], [&str; 2]); 4] = [
    (
        StartKind::Owed,
        ["Write down who has not paid", "Catat siapa yang belum bayar"],
        [
            "You see who owes what and since when, with a message ready for each.",
            "Anda lihat siapa belum bayar berapa dan sejak kapan, dengan pesan siap untuk tiap orang.",
        ],
    ),
    (
        StartKind::Bill,
        ["Paste a bill from a supplier", "Tempel bon dari supplier"],
        [
            "Reeve reads each line, checks the sum and says when it is due.",
            "Reeve membaca tiap baris, mengecek jumlahnya, dan memberi tahu jatuh temponya.",
        ],
    ),
    (
        StartKind::Remind,
        [
            "Remind customers before a date is due",
            "Ingatkan pelanggan sebelum jatuh tempo",
        ],
        [
            "Reeve prepares the reminder; nothing happens without your yes.",
            "Reeve menyiapkan pengingatnya; tidak ada yang terjadi tanpa persetujuan Anda.",
        ],
    ),
    (
        StartKind::Own,
        ["Say what you want in your own words", "Bilang sendiri mau Anda"],
        [
            "Reeve proposes how to do it, and you decide.",
            "Reeve mengusulkan caranya, dan Anda yang memutuskan.",
        ],
    ),
];

fn starts(t: Tongue) -> Vec<DeskStart> {
    STARTS
        .iter()
        .map(|(id, title, line)| DeskStart {
            id: *id,
            title: pick(t, title[0], title[1]).into(),
            line: pick(t, line[0], line[1]).into(),
        })
        .collect()
}

impl Core {
    /// Nothing is written down yet.
    fn nothing_yet(&self) -> bool {
        self.state.people.is_empty()
            && self.state.bills.bills.is_empty()
            && self.state.automations.is_empty()
            && self.state.promises.promises.is_empty()
    }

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
        let due = self.due_now(now);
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
                Tongue::En => format!("A message can be prepared for {}.", ready.len()),
                Tongue::Id => format!("Pesan bisa disiapkan untuk {} orang.", ready.len()),
            },
        };
        Some(Thing {
            rank: Rank::Money,
            by: now,
            shown: DeskThing {
                id: "promises".into(),
                kind: DeskKind::Promises,
                title: pick(t, "Money that is not in yet", "Uang yang belum masuk").into(),
                line: format!("{line} {next}"),
            },
        })
    }

    /// The texts by hand that were opened and not answered, as one thing. After three days without
    /// an answer one is "not known" on its list and is not asked about here any more.
    fn sent_thing(&self, now: u64, t: Tongue) -> Option<Thing> {
        let all = self.state.hand.messages.iter();
        // An email is not sent by the owner's hands: its own line says where it is.
        let opened = all.filter(|m| m.state == HandState::Opened && m.mail.is_none());
        let opened = opened.filter_map(|m| Some((m.opened_at?, m)));
        let mut asked: Vec<_> = opened.filter(|(at, _)| now < at + ASKED_FOR).collect();
        asked.sort_by_key(|(at, m)| (*at, &m.id));
        let (at, first) = asked.first()?;
        let on = day(*at, t).text;
        let mut names: Vec<String> = Vec::new();
        for (_, m) in &asked {
            let name = self.name_of(&m.person);
            if !names.contains(&name) {
                names.push(name);
            }
        }
        let more = names.len().saturating_sub(SHOWN);
        names.truncate(SHOWN);
        let names = names.join(", ");
        let shown = match asked.len() {
            1 => DeskThing {
                id: first.id.clone(),
                kind: DeskKind::Hand,
                title: match t {
                    Tongue::En => format!("Did you send the message to {names}?"),
                    Tongue::Id => format!("Pesan untuk {names} sudah Anda kirim?"),
                },
                line: match t {
                    Tongue::En => format!("You opened it on {on}. Reeve cannot see it."),
                    Tongue::Id => format!("Anda membukanya {on}. Reeve tidak bisa melihatnya."),
                },
            },
            n => DeskThing {
                id: "hand".into(),
                kind: DeskKind::Hand,
                title: match t {
                    Tongue::En => format!("{n} messages: did you send them?"),
                    Tongue::Id => format!("{n} pesan: sudah dikirim?"),
                },
                line: match (t, more) {
                    (Tongue::En, 0) => format!("To {names}. Reeve cannot see it."),
                    (Tongue::En, _) => format!("To {names} and {more} more. Reeve cannot see it."),
                    (Tongue::Id, 0) => format!("Untuk {names}. Reeve tidak bisa melihatnya."),
                    (Tongue::Id, _) => {
                        format!("Untuk {names} dan {more} lagi. Reeve tidak bisa melihatnya.")
                    }
                },
            },
        };
        Some(Thing {
            rank: Rank::Sent,
            by: *at,
            shown,
        })
    }

    /// Everything that needs the owner now, in no order.
    fn desk_things(&self, now: u64, t: Tongue) -> Vec<Thing> {
        let today = wib_day(now).0;
        let mut out: Vec<Thing> = self.money_thing(now, t).into_iter().collect();
        out.extend(self.sent_thing(now, t));
        if let Some(bills) = self.bills_due_card(t) {
            let mut all = self.state.bills.bills.iter();
            let now_due = all.any(|k| k.open() > 0 && k.bill.due_date <= today);
            out.push(Thing {
                rank: if now_due {
                    Rank::EndsToday
                } else {
                    Rank::EndsLater
                },
                // The end of the day, so that a question that ends at nine is before it.
                by: start_of(today) + DAY - 1,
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
                // Midnight is the end of the day before it.
                _ if wib_day(d.deadline.at.saturating_sub(1)).0 <= today => Rank::EndsToday,
                DecisionKind::WhoPaid
                | DecisionKind::SendMessages
                | DecisionKind::CustomerAsks
                | DecisionKind::NotSureItArrived => Rank::EndsLater,
                DecisionKind::ForYou | DecisionKind::LookAtAnswer => Rank::MayBeWrong,
                DecisionKind::ApproveAutomation | DecisionKind::MoreTrust => Rank::Proposal,
            },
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
        let laid = lay(self.desk_things(now, t));
        let (today, wait) = (laid.today, laid.can_wait);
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
            nothing: laid.shown.is_empty().then(|| match t {
                Tongue::En => format!("Nothing needs you. Looked at {looked}."),
                Tongue::Id => format!("Tidak ada yang perlu Anda putuskan. Dicek {looked}."),
            }),
            things: laid.shown.into_iter().map(|x| x.shown).collect(),
            more: (today + wait) as u32,
            // "Can wait" is said only when that is true for all of it.
            more_text: match (today, wait, t) {
                (0, 0, _) => None,
                (0, n, Tongue::En) => Some(format!("{n} more can wait")),
                (0, n, Tongue::Id) => Some(format!("{n} hal lain bisa menunggu")),
                (1, 0, Tongue::En) => Some("1 more ends today".into()),
                (n, 0, Tongue::En) => Some(format!("{n} more end today")),
                (n, 0, Tongue::Id) => Some(format!("{n} lagi berakhir hari ini")),
                (n, k, Tongue::En) => Some(format!("{} more, {n} of them today", n + k)),
                (n, k, Tongue::Id) => Some(format!("{} hal lain, {n} berakhir hari ini", n + k)),
            },
            after: after.after,
            after_text: (after.texts.sent > 0).then_some(after.after_text),
            starts: starts(t),
            first: self.nothing_yet(),
        }
    }
}
