//! Is it still true? (T-PL-955) A message can wait ten minutes, a whole pause, or as long as the
//! program is off. What it says may be over by then: paid, taken off the list, another amount, a
//! date that has passed. So every message is looked at once more, here and nowhere else, right
//! before it leaves.
//!
//! [`Core::clear`] is that look, for every way out: the outbox, and the button by hand (`hand.rs`).
//! A way needs what only this file makes: a link by hand is made from a [`Cleared`], and the outbox
//! is sent with a [`Looked`]. So a new way cannot forget to ask. `tests/one_gate.rs` holds the table
//! of ways and reasons.
//!
//! What is no longer true ends as "not sent", with its reason on the day and in the receipts.
//! What is still true but could not leave on its day is asked again: the owner's own words may say
//! "today", and that is wrong the next day even when every date and amount still fits. The day ends
//! with the hours in which messages may leave ([`crate::hours`]).

use crate::again::base_of;
use crate::core::Core;
use crate::parts::{Side, When, PAGE};
use crate::plan::{Both, Plan, World};
use crate::promise_text::Resting;
use crate::reopen::{Reply, REPLY};
use crate::state::No;
use crate::trust::{Who, ASK};
use crate::words::lang;
use reeve_control::limits::Level;
use reeve_control::outbox::{
    Ended, IdempotencyKey, ItemStatus, KeyParts, OutboxItem, REPLACED_ACTION,
};
use reeve_control::outbox_gate::{Answer, Submit};
use reeve_control::schedule::wib_day;
use reeve_control::send_record::{send_trail, SendState};
use reeve_receipts::{sha256_hex, short_id};
use std::collections::BTreeSet;

/// In what a message is about, when it is asked again because its day is over.
pub(crate) const LATE: &str = "-late-";
/// The same, when it is asked again because its words have changed.
pub(crate) const NEW: &str = "-new-";

/// Why something that waits is taken back, other than by the owner's "no" or undo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Back {
    Replaced,
    Paid,
    LeftList,
    Off,
    Stopped,
}

impl Back {
    /// The code in the receipt of a message in its ten minutes.
    pub(crate) fn code(self) -> &'static str {
        match self {
            Back::Replaced => "replaced",
            Back::Paid => Over::Paid.code(),
            Back::LeftList => Over::LeftList.code(),
            Back::Off => Over::Off.code(),
            Back::Stopped => Over::Stopped.code(),
        }
    }

    /// How a card is closed for it.
    pub(crate) fn card(self) -> Answer {
        Answer::Ended(match self {
            Back::Replaced => return Answer::Replaced,
            Back::Paid => Ended::Paid,
            Back::LeftList => Ended::OffList,
            Back::Off => Ended::SwitchedOff,
            Back::Stopped => Ended::ContactStopped,
        })
    }
}

/// Why a message is not sent any more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Over {
    /// It was an answer, and the answer or a fact in it is not so any more.
    Answer,
    Off,
    Paid,
    LeftList,
    Changed,
    Stopped,
    Past,
    Named,
    /// No permission is written down for them.
    NoPermission,
    /// Words from the same number or email may mean stop.
    MaybeStop,
}

impl Over {
    pub(crate) fn of_code(code: &str) -> Option<Over> {
        use Over::{Changed, LeftList, Named, Off, Paid, Past, Stopped};
        let all = [
            Over::Answer,
            Off,
            Paid,
            LeftList,
            Changed,
            Stopped,
            Past,
            Named,
            Over::NoPermission,
            Over::MaybeStop,
        ];
        all.into_iter().find(|why| why.code() == code)
    }

