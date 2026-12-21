//! T-UX-920 (F-UX-02, SEQ-UX-02, BR-031): edit a draft in plain words, in English and Indonesian.
//!
//! The owner changes two things on a draft: when the reminder goes out and what it says. This
//! module is the view data and the logic behind that editor. It draws nothing: the window and its
//! rendering belong to the shell (ADR-0006, D-07 Option B), which reads [`EditorView`] and calls
//! [`DraftEditor::edit`].
//!
//! The rule that matters: **any real edit makes an earlier approval stale.** The editor names the
//! version by a hash of everything the owner can change, so an edit gives a new hash. The approval
//! on file (BR-031) names the old hash, and the run gate refuses a run of any other version
//! (`Violation::EditedWorkflow`, `workflow_scope.rs`). The editor reads the approval from the same
//! [`ScopeBook`], so what the screen says and what the gate does cannot drift apart. The gate stays
//! the authority: the screen only tells the owner early.
//!
//! Plain code: no network, no clock, no model, no files. Saving a draft is the caller's job. Every
//! example is invented; the same editor fits rent, invoices and bills.

use crate::accessible_view::{ControlData, ScreenData, StateData, StateKind};
use crate::clarify::explain_label;
use crate::limits::Level;
use crate::owner_language::Line;
use crate::recipe_view::{default_wording, EditError, Edited, Hook, RecipeView};
use crate::workflow_scope::{ApprovedScope, RunPlan, ScopeBook, ScopeLimits};
use reeve_receipts::{canonical_json, sha256_hex};
use reeve_verify::Lang;
use reeve_workflow::copy::{Bill, Locale};
use reeve_workflow::predicates::Predicate;
use serde_json::json;

/// The one step the editor's recipe takes: send a reminder message.
pub const STEP: &str = "outbound_message";

fn locale(lang: Lang) -> Locale {
    match lang {
        Lang::English => Locale::En,
        Lang::Indonesian => Locale::Id,
    }
}

/// One change the owner asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    Timing(Predicate),
    Wording(String),
    ResetWording,
}

/// Where the draft stands against the approval on file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalState {
    /// Not checked yet. Nothing to approve.
    Draft,
    /// Checked by the separate checker. The owner may approve.
    ReadyToApprove,
    /// The approval on file names exactly this checked version.
    Approved,
    /// An approval is on file, but for another version (or this one needs checking again).
    Stale,
}

/// What an edit did, ready to show and to read aloud.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditOutcome {
    pub changed: bool,
    /// The edit threw away a check that was done earlier.
    pub dropped_check: bool,
    /// The edit made an approval on file stale.
    pub dropped_approval: bool,
    /// One sentence for a screen reader's live region and for the banner.
    pub announcement: Line,
}

/// One action on the editor, with the reason when it is switched off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorControl {
    pub id: &'static str,
    pub label: String,
    /// One short sentence of help, read after the label.
    pub hint: String,
    pub enabled: bool,
    /// Why it is off, in plain words. `None` when enabled.
    pub why_not: Option<String>,
    pub recommended: bool,
}

/// Everything the shell draws, in one language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorView {
    pub goal: String,
    pub status: &'static str,
    /// One sentence about the approval, the first thing a screen reader says.
    pub banner: String,
    pub lines: Vec<crate::recipe_view::Line>,
    pub hooks: Vec<Hook>,
    pub controls: Vec<EditorControl>,
}

/// A draft being edited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftEditor {
    workflow_id: String,
    subject: String,
    bill: Bill,
    recipe: RecipeView,
}

fn pair(key: &'static str, en: &str, id: &str) -> Line {
    Line::pair(key, en, id)
}

impl DraftEditor {
    /// A new draft with the default words. `workflow_id` is a short name such as `rent-reminders`;
    /// `subject` is the owner's own words for it.
    pub fn new(workflow_id: &str, subject: &str, bill: Bill, when: Predicate) -> DraftEditor {
        DraftEditor {
            workflow_id: workflow_id.to_string(),
            subject: subject.to_string(),
            bill,
            recipe: RecipeView::draft(bill, when),
        }
    }

    /// The boarding-house example: rent reminders three days before it is due.
    pub fn boarding_house() -> DraftEditor {
        DraftEditor::new(
            "rent-reminders",
            "rent reminders",
            Bill::Rent,
            Predicate::ThreeDaysBefore,
        )
    }

    pub fn workflow_id(&self) -> &str {
        &self.workflow_id
    }

    pub fn recipe(&self) -> &RecipeView {
        &self.recipe
    }

    /// SHA-256 hex of everything the owner can change. Any edit gives another value, and the same
    /// draft always gives the same one.
    pub fn version_hash(&self) -> String {
        let value = json!({
            "workflow_id": self.workflow_id,
            "bill": format!("{:?}", self.bill),
            "when": self.recipe.when(),
            "wording_en": self.recipe.wording(Locale::En),
            "wording_id": self.recipe.wording(Locale::Id),
        });
        // Strings and one plain enum always canonicalise.
        sha256_hex(canonical_json(&value).unwrap_or_default().as_bytes())
    }

