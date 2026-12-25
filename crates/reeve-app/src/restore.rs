//! T-PL-965: a Reeve that was put back from a copy. What the screens read, and what is kept in the
//! state about it. The plan is `docs/06-design/delivery/INC-4R-plan.md`, "Backup and restore".
//!
//! A restored Reeve starts with a hold: nothing leaves until the owner has seen which messages the
//! old Reeve may have sent since the copy, and has answered once with the owner code. Reeve cannot
//! know whether the old one is still running, and says so.

use crate::api::{
    LineAnswer, LineSaid, RestoreCall, RestoreLine, RestoreMode, RestorePerson, RestoreView,
    SinceCopy, Tongue,
};
use crate::backup_file::Manifest;
use crate::core::Core;
use crate::plan::Both;
use crate::state::No;
use crate::trust::ASK;
use crate::words::{moment, pick};
use reeve_control::contact_stop::{mark_maybe_stopped, settle_maybe_stopped};
use reeve_control::memory_facts::ReceiptBook;
use reeve_control::outbox::{ItemStatus, OutboxItem};
use serde::{Deserialize, Serialize};

/// One message that was due between the copy and the restore.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DueLine {
    pub id: String,
    pub alias: String,
    /// Which automation, and what the message is about: the same thing is never brought twice.
    pub workflow: String,
    pub about: Vec<String>,
    pub what: Both,
    pub due: u64,
    pub answer: LineAnswer,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersonRow {
    pub alias: String,
    pub answer: SinceCopy,
}

/// Kept in the state of a Reeve that was put back from a copy. No secret is in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RestoreBook {
    /// When the copy was made, and when it was put back.
    pub taken: u64,
    pub restored: u64,
    pub lineage: String,
    pub epoch: u64,
    pub lines: Vec<DueLine>,
    pub people: Vec<PersonRow>,
    /// The card was answered with the owner code: messages can leave again.
    pub answered: bool,
    /// How many people that were erased since the copy were erased again (T-PL-969).
    #[serde(default)]
    pub erased: u32,
}

impl Core {
    pub fn restore_view(&self, t: Tongue) -> RestoreView {
        let Some(book) = &self.state.restore else {
            return RestoreView {
                revision: self.state.revision,
                mode: RestoreMode::None,
                message: String::new(),
                taken: None,
                restored: None,
                lines: Vec::new(),
                people: Vec::new(),
                removed_again: String::new(),
                erased_again: String::new(),
                cannot_know: Vec::new(),
            };
        };
        let name_of = |alias: &str| {
            self.person(alias)
                .map_or_else(|| alias.to_string(), |p| p.name.clone())
        };
        let now = self.now().unwrap_or_default();
        let people: Vec<(String, SinceCopy)> = book
            .people
            .iter()
            .map(|p| (p.alias.clone(), self.since_copy(p, now)))
            .collect();
        let mode = if !book.answered {
            RestoreMode::Card
        } else if people.iter().any(|(_, a)| *a == SinceCopy::Open) {
            RestoreMode::People
        } else {
            RestoreMode::Done
        };
        let taken = moment(book.taken, t);
        // What is said fits what is on the card: a list of messages, only the people, or neither.
        let (en, id) = match mode {
            RestoreMode::Card if !book.lines.is_empty() => (
                "This is a copy from {when}. Since then the old Reeve may have sent the messages below. Reeve cannot know. Nothing leaves until you have said for each if it left.",
                "Ini salinan dari {when}. Sejak itu Reeve yang lama mungkin sudah mengirim pesan di bawah ini. Reeve tidak bisa tahu. Tidak ada yang keluar sampai Anda mengatakan untuk setiap pesan apakah sudah terkirim.",
            ),
            RestoreMode::Card if !people.is_empty() => (
                "This is a copy from {when}. No message was due since then. Nothing leaves until you have said who wrote STOP.",
                "Ini salinan dari {when}. Tidak ada pesan yang jatuh waktunya sejak itu. Tidak ada yang keluar sampai Anda mengatakan siapa yang menulis STOP.",
            ),
            RestoreMode::Card => (
                "This is a copy from {when}. No message was due since then. Nothing leaves until you press Go on.",
                "Ini salinan dari {when}. Tidak ada pesan yang jatuh waktunya sejak itu. Tidak ada yang keluar sampai Anda menekan Lanjutkan.",
            ),
            RestoreMode::People => (
                "This is a copy from {when}. Somebody may have written STOP since then. Nothing goes to them until you say.",
                "Ini salinan dari {when}. Ada yang mungkin sudah menulis STOP sejak itu. Tidak ada yang dikirim ke mereka sampai Anda menjawab.",
            ),
            _ => ("This is a copy from {when}.", "Ini salinan dari {when}."),
        };
        let message = pick(t, en, id).replace("{when}", &taken.text);
        RestoreView {
            revision: self.state.revision,
            mode,
            message,
            taken: Some(taken),
            restored: Some(moment(book.restored, t)),
            lines: book
                .lines
                .iter()
                .map(|l| RestoreLine {
                    id: l.id.clone(),
                    alias: l.alias.clone(),
                    name: name_of(&l.alias),
                    what: l.what.get(crate::words::lang(t)).to_string(),
                    due: moment(l.due, t),
                    answer: l.answer,
                })
                .collect(),
            people: people
                .into_iter()
                .map(|(alias, answer)| RestorePerson {
                    name: name_of(&alias),
                    alias,
                    answer,
                })
                .collect(),
            removed_again: pick(
                t,
                "Somebody you removed or erased since then may be here again. Look at your people and erase them again.",
                "Orang yang sudah Anda hapus sejak itu mungkin ada lagi di sini. Lihat daftar orang Anda dan hapus mereka lagi.",
            )
            .to_string(),
            erased_again: self.erased_again_words(book.erased, t),
            cannot_know: cannot_know(t),
        }
    }

