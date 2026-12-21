//! A candidate crew of four roles and the handoffs between them (T-AG-922, F-AG-04, SEQ-AG-04).
//!
//! The roles are Operator (plans and routes), Worker (writes drafts), Validator (checks them) and
//! Ask (answers the owner's questions, read only). A crew starts as a [`Candidate`]: a plain list
//! of handoffs and of checks per context. Only [`Candidate::activate`] turns it into an
//! [`ActiveCrew`], and it refuses a crew that skips a validation (KEP-17, BR-012, BR-015):
//!
//! - a declared context (money, recipient, date, wording, tone) with no check, or a check marked
//!   skipped;
//! - money, recipient or date checked only by an AI model (those need a code check);
//! - any handoff into the outbox that does not come from the Validator;
//! - no Worker to Validator handoff;
//! - an Ask role with a tool that can write.
//!
//! The running crew sends every draft through the existing [`Gate`]: the code Validator always
//! runs, an AI check can only add failures, and only a passing draft is staged. A draft that
//! fails twice is never staged and the owner gets a P2 card. No clock, no network and no real
//! model: the AI check and the Worker are traits, and tests use fixed fakes.

use crate::p2_defs::{check as check_p2, Choice, OnSilence, P2Template, Undo};
use reeve_receipts::{Ledger, PiiScanner, Store};
use reeve_verify::validator::Facts;
use reeve_verify::{Gate, GateError, Lang, Outbox};

/// The four roles of a crew.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrewRole {
    Operator,
    Worker,
    Validator,
    Ask,
}

/// One end of a handoff: a role, the outbox, or the owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Party {
    Role(CrewRole),
    Outbox,
    Owner,
}

/// How a context is checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckKind {
    /// Deterministic rules in code (the Validator).
    Code,
    /// A model reviews the text. It can only add failures.
    Ai,
}

/// What a check looks at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Context {
    Money,
    Recipient,
    Date,
    Wording,
    Tone,
}

impl Context {
    /// Money, recipient and date are exact facts, so code must check them (KEP-17).
    pub fn needs_code(self) -> bool {
        matches!(self, Context::Money | Context::Recipient | Context::Date)
    }

    fn name(self) -> &'static str {
        match self {
            Context::Money => "money",
            Context::Recipient => "recipient",
            Context::Date => "date",
            Context::Wording => "wording",
            Context::Tone => "tone",
        }
    }
}

/// One check of one context.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Check {
    pub context: Context,
    pub kind: CheckKind,
    /// A skipped check never runs. A crew with one cannot activate.
    pub skipped: bool,
}

/// One handoff, with a short plain label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Handoff {
    pub from: Party,
    pub to: Party,
    pub label: String,
}

/// A tool the Ask role may hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AskTool {
    ReadNotes,
    ReadSchedule,
    ReadReceipts,
    SendMessage,
    WriteReceipt,
}

impl AskTool {
    /// True when the tool changes anything outside the conversation (BR-015).
    pub fn writes(self) -> bool {
        matches!(self, AskTool::SendMessage | AskTool::WriteReceipt)
    }
}

/// Why a candidate crew cannot activate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// No check at all.
    NoChecks,
    /// A declared context has no check that runs.
    Unchecked(Context),
    /// A check is marked skipped.
    Skipped(Context),
    /// An exact-fact context is checked only by AI.
    AiOnly(Context),
    /// A handoff reaches the outbox from someone other than the Validator.
    OutboxNotFromValidator(Party),
    /// There is no Worker to Validator handoff.
    NoValidatorStep,
    /// The Ask role holds a tool that can write.
    AskCanWrite(AskTool),
}