    /// The code in the receipt.
    pub(crate) fn code(self) -> &'static str {
        match self {
            Over::Answer => "answer_changed",
            Over::Off => "switched_off",
            Over::Paid => "paid",
            Over::LeftList => "off_list",
            Over::Changed => "changed",
            Over::Stopped => "contact_stopped",
            Over::Past => "date_passed",
            Over::Named => "named",
            Over::NoPermission => "no_permission",
            Over::MaybeStop => "may_stop",
        }
    }

    pub(crate) fn words(self) -> (&'static str, &'static str) {
        match self {
            Over::Answer => (
                "the answer or a fact in it has changed",
                "jawabannya atau fakta di dalamnya sudah berubah",
            ),
            Over::Off => (
                "its automation was stopped or changed",
                "otomatisasinya dihentikan atau diubah",
            ),
            Over::Paid => ("they have paid", "mereka sudah bayar"),
            Over::LeftList => (
                "they are off your list",
                "mereka sudah tidak ada di daftar Anda",
            ),
            Over::Changed => (
                "the name, day or amount in it has changed",
                "nama, tanggal, atau jumlah di dalamnya sudah berubah",
            ),
            Over::Stopped => ("they wrote STOP", "mereka menulis STOP"),
            Over::Past => (
                "the date in it has passed",
                "tanggal di dalamnya sudah lewat",
            ),
            Over::Named => (
                "it names somebody on your lists",
                "teksnya menyebut orang di daftar Anda",
            ),
            Over::NoPermission => (
                "no permission is written down for them",
                "belum ada persetujuan tercatat untuk mereka",
            ),
            Over::MaybeStop => (
                "words from the same number or email may mean stop",
                "kata-kata dari nomor atau email yang sama mungkin berarti berhenti",
            ),
        }
    }
}

/// A message that wants to leave, by whatever way.
#[derive(Debug, Clone)]
pub(crate) struct Leaving {
    pub parts: KeyParts,
    /// The run it came from, as its receipt says.
    pub run: Option<String>,
    /// What it is about: `due-2027-02-01`, with an ending when it was asked again.
    pub about: Option<String>,
    pub text: String,
    /// The moment it was to leave. Its yes holds until the end of that day.
    pub at: u64,
    /// The owner's own answer to somebody who wrote: also outside the hours.
    pub any_hour: bool,
    /// Not from an automation: the things on the list of what people owe that it names, and the hash
    /// of what the list said about them (T-CT-750).
    pub promises: Option<(Vec<String>, String)>,
    /// The id of the message by hand, which is no reason to wait for itself.
    pub by_hand: Option<String>,
}

/// Why a message does not leave now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Not {
    /// It may later: nothing about it is wrong.
    Yet(Yet),
    /// It is not true any more, and never leaves.
    Over(Over),
    /// Its day is over: it needs a new yes.
    Late,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Yet {
    Paused,
    /// Put back from a copy, and the owner has not said yet what left since.
    Restored,
    /// Another Reeve may have taken over, or has.
    OtherReeve,
    /// Their words may mean stop, and the owner has not said yet (KEP-26).
    MayStop,
    /// Money may have come in from them that is on no list (T-VF-975).
    LookFirst,
    /// This number or email got another text about money in the last days (BR-032).
    Rests(Resting),
    Night,
}

/// This text may go to this person now. Only [`Core::clear`] makes one.
pub(crate) struct Cleared {
    text: String,
}

impl Cleared {
    pub(crate) fn text(&self) -> &str {
        &self.text
    }
}

/// Every message that is due was looked at. Only [`Core::look_before_leaving`] makes one.
pub(crate) struct Looked(());

/// The date in it has passed on `today`. `due` is the due date it is about, for a customer.
fn date_over(plan: &Plan, run_day: &str, due: Option<&str>, today: &str) -> bool {
    match due {
        // A post: only one that names the day of its run.
        None => plan.message().contains("{date}") && run_day < today,
        Some(due) => {
            let side = Side::Before;
            matches!(plan.parts.when, When::Due { side: s, .. } if s == side) && due < today
        }
    }
}

