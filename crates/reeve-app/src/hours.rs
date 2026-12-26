//! Nothing in the night (T-PL-963, KEP-32). Whatever Reeve starts leaves between 08:00 and 20:00 in
//! Jakarta: messages to customers, posts, and answers that go by themselves.
//!
//! - **One yes, ten minutes.** What was queued inside the hours may finish its ten minutes, so a yes
//!   at 20:00 still leaves at 20:10. [`GRACE`] is where that ends.
//! - **A yes in the night is a yes for the morning.** The message waits until the hours open again,
//!   and the owner reads that before and after the yes. An owner who only looks in the evening would
//!   otherwise never get anything out.
//! - **What was to leave in the day and could not** (a pause, the program off) is asked again when the
//!   hours are over: its day will not come back (KEP-31, [`crate::leaving`]).
//! - **The owner's own answer to a customer** goes when they press it, at any hour. An answer by
//!   itself waits for the morning.
//! - A note or a draft for the owner alone is no message to a customer, and has none of this.
//!
//! Open: the two other time zones of Indonesia, and holidays.

use crate::api::{Choice, Fact, Field, Question, Tongue};
use crate::core::Core;
use crate::parts::Place;
use crate::plan::{Both, Plan};
use crate::reopen::REPLY;
use crate::state::No;
use crate::words::{both, clock, moment, pick, start_of};
use reeve_control::outbox::{IdempotencyKey, ItemStatus, Origin, OutboxItem, UNDO_WINDOW_SECS};
use reeve_control::schedule::{wib_day, QUIET_UNTIL_SECS};
use serde::{Deserialize, Serialize};

const DAY: u64 = 86_400;
/// How long after the last minute something may still leave that was queued before it: the ten
/// minutes, and five for a computer that was busy.
pub const GRACE: u64 = UNDO_WINDOW_SECS + 300;

/// When messages may leave, as minutes after midnight in Jakarta. Both ends belong to it. Each
/// business has its own value; there is no screen for it yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hours {
    pub from: u16,
    pub until: u16,
}

impl Default for Hours {
    fn default() -> Hours {
        Hours {
            from: (QUIET_UNTIL_SECS / 60) as u16,
            until: 20 * 60,
        }
    }
}

pub(crate) fn hhmm(minute: u16) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

impl Hours {
    fn seconds(minute: u16) -> u64 {
        u64::from(minute) * 60
    }

    /// Something may be started or decided for now.
    pub fn open(self, now: u64) -> bool {
        let at = u64::from(wib_day(now).1);
        (Hours::seconds(self.from)..=Hours::seconds(self.until)).contains(&at)
    }

    /// Something that was queued inside the hours may leave now.
    pub fn may_leave(self, now: u64) -> bool {
        let at = u64::from(wib_day(now).1);
        (Hours::seconds(self.from)..=Hours::seconds(self.until) + GRACE).contains(&at)
    }

    /// The next moment the hours open.
    pub fn next_open(self, now: u64) -> u64 {
        let today = start_of(wib_day(now).0) + Hours::seconds(self.from);
        if now <= today {
            today
        } else {
            today + DAY
        }
    }

    /// The last minute an automation may start at: its messages wait ten minutes first.
    pub fn last_start(self) -> u16 {
        self.until.saturating_sub((UNDO_WINDOW_SECS / 60) as u16)
    }

    /// The nearest minute an automation may start at. `None`: this one is fine.
    pub fn nearest(self, minute: u16) -> Option<u16> {
        let good = minute.clamp(self.from, self.last_start().max(self.from));
        (good != minute).then_some(good)
    }

    /// Why a time cannot be, and which can.
    fn refusal(self, t: Tongue) -> String {
        let say = pick(
            t,
            "Reeve sends nothing to customers before {from} or after {until}, and each message waits ten minutes first. Choose a time from {from} to {last}.",
            "Reeve tidak mengirim apa pun ke pelanggan sebelum pukul {from} atau setelah pukul {until}, dan setiap pesan menunggu sepuluh menit dulu. Pilih jam dari {from} sampai {last}.",
        );
        say.replace("{from}", &hhmm(self.from))
            .replace("{until}", &hhmm(self.until))
            .replace("{last}", &hhmm(self.last_start()))
    }
}

impl Core {
    pub(crate) fn hours(&self) -> Hours {
        self.state.hours
    }

    /// The good time nearest to this plan's. `None`: its time is fine, or it is for the owner alone.
    pub(crate) fn better_time(&self, plan: &Plan) -> Option<u16> {
        match plan.parts.place {
            Place::Inbox => None,
            Place::Chat | Place::Page => self.hours().nearest(plan.parts.minute),
        }
    }