impl Problem {
    /// A plain English sentence for the person who reads the crew report.
    pub fn reason(&self) -> String {
        match self {
            Problem::NoChecks => "The crew has no checks.".to_string(),
            Problem::Unchecked(c) => format!("Nothing checks the {}.", c.name()),
            Problem::Skipped(c) => format!("The {} check is skipped.", c.name()),
            Problem::AiOnly(c) => format!("The {} needs a code check, not only AI.", c.name()),
            Problem::OutboxNotFromValidator(_) => {
                "Only the Validator may pass a draft to the outbox.".to_string()
            }
            Problem::NoValidatorStep => "Drafts never go to the Validator.".to_string(),
            Problem::AskCanWrite(_) => "The Ask role must only read.".to_string(),
        }
    }
}

/// A crew proposal. Nothing runs from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub contexts: Vec<Context>,
    pub handoffs: Vec<Handoff>,
    pub checks: Vec<Check>,
    pub ask_tools: Vec<AskTool>,
}

fn handoff(from: Party, to: Party, label: &str) -> Handoff {
    Handoff {
        from,
        to,
        label: label.to_string(),
    }
}

impl Candidate {
    /// The standard proposal for these contexts (SEQ-AG-04): exact-fact contexts get a code
    /// check, wording and tone get an AI check, and Ask can only read.
    pub fn propose(contexts: &[Context]) -> Candidate {
        use CrewRole::{Ask, Operator, Validator, Worker};
        use Party::{Outbox, Owner, Role};
        Candidate {
            contexts: contexts.to_vec(),
            handoffs: vec![
                handoff(Role(Operator), Role(Worker), "draft the reminder"),
                handoff(Role(Worker), Role(Validator), "check this draft"),
                handoff(Role(Validator), Outbox, "stage with the undo window"),
                handoff(
                    Role(Validator),
                    Role(Worker),
                    "broken rules, write it again",
                ),
                handoff(Role(Validator), Owner, "failed twice, owner decides"),
                handoff(Owner, Role(Ask), "owner question"),
            ],
            checks: contexts
                .iter()
                .map(|&context| Check {
                    context,
                    kind: if context.needs_code() {
                        CheckKind::Code
                    } else {
                        CheckKind::Ai
                    },
                    skipped: false,
                })
                .collect(),
            ask_tools: vec![
                AskTool::ReadNotes,
                AskTool::ReadSchedule,
                AskTool::ReadReceipts,
            ],
        }
    }

    /// Every reason this crew may not run. Empty means it can activate.
    pub fn problems(&self) -> Vec<Problem> {
        let mut bad = Vec::new();
        if self.checks.is_empty() {
            bad.push(Problem::NoChecks);
        }
        for &c in &self.contexts {
            let mine: Vec<&Check> = self.checks.iter().filter(|k| k.context == c).collect();
            if mine.is_empty() {
                bad.push(Problem::Unchecked(c));
            }
            if mine.iter().any(|k| k.skipped) {
                bad.push(Problem::Skipped(c));
            }
            if c.needs_code()
                && !mine.is_empty()
                && !mine.iter().any(|k| k.kind == CheckKind::Code && !k.skipped)
            {
                bad.push(Problem::AiOnly(c));
            }
        }
        for h in &self.handoffs {
            if h.to == Party::Outbox && h.from != Party::Role(CrewRole::Validator) {
                bad.push(Problem::OutboxNotFromValidator(h.from));
            }
        }
        let worker_to_validator = self.handoffs.iter().any(|h| {
            h.from == Party::Role(CrewRole::Worker) && h.to == Party::Role(CrewRole::Validator)
        });
        if !worker_to_validator {
            bad.push(Problem::NoValidatorStep);
        }
        for &t in self.ask_tools.iter().filter(|t| t.writes()) {
            bad.push(Problem::AskCanWrite(t));
        }
        bad
    }

    /// Turn the proposal into a crew that can run, or say why not.
    pub fn activate(self) -> Result<ActiveCrew, Vec<Problem>> {
        let bad = self.problems();
        if bad.is_empty() {
            Ok(ActiveCrew {
                contexts: self.contexts,
                handoffs: self.handoffs,
                checks: self.checks,
                ask_tools: self.ask_tools,
            })
        } else {
            Err(bad)
        }
    }
}