/// The same for a message that is not made yet: of the run at `at`, about `about`.
pub(crate) fn date_over_at(plan: &Plan, at: u64, about: Option<&str>, now: u64) -> bool {
    let due = about.and_then(|a| a.strip_prefix("due-"));
    let (run_day, today) = (wib_day(at).0.to_string(), wib_day(now).0.to_string());
    date_over(plan, &run_day, due, &today)
}

/// The code of a receipt for a message that ended here, in plain words.
pub(crate) fn in_words(code: &str) -> Option<(&'static str, &'static str)> {
    Some(match code {
        "answer_changed" => (
            "An answer was not sent: the answer or a fact in it has changed",
            "Satu jawaban tidak dikirim: jawabannya atau fakta di dalamnya sudah berubah",
        ),
        "switched_off" => (
            "A message was not sent: its automation was stopped or changed",
            "Satu pesan tidak dikirim: otomatisasinya dihentikan atau diubah",
        ),
        "paid" => (
            "A message was not sent: it was already paid",
            "Satu pesan tidak dikirim: sudah dibayar",
        ),
        "off_list" => (
            "A message was not sent: the person is off the list",
            "Satu pesan tidak dikirim: orangnya sudah tidak ada di daftar",
        ),
        "changed" => (
            "A message was not sent: the name, day or amount in it has changed",
            "Satu pesan tidak dikirim: nama, tanggal, atau jumlahnya sudah berubah",
        ),
        "contact_stopped" => (
            "A message was not sent: the customer wrote STOP",
            "Satu pesan tidak dikirim: pelanggan menulis STOP",
        ),
        "date_passed" => (
            "A message was not sent: the date in it has passed",
            "Satu pesan tidak dikirim: tanggal di dalamnya sudah lewat",
        ),
        "named" => (
            "A post was not sent: it names somebody on your lists",
            "Satu unggahan tidak dikirim: teksnya menyebut orang di daftar Anda",
        ),
        "replaced" => (
            "A message was taken back: a newer version took its place",
            "Satu pesan ditarik kembali: versi yang lebih baru menggantikannya",
        ),
        "ask_again" => (
            "A message on its way by itself became a question to you",
            "Satu pesan yang akan terkirim sendiri menjadi pertanyaan untuk Anda",
        ),
        "next_day" => (
            "A message could not leave on its day, so Reeve asks you again",
            "Satu pesan tidak sempat terkirim pada harinya, jadi Reeve bertanya lagi",
        ),
        _ => return None,
    })
}

impl Core {
    /// May this message leave now? The one place that decides it, for every way out.
    pub(crate) fn clear(&self, m: &Leaving, now: u64) -> Result<Cleared, Not> {
        if let Some(yet) = self.nothing_leaves(now) {
            return Err(Not::Yet(yet));
        }
        // Nobody knows yet if they asked to stop. It is held until the owner has said so, and then
        // it is looked at here again.
        if self.may_have_stopped(&m.parts.tenant_alias) {
            return Err(Not::Yet(Yet::MayStop));
        }
        // By an automation it is held on the people list (`month_due.rs`).
        let about_money =
            m.promises.is_some() || m.about.as_deref().is_some_and(|a| a.starts_with("due-"));
        let unsure = &self.state.promises.look_first;
        if m.by_hand.is_some() && about_money && unsure.contains(&m.parts.tenant_alias) {
            return Err(Not::Yet(Yet::LookFirst));
        }
        if let Some(why) = self.over(m, now) {
            return Err(Not::Over(why));
        }
        if wib_day(now).0.to_string() > wib_day(m.at).0.to_string() {
            return Err(Not::Late);
        }
        let rests = || self.resting(m.by_hand.as_deref(), now);
        if let Some(rest) = m
            .promises
            .as_ref()
            .and_then(|_| rests().remove(&m.parts.tenant_alias))
        {
            return Err(Not::Yet(Yet::Rests(rest)));
        }
        if !(m.any_hour || self.hours().may_leave(now)) {
            return Err(Not::Yet(Yet::Night));
        }
        Ok(Cleared {
            text: m.text.clone(),
        })
    }

