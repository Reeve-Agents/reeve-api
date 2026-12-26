//! The running program (T-PL-955): the folder, the clock and the desks, in one place.
//!
//! **Order of every step:** the receipt is written first, then the step happens, then the state
//! is saved. A card is saved before its yes is carried out. So a program that ends anywhere finds
//! either the finished step or the open question, never a message nobody asked for.
//!
//! When a write fails the step does not count: the desks are built again from the last saved
//! state and the receipts, and nothing starts or leaves until a write works again.

use crate::api::{ErrorCode, From, Mode, Tongue};
use crate::chat::{Channel, MockChat};
use crate::leaving::{Back, Looked};
use crate::names::is_own_word;
use crate::parts::{Place, When, OWNER, PAGE};
use crate::plan::{Both, Item, Person, Plan, World};
use crate::plan_check::SUITE;
use crate::reopen::Reply;
use crate::state::{Automation, Closed, Line, No, State};
use crate::tell::Proposer;
use crate::words::{both, lang, moment, pick, start_of};
use crate::workspace::{Broken, Found, Notice, OpenError, Receipts, Workspace};
use reeve_api::requests::wib_timestamp;
use reeve_control::dispatch::{dispatch_due_in_scope, DispatchReport, Held, Outcome};
use reeve_control::global_pause::{pause_state, PauseState};
use reeve_control::inbound_day::Day;
use reeve_control::inbound_gate::{InboundGate, RateLimit};
use reeve_control::limits::Level;
use reeve_control::outbox::{
    class_name, Ended, IdempotencyKey, ItemStatus, KeyParts, OutboxError, OutboxItem,
};
use reeve_control::outbox_gate::{Answer, DeskError, Submit, Submitted};
use reeve_control::run_start::{self, RunStarter, Tick, WorkflowRecord, WorkflowState};
use reeve_control::saved_work::{bring_back, SavedWork};
use reeve_control::schedule::wib_day;
use reeve_control::send_record::{send_trail, SendState};
use reeve_control::unknown_answer::UnknownDesk;
use reeve_control::workflow_scope::{book_at_start, RunPlan, ScopeBook};
use reeve_receipts::{
    append_checked, Body, GuardError, Ledger, LifecycleBody, LifecycleEvent, PiiScanner,
};
use reeve_verify::{decisions_for, Gate, GateError, OwnerDecision};
use reeve_workflow::triggers::Trigger;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const CHAT_SOURCE: &str = "mock-chat";
/// An open card is declined after this time.
pub const ANSWER_SECS: u64 = 24 * 3_600;
/// More than this between two looks is a time in which Reeve did not run (the same as for the
/// question of who has paid).
const AWAY_SECS: u64 = crate::who_paid::WAS_AWAY;
/// The time of the last look is kept at most this often, so the disk is not written each second.
const LOOK_EVERY_SECS: u64 = 60;
const DAY: u64 = 86_400;
/// How far ahead the next run is looked for: a due day comes every month.
const LOOK_AHEAD_DAYS: u64 = 62;
const MAX_LINES: usize = 200;
const MAX_CLOSED: usize = 50;

/// Reads the time as Unix seconds. `None`: no clock, and then nothing happens.
pub type Clock = Box<dyn Fn() -> Option<u64> + Send>;

/// How the program is started.
pub struct Options {
    /// Only counts for a new folder: a workspace keeps the clock it was made with.
    pub practice: bool,
    pub clock: Clock,
    pub proposer: Box<dyn Proposer + Send>,
    /// [`crate::owner_code::ROUNDS`], or fewer in tests.
    pub rounds: u32,
    /// By which way messages to customers travel.
    pub channel: Channel,
}

pub struct Core {
    pub(crate) workspace: Workspace,
    pub(crate) ledger: Option<Ledger<Receipts>>,
    /// As it is on the disk.
    saved: State,
    /// While a press is being answered the last save of its step waits for the answer, so that both
    /// are in one save ([`crate::presses`]).
    hold: bool,
    held: bool,
    /// The press that this call is, to be written down before its first receipt.
    pub(crate) about_to: Option<crate::presses::Doing>,
    /// A press is being done now.
    pub(crate) in_press: bool,
    /// The moment of a press that was cut off, while it is done again.
    pub(crate) back_at: Option<u64>,
    pub(crate) state: State,
    pub(crate) day: Day,
    pub(crate) book: ScopeBook,
    pub(crate) unsure: UnknownDesk,
    pub(crate) starter: RunStarter,
    pub(crate) chat: MockChat,
    /// The practice page.
    pub(crate) page: MockChat,
    pub(crate) scanner: PiiScanner,
    pub(crate) proposer: Box<dyn Proposer + Send>,
    pub(crate) rounds: u32,
    pub(crate) channel: Channel,
    clock: Clock,
    /// Why nothing may be written, for good.
    pub(crate) broken: Option<Both>,
    /// A write failed. Nothing happens until one works.
    trouble: bool,
    /// What failed first, for the reason of every refusal while it lasts.
    trouble_why: Option<String>,
    pub(crate) notices: Vec<Both>,
    /// How many receipts there were when the runs were last counted.
    pub(crate) settled_at: usize,
    pub(crate) lock: crate::lock::Lock,
    /// The last look at the clock that did something, by the real clock.
    pub(crate) looked: Option<u64>,
    /// When the marker of a Reeve that took over was last looked at (real time, not kept).
    pub(crate) marker_looked: u64,
    /// How many receipts there were when the money steps were last counted (T-VF-971).
    pub(crate) money_len: usize,
    /// A mail server on this computer for the texts by email (T-CN-751). None: the practice file.
    pub(crate) mail_server: Option<String>,
    /// The slow codes of addresses worked out in this run (T-PL-969). Never written.
    pub(crate) stop_codes: std::sync::Arc<crate::erase_codes::StopCodes>,
    /// The slow codes were looked at once in this run.
    pub(crate) stop_warm: bool,
}