    pub(crate) fn fits_the_hours(&self, plan: &Plan) -> Result<(), No> {
        match self.better_time(plan) {
            None => Ok(()),
            Some(_) => {
                let hours = self.hours();
                Err(No {
                    message: both(|t| hours.refusal(t)),
                    ..No::not_accepted(["", ""]).at(Field::Time)
                })
            }
        }
    }

    /// By hand a message travels in a link, and a link carries only so much: a plan whose text
    /// would be longer for somebody on the list is refused when it is drafted, never cut later.
    pub(crate) fn fits_the_link(&self, plan: &Plan) -> Result<(), No> {
        if self.channel.id != crate::hand::BY_HAND || plan.parts.place != crate::parts::Place::Chat
        {
            return Ok(());
        }
        let today = reeve_control::schedule::wib_day(self.now().unwrap_or(0)).0;
        // As it goes: the first message to an address has the line about STOP under it. It is
        // counted for everybody, also for an address that is not new today, because a changed number
        // makes it new again.
        let too_long = self.state.people.iter().any(|p| {
            let text = plan.text_for(p, today);
            !crate::hand::fits_a_link(&self.with_stop_line(&text, plan.language))
        });
        if too_long {
            return Err(No::not_accepted([
                &format!(
                    "This message is too long for a WhatsApp link (more than {} characters, with the name, the amount and the line about STOP in it). Shorten your words.",
                    crate::hand::LINK_TEXT_MAX
                ),
                &format!(
                    "Pesan ini terlalu panjang untuk tautan WhatsApp (lebih dari {} karakter, dengan nama, jumlah, dan baris tentang STOP). Persingkat kata-kata Anda.",
                    crate::hand::LINK_TEXT_MAX
                ),
            ])
            .at(Field::Message));
        }
        Ok(())
    }

    // ---- setting one up ----

    /// "Reeve sends nothing after 20:00. Which time should it be?" with the nearest good time first.
    pub(crate) fn time_question(&self, plan: &Plan, t: Tongue) -> Option<Question> {
        let best = self.better_time(plan)?;
        let hours = self.hours();
        let other = if best == hours.from {
            hours.last_start()
        } else {
            hours.from
        };
        let asked = hhmm(plan.parts.minute);
        Some(Question {
            question: pick(
                t,
                "{asked} is too late or too early: Reeve sends nothing to customers in the night, only from {from} to {until}. Which time should it be?",
                "Pukul {asked} terlalu malam atau terlalu pagi: Reeve tidak mengirim apa pun ke pelanggan di malam hari, hanya dari pukul {from} sampai {until}. Jam berapa sebaiknya?",
            )
            .replace("{asked}", &asked)
            .replace("{from}", &hhmm(hours.from))
            .replace("{until}", &hhmm(hours.until)),
            options: [(best, true), (other, false)]
                .map(|(minute, recommended)| Choice {
                    answer: hhmm(minute),
                    label: hhmm(minute),
                    recommended,
                })
                .to_vec(),
            can_write: false,
        })
    }

    /// An automation from before this rule may run in the night. Its messages would only wait for the
    /// morning, so the owner is asked once for the same one at a good time. Until the yes the old one
    /// goes on.
    pub(crate) fn ask_for_better_times(&mut self, now: u64) -> Result<(), No> {
        for n in 0..self.state.automations.len() {
            let a = &self.state.automations[n];
            if a.time_asked || a.waiting.is_some() {
                continue;
            }
            let Some(mut plan) = a.runs().and_then(|v| v.plan()) else {
                continue;
            };
            let Some(better) = self.better_time(&plan) else {
                continue;
            };
            let (id, old) = (a.id.clone(), plan.parts.minute);
            plan.parts.minute = better;
            match self.ask_for_approval(&plan, None, now) {
                Err(no) if no.code == crate::api::ErrorCode::Stopped => return Err(no),
                asked => {
                    let a = &mut self.state.automations[n];
                    a.time_asked = true;
                    if let (Ok(()), Some(w)) = (asked, a.waiting.as_mut()) {
                        w.replaces = vec![id.clone()];
                    }
                }
            }
            let (name, hours) = (plan.parts.name, self.hours());
            self.tell_once(
                now,
                format!("night:{id}"),
                both(|t| {
                    pick(
                        t,
                        "{name} runs at {old}, and Reeve sends nothing to customers after {until}. The same one at {better} waits for your yes.",
                        "{name} berjalan pukul {old}, dan Reeve tidak mengirim apa pun ke pelanggan setelah pukul {until}. Yang sama pada pukul {better} menunggu persetujuan Anda.",
                    )
                    .replace("{name}", name.get(crate::words::lang(t)))
                    .replace("{old}", &hhmm(old))
                    .replace("{until}", &hhmm(hours.until))
                    .replace("{better}", &hhmm(better))
                }),
            );
        }
        Ok(())
    }