    /// What holds every message, whoever it is for.
    fn nothing_leaves(&self, now: u64) -> Option<Yet> {
        if self.paused() {
            Some(Yet::Paused)
        } else if self.restore_holds() {
            Some(Yet::Restored)
        } else if self.state.backup.retired || self.backup_holds_sending(now) {
            Some(Yet::OtherReeve)
        } else {
            None
        }
    }

    pub(crate) fn leaving(&self, item: &OutboxItem) -> Leaving {
        Leaving {
            parts: item.parts.clone(),
            run: self.run_of_message(item),
            about: item.order_ref.clone(),
            text: item.text.clone(),
            at: item.due_at,
            any_hour: Core::any_hour(item),
            promises: None,
            by_hand: None,
        }
    }

    /// Looks at every message that would leave now. Afterwards only what is still true, and was
    /// to leave today, is left to send.
    pub(crate) fn look_before_leaving(&mut self, now: u64) -> Result<Looked, No> {
        let ready: Vec<OutboxItem> = self
            .day
            .outbox
            .items()
            .iter()
            .filter(|i| {
                i.status == ItemStatus::Failed
                    || (i.status == ItemStatus::Staged && i.due_at <= now)
            })
            .cloned()
            .collect();
        for item in ready {
            let ledger = self.ledger.as_ref().ok_or_else(|| No::stopped())?;
            let trail = send_trail(ledger, &item.key).map(|t| t.state);
            if !matches!(trail, Some(SendState::NotStarted | SendState::Failed)) {
                continue;
            }
            let m = self.leaving(&item);
            match self.clear(&m, now) {
                Ok(_) => {}
                Err(Not::Over(why)) => {
                    // The card is written first: a program that ends in between finds both.
                    if why == Over::Changed {
                        self.ask_with_new_words(&m, item.key.as_str(), now)?;
                    }
                    self.end_message(&item, why.code(), now)?;
                    self.tell_over(&item, why, now);
                    self.answer_over(self.reply_in(&item), why, now)?;
                }
                // In the night its day is over too, only not yet by the calendar.
                Err(Not::Late | Not::Yet(Yet::Night)) => {
                    self.ask_again(&item, LATE, "next_day", now)?;
                }
                // The sending gate holds it too.
                Err(Not::Yet(_)) => {}
            }
        }
        Ok(Looked(()))
    }

    /// What waits for this person in its ten minutes and cannot reach them: ended now and said,
    /// so that nothing is shown as on its way that is not.
    pub(crate) fn end_what_cannot_go(&mut self, alias: &str, now: u64) -> Result<(), No> {
        let waiting: Vec<OutboxItem> = self
            .day
            .outbox
            .items()
            .iter()
            .filter(|i| i.status == ItemStatus::Staged && i.parts.tenant_alias == alias)
            .cloned()
            .collect();
        for item in waiting {
            let why = self.over(&self.leaving(&item), now);
            let Some(why @ (Over::NoPermission | Over::Stopped | Over::MaybeStop)) = why else {
                continue;
            };
            let reply = self.reply_in(&item);
            self.end_message(&item, why.code(), now)?;
            self.tell_over(&item, why, now);
            self.answer_over(reply, why, now)?;
        }
        Ok(())
    }

    /// What waited here was an answer: whoever asked still waits.
    pub(crate) fn answer_over(
        &mut self,
        reply: Option<Reply>,
        why: Over,
        now: u64,
    ) -> Result<(), No> {
        let Some(reply) = reply else { return Ok(()) };
        self.open_again(
            match why {
                // What the owner changed or removed is not offered again.
                Over::Answer => reply.without_words(),
                _ => reply,
            },
            now,
        )
        .map(|_| ())
    }