/// What the AI check says about one text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiVerdict {
    Pass,
    Fail,
    /// The model is not sure. This counts as a failure.
    Unsure,
}

/// A model that reviews wording or tone. Tests use a fixed fake.
pub trait AiCheck {
    fn review(&self, context: Context, text: &str) -> AiVerdict;
}

/// The Worker writes a draft. `broken` holds the rule ids the Validator named after a failure.
pub trait Worker {
    fn draft(&mut self, attempt: u8, broken: &[String]) -> String;
}

/// Most drafts a run may try. The second failure holds the run for the owner.
pub const MAX_DRAFTS: u8 = 2;

/// How a run ended.
#[derive(Debug)]
pub enum Outcome {
    /// A draft passed and sits in the outbox with its undo window.
    Staged { attempts: u8 },
    /// Two drafts failed. Nothing was staged. The owner decides.
    HeldForOwner {
        attempts: u8,
        last_codes: Vec<String>,
    },
    /// The ledger or the privacy gate refused. Nothing was staged.
    Stopped(GateError),
}

/// What the Ask role was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AskRequest {
    Question(String),
    Act(String),
}

/// The Ask role's answer to the routing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AskReply {
    /// The question goes to the read-only tools.
    ReadOnly(Vec<AskTool>),
    /// Ask never acts. Plain reasons in both languages.
    Refused { en: &'static str, id: &'static str },
}

/// A crew that passed [`Candidate::activate`]. Its fields are private, so the only way to hold
/// one is to have passed every check.
#[derive(Debug)]
pub struct ActiveCrew {
    contexts: Vec<Context>,
    handoffs: Vec<Handoff>,
    checks: Vec<Check>,
    ask_tools: Vec<AskTool>,
}

impl ActiveCrew {
    pub fn handoffs(&self) -> &[Handoff] {
        &self.handoffs
    }

    pub fn contexts(&self) -> &[Context] {
        &self.contexts
    }

    /// Run one draft job: Worker, then the Validator and AI checks through the gate, then the
    /// outbox. The code Validator runs on every draft whatever the checks say (BR-012).
    #[allow(clippy::too_many_arguments)]
    pub fn run<S: Store>(
        &self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        outbox: &mut Outbox,
        facts: &Facts,
        ai: &dyn AiCheck,
        worker: &mut dyn Worker,
        at: &str,
        run_id: &str,
    ) -> Outcome {
        let ai_contexts: Vec<Context> = self
            .checks
            .iter()
            .filter(|c| c.kind == CheckKind::Ai)
            .map(|c| c.context)
            .collect();
        let ai_check = |text: &str| -> Vec<String> {
            ai_contexts
                .iter()
                .filter_map(|&c| match ai.review(c, text) {
                    AiVerdict::Pass => None,
                    AiVerdict::Fail => Some(format!("AI_{}", c.name().to_uppercase())),
                    AiVerdict::Unsure => Some(format!("AI_UNSURE_{}", c.name().to_uppercase())),
                })
                .collect()
        };
        let mut gate = Gate::new(facts);
        gate.extra.push(&ai_check);
        let mut broken: Vec<String> = Vec::new();
        for attempt in 1..=MAX_DRAFTS {
            let text = worker.draft(attempt, &broken);
            match gate.check(ledger, scanner, at, run_id, &text) {
                Ok(()) => {
                    return match outbox.stage(ledger, scanner, at, run_id, &text) {
                        Ok(()) => Outcome::Staged { attempts: attempt },
                        Err(e) => Outcome::Stopped(e),
                    }
                }
                Err(GateError::Failed(codes)) => broken = codes,
                Err(e) => return Outcome::Stopped(e),
            }
        }
        Outcome::HeldForOwner {
            attempts: MAX_DRAFTS,
            last_codes: broken,
        }
    }