    /// What was done for the people who were erased since the copy (T-PL-969).
    fn erased_again_words(&self, n: u32, t: Tongue) -> String {
        match (n, t) {
            (0, _) => String::new(),
            (1, Tongue::En) => "1 person you erased since then is erased again.".into(),
            (1, Tongue::Id) => "1 orang yang Anda hapus sejak itu sudah dihapus lagi.".into(),
            (n, Tongue::En) => format!("{n} people you erased since then are erased again."),
            (n, Tongue::Id) => format!("{n} orang yang Anda hapus sejak itu sudah dihapus lagi."),
        }
    }

    /// What is said for this person: on the card, or on the question that holds everything to them
    /// (the same receipts). Whatever is settled in the receipts counts.
    fn since_copy(&self, row: &PersonRow, now: u64) -> SinceCopy {
        if row.answer != SinceCopy::Open || self.may_have_stopped(&row.alias) {
            return row.answer;
        }
        if self.has_stopped(&row.alias, now) {
            SinceCopy::Stopped
        } else {
            SinceCopy::NotStopped
        }
    }

    /// What the receipts hold: how many, and the last. For the look at a copy that was put back.
    pub(crate) fn receipts_count_and_last(&self) -> (usize, Option<String>) {
        let known = self.ledger.as_ref().map(|l| l.store().known());
        (
            known.map_or(0, <[_]>::len),
            known
                .and_then(|k| k.last())
                .and_then(|e| e.entry_hash())
                .map(String::from),
        )
    }

    pub(crate) fn is_broken(&self) -> bool {
        self.broken.is_some()
    }

    /// Marks a folder that was put back, and saves it.
    pub(crate) fn mark_restored(
        &mut self,
        manifest: &Manifest,
        now: u64,
        erased: u32,
    ) -> Result<(), No> {
        self.after_restore(manifest, now)?;
        if let Some(book) = &mut self.state.restore {
            book.erased = erased;
        }
        // The presses of the old one say nothing about this one, and may name somebody.
        self.state.presses.clear();
        self.save()
    }

    /// Nothing leaves while the card of a restored Reeve is not answered.
    pub(crate) fn restore_holds(&self) -> bool {
        self.state.restore.as_ref().is_some_and(|r| !r.answered)
    }

