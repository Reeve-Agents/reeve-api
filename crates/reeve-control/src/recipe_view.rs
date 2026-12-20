//! T-UX-801: the draft recipe in plain words, with edit hooks for timing and wording.
//!
//! The owner reads six numbered lines (check unpaid rooms, prepare the reminder, and so on) and can
//! change two things: when the reminder goes out and what it says. There is no node graph, no
//! arrows and no technical word. Every real change sends the recipe back to **Draft**: a version
//! that was checked earlier must be checked again before the owner can approve it (BR-001).
//!
//! Plain code: no network, no clock, no model. A framework-free view model; on-screen rendering
//! waits for the UI framework decision (ADR-0006, D-07). The same view fits rent, invoices and
//! bills (the example uses a boarding house).

use reeve_workflow::copy::{goal_sentence, timing_phrase, Bill, Locale, Step, ORDER};
use reeve_workflow::predicates::Predicate;

/// The longest reminder wording an owner may write.
pub const MAX_WORDING_CHARS: usize = 300;

/// Timing choices shown to the owner, earliest first.
pub const TIMING_CHOICES: [Predicate; 6] = [
    Predicate::ThreeDaysBefore,
    Predicate::DueTomorrow,
    Predicate::DueToday,
    Predicate::OneDayLate,
    Predicate::ThreeDaysLate,
    Predicate::TenDaysLate,
];

/// Where this recipe stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Being written. Nothing can be approved yet.
    Draft,
    /// Checked by the separate checker. Carries the version it checked.
    Checked { version_hash: String },
}

impl Status {
    pub fn label(&self, locale: Locale) -> &'static str {
        match (self, locale) {
            (Status::Draft, Locale::En) => "Draft",
            (Status::Draft, Locale::Id) => "Draf",
            (Status::Checked { .. }, Locale::En) => "Checked",
            (Status::Checked { .. }, Locale::Id) => "Sudah diperiksa",
        }
    }
}

/// Why an edit was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditError {
    /// That timing sends nothing (for example "once it is paid").
    TimingNotUsable,
    EmptyWording,
    WordingTooLong {
        chars: usize,
    },
    /// Only a draft can be marked as checked, and the version must be named.
    NotCheckable,
}

impl EditError {
    pub fn owner_message(&self, locale: Locale) -> String {
        match (self, locale) {
            (EditError::TimingNotUsable, Locale::En) => {
                "A reminder cannot go out for something that is already paid. Please pick another time.".to_string()
            }
            (EditError::TimingNotUsable, Locale::Id) => {
                "Pengingat tidak bisa dikirim untuk yang sudah dibayar. Silakan pilih waktu lain.".to_string()
            }
            (EditError::EmptyWording, Locale::En) => "The reminder needs some words. Please write a short message.".to_string(),
            (EditError::EmptyWording, Locale::Id) => "Pengingat perlu kata-kata. Silakan tulis pesan singkat.".to_string(),
            (EditError::WordingTooLong { chars }, Locale::En) => format!(
                "The message is too long ({chars} characters, the limit is {MAX_WORDING_CHARS}). Please shorten it."
            ),
            (EditError::WordingTooLong { chars }, Locale::Id) => format!(
                "Pesan terlalu panjang ({chars} karakter, batasnya {MAX_WORDING_CHARS}). Silakan persingkat."
            ),
            (EditError::NotCheckable, Locale::En) => "This version cannot be marked as checked.".to_string(),
            (EditError::NotCheckable, Locale::Id) => "Versi ini tidak bisa ditandai sudah diperiksa.".to_string(),
        }
    }
}

/// What an edit did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edited {
    /// The value was already that. Nothing changed, the status stays.
    Unchanged,
    /// The value changed. The recipe is a draft again.
    Changed { was_checked: bool },
}

/// The default reminder words for a kind of bill.
pub fn default_wording(bill: Bill, locale: Locale) -> &'static str {
    match (bill, locale) {
        (Bill::Rent, Locale::En) => "Hello, a friendly reminder that your rent is due. Thank you!",
        (Bill::Invoice, Locale::En) => {
            "Hello, a friendly reminder that your invoice is due. Thank you!"
        }
        (Bill::Bill, Locale::En) => "Hello, a friendly reminder that your bill is due. Thank you!",
        (Bill::Rent, Locale::Id) => {
            "Halo, pengingat ramah bahwa sewa Anda jatuh tempo. Terima kasih!"
        }
        (Bill::Invoice, Locale::Id) => {
            "Halo, pengingat ramah bahwa faktur Anda jatuh tempo. Terima kasih!"
        }
        (Bill::Bill, Locale::Id) => {
            "Halo, pengingat ramah bahwa tagihan Anda jatuh tempo. Terima kasih!"
        }
    }
}

/// One numbered line of the recipe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub number: usize,
    pub label: &'static str,
    pub detail: String,
}

/// One thing the owner may change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hook {
    /// Which line it belongs to.
    pub number: usize,
    pub title: &'static str,
    pub current: String,
    /// Ready-made choices. Empty when the owner writes their own words.
    pub choices: Vec<String>,
}

/// The draft recipe the owner reads and adjusts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipeView {
    bill: Bill,
    when: Predicate,
    /// The owner's own wording. `None` means the default for the kind of bill.
    wording: Option<String>,
    status: Status,
}

impl RecipeView {
    /// A new draft with the default words.
    pub fn draft(bill: Bill, when: Predicate) -> Self {
        Self {
            bill,
            when,
            wording: None,
            status: Status::Draft,
        }
    }

