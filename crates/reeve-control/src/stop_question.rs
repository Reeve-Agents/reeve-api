//! KEP-26: "Did they ask us to stop?" A customer wrote words that may mean stop
//! ([`crate::contact_stop::may_mean_stop`]). Everything queued or planned for them already waits,
//! on every channel. Here the owner is asked, once per customer.
//!
//! **The fact that makes it safe:** what waits for an answer is read from the ledger, so a restart
//! loses neither the hold nor the question, and no answer keeps it held. Only the words to show
//! are kept here, never in a receipt.
//!
//! Library only: no network, no clock of its own, no model calls.

use crate::contact_stop::{self, Waiting};
use crate::memory_facts::{ReceiptBook, ReceiptError};
use crate::p2_defs::{Choice, OnSilence, P2Template, Undo};
use crate::role::Role;
use reeve_receipts::{Ledger, Store};
use reeve_verify::Lang;
use std::collections::BTreeMap;

/// Longest message shown on the card (characters).
pub const MAX_SHOWN: usize = 300;

/// One open question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StopQuestion {
    /// The customer: every code the message was filed under.
    pub aliases: Vec<String>,
    /// Their words. `None` when a restart or a connector did not keep them.
    pub words: Option<String>,
    /// The time of the message the owner is shown.
    pub asked_at: String,
}

/// The owner's answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopAnswer {
    /// "Yes, stop": written down as their STOP.
    Stop,
    /// "No, go on": what waited may go out.
    GoOn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopAnswerError {
    NotOwner,
    /// Answered already, or settled by the customer's own STOP or START.
    NotWaiting,
    Record,
}

impl StopAnswerError {
    pub fn owner_message(self, lang: Lang) -> &'static str {
        let (en, id) = match self {
            StopAnswerError::NotOwner => (
                "Only the owner or a manager can answer this. Nothing was changed.",
                "Hanya pemilik atau manajer yang bisa menjawab. Tidak ada yang diubah.",
            ),
            StopAnswerError::NotWaiting => (
                "That question is no longer open.",
                "Pertanyaan itu sudah ditutup.",
            ),
            StopAnswerError::Record => (
                "Reeve could not record this, so it stays on hold. Please try again.",
                "Reeve tidak bisa mencatatnya, jadi tetap ditahan. Silakan coba lagi.",
            ),
        };
        match lang {
            Lang::English => en,
            Lang::Indonesian => id,
        }
    }
}

impl From<ReceiptError> for StopAnswerError {
    fn from(_: ReceiptError) -> StopAnswerError {
        StopAnswerError::Record
    }
}

/// The words of the open questions.
#[derive(Debug, Default)]
pub struct StopDesk {
    /// Per customer code: the message time and the words.
    words: BTreeMap<String, (String, String)>,
}

impl StopDesk {
    /// Keeps the words to show for this customer. A newer message replaces an older one.
    pub(crate) fn note(&mut self, alias: &str, asked_at: &str, words: &str) {
        let shown = words.chars().take(MAX_SHOWN).collect();
        self.words
            .insert(alias.to_string(), (asked_at.to_string(), shown));
    }

    pub(crate) fn forget(&mut self, alias: &str) {
        self.words.remove(alias);
    }

    /// Changes the words of everybody but `alias` (T-PL-969).
    pub(crate) fn edit_others(&mut self, alias: &str, edit: &dyn Fn(&str) -> String) {
        for (who, (_, words)) in &mut self.words {
            if who != alias {
                *words = edit(words);
            }
        }
    }

    pub(crate) fn holds(&self, alias: &str) -> bool {
        self.words.contains_key(alias)
    }

    pub(crate) fn saved(&self) -> BTreeMap<String, (String, String)> {
        self.words.clone()
    }

    pub(crate) fn from_saved(words: BTreeMap<String, (String, String)>) -> StopDesk {
        StopDesk { words }
    }

    /// Every question that waits, from the ledger.
    pub fn open<S: Store>(&self, ledger: &Ledger<S>) -> Result<Vec<StopQuestion>, ReceiptError> {
        Ok(contact_stop::waiting(ledger)?
            .into_iter()
            .map(|Waiting { aliases, at }| {
                let words = aliases
                    .iter()
                    .filter_map(|a| self.words.get(a))
                    .find(|(said, _)| *said == at)
                    .map(|(_, words)| words.clone());
                StopQuestion {
                    aliases,
                    words,
                    asked_at: at,
                }
            })
            .collect())
    }

    /// The owner's or a manager's answer to the question as it was shown. After a "No, go on",
    /// words the customer wrote since still wait and are asked about again.
    pub fn answer<S: Store>(
        &mut self,
        book: &mut ReceiptBook<'_, S>,
        question: &StopQuestion,
        answer: StopAnswer,
        role: Role,
    ) -> Result<(), StopAnswerError> {
        if !role.may_decide() {
            return Err(StopAnswerError::NotOwner);
        }
        let mut settled = false;
        for alias in &question.aliases {
            settled |= contact_stop::settle_unsure(
                book,
                alias,
                &question.asked_at,
                answer == StopAnswer::Stop,
            )?;
        }
        if !settled {
            return Err(StopAnswerError::NotWaiting);
        }
        Ok(())
    }
}

/// "Did they ask us to stop?" with the customer's words.
pub fn card(q: &StopQuestion, lang: Lang) -> P2Template {
    let en = lang == Lang::English;
    let pick = |a: &str, b: &str| if en { a.to_string() } else { b.to_string() };
    let who = q.aliases.join(", ");
    let words = match &q.words {
        Some(words) => format!("\"{words}\""),
        None => pick(
            "their last message (please read it in the chat)",
            "pesan terakhir mereka (silakan baca di chat)",
        ),
    };
    P2Template {
        name: "stop_question".into(),
        question: pick(
            "Did they ask us to stop?",
            "Apakah mereka minta kami berhenti?",
        ),
        choices: vec![
            Choice {
                label: pick("Yes, stop", "Ya, berhenti"),
                recommended: true,
            },
            Choice {
                label: pick("No, go on", "Tidak, lanjutkan"),
                recommended: false,
            },
        ],
        reason: if en {
            format!("{who} wrote {words}. That is not a plain STOP, so only you can say what they meant.")
        } else {
            format!("{who} menulis {words}. Itu bukan STOP yang jelas, jadi hanya Anda yang bisa memastikan maksudnya.")
        },
        impact: pick(
            "Yes: nothing more goes to them. No: what was waiting goes out.",
            "Ya: tidak ada lagi yang dikirim ke mereka. Tidak: yang tertunda akan dikirim.",
        ),
        risk: pick(
            "Writing to someone who asked you to stop can lose you the customer and break messaging rules.",
            "Mengirim ke orang yang sudah minta berhenti bisa membuat pelanggan pergi dan melanggar aturan pesan.",
        ),
        cost: pick("Rp0.", "Rp0."),
        explain_first: pick(
            "Reeve stops by itself only for a plain STOP or BERHENTI. For other words it holds everything to this customer until you answer.",
            "Reeve berhenti sendiri hanya untuk STOP atau BERHENTI yang jelas. Untuk kata lain, semua pesan ke pelanggan ini ditahan sampai Anda menjawab.",
        ),
        on_silence: OnSilence::Wait,
        silence_after: pick(
            "Everything to them stays held until you answer",
            "Semua pesan ke mereka tetap ditahan sampai Anda menjawab",
        ),
        undo: Undo::No,
    }
}