    /// The owner said for this message that it left, or did not answer: it is not brought again.
    pub(crate) fn restore_skips(&self, workflow: &str, item: &crate::plan::Item) -> bool {
        self.state.restore.as_ref().is_some_and(|r| {
            r.lines.iter().any(|l| {
                l.answer != LineAnswer::DidNot
                    && l.workflow == workflow
                    && l.alias == item.to
                    && l.about == item.about
            })
        })
    }

    /// Put back from a copy made at `manifest.taken_at`: what the old Reeve may have sent since is
    /// listed for the owner, everything asks again, every person may have written STOP, and nothing
    /// leaves until the owner has answered. Called once, on the folder before it is started.
    pub(crate) fn after_restore(&mut self, manifest: &Manifest, now: u64) -> Result<(), No> {
        let taken = manifest.taken_at;
        let mut lines: Vec<DueLine> = Vec::new();
        let automations = self.state.automations.clone();
        for a in &automations {
            let Some(plan) = a.runs().and_then(|v| v.plan()) else {
                continue;
            };
            for (at, items) in self.moments(&plan, taken, now) {
                for item in items {
                    if self.person(&item.to).is_none() {
                        continue;
                    }
                    lines.push(DueLine {
                        id: format!("due-{}", lines.len() + 1),
                        alias: item.to.clone(),
                        workflow: plan.id.clone(),
                        about: item.about.clone(),
                        what: plan.parts.name.clone(),
                        due: at,
                        answer: LineAnswer::Open,
                    });
                }
            }
        }
        let aliases: Vec<String> = self.state.people.iter().map(|p| p.alias.clone()).collect();
        let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
        let mut book = ReceiptBook {
            ledger,
            scanner: &self.scanner,
            now: Some(now),
        };
        for alias in &aliases {
            mark_maybe_stopped(&mut book, alias, now).map_err(|e| No::stopped_by(&e))?;
        }
        let backup = &mut self.state.backup;
        backup.lineage = Some(manifest.lineage.clone());
        backup.epoch = manifest.epoch + 1;
        backup.generation = backup.generation.max(manifest.generation);
        backup.copies.clear();
        backup.last_try = None;
        backup.reason = None;
        backup.gone_since = None;
        backup.only_reeve_until = None;
        backup.due_now = backup.folder.is_some();
        self.state.restore = Some(RestoreBook {
            taken,
            restored: now,
            lineage: manifest.lineage.clone(),
            epoch: manifest.epoch + 1,
            lines,
            people: aliases
                .into_iter()
                .map(|alias| PersonRow {
                    alias,
                    answer: SinceCopy::Open,
                })
                .collect(),
            answered: false,
            erased: 0,
        });
        self.backup_receipt("restored_from_copy", now)?;
        self.everything_asks_again(now)?;
        // A message that waited out its ten minutes in the copy may have left from the old Reeve in
        // the meantime, also one that the owner said yes to: it is asked again, and does not leave.
        let waiting: Vec<OutboxItem> = self
            .day
            .outbox
            .items()
            .iter()
            .filter(|i| matches!(i.status, ItemStatus::Staged | ItemStatus::Failed))
            .cloned()
            .collect();
        for item in &waiting {
            self.ask_again(item, ASK, "ask_again", now)?;
        }
        Ok(())
    }