    /// Where the draft stands. Read from the approval book, so it matches the run gate.
    pub fn approval_state(&self, book: &ScopeBook) -> ApprovalState {
        match book.scope_for(&self.workflow_id) {
            Some(s) if s.version_hash == self.version_hash() && self.recipe.may_approve() => {
                ApprovalState::Approved
            }
            Some(_) => ApprovalState::Stale,
            None if self.recipe.may_approve() => ApprovalState::ReadyToApprove,
            None => ApprovalState::Draft,
        }
    }

    /// Apply one edit. A real change sends the draft back to unchecked and makes any approval
    /// stale. A refused edit changes nothing.
    pub fn edit(&mut self, book: &ScopeBook, edit: Edit) -> Result<EditOutcome, EditError> {
        let before = self.approval_state(book);
        let done = match edit {
            Edit::Timing(p) => self.recipe.set_timing(p)?,
            Edit::Wording(text) => self.recipe.set_wording(&text)?,
            Edit::ResetWording => self.recipe.reset_wording(),
        };
        Ok(match done {
            Edited::Unchanged => EditOutcome {
                changed: false,
                dropped_check: false,
                dropped_approval: false,
                announcement: pair(
                    "edit_unchanged",
                    "Nothing changed.",
                    "Tidak ada yang berubah.",
                ),
            },
            Edited::Changed { was_checked } => {
                let dropped_approval = before == ApprovalState::Approved;
                let announcement = if dropped_approval {
                    pair(
                        "edit_approval_dropped",
                        "Changed. Your earlier approval no longer counts. Check and approve the draft again.",
                        "Diubah. Persetujuan Anda sebelumnya tidak berlaku lagi. Periksa dan setujui draf ini lagi.",
                    )
                } else if was_checked {
                    pair(
                        "edit_check_dropped",
                        "Changed. The earlier check no longer counts. The draft needs to be checked again.",
                        "Diubah. Pemeriksaan sebelumnya tidak berlaku lagi. Draf perlu diperiksa lagi.",
                    )
                } else {
                    pair(
                        "edit_changed",
                        "Changed. The draft still needs to be checked.",
                        "Diubah. Draf masih perlu diperiksa.",
                    )
                };
                EditOutcome {
                    changed: true,
                    dropped_check: was_checked,
                    dropped_approval,
                    announcement,
                }
            }
        })
    }

    /// The separate checker passed this exact version. Only an unchecked draft can be marked.
    pub fn mark_checked(&mut self) -> Result<(), EditError> {
        let hash = self.version_hash();
        self.recipe.mark_checked(&hash)
    }

    /// The scope the owner would approve for this version: one step, one channel, the named
    /// recipients, never more than `max_messages`, no money, and every send asks first.
    pub fn scope_for_approval(
        &self,
        channel: &str,
        recipients: &[&str],
        max_messages: u32,
    ) -> ApprovedScope {
        ApprovedScope::new(
            &self.workflow_id,
            &self.subject,
            &self.version_hash(),
            &[STEP],
            &[channel],
            recipients,
            ScopeLimits {
                max_messages,
                max_amount: 0,
                max_level: Level::Ask,
            },
        )
    }

    /// What a run of this version would do, for the run gate.
    pub fn run_plan(&self, channel: &str, recipients: &[&str]) -> RunPlan {
        RunPlan {
            workflow_id: self.workflow_id.clone(),
            version_hash: self.version_hash(),
            steps: vec![STEP.to_string()],
            channels: vec![channel.to_string()],
            recipients: recipients.iter().map(|r| (*r).to_string()).collect(),
            messages: recipients.len() as u32,
            amount: 0,
            level: Level::Ask,
        }
    }

    fn banner(&self, state: ApprovalState, lang: Lang) -> String {
        let (en, id) = match state {
            ApprovalState::Draft => (
                "Draft. Not checked yet. Nothing is sent.",
                "Draf. Belum diperiksa. Tidak ada yang dikirim.",
            ),
            ApprovalState::ReadyToApprove => (
                "Checked. Waiting for your approval. Nothing is sent yet.",
                "Sudah diperiksa. Menunggu persetujuan Anda. Belum ada yang dikirim.",
            ),
            ApprovalState::Approved => (
                "Approved. This is the version that may run.",
                "Disetujui. Inilah versi yang boleh berjalan.",
            ),
            ApprovalState::Stale => (
                "Your earlier approval no longer counts because the draft changed. Check and approve it again.",
                "Persetujuan Anda sebelumnya tidak berlaku lagi karena draf berubah. Periksa dan setujui lagi.",
            ),
        };
        match lang {
            Lang::English => en,
            Lang::Indonesian => id,
        }
        .to_string()
    }