    /// The boarding-house example: remind unpaid tenants three days before rent is due.
    pub fn boarding_house() -> Self {
        Self::draft(Bill::Rent, Predicate::ThreeDaysBefore)
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    pub fn is_draft(&self) -> bool {
        self.status == Status::Draft
    }

    pub fn when(&self) -> Predicate {
        self.when
    }

    pub fn wording(&self, locale: Locale) -> String {
        match &self.wording {
            Some(w) => w.clone(),
            None => default_wording(self.bill, locale).to_string(),
        }
    }

    fn changed(&mut self) -> Edited {
        let was_checked = !self.is_draft();
        self.status = Status::Draft;
        Edited::Changed { was_checked }
    }

    /// Hook: change when the reminder goes out.
    pub fn set_timing(&mut self, when: Predicate) -> Result<Edited, EditError> {
        if goal_sentence(when, self.bill, Locale::En).is_none() {
            return Err(EditError::TimingNotUsable);
        }
        if when == self.when {
            return Ok(Edited::Unchanged);
        }
        self.when = when;
        Ok(self.changed())
    }

    /// Hook: change what the reminder says. Spaces and line breaks are tidied.
    pub fn set_wording(&mut self, text: &str) -> Result<Edited, EditError> {
        let clean: String = text
            .chars()
            .filter(|c| !c.is_control() || c.is_whitespace())
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if clean.is_empty() {
            return Err(EditError::EmptyWording);
        }
        let chars = clean.chars().count();
        if chars > MAX_WORDING_CHARS {
            return Err(EditError::WordingTooLong { chars });
        }
        if self.wording.as_deref() == Some(clean.as_str()) {
            return Ok(Edited::Unchanged);
        }
        self.wording = Some(clean);
        Ok(self.changed())
    }

    /// Hook: go back to the default words.
    pub fn reset_wording(&mut self) -> Edited {
        if self.wording.is_none() {
            return Edited::Unchanged;
        }
        self.wording = None;
        self.changed()
    }

    /// Record that the separate checker passed this draft. Only a draft can be marked.
    pub fn mark_checked(&mut self, version_hash: &str) -> Result<(), EditError> {
        if version_hash.trim().is_empty() || !self.is_draft() {
            return Err(EditError::NotCheckable);
        }
        self.status = Status::Checked {
            version_hash: version_hash.trim().to_string(),
        };
        Ok(())
    }

    /// May the owner go on to approve? Only a checked version.
    pub fn may_approve(&self) -> bool {
        matches!(self.status, Status::Checked { .. })
    }

    /// The goal as one plain sentence.
    pub fn goal(&self, locale: Locale) -> String {
        goal_sentence(self.when, self.bill, locale).unwrap_or_default()
    }

    /// The six numbered lines, in the order they happen.
    pub fn lines(&self, locale: Locale) -> Vec<Line> {
        ORDER
            .iter()
            .map(|step| Line {
                number: step.position(),
                label: step.label(locale),
                detail: self.detail(*step, locale),
            })
            .collect()
    }

    fn detail(&self, step: Step, locale: Locale) -> String {
        match (step, locale) {
            (Step::CheckUnpaidRooms, _) => timing_phrase(self.when, self.bill, locale),
            (Step::PrepareReminder, _) => self.wording(locale),
            (Step::CheckWording, Locale::En) => {
                "A separate checker reads it for anything risky.".to_string()
            }
            (Step::CheckWording, Locale::Id) => {
                "Pemeriksa terpisah membacanya untuk mencari hal berisiko.".to_string()
            }
            (Step::AskBeforeSending, Locale::En) => {
                "You see the reminder first and choose to send, change or skip.".to_string()
            }
            (Step::AskBeforeSending, Locale::Id) => {
                "Anda melihat pengingatnya dulu lalu memilih kirim, ubah atau lewati.".to_string()
            }
            (Step::SendApprovedReminder, Locale::En) => "Only after you say yes.".to_string(),
            (Step::SendApprovedReminder, Locale::Id) => {
                "Hanya setelah Anda menyetujui.".to_string()
            }
            (Step::KeepRecord, Locale::En) => {
                "Every step is written down so you can look back.".to_string()
            }
            (Step::KeepRecord, Locale::Id) => {
                "Setiap langkah dicatat agar Anda bisa melihat kembali.".to_string()
            }
        }
    }

    /// The two things the owner may change.
    pub fn hooks(&self, locale: Locale) -> Vec<Hook> {
        let (timing_title, wording_title) = match locale {
            Locale::En => ("When to remind", "What the reminder says"),
            Locale::Id => ("Kapan mengingatkan", "Isi pengingat"),
        };
        vec![
            Hook {
                number: Step::CheckUnpaidRooms.position(),
                title: timing_title,
                current: timing_phrase(self.when, self.bill, locale),
                choices: TIMING_CHOICES
                    .iter()
                    .map(|p| timing_phrase(*p, self.bill, locale))
                    .collect(),
            },
            Hook {
                number: Step::PrepareReminder.position(),
                title: wording_title,
                current: self.wording(locale),
                choices: Vec::new(),
            },
        ]
    }

    /// The whole view as plain text: goal, status, numbered lines. No arrows, no graph.
    pub fn text(&self, locale: Locale) -> String {
        let mut out = format!("{}\n{}\n", self.goal(locale), self.status.label(locale));
        for l in self.lines(locale) {
            out.push_str(&format!("{}. {}: {}\n", l.number, l.label, l.detail));
        }
        out
    }
}