    pub(crate) fn tell_over(&mut self, item: &OutboxItem, why: Over, now: u64) {
        let name = self.names(&item.parts.tenant_alias);
        let (en, id) = why.words();
        self.tell_once(
            now,
            format!("over:{}", item.key.as_str()),
            Both {
                en: format!("The message to {} was not sent: {en}.", name.en),
                id: format!("Pesan ke {} tidak dikirim: {id}.", name.id),
            },
        );
    }

    /// After a restart: what was ended just before the program stopped. The receipts have
    /// it, but the saved state may still show the message waiting, with no card and no line. So
    /// the owner is asked, or told, now (T-VF-951).
    pub(crate) fn finish_cut_off(&mut self, now: u64) -> Result<(), No> {
        let ended: Vec<OutboxItem> = self
            .day
            .outbox
            .items()
            .iter()
            .filter(|i| i.status == ItemStatus::Undone)
            .cloned()
            .collect();
        for item in ended {
            let Some(code) = self.ended_for(&item) else {
                continue;
            };
            let reply = self.reply_in(&item);
            if let Some(why) = Over::of_code(&code) {
                self.tell_over(&item, why, now);
                self.answer_over(reply, why, now)?;
            } else if ["undo", "replaced"].contains(&code.as_str()) {
                if let Some(reply) = reply {
                    self.open_again(reply, now)?;
                }
            } else {
                // It was on its way to becoming a question again.
                let (mark, code) = match code.as_str() {
                    "next_day" => (LATE, "next_day"),
                    "ask_again" => (ASK, "ask_again"),
                    _ => continue,
                };
                // It may have stopped being true since.
                match self.over(&self.leaving(&item), now) {
                    Some(why) => {
                        self.tell_over(&item, why, now);
                        self.answer_over(reply, why, now)?;
                    }
                    None => self.ask_again(&item, mark, code, now)?,
                }
            }
        }
        // The same for an answer that was on a card.
        let cards = self.state.work.open_cards();
        let cards = cards.filter(|(key, ..)| {
            let open = self.day.approvals.pending();
            let queued = self.day.outbox.get(key).is_some();
            !queued && !open.iter().any(|p| p.key == *key) && self.business_closed(key)
        });
        let replies: Vec<Reply> = cards
            .filter_map(|(_, run, parts, text)| self.reply_of(&parts?, run, text))
            .collect();
        for reply in replies {
            self.open_again(reply, now)?;
        }
        Ok(())
    }

    /// Whether this card was closed by a change in the business, and not by an answer or its end.
    pub(crate) fn business_closed(&self, key: &IdempotencyKey) -> bool {
        let last = self.receipts_known().iter().rev().find_map(|e| {
            let text = |k: &str| e.fields().get(k).and_then(|v| v.as_str());
            (text("conversation_id") == Some(key.as_str())).then(|| text("action"))
        });
        let by = [Ended::AnswerChanged, Ended::SwitchedOff].map(Ended::action);
        let by = [by[0], by[1], REPLACED_ACTION];
        last.flatten().is_some_and(|action| by.contains(&action))
    }

    /// Why a message was ended, as its receipt says.
    fn ended_for(&self, item: &OutboxItem) -> Option<String> {
        let known = self.receipts_known();
        known.iter().rev().find_map(|e| {
            let text = |k: &str| e.fields().get(k).and_then(|v| v.as_str());
            (text("event") == Some("outbox_undone")
                && text("operation_id") == Some(item.key.as_str()))
            .then(|| text("reason").map(String::from))
            .flatten()
        })
    }