    /// The screen in one language.
    pub fn view(&self, book: &ScopeBook, lang: Lang) -> EditorView {
        let loc = locale(lang);
        let state = self.approval_state(book);
        EditorView {
            goal: self.recipe.goal(loc),
            status: self.recipe.status().label(loc),
            banner: self.banner(state, lang),
            lines: self.recipe.lines(loc),
            hooks: self.recipe.hooks(loc),
            controls: self.controls(state, lang),
        }
    }

    fn custom_wording(&self) -> bool {
        self.recipe.wording(Locale::En) != default_wording(self.bill, Locale::En)
    }

    fn controls(&self, state: ApprovalState, lang: Lang) -> Vec<EditorControl> {
        let pick = |en: &str, id: &str| match lang {
            Lang::English => en.to_string(),
            Lang::Indonesian => id.to_string(),
        };
        let checked = self.recipe.may_approve();
        let make = |spec: &Spec, enabled: bool, why: Option<String>| EditorControl {
            id: spec.id,
            label: pick(spec.label.0, spec.label.1),
            hint: pick(spec.hint.0, spec.hint.1),
            enabled,
            why_not: if enabled { None } else { why },
            recommended: spec.id == "save_draft",
        };
        SPECS
            .iter()
            .map(|spec| match spec.id {
                "reset_wording" => make(
                    spec,
                    self.custom_wording(),
                    Some(pick(
                        "The message already uses the standard words.",
                        "Pesan sudah memakai kata-kata standar.",
                    )),
                ),
                "ask_for_check" => make(
                    spec,
                    !checked,
                    Some(pick(
                        "This version is already checked.",
                        "Versi ini sudah diperiksa.",
                    )),
                ),
                "approve" => make(
                    spec,
                    checked && state != ApprovalState::Approved,
                    Some(if checked {
                        pick(
                            "This version is already approved.",
                            "Versi ini sudah disetujui.",
                        )
                    } else {
                        pick(
                            "Ask for a check first. Only a checked draft can be approved.",
                            "Minta pemeriksaan dulu. Hanya draf yang sudah diperiksa yang bisa disetujui.",
                        )
                    }),
                ),
                _ => make(spec, true, None),
            })
            .collect()
    }

    /// The screen's controls and states for the accessibility check (T-UX-904): every control has
    /// words in both languages, and loading, offline and error are described.
    pub fn screen_data(&self) -> ScreenData {
        let mut controls: Vec<ControlData> = SPECS
            .iter()
            .map(|s| ControlData::new(s.id, pair("editor_control", s.label.0, s.label.1)))
            .collect();
        // The explain choice reuses the shared words so it reads the same on every screen.
        controls.push(ControlData::new(
            "explain_first",
            Line::both("explain_first", |l| explain_label(l).to_string()),
        ));
        ScreenData {
            screen: "draft_editor",
            controls,
            states: vec![
                StateData::standard(StateKind::Loading),
                StateData::standard(StateKind::Offline),
                StateData::standard(StateKind::Error),
            ],
        }
    }
}

/// A control's id, label and hint in (English, Indonesian). Labels stay within 40 characters.
struct Spec {
    id: &'static str,
    label: (&'static str, &'static str),
    hint: (&'static str, &'static str),
}

const SPECS: [Spec; 7] = [
    Spec {
        id: "change_timing",
        label: ("Change when to remind", "Ubah kapan mengingatkan"),
        hint: (
            "Pick another day for the reminder.",
            "Pilih hari lain untuk pengingat.",
        ),
    },
    Spec {
        id: "change_wording",
        label: ("Change what it says", "Ubah isi pesan"),
        hint: (
            "Write your own words, up to 300 characters.",
            "Tulis kata-kata Anda sendiri, sampai 300 karakter.",
        ),
    },
    Spec {
        id: "reset_wording",
        label: ("Use the standard words", "Pakai kata-kata standar"),
        hint: (
            "Go back to the words we suggest.",
            "Kembali ke kata-kata yang kami sarankan.",
        ),
    },
    Spec {
        id: "ask_for_check",
        label: ("Ask for a check", "Minta diperiksa"),
        hint: (
            "A separate checker reads it for anything risky.",
            "Pemeriksa terpisah membacanya untuk mencari hal berisiko.",
        ),
    },
    Spec {
        id: "approve",
        label: ("Approve this recipe", "Setujui resep ini"),
        hint: (
            "Only this exact version may run after you approve.",
            "Hanya versi persis ini yang boleh berjalan setelah Anda setujui.",
        ),
    },
    Spec {
        id: "save_draft",
        label: ("Save draft", "Simpan draf"),
        hint: (
            "Keep it as a draft. Nothing is sent.",
            "Simpan sebagai draf. Tidak ada yang dikirim.",
        ),
    },
    Spec {
        id: "discard_draft",
        label: ("Discard draft", "Buang draf"),
        hint: ("Throw this draft away.", "Buang draf ini."),
    },
];