    /// The owner's answers on the card. The owner code is needed because this lets messages leave.
    pub(crate) fn restore_call(&mut self, said: &RestoreCall, now: u64) -> Result<Both, No> {
        self.must_be_set_up()?;
        let Some(book) = self.state.restore.clone() else {
            return Err(No::not_accepted([
                "This Reeve was not put back from a copy. There is nothing to answer.",
                "Reeve ini tidak dipulihkan dari salinan. Tidak ada yang perlu dijawab.",
            ]));
        };
        let open_now = |p: &PersonRow| self.since_copy(p, now) == SinceCopy::Open;
        let nothing_open = book.answered && !book.people.iter().any(open_now);
        if nothing_open {
            return Err(No::changed([
                "This was answered already.",
                "Ini sudah dijawab.",
            ]));
        }
        // What is said is looked at before the code is tried: a call that does not fit costs no try.
        for l in &said.lines {
            if book.answered || !book.lines.iter().any(|d| d.id == l.id) {
                return Err(No::not_accepted([
                    "One of the messages is not on the card.",
                    "Salah satu pesan tidak ada di kartu.",
                ]));
            }
        }
        for p in &said.people {
            if !book
                .people
                .iter()
                .any(|r| r.alias == p.alias && r.answer == SinceCopy::Open)
            {
                return Err(No::not_accepted([
                    "One of the people is not waiting for an answer.",
                    "Salah satu orang tidak sedang menunggu jawaban.",
                ]));
            }
        }
        self.check_code(said.owner_code.as_deref())?;
        let mut book = book;
        for l in &said.lines {
            if let Some(d) = book.lines.iter_mut().find(|d| d.id == l.id) {
                d.answer = match l.answer {
                    LineSaid::Left => LineAnswer::Left,
                    LineSaid::DidNot => LineAnswer::DidNot,
                };
            }
        }
        let mut stopped: Vec<String> = Vec::new();
        for p in book
            .people
            .iter_mut()
            .filter(|p| p.answer == SinceCopy::Open)
        {
            let said_for = said.people.iter().find(|s| s.alias == p.alias);
            let answer = match (said_for, said.nobody_stopped) {
                (Some(s), _) if s.stopped => SinceCopy::Stopped,
                (Some(_), _) | (None, true) => SinceCopy::NotStopped,
                (None, false) => continue,
            };
            let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
            let mut receipts = ReceiptBook {
                ledger,
                scanner: &self.scanner,
                now: Some(now),
            };
            settle_maybe_stopped(&mut receipts, &p.alias, answer == SinceCopy::Stopped, now)
                .map_err(|e| No::stopped_by(&e))?;
            if answer == SinceCopy::Stopped {
                stopped.push(p.alias.clone());
            }
            p.answer = answer;
        }
        book.answered = true;
        let waiting = book
            .people
            .iter()
            .filter(|p| self.since_copy(p, now) == SinceCopy::Open)
            .count();
        self.state.restore = Some(book);
        if !stopped.is_empty() {
            let why = Both::new("The customer asked to stop", "Pelanggan minta berhenti");
            self.take_back_for_stop(&stopped, now, why)?;
        }
        Ok(if waiting == 0 {
            Both::new(
                "Reeve goes on. What did not leave asks you as usual.",
                "Reeve melanjutkan. Yang belum terkirim ditanyakan seperti biasa.",
            )
        } else {
            let who = if waiting == 1 {
                "person gets"
            } else {
                "people get"
            };
            Both {
                en: format!("Reeve goes on. {waiting} {who} nothing until you have said if they wrote STOP."),
                id: format!("Reeve melanjutkan. {waiting} orang tidak menerima apa pun sampai Anda mengatakan apakah mereka menulis STOP."),
            }
        })
    }
}

/// What nobody can know without a server, said plainly on the card.
pub fn cannot_know(t: Tongue) -> Vec<String> {
    [
        (
            "Whether the old computer is still running and has sent something since the copy. Reeve can only list what was due.",
            "Apakah komputer lama masih menyala dan sudah mengirim sesuatu sejak salinan. Reeve hanya bisa mendaftar apa yang jatuh tempo.",
        ),
        (
            "What customers wrote to the old computer after the copy: a STOP, \"I paid\", a complaint.",
            "Apa yang ditulis pelanggan ke komputer lama setelah salinan: STOP, \"sudah bayar\", keluhan.",
        ),
        (
            "Whether the old Reeve will ever be told. It learns only when it can read the folder of the copies.",
            "Apakah Reeve yang lama akan pernah diberi tahu. Ia baru tahu kalau bisa membaca folder salinan.",
        ),
    ]
    .iter()
    .map(|(en, id)| pick(t, en, id).to_string())
    .collect()
}