    /// What is no longer true about this message. `None`: all of it is.
    pub(crate) fn over(&self, m: &Leaving, now: u64) -> Option<Over> {
        let to = m.parts.tenant_alias.as_str();
        if to != PAGE {
            if self.person(to).is_none() {
                return Some(Over::LeftList);
            }
            if self.has_stopped(to, now) {
                return Some(Over::Stopped);
            }
            if self.may_have_stopped_elsewhere(to) {
                return Some(Over::MaybeStop);
            }
        }
        if let Some((ids, facts)) = &m.promises {
            if self.person(to).is_some_and(|p| p.agreed.is_none()) {
                return Some(Over::NoPermission);
            }
            return self.promises_over(to, ids, facts, now);
        }
        if let Who::Answers(class) = Who::of_workflow(&m.parts.workflow_id) {
            let same = self.earner(&Who::Answers(class));
            if same.is_none_or(|e| e.hash != m.parts.version_hash) {
                return Some(Over::Off);
            }
            return (!self.answer_still_right(class, &m.text)).then_some(Over::Answer);
        }
        // Whatever cannot be read here counts as over: nothing leaves on a guess.
        let runs = self.automation(&m.parts.workflow_id);
        let version = runs.and_then(|a| a.runs());
        let version = version.filter(|v| v.hash == m.parts.version_hash);
        let (Some(plan), Some(run)) = (version.and_then(|v| v.plan()), m.run.as_deref()) else {
            return Some(Over::Off);
        };
        // The owner's own answer to a customer: there is no list it was made from.
        if run.starts_with(REPLY) {
            return None;
        }
        // Nothing that Reeve starts leaves without a permission (T-PL-966).
        if self.person(to).is_some_and(|p| p.agreed.is_none()) {
            return Some(Over::NoPermission);
        }
        let at = run.strip_prefix(&format!("tick-{}-", plan.id));
        let Some(at) = at.and_then(|at| at.parse().ok()) else {
            return Some(Over::Off);
        };
        let run_day = wib_day(at).0;
        let today = wib_day(now).0.to_string();
        if to == PAGE {
            if self.names_somebody(&plan, &m.text) {
                return Some(Over::Named);
            }
            let past = date_over(&plan, &run_day.to_string(), None, &today);
            return past.then_some(Over::Past);
        }
        let due = m.about.as_deref().and_then(|a| a.strip_prefix("due-"));
        let Some(due) = due.and_then(|d| d.get(..10)) else {
            return Some(Over::Changed);
        };
        if self.person(to).is_some_and(|p| p.paid.contains(due)) {
            return Some(Over::Paid);
        }
        if date_over(&plan, &run_day.to_string(), Some(due), &today) {
            return Some(Over::Past);
        }
        // The same run once more, with the lists of now: it has to come to the same words.
        // With or without the words for a new address, which it may not be any more.
        let words = self.first_words(plan.language);
        let same = self.items_of(&plan, run_day).into_iter().any(|i| {
            let extra = m.text.strip_prefix(i.text.as_str());
            let whole =
                extra.is_some_and(|e| e.is_empty() || e.strip_prefix('\n') == words.as_deref());
            i.to == to && whole && i.about == [format!("due-{due}")]
        });
        (!same).then_some(Over::Changed)
    }

    /// For a yes now to what a run asks: nothing goes out in the night, and by the time it may,
    /// its date has passed. Then the card must not name a time (T-VF-953).
    pub(crate) fn too_late_by_then(&self, run: &str, about: Option<&str>, now: u64) -> bool {
        let Some((plan, at)) = self.plan_of_run(run) else {
            return false;
        };
        let due = about.and_then(|a| a.strip_prefix("due-")?.get(..10));
        let leaves = wib_day(self.leaves_when(now)).0.to_string();
        date_over(&plan, &wib_day(at).0.to_string(), due, &leaves)
    }

    fn items_of(&self, plan: &Plan, day: reeve_control::schedule::Date) -> Vec<crate::plan::Item> {
        let world = World {
            people: &self.state.people,
            stock: &self.state.lists.stock,
            pay: &self.state.lists.pay,
            told: &BTreeSet::new(),
        };
        plan.run_on(day, &world)
    }