    /// Route an owner request to Ask. A question reads. A request to act is refused.
    pub fn ask(&self, req: &AskRequest) -> AskReply {
        match req {
            AskRequest::Question(_) => AskReply::ReadOnly(self.ask_tools.clone()),
            AskRequest::Act(_) => AskReply::Refused {
                en: "Ask only answers questions. To change something, use the normal steps.",
                id: "Ask hanya menjawab pertanyaan. Untuk mengubah sesuatu, pakai langkah yang biasa.",
            },
        }
    }
}

fn choice(label: &str, recommended: bool) -> Choice {
    Choice {
        label: label.to_string(),
        recommended,
    }
}

/// The P2 card for a draft that failed twice. Default: skip it for this run.
pub fn failed_twice_card(lang: Lang) -> P2Template {
    match lang {
        Lang::English => P2Template {
            name: "draft_failed_twice".to_string(),
            question: "The draft failed its checks twice. Skip it this time?".to_string(),
            choices: vec![
                choice("Skip it", true),
                choice("I will write it myself", false),
                choice("Explain first", false),
            ],
            reason: "Two drafts broke a safety rule, so Reeve will not send either.".to_string(),
            impact: "If you skip it, no message goes out for this one. If you write it yourself, it is checked again before it can go.".to_string(),
            risk: "Skipping only costs a missed reminder. Nothing wrong is sent.".to_string(),
            cost: "Rp0. This is practice mode, nothing really goes out.".to_string(),
            explain_first: "Reeve wrote a draft and checked it. It failed, Reeve tried once more, and it failed again. Reeve stops here so a wrong message cannot reach anyone.".to_string(),
            on_silence: OnSilence::Skip,
            silence_after: "The message is skipped for this run at 18:00 today".to_string(),
            undo: Undo::No,
        },
        Lang::Indonesian => P2Template {
            name: "draft_failed_twice".to_string(),
            question: "Draf gagal diperiksa dua kali. Lewati kali ini?".to_string(),
            choices: vec![
                choice("Lewati", true),
                choice("Saya tulis sendiri", false),
                choice("Jelaskan dulu", false),
            ],
            reason: "Dua draf melanggar aturan keamanan, jadi Reeve tidak mengirim keduanya.".to_string(),
            impact: "Jika dilewati, tidak ada pesan yang terkirim untuk yang ini. Jika Anda tulis sendiri, pesan diperiksa lagi sebelum bisa terkirim.".to_string(),
            risk: "Melewati hanya berarti satu pengingat terlewat. Tidak ada pesan salah yang terkirim.".to_string(),
            cost: "Rp0. Ini mode latihan, tidak ada yang benar-benar terkirim.".to_string(),
            explain_first: "Reeve menulis draf lalu memeriksanya. Hasilnya gagal, Reeve mencoba sekali lagi, dan gagal lagi. Reeve berhenti di sini agar pesan yang salah tidak sampai ke siapa pun.".to_string(),
            on_silence: OnSilence::Skip,
            silence_after: "Pesan dilewati untuk putaran ini pada pukul 18.00 hari ini".to_string(),
            undo: Undo::No,
        },
    }
}

/// Problems with the failed-twice card in this language. Empty means valid.
pub fn check_failed_twice_card(t: &P2Template, lang: Lang) -> Vec<String> {
    let mut bad = check_p2(t);
    let explain = match lang {
        Lang::English => "Explain first",
        Lang::Indonesian => "Jelaskan dulu",
    };
    if !t.choices.iter().any(|c| c.label == explain) {
        bad.push("the card must offer explain first".to_string());
    }
    if t.choices
        .iter()
        .any(|c| c.recommended && c.label == explain)
    {
        bad.push("explain first must never be the recommendation".to_string());
    }
    if t.on_silence != OnSilence::Skip {
        bad.push("silence must skip the draft, never send it".to_string());
    }
    bad
}