fn random<const N: usize>() -> Result<[u8; N], OpenError> {
    let mut bytes = [0u8; N];
    getrandom::getrandom(&mut bytes)
        .map_err(|e| OpenError::Folder(std::io::Error::other(e.to_string())))?;
    Ok(bytes)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn why_broken(why: Broken) -> Both {
    match why {
        Broken::Receipts => Both::new(
            "Reeve has stopped: its receipts were changed or damaged. You can read everything, nothing is sent.",
            "Reeve berhenti: catatannya berubah atau rusak. Semua bisa dibaca, tidak ada yang dikirim.",
        ),
        Broken::ReceiptsMissing => Both::new(
            "Reeve has stopped: some of its receipts are missing. You can read everything, nothing is sent.",
            "Reeve berhenti: sebagian catatannya hilang. Semua bisa dibaca, tidak ada yang dikirim.",
        ),
        Broken::State => Both::new(
            "Reeve has stopped: it has receipts, but its own memory cannot be read. Nothing is sent.",
            "Reeve berhenti: catatannya ada, tetapi ingatannya tidak bisa dibaca. Tidak ada yang dikirim.",
        ),
    }
}

/// A text for the page that says what the page may not say: right before it leaves, too.
fn claims_on_the_page(plan: &Plan, text: &str) -> bool {
    plan.parts.place == Place::Page && !crate::claims::public(text).is_empty()
}

/// The name of the line about a run that did not happen on its day.
fn missed_line(automation: &str, at: u64) -> String {
    format!("missed:{automation}:{at}")
}

/// After this many days nobody is asked about a run that was missed.
const LATE_DAYS: u64 = 7;

/// A run was missed. Is this message still one to ask about, or is it over? For the page only the
/// last one counts: nobody waits for two posts of one kind.
fn still_worth_asking(plan: &Plan, at: u64, item: &Item, now: u64, last: bool) -> bool {
    plan.parts.place != Place::Inbox
        && now < at + LATE_DAYS * DAY
        && (last || plan.parts.place == Place::Chat)
        && !crate::leaving::date_over_at(plan, at, item.about.first().map(String::as_str), now)
}

/// Words about money that is owed or paid. Beside one word of a name, a post says who owes.
fn about_debt(text: &str) -> bool {
    const WHOLE: &str = "owe owes owed owing debt debts unpaid overdue arrears pay pays paid \
        payment payments bill bills invoice invoices due deposit installment installments tempo \
        denda kasbon";
    // Also inside a longer word: "membayar", "hutang", "nunggak", "tagihan".
    const STEMS: [&str; 6] = ["bayar", "utang", "unggak", "tagih", "lunas", "cicil"];
    let text = text.to_lowercase();
    let mut words = text.split(|c: char| !c.is_alphanumeric());
    words.any(|word| {
        WHOLE.split_whitespace().any(|w| w == word) || STEMS.iter().any(|s| word.contains(s))
    })
}

impl Core {
    pub fn open(folder: &Path, options: Options) -> Result<Core, OpenError> {
        let Found {
            workspace,
            ledger,
            state,
            notices,
        } = Workspace::open::<State>(folder)?;
        let chat = MockChat::open_as(folder, options.channel.id).map_err(OpenError::Folder)?;
        let page = MockChat::open_page(folder).map_err(OpenError::Folder)?;
        let (ledger, broken) = match ledger {
            Ok(ledger) => (Some(ledger), None),
            Err(why) => (None, Some(why_broken(why))),
        };
        let first = state.is_none();
        let list_is_right = ledger.is_some()
            && !first
            && !notices.iter().any(|n| matches!(n, Notice::PreviousState));
        let state = match state {
            Some(state) => state,
            None => {
                let mut fresh = State {
                    chat_key: hex(&random::<32>()?),
                    practice: options.practice.then_some(0),
                    channel: crate::channel::kept(options.channel.id),
                    ..State::default()
                };
                // A new workspace has had no step of money: it counts from nothing, so that a stop
                // right after the first receipt is noticed. Only an old one is "not counted yet".
                fresh.bills.steps = Some(0);
                fresh.pay.steps = Some(0);
                fresh.month.steps = Some(0);
                fresh.promises.steps = Some(0);
                fresh
            }
        };
        let notices = notices
            .into_iter()
            .map(|n| match n {
                Notice::HalfReceipt => Both::new(
                    "The last receipt was cut off when the program ended. It was set aside; nothing had followed from it.",
                    "Catatan terakhir terpotong saat program berhenti. Catatan itu disisihkan; belum ada yang terjadi karenanya.",
                ),
                Notice::PreviousState => Both::new(
                    "Reeve's memory could not be read, so it uses the one before it. Please check your people list and automations.",
                    "Ingatan Reeve tidak bisa dibaca, jadi dipakai yang sebelumnya. Mohon periksa daftar orang dan otomatisasi Anda.",
                ),
            })
            .collect();
        let mut core = Core {
            workspace,
            ledger,
            saved: state.clone(),
            hold: false,
            held: false,
            about_to: None,
            in_press: false,
            back_at: None,
            state,
            day: Day::default(),
            book: ScopeBook::new(),
            unsure: UnknownDesk::new(),
            starter: RunStarter::new(),
            chat,
            page,
            scanner: PiiScanner::new(Vec::<String>::new()),
            proposer: options.proposer,
            rounds: options.rounds,
            channel: options.channel,
            clock: options.clock,
            broken,
            trouble: false,
            trouble_why: None,
            notices,
            settled_at: 0,
            lock: Default::default(),
            looked: None,
            marker_looked: 0,
            money_len: 0,
            mail_server: None,
            stop_codes: Default::default(),
            stop_warm: false,
        };
        // The receipts need a state beside them from the first one on.
        if first && core.ledger.is_some() {
            core.write_state().map_err(OpenError::Folder)?;
        }
        core.tidy_book(list_is_right);
        if let Err(no) = core.build_desks() {
            core.trouble = true;
            core.trouble_why = no.why.as_deref().map(String::from);
        }
        // What was said yes to is kept as it was (the pay of a month). Only what is new is saved.
        if core.broken.is_none() && !core.trouble {
            core.keep_approved_months();
            core.keep_paid_marks();
            if let Err(no) = core.save() {
                core.fall_back(&no);
            }
            core.finish_what_was_cut_off();
        }
        Ok(core)
    }

    // ---- time ----

    pub(crate) fn real_now(&self) -> Option<u64> {
        (self.clock)()
    }

    /// The time Reeve lives in: the real one, or ahead of it in a practice workspace.
    pub fn now(&self) -> Option<u64> {
        if self.back_at.is_some() {
            return self.back_at;
        }
        Some(self.real_now()? + self.state.practice.unwrap_or(0))
    }

    pub fn has_practice_clock(&self) -> bool {
        self.state.practice.is_some()
    }

    pub fn mode(&self) -> Mode {
        if self.broken.is_some() || self.trouble {
            return Mode::Stopped;
        }
        if self.state.setup.is_none() {
            return Mode::Setup;
        }
        if self.paused() {
            return Mode::Paused;
        }
        Mode::Running
    }

    pub(crate) fn paused(&self) -> bool {
        let state = self.ledger.as_ref().map(pause_state);
        !matches!(state, Some(PauseState::Running))
    }

    pub(crate) fn language(&self) -> Tongue {
        self.state.setup.as_ref().map_or(Tongue::Id, |s| s.language)
    }

    // ---- saving, and starting again from what is saved ----

    pub(crate) fn write_state(&mut self) -> std::io::Result<()> {
        let known = self.ledger.as_ref().map_or(&[][..], |l| l.store().known());
        self.workspace.save(&self.state, known)?;
        self.saved = self.state.clone();
        Ok(())
    }

    /// Saves when something changed. After an error nothing of it counts.
    pub(crate) fn save(&mut self) -> Result<(), No> {
        self.state.work = SavedWork::of(&self.day);
        self.state.scopes = Some(self.book.saved_text());
        if self.state == self.saved {
            return Ok(());
        }
        self.state.revision += 1;
        self.write_state().map_err(|e| No::stopped_by(&e))
    }

    fn save_or_hold(&mut self) -> Result<(), No> {
        if !self.hold {
            return self.save();
        }
        self.state.work = SavedWork::of(&self.day);
        self.state.scopes = Some(self.book.saved_text());
        if self.state != self.saved {
            self.state.revision += 1;
            self.held = true;
        }
        Ok(())
    }

    pub(crate) fn hold_the_save(&mut self) {
        self.hold = true;
    }

    /// Writes what waited, now with the press and its answer beside it.
    pub(crate) fn save_what_was_held(&mut self, changed: bool) -> Result<(), No> {
        let wait = std::mem::take(&mut self.held) || changed;
        self.hold = false;
        if !wait || self.state == self.saved {
            return Ok(());
        }
        self.write_state().map_err(|e| {
            let no = No::stopped_by(&e);
            self.fall_back(&no);
            no
        })
    }

    /// A call that ended in the middle (a panic) may have left its step without its save. The step
    /// itself was whole and its receipts are written, so it is saved like any other.
    pub(crate) fn let_go_of_a_held_save(&mut self) {
        let _ = self.save_what_was_held(false);
    }

    /// The desks as the saved state and the receipts have them.
    fn build_desks(&mut self) -> Result<(), No> {
        self.state = self.saved.clone();
        self.know_names();
        let now = self.now();
        let Some(ledger) = self.ledger.as_mut() else {
            return Ok(());
        };
        let mut gate = InboundGate::new();
        gate.register(
            CHAT_SOURCE,
            self.state.chat_key.as_bytes(),
            &["message"],
            RateLimit::new(1_000, 1),
        )
        .map_err(|e| No::stopped_by(&e))?;
        let back = bring_back(&self.state.work, gate, ledger, &self.scanner, now)
            .map_err(|e| No::stopped_by(&e))?;
        self.day = back.day;
        for p in self.state.people.iter().chain(&self.state.gone) {
            self.day.know_sender(CHAT_SOURCE, &p.alias, &p.alias);
        }
        self.unsure = UnknownDesk::new();
        for key in &back.unsure {
            // Already answered ones are refused here, and that is right.
            let _ = self.unsure.raise(&self.day.outbox, ledger, key);
        }
        self.book = book_at_start(self.state.scopes.as_deref()).book;
        self.starter = RunStarter::new();
        self.settled_at = 0;
        for (key, _) in back.left_out {
            self.tell_once(
                now.unwrap_or_default(),
                format!("left-out:{}", key.as_str()),
                Both::new(
                    "A waiting message did not fit its receipt after the restart. It was not sent.",
                    "Pesan yang menunggu tidak cocok dengan catatannya setelah mulai ulang. Pesan itu tidak dikirim.",
                ),
            );
        }
        self.stop_what_was_stopped();
        self.wait_for_the_morning();
        match now {
            Some(now) => self.finish_cut_off(now),
            None => Ok(()),
        }
    }

    /// The owner stopped it, and the program ended before that was saved. The receipts win: it sends
    /// nothing any more, so it may not be shown as on.
    fn stop_what_was_stopped(&mut self) {
        let Some(ledger) = &self.ledger else { return };
        let known = ledger.store().known();
        for a in &mut self.state.automations {
            let last = a.runs().map(|v| decisions_for(known, &v.hash));
            if let Some(Some((_, OwnerDecision::Declined))) = last.map(|mut all| all.pop()) {
                a.stopped = true;
            }
        }
    }

    pub(crate) fn know_names(&mut self) {
        let names = self.state.people.iter().chain(&self.state.gone);
        let names = names.flat_map(|p| {
            let address = [p.phone.as_deref(), p.email.as_deref()];
            std::iter::once(p.name.as_str()).chain(address.into_iter().flatten())
        });
        let names = names.chain(self.state.lists.names.iter().map(String::as_str));
        // One that looks like a word of the receipts would stop every receipt. It is refused when
        // it is added; a list from before that rule may still have one.
        self.scanner = PiiScanner::new(names.filter(|name| !is_own_word(name)));
    }

    /// The refusal while a write that failed has not worked again: it says what failed first.
    fn still_stopped(&self) -> No {
        let first = self.trouble_why.as_deref().unwrap_or("unknown");
        No::stopped_for(format!("still stopped after {first}"))
    }

    /// Something could not be written: forget the step and wait.
    pub(crate) fn fall_back(&mut self, why: &No) {
        self.trouble = true;
        self.trouble_why = why.why.as_deref().map(String::from);
        self.state = self.saved.clone();
        self.held = false;
        self.settled_at = 0;
    }

    /// After a write that failed: when it works again, the press that was cut off by it is finished.
    pub(crate) fn up_again(&mut self) {
        if self.trouble && self.broken.is_none() && self.recover() {
            self.finish_what_was_cut_off();
        }
    }

    /// A step that cannot be done again as it was is let go: what is saved counts.
    pub(crate) fn let_go_of_the_step(&mut self) {
        if self.ledger.as_ref().is_none_or(Ledger::is_paused) {
            return;
        }
        self.trouble = false;
        self.trouble_why = None;
        let done = self.build_desks().and_then(|()| {
            self.state.doing = None;
            self.write_state().map_err(|e| No::stopped_by(&e))
        });
        if let Err(no) = done {
            self.fall_back(&no);
        }
    }

    /// Tries to write again. True when all is well.
    fn recover(&mut self) -> bool {
        let Some(ledger) = self.ledger.as_mut() else {
            return false;
        };
        if ledger.is_paused() && ledger.resume().is_err() {
            return false;
        }
        self.state = self.saved.clone();
        if self.write_state().is_err() || self.build_desks().is_err() {
            return false;
        }
        self.trouble = false;
        true
    }

    /// One change by the owner or a customer: done and saved, or refused with the reason.
    pub fn change<T>(
        &mut self,
        step: impl FnOnce(&mut Core, u64) -> Result<T, No>,
    ) -> Result<T, No> {
        if let Some(why) = &self.broken {
            return Err(No {
                message: why.clone(),
                ..No::stopped()
            });
        }
        let now = self.now().ok_or_else(|| No::stopped())?;
        if self.trouble && !self.recover() {
            return Err(self.still_stopped());
        }
        self.questions_while_away();
        if let Err(no) = self.follow_the_channel(now).and_then(|()| self.save()) {
            self.fall_back(&no);
            return Err(no);
        }
        if self.state.doing.is_some() && !self.in_press {
            return Err(self.still_stopped());
        }
        // Before the first receipt of the press: the press itself, so that a program that ends in the
        // middle of it can finish it ([`Core::finish_what_was_cut_off`]).
        if let Some(mut press) = self.about_to.take() {
            (press.at, press.receipts) = (now, self.receipts_so_far());
            self.state.doing = Some(press);
            if let Err(e) = self.write_state() {
                let no = No::stopped_by(&e);
                self.fall_back(&no);
                return Err(no);
            }
        }
        let done = step(self, now).and_then(|done| self.settle_months(now).map(|()| done));
        let stopped = matches!(&done, Err(no) if no.code == ErrorCode::Stopped);
        // The reason of the first thing that failed is the one that is kept.
        let failed = match (stopped, done) {
            (true, Err(no)) => no,
            (_, done) => match self.save_or_hold() {
                Ok(()) => return done,
                Err(no) => no,
            },
        };
        self.fall_back(&failed);
        Err(failed)
    }

    // ---- telling the owner ----

    /// The number of the last receipt.
    pub(crate) fn last_receipt(&self) -> Option<u64> {
        let known = self.ledger.as_ref()?.store().known();
        known.len().checked_sub(1).map(|n| n as u64)
    }

    fn push_line(&mut self, line: Line) {
        self.state.lines.push(line);
        let over = self.state.lines.len().saturating_sub(MAX_LINES);
        self.state.lines.drain(..over);
    }

    /// Something that just happened, with the receipt behind it.
    pub(crate) fn tell(&mut self, at: u64, text: Both) {
        let receipt = self.last_receipt();
        self.push_line(Line {
            at,
            text,
            receipt,
            attention: false,
            about: None,
            by_itself: false,
        });
    }

    /// Something that went wrong. The same thing is told once.
    pub(crate) fn tell_once(&mut self, at: u64, about: String, text: Both) {
        if self
            .state
            .lines
            .iter()
            .any(|l| l.about.as_ref() == Some(&about))
        {
            return;
        }
        self.push_line(Line {
            at,
            text,
            receipt: None,
            attention: true,
            about: Some(about),
            by_itself: false,
        });
    }

    pub(crate) fn close(&mut self, closed: Closed) {
        self.state.closed.push(closed);
        let over = self.state.closed.len().saturating_sub(MAX_CLOSED);
        self.state.closed.drain(..over);
    }

    /// Who gets something, inside a sentence.
    pub(crate) fn names(&self, alias: &str) -> Both {
        match alias {
            PAGE => Both::new("your page", "halaman Anda"),
            OWNER => Both::new("you", "Anda"),
            _ => both(|_| self.name_of(alias)),
        }
    }

    /// `name` as the owner reads it. Of somebody who was erased only the code is left in the lists,
    /// and a code is no word for an owner.
    pub(crate) fn no_code(&self, name: String, t: Tongue) -> String {
        match self.state.gone.iter().any(|p| p.erased && p.alias == name) {
            true => pick(t, "Erased person", "Orang yang dihapus").into(),
            false => name,
        }
    }

    pub(crate) fn name_of(&self, alias: &str) -> String {
        let all = self.state.people.iter().chain(&self.state.gone);
        all.into_iter()
            .find(|p| p.alias == alias)
            .map_or_else(|| alias.to_string(), |p| p.name.clone())
    }

    // ---- the clock ----

    /// Looks at the clock and does what is due. Called about once a second, and by the practice
    /// clock at every moment it passes.
    pub fn tick(&mut self) {
        // Seen here too, so that a clock that is set back later does not open it.
        self.is_locked();
        self.questions_while_away();
        self.up_again();
        if self.broken.is_some() || self.trouble {
            return;
        }
        let Some(now) = self.now() else { return };
        if self.state.setup.is_none() {
            return;
        }
        let done = self.work(now).and_then(|()| self.save()).and_then(|()| {
            // A copy that fails never stops Reeve: it is written down, and the day tells of it.
            self.backup_pass(now);
            self.save()
        });
        if let Err(no) = done {
            self.fall_back(&no);
        }
    }

    fn work(&mut self, now: u64) -> Result<(), No> {
        self.note_running();
        // First: what may be lost holds back the messages about it.
        self.look_for_lost_money_steps(now);
        self.settle_months(now)?;
        self.follow_the_channel(now)?;
        self.finish_erasing()?;
        self.write_pending_erased(now)?;
        self.warm_stop_codes();
        self.convert_stop_codes(now)?;
        self.settle_book(now)?;
        self.listen(now)?;
        self.send_due_mail(now)?;
        self.close_unanswered(now)?;
        if self.paused() || self.restore_holds() || self.state.backup.retired {
            return Ok(());
        }
        self.settle_replaced(now)?;
        self.ask_for_better_times(now)?;
        self.back_to_asking(now)?;
        self.back_after_a_while(now);
        self.ask_who_paid(now)?;
        self.start_runs(now)?;
        self.bring_again(now)?;
        self.look_at_answers(now);
        // The cards are on the disk before anything leaves.
        self.save()?;
        self.send(now)?;
        self.settle_runs(now)
    }

    /// The moments an automation was to run at, after `from` and up to `until`, with what each
    /// would send today's list.
    pub(crate) fn moments(&self, plan: &Plan, from: u64, until: u64) -> Vec<(u64, Vec<Item>)> {
        let nothing = BTreeSet::new();
        let world = World {
            people: &self.state.people,
            stock: &self.state.lists.stock,
            pay: &self.state.lists.pay,
            told: self.automation(&plan.id).map_or(&nothing, |a| &a.told),
        };
        let mut out = Vec::new();
        let mut day = start_of(wib_day(from).0);
        while day <= until {
            let at = day + u64::from(plan.parts.minute) * 60;
            if at > from && at <= until {
                let items = plan.run_on(wib_day(at).0, &world);
                if !items.is_empty() {
                    out.push((at, items));
                }
            }
            day += DAY;
        }
        out
    }

    /// When this automation has something to do next.
    pub fn next_run(&self, plan: &Plan, after: u64) -> Option<u64> {
        let until = after + LOOK_AHEAD_DAYS * DAY;
        // Only a run that has something to ask: not one for what was sent or refused already.
        let moments = self.moments(plan, after, until);
        let real = moments
            .into_iter()
            .find(|(_, items)| items.iter().any(|i| !self.handled(plan, i, after)));
        real.map(|(at, _)| at)
    }

    /// The next moment for the day and the proposal. What is low has no day of its own, so this is
    /// when Reeve looks next.
    pub fn next_shown(&self, plan: &Plan, after: u64) -> Option<u64> {
        if !matches!(plan.parts.when, When::Low { .. }) {
            let next = || Some(self.goes_later(plan, self.next_run(plan, after)?));
            return self.waiting_run(plan, after).or_else(next);
        }
        let today = start_of(wib_day(after).0) + u64::from(plan.parts.minute) * 60;
        Some(if today > after { today } else { today + DAY })
    }

    fn start_runs(&mut self, now: u64) -> Result<(), No> {
        for n in 0..self.state.automations.len() {
            let automation = &self.state.automations[n];
            let Some(version) = automation.runs().cloned() else {
                continue;
            };
            // A computer clock that was set back: look again from now on. A run that already
            // started is known from its receipt.
            let looked_until = automation.looked_until;
            let from = looked_until.min(now);
            let Some(plan) = version.plan() else {
                let id = automation.id.clone();
                self.tell_once(
                    now,
                    format!("unreadable:{id}:{}", version.hash),
                    Both::new(
                        "An automation was not started: its approved version cannot be read by this program. Please tell Reeve again what you want.",
                        "Satu otomatisasi tidak dimulai: versi yang disetujui tidak bisa dibaca program ini. Mohon beri tahu Reeve lagi apa yang Anda mau.",
                    ),
                );
                continue;
            };
            let today = start_of(wib_day(now).0);
            let moments = self.moments(&plan, from, now);
            // Moved when the time of day has passed, also when nobody was due: each day is looked
            // at once, and the disk is not written to each second.
            let time = today + u64::from(plan.parts.minute) * 60;
            let last = if time <= now { time } else { time - DAY };
            let moved = last > from || from != looked_until;
            let last_moment = moments.last().map(|(at, _)| *at);
            let mut waits = None;
            for (at, mut items) in moments {
                // What the owner said left, or did not answer, after a restore, is not brought again.
                items.retain(|i| !self.restore_skips(&plan.id, i));
                if items.is_empty() {
                    continue;
                }
                // Nobody else waits for what is for the owner, so the last one still comes.
                let late = plan.parts.place == Place::Inbox && Some(at) == last_moment;
                if at >= today || late {
                    // The last one of all: only today's run can wait.
                    if self.waits_for_who_paid(&plan, at, now) {
                        waits = Some(at);
                        break;
                    }
                    self.who_paid_is_over(n, &plan, at, now);
                    self.start(&plan, &version, at, now, items)?;
                    continue;
                }
                let last = Some(at) == last_moment;
                items.retain(|i| still_worth_asking(&plan, at, i, now, last));
                if items.is_empty() {
                    self.missed(&plan, at, now)?;
                } else {
                    self.start(&plan, &version, at, now, items)?;
                }
                self.tell_missed(&plan, at, now);
            }
            if let Some(at) = waits {
                self.state.automations[n].looked_until = at - 1;
            } else if moved {
                self.state.automations[n].looked_until = now;
            }
            // What the version before it had not finished, also when its own day is behind us.
            self.catch_up(n, &plan, &version, now)?;
        }
        Ok(())
    }

    fn missed(&mut self, plan: &Plan, at: u64, now: u64) -> Result<(), No> {
        // What is low is looked at again today, so no day of it is missed.
        if matches!(plan.parts.when, When::Low { .. }) {
            return Ok(());
        }
        let body = Body::Lifecycle(LifecycleBody {
            at: wib_timestamp(now as i64),
            run_id: format!("tick-{}-{at}", plan.id),
            event: LifecycleEvent::ScheduleSkipped,
            operation_id: None,
            reason: Some("missed".into()),
            receipt_hash: None,
        });
        let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
        append_checked(ledger, &self.scanner, &body).map_err(|e| No::stopped_by(&e))?;
        Ok(())
    }

    /// Which run did not happen on its day, why, and whether the owner is asked about it now.
    fn tell_missed(&mut self, plan: &Plan, at: u64, now: u64) {
        if matches!(plan.parts.when, When::Low { .. }) {
            return;
        }
        let run_id = format!("tick-{}-{at}", plan.id);
        let asked = self.day.approvals.pending();
        let asked = asked.iter().any(|p| p.run_id == run_id);
        let text = both(|t| {
            let then = match asked {
                true => pick(
                    t,
                    "Should it still go? The question is in your decisions.",
                    "Masih mau dikirim? Pertanyaannya ada di keputusan Anda.",
                ),
                false => pick(t, "It is not sent late.", "Ini tidak dikirim menyusul."),
            };
            let name = plan.parts.name.get(lang(t));
            format!("{name}: {} {then}", self.why_missed(at, t))
        });
        self.tell_once(now, missed_line(&plan.id, at), text);
    }

    /// "The run of Monday 1 February, 08:00 did not happen: you had paused Reeve then."
    fn why_missed(&self, at: u64, t: Tongue) -> String {
        let words = match self.was_paused(at) {
            true => pick(
                t,
                "the run of {at} did not happen, because you had paused Reeve then.",
                "jadwal {at} tidak berjalan, karena Reeve sedang Anda jeda saat itu.",
            ),
            false => pick(
                t,
                "the run of {at} did not happen, because Reeve was not running then: the computer was off or asleep, or Reeve was closed.",
                "jadwal {at} tidak berjalan, karena Reeve tidak menyala saat itu: komputernya mati atau tidur, atau Reeve ditutup.",
            ),
        };
        words.replace("{at}", &moment(at, t).text)
    }

    /// For the card of a run that is asked about after its day.
    pub(crate) fn late_run(&self, run: &str, t: Tongue) -> Option<String> {
        let (plan, at) = self.plan_of_run(run)?;
        let about = missed_line(&plan.id, at);
        let told = self.state.lines.iter();
        told.filter_map(|l| l.about.as_ref())
            .find(|a| **a == about)?;
        let words = self.why_missed(at, t);
        let mut letters = words.chars();
        let first = letters.next()?.to_uppercase();
        Some(first.chain(letters).collect())
    }

    /// Whether the owner had paused everything at this moment, as the receipts have it.
    fn was_paused(&self, at: u64) -> bool {
        use reeve_control::global_pause::{REF_PAUSE, RULEBOOK};
        let switched = self.receipts_known().iter().rev().find_map(|e| {
            let text = |k: &str| e.fields().get(k).and_then(|v| v.as_str());
            let on = text("event") == Some("blocked") && text("ref") == Some(REF_PAUSE);
            let off = text("rulebook_id") == Some(RULEBOOK);
            let when = text("at").and_then(crate::views::seconds)?;
            ((on || off) && when <= at).then_some(on)
        });
        switched == Some(true)
    }

    /// Starts one run: a receipt, then one card with every exact text. Doing it twice, after a
    /// program that ended half way, gives the same one card.
    pub(crate) fn start(
        &mut self,
        plan: &Plan,
        version: &crate::state::Version,
        at: u64,
        now: u64,
        items: Vec<Item>,
    ) -> Result<(), No> {
        let run_id = format!("tick-{}-{at}", plan.id);
        // A run that only starts in the night is late for its day: nothing of it goes by itself.
        // Neither does anything of a run whose own day is over.
        let today = start_of(wib_day(now).0);
        // And nothing about money before the owner could say who has paid (T-WF-962).
        let alone = self.hours().open(now) && at >= today && self.may_go_unasked(plan, at, now);
        let level = match alone {
            true => self
                .automation(&plan.id)
                .map_or(Level::Ask, |a| self.level(a)),
            false => Level::Ask,
        };
        let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
        let started = ledger.store().known().iter().any(|e| {
            let is = |k: &str, v: &str| e.fields().get(k).and_then(|x| x.as_str()) == Some(v);
            is("event", "schedule_started") && is("run_id", &run_id)
        });
        if !started {
            let class = class_name(plan.class()).to_string();
            let tick = self
                .starter
                .tick_in_scope(
                    ledger,
                    &self.scanner,
                    &[WorkflowRecord {
                        id: plan.id.clone(),
                        state: WorkflowState::Active,
                        trigger: Trigger::Schedule {
                            interval_minutes: 24 * 60,
                            minute_wib: plan.parts.minute,
                        },
                        approved_hash: version.hash.clone(),
                        stored_version: version.stored.clone(),
                    }],
                    &Tick {
                        workflow_id: plan.id.clone(),
                        at: Some(at),
                    },
                    &plan.parts.name.en,
                    SUITE,
                    (
                        &mut self.book,
                        &RunPlan {
                            workflow_id: plan.id.clone(),
                            version_hash: version.hash.clone(),
                            steps: vec![class],
                            channels: vec![plan.channel().to_string()],
                            recipients: items.iter().map(|i| i.to.clone()).collect(),
                            messages: items.len() as u32,
                            amount: 0,
                            level,
                        },
                    ),
                )
                .map_err(|e| No::stopped_by(&e))?;
            if let run_start::Outcome::Skipped(why) = tick.result.outcome {
                let name = plan.parts.name.clone();
                self.tell_once(
                    now,
                    format!("skipped:{run_id}"),
                    both(|t| {
                        format!(
                            "{} {} ({})",
                            name.get(lang(t)),
                            pick(
                                t,
                                "did not start: this version is not cleared to run. Please approve it again.",
                                "tidak dimulai: versi ini belum boleh berjalan. Mohon setujui lagi."
                            ),
                            why.code()
                        )
                    }),
                );
                return Ok(());
            }
            // What goes to the owner or the page says what waits for them, not that it "started".
            let line = match plan.parts.place {
                Place::Chat => Both {
                    en: format!("{} started", plan.parts.name.en),
                    id: format!("{} dimulai", plan.parts.name.id),
                },
                Place::Inbox => Both {
                    en: format!("{}: a note waits for you", plan.parts.name.en),
                    id: format!("{}: ada catatan menunggu Anda", plan.parts.name.id),
                },
                Place::Page => Both {
                    en: format!("{}: a post waits for your yes", plan.parts.name.en),
                    id: format!(
                        "{}: ada unggahan menunggu persetujuan Anda",
                        plan.parts.name.id
                    ),
                },
            };
            self.tell(if at < today { now } else { at }, line);
        }
        let mut going = Vec::new();
        for mut item in items {
            // What is checked and shown is the whole text, also what a new address gets with it.
            item.text = self.as_it_goes(&item.to, &item.text, plan.language);
            if self.passes(plan, &run_id, now, &item)? {
                going.push(item);
            }
        }
        let many = going.len();
        for item in going {
            if plan.parts.place == Place::Inbox {
                self.bring(plan, &run_id, now, item)?;
            } else {
                // Reeve sends the usual ones by itself, once the owner has said so.
                let unusual = (level > Level::Ask)
                    .then(|| self.unusual(plan, &item, many))
                    .flatten();
                let to = (item.to.clone(), item.amounts.clone());
                let how = (level, unusual.is_some());
                if self.ask_to_send(plan, version, &run_id, now, item, how)? {
                    let who = crate::trust::Who::Automation(plan.id.clone());
                    self.note_message(&who, &run_id, to, unusual, now);
                }
            }
        }
        Ok(())
    }

    /// The checks every text passes before anyone sees it, with a receipt. A text that does not
    /// pass, or that is for somebody who wrote STOP, is told and dropped.
    pub(crate) fn passes(
        &mut self,
        plan: &Plan,
        run_id: &str,
        now: u64,
        item: &Item,
    ) -> Result<bool, No> {
        let name = self.names(&item.to);
        // Words that only may mean stop: the card opens, and the sending gate holds the message
        // until the owner has said what they meant.
        if self.has_stopped(&item.to, now) {
            self.tell_once(
                now,
                format!("stopped:{run_id}:{}", item.to),
                Both {
                    en: format!("{} gets no reminder: they wrote STOP.", name.en),
                    id: format!("{} tidak menerima pengingat: mereka menulis STOP.", name.id),
                },
            );
            return Ok(false);
        }
        let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
        let facts = plan.facts(&item.amounts);
        let at = wib_timestamp(now as i64);
        let mut gate = Gate::new(&facts);
        gate.rules = plan.rules();
        match gate.check(ledger, &self.scanner, &at, run_id, &item.text) {
            Ok(())
                if !self.names_somebody(plan, &item.text)
                    && !claims_on_the_page(plan, &item.text) =>
            {
                return Ok(true)
            }
            // Held for the owner: the same text was refused before, by a program that ended there.
            Ok(()) | Err(GateError::Failed(_) | GateError::HeldForOwner) => {}
            Err(GateError::Guard(GuardError::RawPii(_))) => {
                self.name_in_the_way(&item.to, now);
                return Ok(false);
            }
            Err(e) => return Err(No::stopped_by(&e)),
        }
        self.tell_once(
            now,
            format!("refused:{run_id}:{}", item.to),
            Both {
                en: format!(
                    "The message for {} did not pass the check, so it is not used.",
                    name.en
                ),
                id: format!(
                    "Pesan untuk {} tidak lolos pemeriksaan, jadi tidak dipakai.",
                    name.id
                ),
            },
        );
        Ok(false)
    }

    /// A receipt about this person was refused because it would hold a name. Only their message
    /// stops, and the owner hears whose it is.
    fn name_in_the_way(&mut self, alias: &str, now: u64) {
        let name = self.names(alias);
        self.tell_once(
            now,
            format!("name:{alias}"),
            Both {
                en: format!("The message to {} stopped: a name on your lists looks like a word in Reeve's own records. Please write that name out in full. The others go on.", name.en),
                id: format!("Pesan ke {} berhenti: ada nama di daftar Anda yang mirip kata di catatan Reeve. Mohon tulis nama itu lengkap. Yang lain tetap jalan.", name.id),
            },
        );
    }

    /// A public text with the name of somebody on a list in it: a whole name, or one word of a
    /// name beside words about money that is owed or paid.
    pub(crate) fn names_somebody(&self, plan: &Plan, text: &str) -> bool {
        plan.parts.place == Place::Page
            && (!self.scanner.scan_str(text).is_empty()
                // Looked for in the owner's own words only: a day that is filled in may be "May".
                || about_debt(plan.message()) && self.name_word_in(plan.message()).is_some())
    }

    /// One word of a name alone may well be an ordinary word, as in "roti sari kelapa". The owner
    /// is told, and decides: a post always asks.
    pub(crate) fn may_mean_somebody(&self, plan: &Plan, t: Tongue) -> Option<String> {
        if plan.parts.place != Place::Page {
            return None;
        }
        let word = self.name_word_in(plan.message())?;
        let says = pick(
            t,
            "{word} is also somebody on your list. Is this about them?",
            "{word} juga nama di daftar Anda. Apakah ini tentang mereka?",
        );
        Some(says.replace("{word}", &word))
    }

    /// The plan of the automation this run is of.
    pub(crate) fn plan_of_run(&self, run: &str) -> Option<(Plan, u64)> {
        self.state.automations.iter().find_map(|a| {
            let at = run.strip_prefix(&format!("tick-{}-", a.id))?;
            Some((a.runs()?.plan()?, at.parse().ok()?))
        })
    }

    /// False: this person already has today's reminder, so there is no message in this run.
    fn ask_to_send(
        &mut self,
        plan: &Plan,
        version: &crate::state::Version,
        run_id: &str,
        now: u64,
        item: Item,
        (level, unusual): (Level, bool),
    ) -> Result<bool, No> {
        // Nobody gets two reminders of one kind on one day, from two versions or two automations.
        if plan.people().contains(&item.to)
            && self.reminded_today(plan, &item.to, &item.about.join(","), now)
        {
            let name = self.names(&item.to);
            self.tell_once(
                now,
                format!("twice:{run_id}:{}", item.to),
                Both {
                    en: format!("{} already has today's reminder from another one, so there is no second.", name.en),
                    id: format!("{} sudah menerima pengingat hari ini dari yang lain, jadi tidak ada yang kedua.", name.id),
                },
            );
            return Ok(false);
        }
        // What was taken back inside its ten minutes has a spent key: the new one asks under its own.
        let about = self.about_for(plan, version, &item.to, &item.about.join(","));
        let submit = Submit {
            run_id,
            parts: KeyParts {
                workflow_id: plan.id.clone(),
                version_hash: version.hash.clone(),
                tenant_alias: item.to.clone(),
                action_class: plan.class(),
                due_slot: wib_day(now).0.to_string(),
            },
            text: &item.text,
            supplied_key: None,
            level,
            unusual,
            lang: plan.language,
            subject: "message",
            recipient: "customer",
        };
        // One text about one thing, for good: a "no" is not asked again.
        self.submit_once(now, &submit, &about).map(|_| true)
    }

    /// Opens the card for one message, once for each `about`. `None`: it was answered or sent
    /// before.
    ///
    /// A message that was queued by an earlier program and is not in this one's outbox can never
    /// leave: its text is gone (the state was older than the receipts). It is asked again under a
    /// new key, but only when its receipts show that no send was ever started.
    pub(crate) fn submit_once(
        &mut self,
        now: u64,
        submit: &Submit<'_>,
        about: &str,
    ) -> Result<Option<IdempotencyKey>, No> {
        for n in 1..10 {
            let about = match n {
                1 => about.to_string(),
                n => format!("{about}-{n}"),
            };
            let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
            let key = match self.day.approvals.submit_for_order(
                &mut self.day.outbox,
                ledger,
                &self.scanner,
                Some(now),
                submit,
                &about,
            ) {
                Ok(Submitted::Asked(key) | Submitted::AlreadyAsked(key)) => return Ok(Some(key)),
                Err(OutboxError::Declined) => return Ok(None),
                Err(OutboxError::Receipt(GuardError::RawPii(_))) => {
                    self.name_in_the_way(&submit.parts.tenant_alias, now);
                    return Ok(None);
                }
                Err(e) => return Err(No::stopped_by(&e)),
                Ok(Submitted::Countdown(queued)) => queued.key().clone(),
            };
            self.wait_for_the_morning();
            let ledger = self.ledger.as_ref().ok_or_else(|| No::stopped())?;
            let lost = self.day.outbox.get(&key).is_none()
                && send_trail(ledger, &key).map(|t| t.state) == Some(SendState::NotStarted);
            if !lost {
                return Ok(None);
            }
        }
        Ok(None)
    }

    // ---- cards nobody answered ----

    /// A customer's question that nobody answers ends after 24 hours in which Reeve runs. The time
    /// of the last look is kept (at most each minute) while a question is open; when more than a
    /// short while passed since, the time is given back to every open question. A clock that was set
    /// back gives nothing and takes nothing.
    pub(crate) fn questions_while_away(&mut self) {
        let Some(real) = self.real_now() else { return };
        if self.day.questions.open_ids().is_empty() {
            self.state.looked_real = None;
            return;
        }
        match self.state.looked_real {
            Some(last) if real < last => self.state.looked_real = Some(real),
            Some(last) if real - last > AWAY_SECS => {
                self.day.questions.give_time(real - last);
                self.state.looked_real = Some(real);
            }
            Some(last) if real - last >= LOOK_EVERY_SECS => self.state.looked_real = Some(real),
            None => self.state.looked_real = Some(real),
            Some(_) => {}
        }
    }

    fn close_unanswered(&mut self, now: u64) -> Result<(), No> {
        let late: Vec<IdempotencyKey> = self
            .day
            .approvals
            .pending()
            .iter()
            .filter(|p| now >= p.asked_at.saturating_add(ANSWER_SECS))
            .map(|p| p.key.clone())
            .collect();
        self.close_runs(
            &late,
            now,
            Both::new("No answer in 24 hours", "Tidak dijawab dalam 24 jam"),
            Answer::Ended(Ended::Unanswered),
        )?;
        self.close_late_versions(now)?;
        self.close_late_offers(now);
        self.close_late_questions(now)
    }

    /// Closes these cards without sending, and writes one closed decision for each run. `how` is what
    /// the receipts say.
    pub(crate) fn close_runs(
        &mut self,
        keys: &[IdempotencyKey],
        now: u64,
        answer: Both,
        how: Answer,
    ) -> Result<(), No> {
        let mut runs: BTreeMap<String, (usize, String)> = BTreeMap::new();
        for key in keys {
            let (run, to) = self.run_of(key);
            if !self.answer_card(key, now, how)? {
                continue;
            }
            let run = runs.entry(run).or_insert((0, to));
            run.0 += 1;
        }
        let receipt = self.last_receipt();
        for (run, (count, to)) in runs {
            self.close(Closed {
                id: crate::decide::run_decision(&run),
                kind: crate::api::DecisionKind::SendMessages,
                question: crate::say::run_question(&to, count, self.by_hand()),
                answer: answer.clone(),
                at: now,
                receipt,
            });
        }
        Ok(())
    }

    /// The run a card belongs to, and who it is for.
    pub(crate) fn run_of(&self, key: &IdempotencyKey) -> (String, String) {
        let all = self.day.approvals.pending();
        all.iter()
            .find(|p| &p.key == key)
            .map(|p| (p.run_id.clone(), p.parts.tenant_alias.clone()))
            .unwrap_or_default()
    }

    /// Carries out the answer to one card. False: its receipt was refused because of a name, so
    /// nothing was done and the card stays.
    pub(crate) fn answer_card(
        &mut self,
        key: &IdempotencyKey,
        now: u64,
        answer: Answer,
    ) -> Result<bool, No> {
        let (_, to) = self.run_of(key);
        let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
        let answered = self.day.approvals.answer(
            &mut self.day.outbox,
            ledger,
            &self.scanner,
            Some(now),
            key,
            answer,
        );
        match answered {
            Ok(_) => {
                self.wait_for_the_morning();
                Ok(true)
            }
            Err(DeskError::Outbox(OutboxError::Receipt(GuardError::RawPii(_)))) => {
                self.name_in_the_way(&to, now);
                Ok(false)
            }
            Err(e) => Err(No::stopped_by(&e)),
        }
    }

    /// Takes back everything that waits for these people or this automation: open cards and
    /// messages in their ten minutes. Returns how many. `mine` also gets what a message is about,
    /// such as `due-2027-02-01`. The receipts say `back`, which is never the owner's "no": the owner
    /// did something else, or a customer did. What a newer version takes the place of is taken back
    /// also when it is held past its ten minutes.
    pub(crate) fn take_back(
        &mut self,
        now: u64,
        mine: impl Fn(&KeyParts, &str) -> bool,
        why: Both,
        back: Back,
    ) -> Result<usize, No> {
        let replaced = back == Back::Replaced;
        let cards = self.day.approvals.pending().iter();
        let cards = cards.filter(|p| mine(&p.parts, p.order_ref.as_deref().unwrap_or("")));
        let (cards, mut replies): (Vec<IdempotencyKey>, Vec<Option<Reply>>) = cards
            .map(|p| (p.key.clone(), self.reply_of(&p.parts, &p.run_id, &p.text)))
            .unzip();
        self.close_runs(&cards, now, why, back.card())?;
        let waiting: Vec<OutboxItem> = self
            .day
            .outbox
            .items()
            .iter()
            .filter(|i| i.status == ItemStatus::Staged && (replaced || now < i.due_at))
            .filter(|i| mine(&i.parts, i.order_ref.as_deref().unwrap_or("")))
            .cloned()
            .collect();
        for item in &waiting {
            replies.push(self.reply_in(item));
            self.end_message(item, back.code(), now)?;
        }
        // Nobody writes to somebody who said stop, or who is off the list.
        if !matches!(back, Back::Stopped | Back::LeftList) {
            for reply in replies.into_iter().flatten() {
                self.open_again(reply, now)?;
            }
        }
        Ok(cards.len() + waiting.len())
    }

    // ---- sending ----

    fn send(&mut self, now: u64) -> Result<(), No> {
        // The folder of the copies cannot be seen for a day: another Reeve may have taken over.
        if self.backup_holds_sending(now) {
            return Ok(());
        }
        let looked = self.look_before_leaving(now)?;
        // By hand nothing is sent: what is due and still true waits for the owner's hands.
        if self.channel.id == crate::hand::BY_HAND {
            self.take_by_hand(&looked, now)?;
        }
        self.close_by_hand(now)?;
        self.dispatch(looked, now)
    }

    /// Sends what is due. `Looked`: every message was asked if it is still true.
    fn dispatch(&mut self, _: Looked, now: u64) -> Result<(), No> {
        let outbox = &self.day.outbox;
        let again = outbox
            .items()
            .iter()
            .any(|i| i.status == ItemStatus::Failed);
        if outbox.due(now).is_empty() && !again {
            return Ok(());
        }
        let mut reports = Vec::new();
        // Each takes its own: the chat never gets a post, the page never a message.
        for connector in [&mut self.chat, &mut self.page] {
            connector.now = now;
            let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
            let report = dispatch_due_in_scope(
                &mut self.day.outbox,
                ledger,
                &self.scanner,
                Some(now),
                SUITE,
                connector,
                &mut self.book,
            )
            .map_err(|e| No::stopped_by(&e))?;
            reports.push(report);
        }
        for report in reports {
            self.after_sending(report, now)?;
        }
        Ok(())
    }

    fn after_sending(&mut self, report: DispatchReport, now: u64) -> Result<(), No> {
        for sent in &report.dispatched {
            let alias = self.alias_of(&sent.key);
            let name = self.names(&alias);
            match &sent.outcome {
                Outcome::Accepted => {
                    let text = self.day.outbox.get(&sent.key).map(|i| i.text.clone());
                    self.greet(&alias, &text.unwrap_or_default());
                    let alone = self.sent_by_itself(&sent.key);
                    let what = alone.as_ref().map_or_else(
                        || Both::new("", ""),
                        |what| both(|t| format!(": {}", what.get(lang(t)))),
                    );
                    self.tell(
                        now,
                        Both {
                            en: format!("Sent to {}{}", name.en, what.en),
                            id: format!("Terkirim ke {}{}", name.id, what.id),
                        },
                    );
                    if let (Some(line), Some(_)) = (self.state.lines.last_mut(), alone) {
                        line.by_itself = true;
                    }
                    self.point_at_receipt(&sent.key);
                }
                Outcome::NotDelivered(_) => self.tell_once(
                    now,
                    format!("not-delivered:{}", sent.key.as_str()),
                    Both {
                        en: format!(
                            "The message to {} could not be delivered. Reeve tries again.",
                            name.en
                        ),
                        id: format!(
                            "Pesan ke {} belum bisa dikirim. Reeve mencoba lagi.",
                            name.id
                        ),
                    },
                ),
                Outcome::Unknown => {}
            }
        }
        for card in &report.cards {
            let ledger = self.ledger.as_ref().ok_or_else(|| No::stopped())?;
            let _ = self.unsure.raise(&self.day.outbox, ledger, &card.key);
        }
        for (key, why) in &report.held {
            match why {
                Held::Receipt(GuardError::RawPii(_)) => {
                    let alias = self.alias_of(key);
                    self.name_in_the_way(&alias, now);
                    continue;
                }
                Held::Receipt(e) => return Err(No::stopped_by(&e)),
                _ => {}
            }
            let name = self.names(&self.alias_of(key));
            let reason = both(|t| why.owner_message(lang(t)).to_string());
            self.tell_once(
                now,
                format!("held:{}", key.as_str()),
                Both {
                    en: format!("The message to {} was not sent. {}", name.en, reason.en),
                    id: format!("Pesan ke {} tidak dikirim. {}", name.id, reason.id),
                },
            );
        }
        if !report.unrecorded.is_empty() {
            return Err(No::stopped());
        }
        Ok(())
    }

    pub(crate) fn alias_of(&self, key: &IdempotencyKey) -> String {
        let item = self.day.outbox.get(key);
        item.map(|i| i.parts.tenant_alias.clone())
            .unwrap_or_default()
    }

    /// The last line points at the receipt that says this message was sent.
    fn point_at_receipt(&mut self, key: &IdempotencyKey) {
        let known = self.ledger.as_ref().map_or(&[][..], |l| l.store().known());
        let number = known.iter().rposition(|e| {
            e.fields().get("operation_id").and_then(|v| v.as_str()) == Some(key.as_str())
        });
        if let (Some(line), Some(number)) = (self.state.lines.last_mut(), number) {
            line.receipt = Some(number as u64);
        }
    }

    // ---- the practice clock (T-PL-957) ----

    /// The next moment something is planned: a run, a message that leaves, or a deadline.
    pub(crate) fn next_event(&self, now: u64) -> Option<u64> {
        let runs = self.state.automations.iter().filter_map(|a| {
            let plan = a.runs()?.plan()?;
            self.next_run(&plan, now)
        });
        let leaving = self
            .day
            .outbox
            .items()
            .iter()
            .filter(|i| i.status == ItemStatus::Staged)
            .map(|i| i.due_at);
        let cards = self
            .day
            .approvals
            .pending()
            .iter()
            .map(|p| p.asked_at + ANSWER_SECS);
        let versions = self
            .state
            .automations
            .iter()
            .filter_map(|a| a.waiting.as_ref())
            .map(|w| w.asked_at + ANSWER_SECS);
        runs.chain(leaving)
            .chain(cards)
            .chain(versions)
            .chain(self.question_deadlines())
            .chain(self.offer_deadlines())
            .chain(self.look_moments())
            .chain(self.note_moments())
            .chain(self.mail_moments())
            .chain(self.who_paid_moments(now))
            .filter(|at| *at > now)
            .min()
    }

    /// Moves the practice clock. Every planned moment on the way happens at its own time.
    pub fn skip(&mut self, to: crate::api::SkipTo) -> Result<Both, No> {
        use crate::api::SkipTo;
        let Some(_) = self.state.practice else {
            return Err(No::not_here());
        };
        let start = self.now().ok_or_else(|| No::stopped())?;
        let target = match to {
            SkipTo::Hour => start + 3_600,
            SkipTo::Day => start + DAY,
            SkipTo::NextEvent => self.next_event(start).ok_or_else(|| {
                No::changed([
                    "Nothing is planned, so there is nothing to skip to.",
                    "Tidak ada yang direncanakan, jadi tidak ada yang dituju.",
                ])
            })?,
        };
        let mut now = start;
        while now < target {
            let next = self.next_event(now).map_or(target, |at| at.min(target));
            self.change(|core, _| {
                core.state.practice = core.state.practice.map(|ahead| ahead + (next - now));
                Ok(())
            })?;
            self.tick();
            if self.trouble {
                return Err(self.still_stopped());
            }
            now = next;
        }
        Ok(both(|t| {
            format!(
                "{} {}.",
                pick(t, "It is now", "Sekarang"),
                moment(target, t).text
            )
        }))
    }

    // ---- small things the other parts need ----

    pub(crate) fn person(&self, alias: &str) -> Option<&Person> {
        self.state.people.iter().find(|p| p.alias == alias)
    }

    pub(crate) fn automation(&self, id: &str) -> Option<&Automation> {
        self.state.automations.iter().find(|a| a.id == id)
    }

    /// What was written in the chat before this message, newest last, at most five.
    pub(crate) fn before(&self, alias: &str, id: &str) -> Vec<&crate::chat::Said> {
        let thread: Vec<_> = self
            .chat
            .said()
            .iter()
            .filter(|s| s.alias == alias)
            .collect();
        let at = thread
            .iter()
            .position(|s| s.from == From::Customer && s.id == id)
            .unwrap_or(thread.len());
        thread[at.saturating_sub(5)..at].to_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No receipt has a name in it today. This is the guard for the day a mistake puts one there.
    #[test]
    fn a_receipt_with_the_name_of_somebody_on_the_list_is_refused() {
        let folder = std::env::temp_dir().join(format!("reeve-core-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let mut core = Core::open(
            &folder,
            Options {
                practice: false,
                clock: Box::new(|| Some(1_800_842_400)),
                proposer: Box::new(crate::tell::Rules),
                rounds: 2,
                channel: Channel::practice(),
            },
        )
        .unwrap();
        let setup = crate::api::Setup {
            business_name: "Kost Contoh".into(),
            language: Tongue::En,
            owner_code: "482915".into(),
        };
        core.change(|c, _| c.set_up(&setup)).unwrap();
        let new = crate::api::AddPerson {
            phone: None,
            email: None,
            agreed: None,
            name: "Sari Contoh".into(),
            due_day: 1,
            amount: 5,
        };
        core.change(|c, now| c.add_person(&new, now)).unwrap();
        let named = |core: &Core| core.scanner.scan_str("paid by sari contoh").len();
        assert_eq!(named(&core), 1);
        // Also when they are off the list.
        let off = crate::api::ChangePerson {
            remove: true,
            ..Default::default()
        };
        core.change(|c, now| c.change_person("K01", &off, now))
            .unwrap();
        assert_eq!(named(&core), 1);
        // A name from before the rule that looks like a code is not searched for: every receipt
        // about that person would be refused.
        core.state.gone[0].name = "K01".into();
        core.know_names();
        assert!(core.scanner.scan_str("K01").is_empty());
        drop(core);
        let _ = std::fs::remove_dir_all(&folder);
    }
    /// Right before a post leaves, the page's own rules are looked at once more: a text that was
    /// approved before a rule, or by a program that ended there, does not go.
    #[test]
    fn a_post_with_a_claim_does_not_leave() {
        let folder = std::env::temp_dir().join(format!("reeve-claim-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let mut core = Core::open(
            &folder,
            Options {
                practice: false,
                clock: Box::new(|| Some(1_800_842_400)),
                proposer: Box::new(crate::tell::Rules),
                rounds: 2,
                channel: Channel::practice(),
            },
        )
        .unwrap();
        let setup = crate::api::Setup {
            business_name: "Kost Contoh".into(),
            language: Tongue::En,
            owner_code: "482915".into(),
        };
        core.change(|c, _| c.set_up(&setup)).unwrap();
        let words = crate::api::Tell {
            words: "post fresh bread every monday".into(),
            pasted: None,
        };
        core.change(|c, _| c.tell_reeve(&words)).unwrap();
        let telling = core.state.telling.clone().unwrap();
        let plan = core.plan_of_telling(&telling).unwrap().unwrap();
        let item = |text: &str| Item {
            to: crate::parts::PAGE.into(),
            about: vec!["2027-01-25".into()],
            amounts: Vec::new(),
            text: text.into(),
        };
        let now = 1_800_842_400;
        for (text, leaves) in [
            (
                "Fresh bread. Come and see us! (Made with AI assistance)",
                true,
            ),
            ("Fresh bread, 20% off! (Made with AI assistance)", false),
            ("Roti terbaik di kota! (Dibuat dengan bantuan AI)", false),
        ] {
            let said = core.passes(&plan, "run-1", now, &item(text)).unwrap();
            assert_eq!(said, leaves, "{text}");
        }
        drop(core);
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// The words of the receipts are checked by `tests/names.rs`. This is for the one it misses:
    /// a receipt that is refused stops the message it is about and nothing else.
    #[test]
    fn a_refused_receipt_stops_one_message_and_says_whose_it_is() {
        use std::sync::atomic::{AtomicU64, Ordering};
        // Which step meets the name: the card, the yes, or the sending. Only the last has the
        // code of the person in it, so the first two are met by both of them.
        for (step, word) in ["asked", "staged", "K02"].into_iter().enumerate() {
            let folder =
                std::env::temp_dir().join(format!("reeve-name-{}-{step}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            static NOW: AtomicU64 = AtomicU64::new(0);
            NOW.store(1_800_842_400, Ordering::SeqCst);
            let options = Options {
                practice: false,
                clock: Box::new(|| Some(NOW.load(Ordering::SeqCst))),
                proposer: Box::new(crate::tell::Rules),
                rounds: 2,
                channel: Channel::practice(),
            };
            let mut core = Core::open(&folder, options).unwrap();
            let setup = crate::api::Setup {
                business_name: "Kost Contoh".into(),
                language: Tongue::En,
                owner_code: "482915".into(),
            };
            core.change(|c, _| c.set_up(&setup)).unwrap();
            for name in ["Sari Contoh", "Budi Contoh"] {
                let new = crate::api::AddPerson {
                    phone: None,
                    email: None,
                    agreed: Some(crate::api::Consent {
                        how: crate::api::AgreedHow::SaidSo,
                        words: None,
                    }),
                    name: name.into(),
                    due_day: 28,
                    amount: 5,
                };
                core.change(|c, now| c.add_person(&new, now)).unwrap();
            }
            let words = crate::api::Tell {
                words: "remind my tenants three days before the rent is due".into(),
                pasted: None,
            };
            core.change(|c, _| c.tell_reeve(&words)).unwrap();
            let yes = crate::api::TellAnswer {
                this_is_it: true,
                ..Default::default()
            };
            core.change(|c, now| c.answer_telling("tell-1", &yes, now))
                .unwrap();
            let answer = |core: &mut Core, answer: &str| {
                let id = core.decisions(Tongue::En).open[0].id.clone();
                let said = crate::api::Decide {
                    answer: answer.into(),
                    text: None,
                    leave_out: Vec::new(),
                    owner_code: Some("482915".into()),
                    paid: Vec::new(),
                };
                core.change(|c, now| c.decide(&id, &said, now))
            };
            // Approved at nine, so today's run is over; one second before it would be due.
            answer(&mut core, "approve").unwrap();
            core.state.automations[0].looked_until -= DAY;
            core.saved = core.state.clone();
            let odd = |core: &mut Core| core.scanner = PiiScanner::new([word]);
            if step == 0 {
                odd(&mut core);
            }
            core.tick();
            if step == 1 {
                odd(&mut core);
            }
            if step > 0 {
                let said = answer(&mut core, "send");
                assert_eq!(said.is_ok(), step == 2, "step {step}: {said:?}");
            }
            if step == 2 {
                odd(&mut core);
            }
            NOW.fetch_add(601, Ordering::SeqCst);
            core.tick();
            assert_eq!(core.mode(), Mode::Running, "step {step}");
            let got: Vec<&str> = core.chat.said().iter().map(|s| s.alias.as_str()).collect();
            let told = core.home(Tongue::En).attention;
            if step == 2 {
                assert_eq!(got, ["K01"]);
                assert_eq!(told.len(), 1, "{told:?}");
            } else {
                assert_eq!(got, [""; 0]);
                assert_eq!(told.len(), 2, "step {step}: {told:?}");
            }
            let budi = "The message to Budi Contoh stopped";
            assert!(told.iter().any(|l| l.text.starts_with(budi)), "{told:?}");
            drop(core);
            let _ = std::fs::remove_dir_all(&folder);
        }
    }
}