    /// The run a queued message came from, as its receipt says.
    pub(crate) fn run_of_message(&self, item: &OutboxItem) -> Option<String> {
        let known = self.ledger.as_ref()?.store().known();
        known.iter().rev().find_map(|e| {
            let text = |k: &str| e.fields().get(k).and_then(|v| v.as_str());
            (text("event") == Some("outbox_staged")
                && text("operation_id") == Some(item.key.as_str()))
            .then(|| text("run_id").map(String::from))
            .flatten()
        })
    }

    /// Ends a message that has not left, with the reason in its receipt.
    pub(crate) fn end_message(&mut self, item: &OutboxItem, why: &str, now: u64) -> Result<(), No> {
        let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
        self.day
            .outbox
            .withdraw(ledger, &self.scanner, now, &item.key, why)
            .map_err(|e| No::stopped_by(&e))
    }

    /// The name, the day or the amount changed: what the same run says with the lists of now goes in
    /// front of the owner. The old yes was for the old words. Nothing is asked when the run would
    /// not write to them any more. `key` is the message that these words take the place of.
    pub(crate) fn ask_with_new_words(
        &mut self,
        m: &Leaving,
        key: &str,
        now: u64,
    ) -> Result<(), No> {
        let to = m.parts.tenant_alias.as_str();
        let found = m.run.as_deref().and_then(|run| self.plan_of_run(run));
        let base = m.about.as_deref().map(base_of);
        let (Some((plan, at)), Some(base)) = (found, base) else {
            return Ok(());
        };
        let items = self.items_of(&plan, wib_day(at).0).into_iter();
        let mut items = items.filter(|i| i.to == to && i.about.len() == 1 && i.about[0] == base);
        let Some(mut item) = items.next() else {
            return Ok(());
        };
        item.text = self.as_it_goes(to, &item.text, plan.language);
        let new = Leaving {
            text: item.text.clone(),
            ..m.clone()
        };
        let run = m.run.clone().unwrap_or_default();
        if self.over(&new, now).is_some() || !self.passes(&plan, &run, now, &item)? {
            return Ok(());
        }
        // One card for one change, also when the program ended before it was kept.
        let mark = short_id(&sha256_hex(format!("{key}|{}", item.text).as_bytes()), 8);
        self.ask(&new, &format!("{base}{NEW}{mark}"), now)
    }

    /// Puts a waiting message back in front of the owner instead of sending it. The card is
    /// written first: a program that ends in between finds both, and never neither.
    pub(crate) fn ask_again(
        &mut self,
        item: &OutboxItem,
        mark: &str,
        why: &str,
        now: u64,
    ) -> Result<(), No> {
        self.ask_for_today(&self.leaving(item), mark, now)?;
        self.end_message(item, why, now)
    }

    /// The same words, for today.
    pub(crate) fn ask_for_today(&mut self, m: &Leaving, mark: &str, now: u64) -> Result<(), No> {
        let day = wib_day(now).0;
        let about = m.about.as_deref().unwrap_or("message");
        // A message that is asked a second time keeps one mark, with the newest day.
        let about = about.split(mark).next().unwrap_or(about);
        self.ask(m, &format!("{about}{mark}{day}"), now)
    }

    fn ask(&mut self, m: &Leaving, about: &str, now: u64) -> Result<(), No> {
        let run_id = m.run.as_deref().ok_or_else(|| No::stopped())?;
        let plan = self.automation(&m.parts.workflow_id);
        let plan = plan.and_then(|a| a.runs()?.plan());
        // An answer has no plan; it is in the language of the business.
        let language = plan.map_or_else(|| lang(self.language()), |p| p.language);
        let submit = Submit {
            run_id,
            parts: KeyParts {
                due_slot: wib_day(now).0.to_string(),
                ..m.parts.clone()
            },
            text: &m.text,
            supplied_key: None,
            level: Level::Ask,
            unusual: false,
            lang: language,
            subject: "message",
            recipient: "customer",
        };
        self.submit_once(now, &submit, about).map(|_| ())
    }
}