    /// On the approval card of such a version: what is new about it.
    pub(crate) fn time_line(&self, id: &str, new: &Plan, t: Tongue) -> Option<Fact> {
        let old = self.automation(id)?.runs()?.plan()?;
        let better = self.better_time(&old)?;
        (new.parts.minute == better).then(|| Fact {
            label: pick(t, "New time", "Jam baru").into(),
            text: pick(
                t,
                "{new} instead of {old}. Reeve sends nothing to customers in the night.",
                "Pukul {new}, bukan {old}. Reeve tidak mengirim apa pun ke pelanggan di malam hari.",
            )
            .replace("{new}", &hhmm(better))
            .replace("{old}", &hhmm(old.parts.minute)),
        })
    }

    // ---- leaving ----

    /// The owner pressed these words for a customer who wrote. They go at any hour.
    pub(crate) fn any_hour(item: &OutboxItem) -> bool {
        let about = item.order_ref.as_deref().unwrap_or("");
        about.starts_with(REPLY) && matches!(item.origin, Origin::OwnerApproved(_))
    }

    /// When a message that is queued now leaves: after its ten minutes, or when the hours open.
    pub(crate) fn leaves_when(&self, queued: u64) -> u64 {
        let soon = queued + UNDO_WINDOW_SECS;
        if self.hours().open(queued) {
            soon
        } else {
            self.hours().next_open(queued).max(soon)
        }
    }

    /// What was queued in the night waits for the morning. The desks do not know the hours, so this
    /// is said again after a restart.
    pub(crate) fn wait_for_the_morning(&mut self) {
        let waiting = self.day.outbox.items().iter();
        let late: Vec<(IdempotencyKey, u64)> = waiting
            .filter(|i| i.status == ItemStatus::Staged && !Core::any_hour(i))
            .map(|i| (i.key.clone(), self.leaves_when(i.staged_at)))
            .collect();
        for (key, at) in late {
            self.day.outbox.wait_until(&key, at);
        }
    }

    /// "at 10:15", or for a yes in the night "in the morning, Tuesday 26 January, 08:00".
    pub(crate) fn leaves_words(at: u64, now: u64) -> Both {
        let today = wib_day(at).0 == wib_day(now).0;
        both(|t| match today {
            true => format!("{} {}", pick(t, "at", "pukul"), clock(at)),
            false => format!(
                "{} {}",
                pick(t, "in the morning,", "besok pagi,"),
                moment(at, t).text
            ),
        })
    }

    /// Said on a card that is open in the night: the yes is for the morning.
    pub(crate) fn night_words(&self, t: Tongue) -> Option<String> {
        let now = self.now()?;
        if self.hours().open(now) {
            return None;
        }
        let (en, id) = if self.by_hand() {
            (
                "No message is prepared in the night. With your yes now it is ready for you on {at}.",
                "Pesan tidak disiapkan di malam hari. Jika Anda setuju sekarang, pesan siap untuk Anda pada {at}.",
            )
        } else {
            (
                "Reeve sends nothing in the night. With your yes now it goes out on {at}.",
                "Reeve tidak mengirim apa pun di malam hari. Jika Anda setuju sekarang, pesan keluar pada {at}.",
            )
        };
        Some(pick(t, en, id).replace("{at}", &moment(self.leaves_when(now), t).text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Monday 25 January 2027, 00:00 in Jakarta.
    const MIDNIGHT: u64 = 1_800_810_000;

    fn at(h: u64, m: u64, s: u64) -> u64 {
        MIDNIGHT + h * 3_600 + m * 60 + s
    }

    #[test]
    fn the_hours_have_two_ends_and_ten_minutes_after_the_last() {
        let hours = Hours::default();
        for (now, open, leave) in [
            (at(0, 0, 0), false, false),
            (at(7, 59, 59), false, false),
            (at(8, 0, 0), true, true),
            (at(20, 0, 0), true, true),
            (at(20, 0, 1), false, true),
            (at(20, 15, 0), false, true),
            (at(20, 15, 1), false, false),
            (at(23, 59, 59), false, false),
        ] {
            assert_eq!((hours.open(now), hours.may_leave(now)), (open, leave));
        }
        assert_eq!(hours.next_open(at(3, 0, 0)), at(8, 0, 0));
        assert_eq!(hours.next_open(at(20, 0, 1)), at(32, 0, 0));
    }

    #[test]
    fn the_nearest_good_time_leaves_room_for_the_ten_minutes() {
        let hours = Hours::default();
        for (minute, good) in [
            (0, Some(480)),
            (479, Some(480)),
            (480, None),
            (1_190, None),
            (1_191, Some(1_190)),
            (1_425, Some(1_190)),
        ] {
            assert_eq!(hours.nearest(minute), good, "{minute}");
        }
    }
}
