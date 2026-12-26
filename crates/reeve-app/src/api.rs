//! The shapes between the core and the screens (T-PL-956). Frozen for INC-4R: a field may be added,
//! none is renamed or removed.
//!
//! - Every text is plain words in one language, the one asked for with `?lang=en` or `?lang=id`.
//! - Every text is **data**. A screen writes it as text, never as markup: names and messages come
//!   from outside.
//! - A field that has nothing to say is `null` or an empty list. It is never left out.
//! - Times are Unix seconds, with a ready text beside them. Amounts are whole rupiah.
//! - `alias` (`K01`) is the code of a person. It stays the same for good. Two codes are never a
//!   person: `owner` is the owner, `page` is the public page. Their `name` is "You" and "Your page".
//!
//! One example per route is in `crates/reeve-app/api`. `tests/api_examples.rs` reads each into the
//! type here.

use crate::parts::{ListId, Place, Weekday};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The language of one answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tongue {
    En,
    Id,
}

/// A moment, with the words for it ("Tuesday 08:00").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct When {
    pub at: u64,
    pub text: String,
}

/// Every refusal has this shape, with a matching HTTP status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Refusal {
    pub error: Problem,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Problem {
    pub code: ErrorCode,
    pub message: String,
    pub next_step: String,
    /// Only for `stopped`, and only for a developer: the place that stopped and what failed there.
    /// Fixed words: no name and no text of the owner is ever in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Only for `asked`: the number the question is about, as it stands in the text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<String>,
    /// The box of the form that is refused (`name`, `phone`, `amount`, ...), when one is. The
    /// screens mark it and put the cursor there; what was typed stays in every box.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<Field>,
}

/// A box of a form that a refusal can be about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    Name,
    DueDay,
    Amount,
    Phone,
    Email,
    /// What the owner typed as words: how somebody agreed, or a wish.
    Words,
    /// An owner code being chosen.
    Code,
    Number,
    Limit,
    Unit,
    Value,
    Note,
    Day,
    Date,
    What,
    Reason,
    Time,
    Message,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// 401: no key or a wrong one, or a call from another website.
    NotYours,
    /// 400: the call cannot be read.
    BadRequest,
    /// 404: no such thing here.
    NotFound,
    /// 409: `POST /setup` has to come first.
    SetupFirst,
    /// 409: already done, already answered or no longer open. Read the page again.
    Changed,
    /// 403: the owner code is missing or wrong.
    CodeWrong,
    /// 429: too many wrong codes. Wait.
    CodeLocked,
    /// 422: the words, name, amount or text cannot be used. The message says why.
    NotAccepted,
    /// 422: a question comes first. `ask` holds what it is about, and the call is made again with
    /// the answer.
    Asked,
    /// 503: Reeve has stopped because it cannot trust or write its own records.
    Stopped,
    /// 423: Reeve is locked. Show `GET /lock`, and forget everything that was read before.
    Locked,
}

// ---- POST /language ----

/// The language the owner pressed on a screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LanguageChoice {
    pub language: Tongue,
}

/// What every changing call answers besides its own result: read the page again when `revision`
/// is not the one you have.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Done {
    pub revision: u64,
    /// One line for the owner about what happened now.
    pub message: String,
}

// ---- GET /status ----

/// Small, and polled every two seconds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Status {
    /// Goes up with every change. The same number means nothing changed.
    pub revision: u64,
    pub mode: Mode,
    /// Said on every screen while it is not empty: why Reeve stopped, what a restart may have lost.
    pub notices: Vec<String>,
    pub business_name: Option<String>,
    pub language: Tongue,
    /// The language pressed last on a screen, kept over a restart. `null` when none was. The texts
    /// to customers keep the business's language.
    pub chosen_language: Option<Tongue>,
    pub now: When,
    /// The clock can skip ahead, and every screen says that this is practice.
    pub practice_clock: bool,
    pub open_decisions: u32,
    /// Seconds until Reeve locks when nothing is pressed (T-PL-967). It goes down without a new
    /// `revision`. `null` before the first start.
    pub locks_in: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Nothing is set up. Show the first start.
    Setup,
    Running,
    /// The owner paused everything.
    Paused,
    /// Reeve cannot trust or write its records. It can be read, nothing can be changed.
    Stopped,
}

// ---- GET /lock, POST /lock (T-PL-967) ----

/// All that is said while Reeve is locked: no name of a customer, no amount and no text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LockView {
    /// Every other route answers `locked` now, except opening it and `POST /pause` with `on`.
    pub locked: bool,
    /// `null` before the first start: there is no code yet, and nothing to lock.
    pub business_name: Option<String>,
    /// "2 things wait for you."
    pub waiting: String,
    pub mode: Mode,
    pub language: Tongue,
    pub chosen_language: Option<Tongue>,
    /// Seconds until it locks when nothing is pressed. `null` while it is locked.
    pub locks_in: Option<u64>,
    /// After how many minutes without a press it locks.
    pub minutes: u16,
    pub choices: Vec<LockAfter>,
    /// Said instead of the field for the code after five wrong ones.
    pub wait: Option<String>,
    /// The same in seconds, to count down.
    pub wait_secs: Option<u64>,
    /// What a forgotten code means. Said where the code is made, and under "Forgot your code?".
    pub forgotten: String,
    /// Said instead of "what you approved goes on" while something holds everything back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holds: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LockAfter {
    pub minutes: u16,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LockCall {
    pub action: LockAction,
    /// For `open`.
    #[serde(default)]
    pub owner_code: Option<String>,
    /// For `minutes`: one of `LockView.choices`.
    #[serde(default)]
    pub minutes: Option<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LockAction {
    /// With the owner code. The same five tries as everywhere.
    Open,
    /// The owner pressed something or typed. At most twice a minute, and never by itself: what a
    /// screen reads on its own does not keep Reeve open. Every other `POST` counts too.
    StillHere,
    /// Now, without waiting.
    Lock,
    Minutes,
}

// ---- POST /setup ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setup {
    pub business_name: String,
    pub language: Tongue,
    /// Six digits or more. It is not a passkey, and the screen says so.
    pub owner_code: String,
}

// ---- GET /home ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Home {
    pub revision: u64,
    pub title: String,
    pub summary: String,
    pub automations: Vec<Automation>,
    /// What went wrong or was missed.
    pub attention: Vec<Line>,
    /// What happened, newest first, at most 20.
    pub activity: Vec<Line>,
    /// Messages in their ten minutes, soonest first.
    pub leaving_soon: Vec<Leaving>,
    /// What Reeve sent today without asking, newest first. Empty when it asked for everything.
    pub by_itself: Vec<Line>,
    /// Bills to pay this week: on Mondays, and when one is due in three days or is late.
    pub bills_due: Option<BillsDue>,
    /// Messages wait for the owner's own hands: the day says "ready", never that they leave.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_hand: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Line {
    pub when: When,
    pub text: String,
    /// The number of the receipt behind it, for `GET /receipts`.
    pub receipt: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Automation {
    pub id: String,
    pub name: String,
    pub state: AutomationState,
    pub state_text: String,
    /// What it does, one line each.
    pub does: Vec<String>,
    pub next_run: Option<When>,
    /// Aliases on the approved list.
    pub people: Vec<String>,
    /// Aliases the owner added later. They get nothing until the changed version is approved.
    pub not_included: Vec<String>,
    /// Where it goes. `people` is empty for `inbox` and `page`.
    pub place: Place,
    /// How much it asks. `null` when there is nothing to ask: it is for the owner only, or it is
    /// not on.
    pub trust: Option<Trust>,
}

/// How far something is on the way to running without a question each time (KEP-30).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trust {
    pub level: TrustLevel,
    /// Clean runs since the last yes, stop, undo or refusal.
    pub clean: u32,
    pub needed: u32,
    /// "12 of 20 clean runs". A quiet line, not a goal to reach.
    pub text: String,
    /// It runs by itself and can go back to asking with `ask_again`, at once and without a code.
    pub can_step_back: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustLevel {
    Asks,
    /// The usual ones go by themselves, with ten minutes to take back. Anything unusual asks.
    ByItself,
    /// This kind asks for good: a public post, a price.
    AlwaysAsks,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutomationState {
    WaitingForYes,
    On,
    /// Stopped by the owner. Starting again is a new approval.
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Leaving {
    /// For `POST /undo/{id}`.
    pub id: String,
    pub to: Person,
    pub text: String,
    pub leaves: When,
    /// Nobody was asked about this one.
    pub by_itself: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Person {
    pub alias: String,
    pub name: String,
}

// ---- GET /tell, POST /tell and POST /tell/{id} ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tell {
    /// The owner's own words.
    pub words: String,
    /// Text the owner pasted. It is information only and can never pick what Reeve does.
    pub pasted: Option<String>,
}

/// Exactly one part is set.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct TellAnswer {
    /// The `answer` of one of [`Question::options`].
    pub answer: Option<String>,
    /// The owner's own words, for a question with [`Question::can_write`].
    pub text: Option<String>,
    /// Another day, time or text for the proposal.
    pub change: Option<Change>,
    /// "Yes, this is what I mean." The version is checked and the approval card opens in the
    /// decision inbox. This approves nothing.
    pub this_is_it: bool,
    /// The people list was filled in: look again.
    pub go_on: bool,
    pub drop: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Change {
    pub days_before: Option<u8>,
    /// For [`ScheduleKind::AfterDue`].
    pub days_after: Option<u8>,
    /// For [`ScheduleKind::EachWeek`].
    pub weekdays: Option<Vec<Weekday>>,
    /// For [`ScheduleKind::EachMonth`].
    pub month_day: Option<u8>,
    /// `HH:MM`, not before 08:00. For customers and the page also not after 19:50.
    pub time: Option<String>,
    pub message: Option<String>,
    /// The whole list of aliases it should reach.
    pub people: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Telling {
    pub revision: u64,
    pub id: String,
    pub words: String,
    pub step: TellStep,
    /// What Reeve says at this step.
    pub message: String,
    /// Set at `question`.
    pub question: Option<Question>,
    /// Set at `proposal` and `waiting_for_yes`.
    pub proposal: Option<Proposal>,
    /// Set at `waiting_for_yes`: the card in the decision inbox.
    pub decision: Option<String>,
    /// Set at `needs_list`: the list to show and fill in.
    pub list: Option<ListId>,
    /// Set at `not_possible` when `message` offers "Use my guess": the whole sentence that guess
    /// is. The screen sends it to `POST /tell` as if the owner had typed it, so it still ends at the
    /// card with the yes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guess: Option<String>,
}

/// `GET /tell`: what the owner was busy with, also after a restart.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TellNow {
    pub revision: u64,
    /// `null` when there is nothing open: show the empty box.
    pub current: Option<Telling>,
    /// The words of a second wish in the last sentence, once the first is approved or dropped.
    /// The screen offers them as one button that fills the box. `null` when there are none.
    pub rest: Option<String>,
}

// ---- GET /ready ----

/// Sentences that are known to work, in the owner's language. The screen offers them under the
/// empty box; a press only fills the box.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadySentences {
    pub sentences: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TellStep {
    Question,
    /// It needs people, with a due day. Show the people form, then `go_on`.
    NeedsPeople,
    /// It needs rows in [`Telling::list`]. Show that list, then `go_on`.
    NeedsList,
    Proposal,
    /// Checked. The approval card is in the inbox.
    WaitingForYes,
    /// Reeve cannot do this yet, and says so.
    NotPossible,
    Dropped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Question {
    pub question: String,
    pub options: Vec<Choice>,
    /// The owner can also write it in their own words: [`TellAnswer::text`].
    pub can_write: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    /// What to send back. Never shown.
    pub answer: String,
    pub label: String,
    /// Exactly one in each list.
    pub recommended: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proposal {
    pub name: String,
    pub goal: String,
    pub does_alone: Vec<String>,
    pub asks_first: Vec<String>,
    pub never_does: Vec<String>,
    /// The same as in `schedule`. 0 when it does not run before a due day.
    pub days_before: u8,
    pub time: String,
    /// The text, with the places of `fields` in it.
    pub message: String,
    /// The same text as the first person would get it.
    pub message_example: String,
    pub people: Vec<Person>,
    pub first_run: Option<When>,
    pub cost: String,
    /// For example that a wish to never be asked cannot be granted yet.
    pub notes: Vec<String>,
    /// When it runs. Its `kind` says which parts of [`Change`] can be sent.
    pub schedule: Schedule,
    /// Where it goes. `people` is empty for `inbox` and `page`.
    pub place: Place,
    /// It prepares a draft that the owner uses themselves.
    pub draft: bool,
    /// What the text may use, for example `{name}`. Other words between braces are refused.
    pub fields: Vec<String>,
    /// One press that changes the text: words that were not used, put back where they stood. A press
    /// sends `change.message` with the `message` of the offer; nothing is changed by itself.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub offers: Vec<TextOffer>,
}

/// A change of the text that the owner may press.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextOffer {
    /// "Use these words too: dan roti".
    pub label: String,
    /// The whole new text, with its AI line, as `change.message` takes it.
    pub message: String,
}

/// When an automation runs. What does not belong to its `kind` is `null` or empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Schedule {
    pub kind: ScheduleKind,
    /// Before or after the due day.
    pub days: Option<u8>,
    pub weekdays: Vec<Weekday>,
    pub month_day: Option<u8>,
    /// "Every Monday at 08:00".
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleKind {
    BeforeDue,
    AfterDue,
    EachWeek,
    EachMonth,
    /// When a number in a list is at its limit or under it.
    WhenLow,
}

// ---- GET /people, POST /people, POST /people/{alias} ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct People {
    pub revision: u64,
    pub people: Vec<PersonRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersonRow {
    pub alias: String,
    /// How a text about money reaches them. Not there for the usual way, chat.
    #[serde(default, skip_serializing_if = "Way::is_chat")]
    pub way: Way,
    pub name: String,
    pub due_day: u8,
    pub amount: u64,
    pub amount_text: String,
    pub next_due: When,
    /// The due date in `next_due` is paid.
    pub paid: bool,
    /// The due date before `next_due`, for a reminder after the due day. `null` when they were not
    /// on the list then, or when it is more than 28 days ago.
    pub last_due: Option<When>,
    pub last_paid: bool,
    /// The customer wrote STOP. Reeve sends them nothing until they write START.
    pub stopped: bool,
    /// In the form people know ("0812-0000-0011", or with "+" from another country).
    pub phone: Option<String>,
    pub email: Option<String>,
    /// How and when they agreed to get messages. `null`: not yet.
    pub agreed: Option<Agreed>,
    /// They have no monthly amount: they are on the list because they owe something once, or because
    /// they get messages. `amount` is 0 and the due day means nothing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_monthly: bool,
    /// The same in words, always filled.
    pub permission_text: String,
    /// Set when another entry has the same number or address: one STOP stops both.
    pub shared_text: Option<String>,
}

// ---- Address and permission (T-PL-966, KEP-32) ----

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgreedHow {
    /// They wrote to the business first.
    WroteFirst,
    /// It is in the contract.
    Contract,
    /// They said so.
    SaidSo,
    /// In the owner's own words.
    Other,
}

/// What the owner says about how somebody agreed. Only the owner writes it, never a customer's
/// text or a pasted line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Consent {
    pub how: AgreedHow,
    /// Needed for `other`, not used for the rest.
    pub words: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Agreed {
    pub how: AgreedHow,
    pub words: Option<String>,
    /// When the owner wrote it down.
    pub since: When,
}

// ---- POST /people-agreed ----

/// "They all agreed": one press and one question how, for many people at once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgreeAll {
    pub aliases: Vec<String>,
    pub how: AgreedHow,
    pub words: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddPerson {
    pub name: String,
    /// 1 to 31. A month that is shorter uses its last day.
    pub due_day: u8,
    /// Whole rupiah.
    pub amount: u64,
    /// Optional while nothing real can be sent. Checked for its form only.
    pub phone: Option<String>,
    pub email: Option<String>,
    /// Left out: not yet.
    pub agreed: Option<Consent>,
}

/// How a text about money reaches a person (T-CN-751).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    /// The owner opens it in her chat app and sends it herself.
    #[default]
    Chat,
    /// Reeve sends it by email after the owner pressed, once ten minutes have passed. Practice only.
    Email,
}

impl Way {
    pub fn is_chat(&self) -> bool {
        *self == Way::Chat
    }
}

/// What is `null` stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ChangePerson {
    /// How a text about money reaches them: by chat (the owner sends it by hand) or by email.
    pub way: Option<Way>,
    pub name: Option<String>,
    pub due_day: Option<u8>,
    pub amount: Option<u64>,
    /// About the due date in [`PersonRow::next_due`].
    pub paid: Option<bool>,
    /// About the due date in [`PersonRow::last_due`].
    pub last_paid: Option<bool>,
    pub remove: bool,
    /// An empty text takes the number off.
    pub phone: Option<String>,
    pub email: Option<String>,
    pub agreed: Option<Consent>,
    /// Takes the permission back.
    pub not_agreed: bool,
    /// The owner has seen the old and the new address beside each other. Without it a changed
    /// address is only shown back in [`PersonDone::check`].
    pub seen: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersonDone {
    pub revision: u64,
    pub message: String,
    pub alias: String,
    /// Not empty: nothing was changed yet. Show these and send the same change with `seen`.
    pub check: Vec<AddressChange>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddressChange {
    /// "Phone" or "Email", in the owner's language.
    pub label: String,
    pub before: String,
    /// Empty when the address is taken off.
    pub after: String,
}

// ---- POST /people-lines ----

/// Lines pasted from a chat or a sheet: a name, a day of the month and an amount (T-PL-962).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct PeopleLines {
    pub text: String,
    /// For lines whose amount could be read two ways: the line's number and the amount meant.
    pub chosen: BTreeMap<u32, u64>,
    /// `false`: only read and show. `true`: add the good lines, all in one step.
    pub add: bool,
    /// Asked once for the whole paste, for the people it adds. Left out: not yet.
    pub agreed: Option<Consent>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PeopleRead {
    pub revision: u64,
    /// One line for the owner about all of it.
    pub message: String,
    pub lines: Vec<ReadLine>,
    /// How many lines can be added.
    pub good: u32,
    /// How many were added by this call.
    pub added: u32,
}

/// One pasted line as Reeve read it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadLine {
    /// Its place in the pasted text, from 1.
    pub number: u32,
    pub text: String,
    pub state: LineState,
    pub name: Option<String>,
    pub due_day: Option<u8>,
    pub amount: Option<u64>,
    pub amount_text: Option<String>,
    /// Why it is not added. `null` for a good line.
    pub problem: Option<String>,
    /// Set at `ask`: the two ways the amount can be read.
    pub choices: Vec<AmountChoice>,
    /// A fourth or fifth thing on the line, in either order.
    pub phone: Option<String>,
    pub email: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineState {
    /// Will be added.
    Good,
    /// Already on the list, or twice in the paste.
    OnList,
    /// The amount can be read two ways.
    Ask,
    Unreadable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AmountChoice {
    pub amount: u64,
    pub text: String,
}

// ---- GET /decisions and POST /decisions/{id} ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decisions {
    pub revision: u64,
    pub title: String,
    pub summary: String,
    /// Oldest deadline first.
    pub open: Vec<Decision>,
    /// Newest first, at most 20.
    pub closed: Vec<Closed>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub id: String,
    pub kind: DecisionKind,
    pub question: String,
    /// What it is about, one line each: the summary of a version, the proof of its check.
    pub about: Vec<Fact>,
    /// The exact texts that leave after a yes. Empty for other kinds.
    pub messages: Vec<Draft>,
    /// Who has not paid, each with a press "Already paid": the answer `paid`, with their alias in
    /// `paid`. Set on `who_paid`, and on a card that sends reminders about money.
    pub unpaid: Vec<Unpaid>,
    /// Who it goes to, with the address and whether they may get it. Set on the card that approves
    /// an automation and on a card that sends; empty elsewhere.
    pub reach: Vec<Reach>,
    /// The words the first message to a new address carries too, letter for letter. They are part
    /// of what is approved.
    pub first_words: Option<String>,
    /// Set when a customer wrote something.
    pub customer: Option<Customer>,
    pub reason: String,
    pub impact: String,
    pub risk: String,
    pub cost: String,
    /// Shown when the owner picks "Explain first". Nothing is sent to the core for that.
    pub explain: String,
    pub options: Vec<Choice>,
    /// The owner code is needed for the answer `approve`.
    pub needs_code: bool,
    /// The answer `own_words` is possible, with `text`.
    pub can_write: bool,
    pub deadline: When,
    /// What happens when nobody answers.
    pub if_silent: String,
    pub undo: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionKind {
    /// Answers: `approve`, `not_yet`.
    ApproveAutomation,
    /// Answers: `send`, `dont_send`. `leave_out` can name people. `paid` for people in `unpaid`.
    SendMessages,
    /// Answers: `first`, `second`, `own_words`, `no_reply`. When their words may mean stop:
    /// `they_stop`, `go_on`.
    CustomerAsks,
    /// It is not sure that a message arrived. Answers: `hold`, `it_was_sent`, `send_again`.
    NotSureItArrived,
    /// Something for the owner to read: what is running out, or a draft. The text is in `messages`,
    /// to `owner`. It has arrived with this card; nothing leaves. Answers: `done`, `tomorrow`.
    ForYou,
    /// Enough clean runs: may it run without a question each time? `about` says what changes, what
    /// stays and how to take it back. Answers: `approve` (with the owner code), `keep_asking`.
    MoreTrust,
    /// Something changed that an answer of the owner says. `messages` holds the old words and, when
    /// Reeve can write them, the new ones. Not used until the owner has looked. Answers: `use_new`
    /// (only when it is one of the options), `own_words`, `later`, `remove`.
    LookAtAnswer,
    /// On the morning of a run about money that goes by itself: has one of these paid? Answers:
    /// `paid` for the people in `paid`, as often as needed, and `nobody_else`.
    WhoPaid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fact {
    pub label: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    pub to: Person,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unpaid {
    pub alias: String,
    pub name: String,
    /// "Rp1,500,000, due Monday 1 February".
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reach {
    pub alias: String,
    pub name: String,
    /// The number, or the email when there is no number. `null` when there is neither.
    pub address: Option<String>,
    /// `false`: no permission yet. "They all agreed" sends these aliases.
    pub agreed: bool,
    /// `false`: nothing of this card reaches them, for want of a permission or because of a STOP.
    pub gets: bool,
    /// The line to show, in words: not by colour alone.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Customer {
    pub person: Person,
    pub wrote: String,
    /// The messages before it, oldest first, at most five.
    pub before: Vec<Bubble>,
    /// The two answers behind `first` and `second`.
    pub suggestions: Vec<String>,
    /// The first of them is what the owner answered to the same question before.
    pub from_before: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Closed {
    pub id: String,
    pub kind: DecisionKind,
    pub question: String,
    pub answer: String,
    pub when: When,
    pub receipt: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decide {
    pub answer: String,
    /// The words for `own_words`.
    #[serde(default)]
    pub text: Option<String>,
    /// Aliases that should not get their message in this run.
    #[serde(default)]
    pub leave_out: Vec<String>,
    /// Aliases that have paid, for the answer `paid`.
    #[serde(default)]
    pub paid: Vec<String>,
    /// Never kept in the page.
    #[serde(default)]
    pub owner_code: Option<String>,
}

// ---- POST /automations/{id} ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeAutomation {
    pub action: AutomationAction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutomationAction {
    /// At once, without a code.
    Stop,
    /// Opens an approval card for a version with everyone on the people list.
    IncludeEveryone,
    /// Asks before each run again. At once, without a code. The count starts at zero.
    AskAgain,
}

// ---- GET /chat and POST /chat/{alias} ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Chat {
    pub revision: u64,
    /// "This is a practice chat. Nothing really goes out."
    pub notice: String,
    pub threads: Vec<Thread>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Thread {
    pub person: Person,
    pub stopped: bool,
    pub messages: Vec<Bubble>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bubble {
    pub from: From,
    pub text: String,
    pub when: When,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum From {
    Business,
    Customer,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Say {
    pub text: String,
    /// Made by the page for each message, so a double click is one message.
    pub message_id: String,
}

// ---- GET /lists, POST /lists/{list}, POST /lists/{list}/{row} ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lists {
    pub revision: u64,
    /// Every list there is, also an empty one.
    pub lists: Vec<NumberList>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NumberList {
    pub id: ListId,
    /// "Stock".
    pub name: String,
    /// What the number is: "How many there are".
    pub number_label: String,
    /// Rows have a unit and a limit.
    pub has_limit: bool,
    pub rows: Vec<ListRow>,
    /// Set for a list of amounts.
    pub total_text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListRow {
    /// Stays the same for good.
    pub id: String,
    pub name: String,
    /// A whole number.
    pub number: u64,
    /// "8 kg", "Rp2,500,000".
    pub number_text: String,
    pub unit: Option<String>,
    /// At this number or under it there are too few.
    pub limit: Option<u64>,
    pub limit_text: Option<String>,
    pub low: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddRow {
    pub name: String,
    pub number: u64,
    /// Only for a list with `has_limit`.
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub limit: Option<u64>,
}

/// What is `null` stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ChangeRow {
    pub name: Option<String>,
    pub number: Option<u64>,
    pub unit: Option<String>,
    pub limit: Option<u64>,
    pub remove: bool,
}

/// The answer to both.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RowDone {
    pub revision: u64,
    pub message: String,
    pub row: String,
}

// ---- GET /bills, POST /bills/read, POST /bills (T-PL-970) ----

/// The supplier bills the owner wrote down. Reeve pays nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bills {
    pub revision: u64,
    pub bills: Vec<BillRow>,
    /// What is open on every bill together, "Rp2,021,000".
    pub open_text: String,
    /// "Reeve pays nothing. You pay in your own bank app, and tell Reeve."
    pub says: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BillState {
    Open,
    PartPaid,
    Paid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BillRow {
    /// Stays the same for good: "B001".
    pub id: String,
    pub supplier: String,
    pub number: String,
    /// "1/2" for a bill in two parts, empty otherwise.
    pub part: String,
    /// `YYYY-MM-DD`.
    pub bill_date: String,
    pub due_date: String,
    /// "in 3 days", "today", "overdue since 22 March"; empty for a bill that is paid.
    pub due_words: String,
    /// Whole rupiah.
    pub total: i64,
    pub total_text: String,
    pub open: i64,
    pub open_text: String,
    pub state: BillState,
    pub lines: Vec<BillLine>,
    pub checks: Vec<BillCheck>,
    pub payments: Vec<BillPayment>,
    pub note: String,
    /// Why the total of the bill was kept and not the sum of its lines.
    pub kept_written: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BillLine {
    /// `takes` for a discount, a return or a deposit and `adds` for a delivery, a tax or a fee.
    /// Left out for goods.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub kind: String,
    pub what: String,
    /// "12,5 kg".
    pub quantity_text: String,
    pub unit_price_text: String,
    pub line_total_text: String,
    /// For a line with a sign, in words: "Potongan Rp50.000". Never compared as a price.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sign_words: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BillCheck {
    /// `sum_off`, `twice`, `price_up`, `far_off`, `total_far_off`, `unit_changed`, `date_off`,
    /// `part_missing`, `new_supplier` or `new_item`.
    pub code: String,
    /// The bill is not added until the owner has read it and says to go on.
    pub holds: bool,
    /// The line it is about, from 0.
    pub line: Option<usize>,
    pub words: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BillPayment {
    pub id: u32,
    pub date: String,
    pub amount_text: String,
    pub taken_back: bool,
    /// Within ten minutes of marking it.
    pub can_take_back: bool,
    /// Marked while a list was approved for this week and this bill was not on it.
    pub outside_list: bool,
}

/// What the owner wrote: a text to paste, or the words of each field.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct BillWordsIn {
    pub supplier: String,
    pub number: String,
    pub part: String,
    pub bill_date: String,
    pub due: String,
    pub total: String,
    pub note: String,
    pub lines: Vec<LineWordsIn>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct LineWordsIn {
    /// `takes` or `adds`; empty for goods.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub kind: String,
    pub what: String,
    /// "12,5 kg".
    pub quantity: String,
    pub price: String,
    /// What the bill says for the line. May be empty.
    pub total: String,
}

/// The owner's choice for a thing that can mean two numbers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AskAnswer {
    /// The `field` of the ask: `quantity:0`, `price:2`, `line_total:1`, `total`, or `row:3` for a
    /// line with one amount: `larger` then means that it is the total of the line.
    pub field: String,
    pub larger: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ReadBill {
    /// A whole bill as pasted text. When there is text, `words` is not used.
    pub text: Option<String>,
    pub words: Option<BillWordsIn>,
    pub answers: Vec<AskAnswer>,
    /// The name of a kept supplier that this one is the same as.
    pub same_as: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BillRead {
    pub revision: u64,
    /// The bill is read whole: nothing is refused and nothing is asked.
    pub ok: bool,
    /// The pasted text could not be taken apart, and why.
    pub text_fault: Option<String>,
    pub bill: Option<BillPreview>,
    pub refusals: Vec<FieldWords>,
    pub asks: Vec<BillAsk>,
    pub checks: Vec<BillCheck>,
    /// A kept supplier whose name is nearly this one. Ask once; send the answer as `same_as`.
    pub maybe_same: Option<String>,
    /// A check holds the bill until the owner says to go on.
    pub held: bool,
    /// The due day was left out. Ask this, then send `due` as `already paid`, `today` or a date.
    pub due_question: Option<String>,
    /// For a text written as people write it: the words as Reeve read them, to show and to correct
    /// one field at a time (send them back as `words`).
    pub parsed: Option<BillWordsIn>,
    /// What stood in the text for each line of `parsed`, in the same order.
    pub sources: Vec<String>,
    /// What could not be read, to show beside the bill. The bill is not added until the owner says
    /// to go on (`accept` `unread`).
    pub unread: Vec<UnreadLine>,
    /// Which reading the written total settled, in words.
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnreadLine {
    pub line: usize,
    pub text: String,
    pub words: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BillPreview {
    pub supplier: String,
    pub number: String,
    pub part: String,
    pub bill_date: String,
    pub due_date: String,
    pub due_words: String,
    pub lines: Vec<BillLine>,
    /// The sum of the lines.
    pub total_text: String,
    /// What the bill says for the whole, when it says something.
    pub written_total_text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldWords {
    /// `supplier`, `number`, `part`, `bill_date`, `due`, `total`, `note`, `lines`, `what:0`, `quantity:0`, `price:0`, `line_total:0`.
    pub field: String,
    pub words: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BillAsk {
    pub field: String,
    pub smaller_text: String,
    pub larger_text: String,
    pub words: String,
}

/// What `POST /bills` takes: what `POST /bills/read` takes, and what the owner said to the checks.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct AddBill {
    pub text: Option<String>,
    pub words: Option<BillWordsIn>,
    pub answers: Vec<AskAnswer>,
    pub same_as: Option<String>,
    /// The `code` of each check that holds and that the owner read and goes on with.
    pub accept: Vec<String>,
    /// Keep the total that the bill says, for this reason (3 to 120 characters).
    pub keep_written: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BillAdded {
    pub revision: u64,
    pub message: String,
    /// `None`: nothing was added yet, and `read` says why.
    pub id: Option<String>,
    pub read: BillRead,
}

// ---- POST /bills/{id}, GET /bills/week, POST /bills/week/limit (T-DP-970) ----

/// One thing to do with a bill. Reeve only writes down what the owner did in their own bank app.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ChangeBill {
    /// Mark this many rupiah as paid, a part or all of what is open.
    pub pay: Option<u64>,
    /// The same amount of the same thing was written down a moment ago, the owner was asked, and it is
    /// other money.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub again: bool,
    /// Take back the mark of this payment, within ten minutes of making it.
    pub take_back: Option<u32>,
    /// Change the note of the bill. An empty note takes it away.
    pub note: Option<String>,
    /// Take the bill off the list. Not a bill that has a payment.
    pub remove: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BillDone {
    pub revision: u64,
    pub message: String,
    pub id: String,
}

/// What is due this week: today and the six days after it, and what is overdue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BillsWeek {
    pub revision: u64,
    /// Names exactly this list. Send it back with the yes.
    pub list_hash: String,
    /// `YYYY-MM-DD`.
    pub week_from: String,
    pub week_to: String,
    pub items: Vec<WeekItem>,
    pub total: i64,
    /// "Rp2,021,000".
    pub total_text: String,
    /// What the owner set as most to pay in one week. Only a warning.
    pub limit: Option<i64>,
    pub limit_text: Option<String>,
    /// "Rp500,000 over the limit you set."
    pub over_limit_text: Option<String>,
    /// The owner said yes to exactly this list.
    pub approved: bool,
    /// "Reeve pays nothing. You pay, and tell Reeve."
    pub says: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeekItem {
    pub bill: String,
    pub supplier: String,
    pub number: String,
    pub open: i64,
    pub open_text: String,
    pub due_date: String,
    pub due_words: String,
    pub overdue: bool,
}

/// The yes to a list, with the owner code. It pays nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApproveWeek {
    /// The `list_hash` of the list the owner looked at.
    pub list_hash: String,
    pub owner_code: Option<String>,
}

/// The card on the home screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BillsDue {
    /// "2 bills are due by 22 March, Rp2,021,000 together. Reeve pays nothing: you pay, and tell it."
    pub text: String,
    pub count: usize,
    pub total_text: String,
    /// How many of them are late.
    pub overdue: usize,
    /// The owner said yes to exactly this list.
    pub approved: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeekLimit {
    /// `null` takes the limit away.
    pub limit: Option<u64>,
}

// ---- GET /pay/{month}, POST /pay/{month}/person/{id}, POST /pay/advances, POST /pay/advances/{id} (T-PL-971) ----

/// How a person is paid for a month.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PayModeIn {
    /// One amount for the month, as on the pay list.
    Fixed { amount: u64 },
    /// A rate for one day and the days worked, counted in halves (18,5 days is 37).
    Daily { rate: u64, halves: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PayState {
    Draft,
    Approved,
}

/// The second computation of the draft (T-DP-972). Where it does not agree, the person has a fault
/// with both pays and the draft cannot be approved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PayCheck {
    pub agrees: bool,
    /// The sum of the pays of the second computation.
    pub second_total: i64,
}

/// The pay of one month. Reeve pays nothing: the owner pays in her own bank app and tells Reeve.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PayMonthView {
    pub revision: u64,
    /// `YYYY-MM`.
    pub month: String,
    /// "March 2027".
    pub month_text: String,
    pub state: PayState,
    /// Starts at 1; a change after the yes makes the next one.
    pub version: u32,
    /// Names exactly what was looked at. Send it back with the yes.
    pub hash: String,
    pub people: Vec<PayRow>,
    pub totals: PayTotals,
    /// Money given to people before their pay, with what is still open of it.
    pub advances: Vec<AdvanceRow>,
    /// Nobody has a fault: the figures can be looked at as a whole.
    pub ready: bool,
    pub check: PayCheck,
    /// "Reeve pays nothing. This is not checked against minimum wage, social insurance or tax."
    pub says: String,
    /// Corrections of an earlier month that wait for this pay: suggested, never put in by
    /// themselves.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suggested: Vec<PayCorrection>,
    /// In a draft: who was in the last month with a yes and is not in this one, and who is new.
    /// Neither computation can see that somebody was forgotten. It holds nothing back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub who_changed: Option<String>,
    /// In a month that an older program said yes to: "What was open of the advances at that time was
    /// not kept." Then the open advances are these words and no figure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub advances_note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PayRow {
    /// The id of the row on the pay list: `pay-1`.
    pub id: String,
    pub name: String,
    pub mode: PayModeIn,
    /// "18,5 days", for a person paid by the day.
    pub days_text: Option<String>,
    pub base_text: String,
    pub lines: Vec<PayLine>,
    pub extra_text: String,
    pub taken_off_text: String,
    /// Whole rupiah.
    pub pay: i64,
    pub pay_text: String,
    /// What was open of advances before this month's lines, and what is open after them.
    pub advance_open_text: String,
    pub advance_open_after_text: String,
    /// The advance asked for was more than was earned: the rest stays open.
    pub advance_clipped: bool,
    /// The day the owner said she paid, `YYYY-MM-DD`.
    pub paid_on: Option<String>,
    /// Why no pay can be made for this person yet.
    pub fault: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PayLine {
    /// The place in the list, from 0.
    pub index: usize,
    /// `bonus`, `cut`, `advance`, `correction_adds` or `correction_takes_off`.
    pub kind: String,
    /// What the line really adds or takes off: of an advance only what the pay can carry.
    pub amount_text: String,
    /// "of Rp600.000": the amount that was typed, when less than that was taken off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typed_text: Option<String>,
    pub reason: String,
}

/// A slip of one person for the owner's eyes only (T-DP-973). Nothing sends it: it is not in an
/// outbox, in the chat or in a receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SlipView {
    pub revision: u64,
    /// `YYYY-MM`.
    pub month: String,
    pub month_text: String,
    pub id: String,
    pub name: String,
    /// A slip of a draft says so; only an approved pay is final. A person who was marked paid
    /// stays approved when somebody else's pay is changed.
    pub state: PayState,
    /// The day the owner said she paid this person, `YYYY-MM-DD`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paid_on: Option<String>,
    pub base_text: String,
    pub days_text: Option<String>,
    pub lines: Vec<SlipLine>,
    pub pay_text: String,
    pub advance_open_after_text: String,
    pub says: String,
    /// The same slip as plain text, to copy.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SlipLine {
    /// "Bonus", "Cut", "Advance taken off", ...
    pub label: String,
    /// `+` or `-`.
    pub sign: String,
    pub amount_text: String,
    /// "of Rp600.000", as on [`PayLine`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typed_text: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PayTotals {
    pub base_text: String,
    pub extra_text: String,
    pub taken_off_text: String,
    pub pay: i64,
    pub pay_text: String,
    pub advance_open_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdvanceRow {
    pub id: u32,
    /// The id of the row on the pay list.
    pub person: String,
    pub name: String,
    /// `YYYY-MM-DD`: the day it was given. It counts in the month page on that day.
    pub date: String,
    pub amount_text: String,
    pub reason: String,
    /// It can be taken off the list while no pay has taken any of it.
    pub can_remove: bool,
}

/// One thing to change for a person in a month.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ChangePay {
    pub mode: Option<PayModeIn>,
    pub add_line: Option<NewPayLine>,
    /// The place in the list of lines, from 0.
    pub remove_line: Option<usize>,
    /// Put the suggested correction with this number into this pay (T-DP-974).
    pub use_correction: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewPayLine {
    pub kind: String,
    pub amount: u64,
    /// 3 to 120 characters.
    pub reason: String,
}

/// Money given to a person before their pay, in cash or by the bank. Write it down on the day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GiveAdvance {
    /// The id of the row on the pay list.
    pub person: String,
    pub amount: u64,
    pub reason: String,
    /// The day it was given, `YYYY-MM-DD`, today or before. Empty is today.
    #[serde(default)]
    pub date: Option<String>,
    /// The same amount of the same thing was written down a moment ago, the owner was asked, and it is
    /// other money.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub again: bool,
}

/// The yes to the pay of a month, with the owner code. It pays nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApprovePay {
    /// The `hash` of the pay the owner looked at.
    pub hash: String,
    pub owner_code: Option<String>,
}

/// `POST /pay/{month}/reopen`: the owner takes her yes back on purpose, for a month where nobody is
/// marked as paid yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReopenPay {
    pub owner_code: Option<String>,
}

/// The owner says she paid a person, or takes that back within ten minutes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarkPaid {
    pub paid: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ChangeAdvance {
    pub remove: bool,
}

// ---- GET /answers, POST /answers/{id}, POST /answer-classes/{id}, POST /facts, POST /facts/{id} ----

/// What the owner has answered before, and what the business says about itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Answers {
    pub revision: u64,
    /// Only classes with an answer in them.
    pub classes: Vec<AnswerClass>,
    pub facts: Vec<KnownFact>,
}

/// One kind of question, such as opening hours. Trust is earned for each kind on its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnswerClass {
    pub id: String,
    /// "Opening hours".
    pub name: String,
    pub trust: Trust,
    pub answers: Vec<SavedAnswer>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedAnswer {
    pub id: String,
    /// The question as a customer wrote it. Without who it was.
    pub question: String,
    pub answer: String,
    pub state: AnswerState,
    pub state_text: String,
    /// How often the owner gave this answer.
    pub given: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnswerState {
    InUse,
    /// A fact in it changed. It is not used until the owner has looked at it.
    LookAgain,
}

/// One thing the business says about itself: "Opening hours", "08:00 to 17:00".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnownFact {
    pub id: String,
    pub name: String,
    pub value: String,
    /// The answers that say it.
    pub used_in: Vec<String>,
}

/// Exactly one part is set.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ChangeAnswer {
    pub text: Option<String>,
    pub remove: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeClass {
    pub action: ClassAction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClassAction {
    /// The same as for an automation.
    AskAgain,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddFact {
    pub name: String,
    pub value: String,
}

/// Exactly one part is set.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ChangeFact {
    pub value: Option<String>,
    pub remove: bool,
}

// ---- GET /page ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    pub revision: u64,
    /// "This is a practice page. Nobody else can see it."
    pub notice: String,
    /// Newest first.
    pub posts: Vec<Post>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Post {
    pub text: String,
    pub when: When,
}

// ---- GET /receipts ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipts {
    pub revision: u64,
    pub adds_up: bool,
    /// What `adds_up` means in plain words, also what it does not prove.
    pub message: String,
    /// Newest first, at most 200.
    pub receipts: Vec<Receipt>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub number: u64,
    pub when: When,
    pub text: String,
    /// The first twelve letters of its fingerprint.
    pub fingerprint: String,
}

// ---- POST /pause and POST /practice/skip ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pause {
    pub on: bool,
    /// Needed to switch Reeve on again, not to pause it.
    #[serde(default)]
    pub owner_code: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Skip {
    pub to: SkipTo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkipTo {
    /// The next moment something is planned: a run, a message that leaves, a deadline.
    NextEvent,
    Hour,
    Day,
}

// ---- GET /backup, POST /backup, POST /recover (T-PL-964, KEP-35) ----

/// Where the copies of the workspace stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackupMode {
    /// Nothing is set up. `asks` says if the day asks for it now.
    Off,
    /// A folder is chosen. The recovery code has to be made.
    NeedsCode,
    /// The recovery code was shown once. It has to be typed back before the first copy.
    NeedsTypedBack,
    /// Copies are made, and the last one worked less than three days ago.
    Working,
    /// The last copy that worked is more than three days old, or none worked yet. `reason` says why.
    Late,
    /// Another Reeve took over from a copy (T-PL-965). This one writes no copies and sends nothing.
    Retired,
}

/// How old a copy is allowed to get before it goes: the last day by the hour, then by the day, then
/// by the week.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CopyKind {
    Hour,
    Day,
    Week,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CopyRow {
    pub at: When,
    pub kind: CopyKind,
    /// Kilobytes, rounded up.
    pub kb: u64,
}

/// One recovery code that locks copies, from the day it was made. The newest is `current`. A copy
/// is opened with the code that was current on the day of the copy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CodeRow {
    pub since: When,
    pub current: bool,
    /// "Copies from 25 January to 3 February need this code."
    pub words: String,
}

/// `GET /backup`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackupView {
    pub revision: u64,
    pub mode: BackupMode,
    /// What to tell now, in plain words: why a copy matters, or what went wrong.
    pub message: String,
    /// The day asks for a copy: once the first automation is approved, and not while the owner
    /// said "later".
    pub asks: bool,
    pub folder: Option<String>,
    /// For example that the folder is on the same disk as Reeve.
    pub warning: Option<String>,
    pub last_worked: Option<When>,
    pub last_try: Option<When>,
    /// Fixed words of why the last try failed: `folder_gone`, `disk_full`, `no_right`, `other`.
    pub reason: Option<String>,
    pub next_copy: Option<When>,
    /// Newest first.
    pub copies: Vec<CopyRow>,
    /// Newest first.
    pub codes: Vec<CodeRow>,
    /// When the owner last typed the code to see that it still opens the newest copy.
    pub checked: Option<When>,
    /// A month has passed since: the day asks for it.
    pub check_due: bool,
    /// "Is this your only Reeve?", asked when the folder has not been there for a day.
    pub question: Option<Question>,
    /// What happens when the code is lost. Shown before the code and again after.
    pub lost_code: String,
}

/// `POST /backup`. Exactly one part is set; `owner_code` goes with `new_code`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct BackupCall {
    /// Where the copies go. A folder outside the workspace; a test file is written and read back.
    pub folder: Option<String>,
    /// Makes the recovery code. Answered once, in `code`.
    pub make_code: bool,
    /// The recovery code typed back, to start (and to see that it was written down right).
    pub typed_back: Option<String>,
    /// Make a copy now.
    pub now: bool,
    /// "Later": the day asks again in a week.
    pub later: bool,
    /// The answer to "Is this your only Reeve?": `true` holds for seven days or until the folder is
    /// back.
    pub only_reeve: Option<bool>,
    /// The recovery code, typed to see that it still opens the newest copy. Nothing is changed.
    pub check_code: Option<String>,
    /// A new recovery code, while the program runs. Asks for `owner_code`. Answered once, in `code`.
    pub new_code: bool,
    pub owner_code: Option<String>,
}

/// What `POST /backup` answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackupDone {
    pub revision: u64,
    pub message: String,
    /// The recovery code, shown this once and never again. 24 letters and digits in six groups.
    /// The screen must say that nobody can read the copies without it, and must not keep it.
    pub code: Option<String>,
}

/// `POST /recover`: the owner code is forgotten. The recovery code makes a new one. It also sends
/// everything that earned a "by itself" back to asking, and leaves Reeve locked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recover {
    pub recovery_code: String,
    pub new_owner_code: String,
}

// ---- GET /restore, POST /restore (T-PL-965, KEP-35) ----

/// Where the card of a restored Reeve stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RestoreMode {
    /// This Reeve was not put back from a copy. Nothing to show.
    None,
    /// Nothing leaves. The owner has to see what the old Reeve may have sent since the copy, and
    /// answers once with the owner code.
    Card,
    /// The card is answered and Reeve goes on, but some people may have written STOP since the copy:
    /// nothing goes to them until the owner has said for each, or for all.
    People,
    /// All is answered. The facts stay to be read.
    Done,
}

/// What the owner says about one message that was due between the copy and now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineAnswer {
    /// Not answered. It does not go.
    Open,
    /// "It left." It is marked as sent: never again.
    Left,
    /// "It did not." It asks as usual.
    DidNot,
}

/// What the owner says about one person who may have written STOP since the copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SinceCopy {
    /// Not said. Nothing goes to them.
    Open,
    /// "They stopped." Written as a STOP.
    Stopped,
    /// "They did not." Messages to them can go.
    NotStopped,
}

/// One message that the old Reeve may have sent. Reeve cannot know if it did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RestoreLine {
    pub id: String,
    pub alias: String,
    pub name: String,
    /// "Rent reminder, for the rent due 1 February."
    pub what: String,
    /// When it was due to leave.
    pub due: When,
    pub answer: LineAnswer,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RestorePerson {
    pub alias: String,
    pub name: String,
    pub answer: SinceCopy,
}

/// `GET /restore`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RestoreView {
    pub revision: u64,
    pub mode: RestoreMode,
    /// "This is a copy from Monday 25 January, 09:00. Since then the old Reeve may have sent these:"
    pub message: String,
    /// When the copy was made, and when it was put back.
    pub taken: Option<When>,
    pub restored: Option<When>,
    pub lines: Vec<RestoreLine>,
    pub people: Vec<RestorePerson>,
    /// "Somebody you removed or erased since then may be here again." Always said on the card.
    pub removed_again: String,
    /// "2 people you erased since then are erased again." Empty when nobody was erased since the
    /// copy that the folder of the copies knows of.
    pub erased_again: String,
    /// What Reeve cannot know without a server, in plain words, one line each.
    pub cannot_know: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineSaid {
    Left,
    DidNot,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LineCall {
    pub id: String,
    pub answer: LineSaid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersonCall {
    pub alias: String,
    /// `true`: they wrote STOP. `false`: they did not.
    pub stopped: bool,
}

/// `POST /restore`: the answers. A message that is not answered does not go. A person who is not
/// answered (and not covered by `nobody_stopped`) gets nothing. The owner code is needed because
/// this lets messages leave again.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct RestoreCall {
    pub lines: Vec<LineCall>,
    pub people: Vec<PersonCall>,
    /// Says for everybody who is still open that nobody stopped.
    pub nobody_stopped: bool,
    pub owner_code: Option<String>,
}

// ---- The channel by hand (KEP-39, T-CN-980) ----

/// `GET /hand`: the messages Reeve has prepared and the owner sends herself, in WhatsApp. Reeve
/// cannot see whether one was sent or whether it arrived, and never says so.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hand {
    pub revision: u64,
    /// How many wait for the owner: ready, opened and not answered, or later.
    pub open: u32,
    pub messages: Vec<HandMessage>,
    pub follow: HandFollow,
    /// Always the same plain sentence: Reeve prepares, you send, you tell Reeve.
    pub says: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandState {
    /// Approved and due; the button has not been pressed.
    Ready,
    /// The button was pressed. Not answered yet: it is not known whether it was sent.
    Opened,
    /// The owner says she sent it. Not that it arrived.
    Sent,
    /// The owner says she did not send it.
    NotSent,
    /// The owner says later: the button is there again.
    Later,
    /// Not right any more, and never sent as far as the owner said. `state_words` has the reason. One
    /// that may be out stays `opened`.
    Closed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandMessage {
    /// `hand-1`.
    pub id: String,
    /// Where a text by email is: waiting its ten minutes, sent, or not known. Not there for a text
    /// that goes by hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mail: Option<MailState>,
    /// What the owner sees before she presses for an email: the address, the subject, and whether
    /// anything really leaves. Not there for a person who gets texts by chat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by_email: Option<HandByEmail>,
    /// The code of the person on the list.
    pub person: String,
    pub name: String,
    /// Exactly the approved text.
    pub text: String,
    /// What it is about, in words: "Rent for March, Rp1.500.000".
    pub about: String,
    pub state: HandState,
    /// For the owner: "Ready", "Opened on 26 December. Not known if you sent it.", "You say you
    /// sent it on 26 December."
    pub state_words: String,
    /// The button is there: a valid number, a written permission, no STOP, and the hours allow it.
    pub can_open: bool,
    /// Why there is no button.
    pub why_not: Option<String>,
    /// For a second press: "You opened this on 26 December. It may be out already."
    pub warns: Option<String>,
    /// `YYYY-MM-DD`.
    pub opened_on: Option<String>,
    pub answered_on: Option<String>,
    /// "Did you send it?" while it is opened and not answered.
    pub question: Option<String>,
    /// "Has Ibu Sari paid since you sent it?" some days after she said sent, until answered.
    pub asks_came_in: Option<String>,
    /// The day the owner said it came in, `YYYY-MM-DD`.
    pub came_in_on: Option<String>,
}

/// A text that goes by email: where, under which subject, and what the press does (T-UX-750).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandByEmail {
    /// The address it goes to, as Reeve will use it. `null`: there is no valid address.
    pub to: Option<String>,
    pub subject: String,
    /// Practice: nothing leaves this computer. Email goes out in practice only for now.
    pub practice: bool,
    /// For the owner: "Practice: nothing really leaves. The email only stays on this computer."
    pub says: String,
    /// The press for an email is there: practice, a valid address, and the rules allow it.
    pub can_send: bool,
    /// When it goes, while it waits and can be taken back.
    pub leaves_at: Option<When>,
}

/// Who still owes after a message by hand, and what came in within 14 days of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandFollow {
    pub window_days: u32,
    pub still_open: Vec<HandOwes>,
    pub still_open_text: String,
    /// What came in within the window after a message.
    pub came_in: Vec<HandOwes>,
    pub came_in_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandOwes {
    pub person: String,
    pub name: String,
    /// Whole rupiah.
    pub amount: u64,
    pub amount_text: String,
    /// The due date, `YYYY-MM-DD`.
    pub due: String,
    /// The day the owner said she sent a message about it.
    pub sent_on: Option<String>,
    pub came_in_on: Option<String>,
}

/// `POST /hand/{id}/open`: the owner presses the button.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct HandOpenIn {
    /// A second press: yes, open it although it may be out already.
    pub again: bool,
}

/// A text by email.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MailState {
    /// The owner pressed. It goes when ten minutes have passed and it is still right; until then it
    /// can be taken back.
    Waiting,
    /// The mail server took it. Not that it arrived or was read.
    Sent,
    /// It may be out: the answer of the mail server did not come. Reeve does not try again.
    Unknown,
}

/// `POST /hand/{id}/email`: send this text by email (practice only for now).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct HandEmailIn {}

/// What the press for an email gives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandEmailed {
    pub revision: u64,
    pub id: String,
    pub to: String,
    /// When it goes, and until when it can be taken back.
    pub leaves_at: When,
    /// "It goes at 14:10. You can take it back until then."
    pub says: String,
}

/// What a press gives. In business mode a link, in practice mode a practice page: never both.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandOpened {
    pub revision: u64,
    pub id: String,
    /// `https://wa.me/<digits>?text=...`, made now from the approved text. It holds a name's
    /// number: it is in this answer only, not in a log, a receipt, an error or the state.
    pub link: Option<String>,
    pub practice: Option<HandPractice>,
    /// "Did you send it?"
    pub question: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandPractice {
    pub to: String,
    pub text: String,
    /// "Practice: nothing was opened outside Reeve."
    pub says: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandAnswer {
    Sent,
    NotSent,
    Later,
}

/// `POST /hand/{id}/answer`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandAnswerIn {
    pub answer: HandAnswer,
}

/// `POST /hand/{id}/came-in`: some days after "sent", the owner says whether the money came in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandCameIn {
    pub paid: bool,
}

// ---- The money that has not come in yet (INC-10, T-PL-750) ----

/// `GET /promises`: who owes what, since when. The owner writes all of it; Reeve collects nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Promises {
    pub revision: u64,
    /// From how many people something is still to come in.
    pub people: u32,
    /// Whole rupiah, with what is disputed and without what the owner let go.
    pub open: u64,
    /// "Rp3.420.000 is not in yet, from 5 people."
    pub open_text: String,
    /// The part of it whose day is over.
    pub late: u64,
    pub late_text: String,
    /// What is open, the oldest day first.
    pub rows: Vec<PromiseRow>,
    /// Paid or let go, the newest first, at most 50.
    pub closed: Vec<PromiseRow>,
    /// "Has any of this come in?", once a day, as long as something is due. `null`: nothing to ask.
    pub ask: Option<PromiseAsk>,
    /// For whom a text may be prepared now.
    pub texts: PromiseTexts,
    /// Always the same plain sentence: Reeve collects nothing and holds no money.
    pub says: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PromiseKind {
    Service,
    Trip,
    Brand,
    Preorder,
    Rent,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PromiseState {
    Open,
    /// The person says it is wrong. It still counts as not in, and gets no text.
    Disputed,
    Paid,
    GivenUp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PromiseRow {
    /// `promise-1`.
    pub id: String,
    /// The code of the person on the people list.
    pub person: String,
    pub name: String,
    pub what: String,
    pub kind: PromiseKind,
    pub kind_words: String,
    pub amount: u64,
    pub amount_text: String,
    pub open: u64,
    pub open_text: String,
    /// `YYYY-MM-DD`.
    pub due: String,
    /// "12 days late", "today", "in 3 days". Not on what is closed.
    pub due_words: Option<String>,
    pub late: bool,
    /// The day the person named, `YYYY-MM-DD`.
    pub promised: Option<String>,
    pub promised_words: Option<String>,
    pub state: PromiseState,
    pub state_words: String,
    pub parts: Vec<PromisePart>,
    /// The last text about it. The text itself is in `GET /hand`.
    pub text: Option<PromiseText>,
    /// The monthly amount of the people list: its amount and day are changed there.
    pub monthly: bool,
    /// Why no text by hand is prepared about it: an approved reminder has it now.
    pub waits: Option<String>,
    /// Money may have come in from this person that is on no list. The owner looks and says so
    /// (`looked`); until then no text about money goes to them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub look: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PromisePart {
    pub id: u32,
    /// The day it came, `YYYY-MM-DD`.
    pub date: String,
    pub amount: u64,
    pub amount_text: String,
    pub taken_back: bool,
    /// For ten minutes after it was written down.
    pub can_take_back: bool,
}

/// `POST /promises`. Either `person` or `name`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddPromise {
    /// The code of somebody on the people list.
    #[serde(default)]
    pub person: Option<String>,
    /// A new name. They come on the people list, without a monthly amount.
    #[serde(default)]
    pub name: Option<String>,
    /// The name is on the list already, and this is another person.
    #[serde(default)]
    pub somebody_else: bool,
    pub what: String,
    pub kind: PromiseKind,
    /// Whole rupiah.
    pub amount: u64,
    /// `YYYY-MM-DD`.
    pub due: String,
    /// The same person, thing, amount and day is on the list already, and this is a second one.
    #[serde(default)]
    pub again: bool,
}

/// `POST /promises/{id}`: one thing at a time. A correction may hold several fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ChangePromise {
    /// Money that came, in whole rupiah.
    pub came: Option<u64>,
    /// With `came`: the day it came, `YYYY-MM-DD`. Left out: today.
    pub came_on: Option<String>,
    /// The same amount of the same thing was written down a moment ago, the owner was asked, and it is
    /// other money.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub again: bool,
    /// The number of a part, within ten minutes.
    pub take_back: Option<u32>,
    /// The day the person named, `YYYY-MM-DD`. An empty text takes it off.
    pub promised: Option<String>,
    /// They say it is wrong (`true`), or the owner looked and it is right (`false`).
    pub disputed: Option<bool>,
    /// Let it go (`true`), or open it again (`false`).
    pub given_up: Option<bool>,
    /// A correction, while something of it is open.
    pub what: Option<String>,
    pub kind: Option<PromiseKind>,
    pub amount: Option<u64>,
    pub due: Option<String>,
    /// Another person of the list, as long as no money came.
    pub person: Option<String>,
    /// The owner looked at a row that says `look`, and wrote down what was missing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub looked: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PromiseDone {
    pub revision: u64,
    pub message: String,
    pub id: String,
    /// The code of the person.
    pub person: String,
}

// ---- GET /erase/{alias}, POST /erase/{alias} (T-PL-969, KEP-36) ----

/// `GET /erase/{alias}`: what erasing one customer does, before it is done.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EraseView {
    pub revision: u64,
    pub person: Person,
    /// What goes for good, one line each: "Name and numbers", "Messages in the chat: 12 lines".
    pub goes: Vec<Fact>,
    /// What stays, and why: the receipts without a name, a STOP as a code.
    pub stays: Vec<Fact>,
    /// What the locked copies do: they forget the person within 8 weeks, and a restore erases them
    /// again.
    pub copies: String,
    /// Why it cannot be done now (money from them has not come in). `null`: it can.
    pub blocked: Option<String>,
    /// Always true: this cannot be taken back.
    pub needs_code: bool,
}

/// `POST /erase/{alias}`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct EraseCall {
    pub owner_code: Option<String>,
}

/// The question of the day. Each person is one press, and `none` is the press for "nobody".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PromiseAsk {
    /// `YYYY-MM-DD`, given back with the answer.
    pub day: String,
    pub question: String,
    pub people: Vec<PromiseAsked>,
    pub none: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PromiseAsked {
    pub person: String,
    pub name: String,
    /// What is due, in the owner's words.
    pub about: String,
    pub open: u64,
    pub open_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PromiseTexts {
    /// The codes of the people, the oldest day first.
    pub people: Vec<String>,
    /// Why there is no text for anybody, while something is due.
    pub why_not: Option<String>,
    /// For each person who says that something is wrong: which thing no text names. The owner reads
    /// it before the button.
    pub left_out: Vec<LeftOut>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeftOut {
    pub person: String,
    /// "Rina says this is wrong: foto nikah. The text leaves it out."
    pub words: String,
}

/// `POST /came-in`: the answer. From these people everything that is due came in today, from the
/// others not. A part of an amount goes through `POST /promises/{id}` first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CameIn {
    pub day: String,
    pub came: Vec<String>,
}

// ---- POST /promise-lines (T-CN-750) ----

/// Many lines from a chat or a sheet: a name, what it is for, an amount and a day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PromiseLines {
    pub text: String,
    /// One kind for the whole paste.
    pub kind: PromiseKind,
    /// For lines at `amount`: the line's number and the amount meant.
    #[serde(default)]
    pub amounts: BTreeMap<u32, u64>,
    /// For lines at `name`: the line's number and the name, one of the offered ones or more or
    /// fewer words from the beginning of the line.
    #[serde(default)]
    pub names: BTreeMap<u32, String>,
    /// For lines at `due`: the line's number and the day, `YYYY-MM-DD`.
    #[serde(default)]
    pub dues: BTreeMap<u32, String>,
    /// For lines at `who`: the line's number and the code of the person, or `new`.
    #[serde(default)]
    pub who: BTreeMap<u32, String>,
    /// Lines at `same` that are a second thing and not the same one.
    #[serde(default)]
    pub again: BTreeSet<u32>,
    /// Lines at `paid` that are still to come in.
    #[serde(default)]
    pub owed: BTreeSet<u32>,
    /// `false`: only read and show. `true`: add the good lines, all in one step.
    pub add: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PromisesRead {
    pub revision: u64,
    /// One line for the owner about all of it.
    pub message: String,
    /// How days are read, so that the owner looks at them.
    pub says: String,
    pub lines: Vec<PromiseLine>,
    /// How many lines can be added.
    pub good: u32,
    /// How many were added by this call.
    pub added: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PromiseLine {
    /// Its place in the pasted text, from 1.
    pub number: u32,
    pub text: String,
    pub state: PromiseLineState,
    pub name: Option<String>,
    /// The code of somebody on the people list. `null` in a good line: a new person.
    pub person: Option<String>,
    pub what: Option<String>,
    pub amount: Option<u64>,
    pub amount_text: Option<String>,
    /// `YYYY-MM-DD`.
    pub due: Option<String>,
    pub due_text: Option<String>,
    /// The question, or why it is not added. `null` for a good line.
    pub problem: Option<String>,
    /// Set at `amount`: the amounts it can be.
    pub choices: Vec<AmountChoice>,
    /// Set at `name`: where the name may end.
    pub names: Vec<String>,
    /// Set at `who`: the people with this name.
    pub people: Vec<PromisePerson>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PromiseLineState {
    /// Will be added.
    Good,
    /// It is not sure where the name ends and what it is for begins.
    Name,
    /// The line says that it is paid. It is added only after "not paid yet".
    Paid,
    /// The amount can be read two ways, there are two, or something beside it can change it.
    Amount,
    /// There is no day, or one that Reeve cannot use. A field for a day.
    Due,
    /// More than one person has this name.
    Who,
    /// The same person, amount and day is on the list, or further up in the paste.
    Same,
    Unreadable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PromisePerson {
    pub person: String,
    pub name: String,
    /// What tells them apart: something they owe.
    pub about: String,
}

// ---- GET /came-after (T-DP-751) ----

/// What came in within 14 days after a text the owner says was sent. The word is "after".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CameAfter {
    pub revision: u64,
    pub window_days: u32,
    /// Everything of the list that came in, whole rupiah.
    pub came: u64,
    pub came_text: String,
    /// The part of it that came within the days after a text.
    pub after: u64,
    /// "Rp2.000.000 came in within 14 days after a text you sent."
    pub after_text: String,
    pub texts: CameTexts,
    /// How many days late things were paid, before the first text and since. `null`: nothing yet.
    pub before_first_text: Option<CameDays>,
    pub since_first_text: Option<CameDays>,
    /// The last twelve weeks in which something came in or was sent, the newest last.
    pub weeks: Vec<CameWeek>,
    /// Parts that are on the list and have no receipt. They are not counted. Not 0: something is
    /// wrong with the records.
    pub without_receipt: u32,
    /// Always the same plain sentence about what this figure does not show.
    pub says: String,
}

/// Texts about money, by what the owner said about them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CameTexts {
    pub sent: u32,
    pub ready: u32,
    pub not_sent: u32,
    /// Opened, and the owner has not said whether it was sent.
    pub not_known: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CameDays {
    /// The middle one, in days after the due day.
    pub middle: u32,
    /// Over how many things.
    pub things: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CameWeek {
    /// The Monday, `YYYY-MM-DD`.
    pub from: String,
    pub from_text: String,
    pub came: u64,
    pub came_text: String,
    pub after: u64,
    pub after_text: String,
    pub sent: u32,
}

// ---- POST /promise-text (T-CT-750) ----

/// One text for one person, about everything that is due from them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MakeText {
    pub person: String,
    /// The owner's own words. Left out: Reeve writes it from the list.
    #[serde(default)]
    pub text: Option<String>,
    /// Answers to "is 1234567890 an amount of money?": the number as it stood in `ask`, and `true`
    /// when it is money.
    #[serde(default)]
    pub numbers: BTreeMap<String, bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextMade {
    pub revision: u64,
    /// `hand-3`, for `POST /hand/{id}/open`.
    pub id: String,
    pub text: String,
    /// What it does not name, because the person says that it is wrong.
    pub left_out: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PromiseText {
    pub id: String,
    pub state: HandState,
    pub words: String,
}

// ---- GET /desk (T-UX-751) ----

/// What needs the owner now: at most three things in a fixed order, and how many more there are.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Desk {
    pub revision: u64,
    /// When Reeve looked last.
    pub looked: When,
    /// Set on the day Reeve is back after two days off or more. It stands first.
    pub away: Option<String>,
    pub paused: Option<String>,
    /// Set when there is nothing to decide.
    pub nothing: Option<String>,
    pub things: Vec<DeskThing>,
    pub more: u32,
    /// "4 more can wait", or "2 more end today" when that is so.
    pub more_text: Option<String>,
    /// The same figure as in `GET /came-after`.
    pub after: u64,
    /// `null` until the owner has sent a first text.
    pub after_text: Option<String>,
    /// Ways to start, only of parts that are built. A press opens a screen; nothing is filled in.
    pub starts: Vec<DeskStart>,
    /// Nothing is written down yet: no person, bill, automation or money owed. The desk is the
    /// starts then.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub first: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeskStart {
    pub id: StartKind,
    pub title: String,
    /// What comes out of it.
    pub line: String,
}

/// Which screen a start opens, and which box on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartKind {
    /// "Not in yet", with the box to add one.
    Owed,
    /// The bills, with the box to paste one.
    Bill,
    /// The box for a wish, with the ready sentences open.
    Remind,
    /// The box for a wish.
    Own,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeskThing {
    /// The id of the decision or of the text by hand; `promises`, `bills`, and `hand` for more than
    /// one text, for those screens.
    pub id: String,
    pub kind: DeskKind,
    pub title: String,
    pub line: String,
}

/// Which screen a press opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeskKind {
    Promises,
    Hand,
    Bills,
    Decision,
}

// ---- The month page (T-CN-972) ----

/// `GET /month/{month}`: what the owner told Reeve about money, counted in the month in which it
/// came in or went out. It is not books, not a tax figure and not advice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MonthPage {
    pub revision: u64,
    /// `YYYY-MM`.
    pub month: String,
    pub month_text: String,
    /// People marked as paid, parts of what people owed, and what was typed.
    pub came_in: MonthPart,
    /// Bills paid, and the pay marked as paid, and the advances given, each on its own day.
    pub went_out_bills: MonthPart,
    pub went_out_pay: MonthPart,
    pub went_out_advances: MonthPart,
    /// Pay and advances together.
    pub went_out_pay_and_advances_text: String,
    pub went_out: i64,
    pub went_out_text: String,
    /// Came in minus went out, of what is written here. Can be below zero.
    pub left: i64,
    pub left_text: String,
    /// At the end of the month: bills not paid yet.
    pub open_bills: MonthPart,
    /// Pay approved and not yet marked as paid.
    pub open_pay: MonthPart,
    /// What is left if everything still open is paid: the open bills and the approved pay that is
    /// not marked as paid. What staff owe stays outside.
    pub left_if_paid: i64,
    pub left_if_paid_text: String,
    /// What staff still owe of advances, a line of its own and not counted above.
    pub staff_owe: MonthPart,
    /// Nothing at all was written for this month.
    pub empty: bool,
    /// Always the same plain sentence.
    pub says: String,
    /// The same page as plain text, to copy.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MonthPart {
    pub rows: Vec<MonthRow>,
    /// How many rows.
    pub count: u32,
    pub total: i64,
    pub total_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MonthRow {
    /// A person, a supplier or the note of a typed line.
    pub what: String,
    /// The day it counts on, `YYYY-MM-DD`.
    pub day: String,
    pub amount: i64,
    pub amount_text: String,
    /// The number of a typed line, to change or remove it.
    pub typed_id: Option<u32>,
    /// Where it was written down: "typed, not checked" for what the owner typed, "from what they
    /// owed" for a part of a promise.
    pub words: Option<String>,
}

/// `POST /month/{month}/typed`: money that came in and Reeve cannot know, typed by the owner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddTyped {
    /// 3 to 80 characters.
    pub note: String,
    /// Whole rupiah, at least Rp1.
    pub amount: u64,
    /// `YYYY-MM-DD`, in that month. Without it: today, or the last day of a month that is over.
    pub day: Option<String>,
    /// The same amount of the same thing was written down a moment ago, the owner was asked, and it is
    /// other money.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub again: bool,
}

/// `POST /month/{month}/typed/{n}`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ChangeTyped {
    pub note: Option<String>,
    pub amount: Option<u64>,
    pub remove: bool,
}

// ---- What things cost (T-DP-756) ----

/// `GET /things`: every thing in the files of the owner, what sells most first, and what is asked
/// about them now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Things {
    pub revision: u64,
    /// At most ten for each file that was read. Empty: nothing to ask.
    pub questions: Vec<ThingQuestion>,
    pub things: Vec<ThingRow>,
    /// The file that was read last. `null`: none yet.
    pub file: Option<FileRead>,
    /// The day of the last sale in the files, `YYYY-MM-DD`: `sold` counts the 30 days up to it.
    pub sold_until: Option<String>,
    /// Always the same plain sentence.
    pub says: String,
}

/// For the button "since the first day of this file".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileRead {
    /// "Monday 25 January".
    pub read_text: String,
    /// `YYYY-MM-DD`, and in words.
    pub first: String,
    pub first_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThingQuestion {
    /// The address for `POST /things/{id}`.
    pub id: String,
    pub words: String,
    /// The day of its first sale in the files, `YYYY-MM-DD`, and in words.
    pub first_day: String,
    pub first_day_text: String,
    /// Prices on supplier bills with the same words. A press puts one in; nothing goes in by itself.
    pub offers: Vec<CostOffer>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CostOffer {
    /// The bill it stands on: "B001".
    pub bill: String,
    /// The price of one unit of the bill, which can be another unit than the one that is sold.
    pub amount: u64,
    pub amount_text: String,
    /// "Rp350,000 for one sack, on the bill of Toko Makmur of 3 January 2027 (4 sack)".
    pub words: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThingState {
    /// Nothing was said about its cost yet.
    NotSaid,
    /// "I do not know." Never shown as Rp0.
    Unknown,
    Cost,
    /// A service, an hour of work: nothing is bought for it.
    NoCost,
}

/// A name in a place. The same thing can have more than one; only the owner says so.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThingName {
    /// The code of the place: `shopee`.
    pub place: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThingRow {
    pub id: String,
    /// The first is what it is called.
    pub names: Vec<ThingName>,
    /// Sales less refunds in the 30 days up to `sold_until`. Can be below zero.
    pub sold: i64,
    pub sold_text: String,
    /// The first and the last day of a sale. `null`: no file has it now.
    pub first_day: Option<String>,
    pub last_day: Option<String>,
    pub state: ThingState,
    /// What it costs now, or why there is no figure: "Rp5,000", "not said yet".
    pub text: String,
    /// By their first day. A cost holds until the first day of the next one.
    pub costs: Vec<CostRow>,
    /// After "I do not know": the day from which it is asked again, in words.
    pub asked_again: Option<String>,
    /// Ids of things with the same words in another place: perhaps the same thing.
    pub like: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CostRow {
    /// `YYYY-MM-DD`, and in words.
    pub from: String,
    pub from_text: String,
    /// Whole rupiah for one piece. `null`: no cost of its own.
    pub amount: Option<u64>,
    pub text: String,
}

/// `POST /things/{id}`: exactly one of these. An id stays the same until two things are joined or
/// taken apart, so read `GET /things` again after that.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct SayThing {
    /// Whole rupiah for one piece. Rp0 is asked about once more: `ask` is `nothing`.
    pub cost: Option<u64>,
    /// The answer to that: yes, it costs nothing.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub nothing: bool,
    /// It has no cost of its own.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_cost: bool,
    /// The first day of `cost` or `no_cost`, `YYYY-MM-DD`: today or before.
    pub from: Option<String>,
    /// "I do not know."
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unknown: bool,
    /// It is the same thing as the one with this id, whose cost then holds for both.
    pub same_as: Option<String>,
    /// This name is a thing of its own again.
    pub apart: Option<ThingName>,
    /// Takes away the cost with this first day.
    pub take_back: Option<String>,
}

// ---- Ads (T-DP-757) ----

/// `GET /ads`: for every place and month with a sale, what is known of the ads, and what is asked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ads {
    pub revision: u64,
    /// The newest month first, at most ten. Empty: nothing to ask now.
    pub questions: Vec<AdQuestion>,
    /// The newest month first.
    pub periods: Vec<AdPeriod>,
    /// Always the same plain sentence.
    pub says: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdQuestion {
    /// The address for `POST /ads/{place}`.
    pub place: String,
    /// `YYYY-MM`.
    pub month: String,
    /// The days that are asked about, `YYYY-MM-DD`: send them back with the answer.
    pub from: String,
    pub to: String,
    pub words: String,
    /// `false`: the payouts took something for ads, so there is no button "no ads".
    pub can_be_none: bool,
    /// The first day of this place in the files. "No ads since then" is one press: `from` is this
    /// day, `to` the one of the question.
    pub no_ads_since: String,
    pub no_ads_since_text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdState {
    /// The owner said an amount for every day of it.
    Known,
    NoAds,
    NotSaid,
    /// Said for some of its days.
    Part,
    Unknown,
    /// The payouts took more for ads than the owner said: asked again.
    TookMore,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdPeriod {
    pub place: String,
    /// `YYYY-MM`, and in words.
    pub month: String,
    pub month_text: String,
    /// The days of the month that the files tell about, `YYYY-MM-DD`.
    pub from: String,
    pub to: String,
    pub state: AdState,
    /// Every figure of this place and month carries the words "before ads".
    pub before_ads: bool,
    /// All that was spent, together with `taken`. `null`: not known.
    pub amount: Option<u64>,
    /// "Rp500,000", "no ads", "before ads".
    pub text: String,
    /// What the place took from the payouts for ads. Known, and not all of it.
    pub taken: u64,
    pub taken_text: String,
    /// What the owner said about days of this month.
    pub told: Vec<AdTold>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdTold {
    /// `YYYY-MM-DD`: `take_back` takes these two days. They can go beyond the month.
    pub from: String,
    pub to: String,
    pub days_text: String,
    pub amount: Option<u64>,
    pub text: String,
}

/// `POST /ads/{place}`: the days, and exactly one of the others.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct SayAds {
    /// `YYYY-MM-DD`, until today at the latest. An amount is for days of one month.
    pub from: String,
    pub to: String,
    /// Whole rupiah: everything that was spent, together with what the payouts took.
    pub amount: Option<u64>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_ads: bool,
    /// "I do not know."
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unknown: bool,
    /// Takes away what was said for exactly these days.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub take_back: bool,
}

// ---- Money in more than one file (BR-034) ----

/// `GET /book-questions`: what only the owner can settle about the files, and what was answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BookQuestions {
    pub revision: u64,
    /// Until one is answered the book counts less, and the figures of the month say so.
    pub questions: Vec<BookQuestion>,
    pub answered: Vec<BookAnswered>,
    /// Always the same plain sentence.
    pub says: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BookQuestionKind {
    /// Days without an order in any file. A new file is an answer too.
    Orders,
    /// Money that a payout took away: a refund that the order file has already?
    Refund,
    /// Two files that may tell about the same money. The one read later does not count until then.
    SameMoney,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BookQuestion {
    /// The address for `POST /book-questions/{id}`. Another one when the days change.
    pub id: String,
    pub kind: BookQuestionKind,
    /// The code of the place, and its name.
    pub place: String,
    pub place_text: String,
    pub words: String,
    pub days: Vec<BookDays>,
    pub choices: Vec<BookChoice>,
    /// The owner said "not now": do not show it by itself, only where the owner looks for it.
    pub put_aside: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BookDays {
    /// `YYYY-MM-DD`, both of them in it.
    pub from: String,
    pub to: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BookChoice {
    /// Send this back as `answer`: `yes`, `no`, `none` or `later`.
    pub answer: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BookAnswered {
    /// `POST /book-questions/{id}` with `take_back` takes it away.
    pub id: String,
    pub text: String,
}

/// `POST /book-questions/{id}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SayBook {
    /// One of the `choices` of the question, or `take_back` for an answer.
    pub answer: String,
}

// ---- What is left (T-DP-758) ----

/// `GET /earned`: the newest month with a sale. `GET /earned/{YYYY-MM}`: that month.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Earned {
    pub revision: u64,
    /// Every month with money in it, the newest first. Empty: no file was read in yet.
    pub months: Vec<EarnedMonth>,
    /// The month that is shown. `null`: none yet, and then `things` is empty and `total` is `null`.
    pub month: Option<EarnedMonth>,
    /// What sold most first; what belongs to no thing last, with the id `rest`.
    pub things: Vec<EarnedRow>,
    /// All of them together, with the id `all`.
    pub total: Option<EarnedRow>,
    pub payout: Option<EarnedPayout>,
    /// Always the same plain sentence.
    pub says: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EarnedMonth {
    /// `YYYY-MM`, and in words.
    pub month: String,
    pub text: String,
}

/// How sure a figure is. The worst of its parts wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EarnedMark {
    Sure,
    /// Something of it is not paid out yet.
    Provisional,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EarnedRow {
    /// `GET /earned/{YYYY-MM}/{id}` gives what is behind it.
    pub id: String,
    pub name: String,
    /// How many were sold. `null`: the files do not say, or it is not one thing.
    pub pieces: Option<u64>,
    /// Whole rupiah; below zero is a loss. `null`: unknown, never shown as Rp0.
    pub left: Option<i64>,
    /// "Rp9,400", "a loss of Rp1,200", "not known yet".
    pub text: String,
    /// The same for one piece. Empty for `all`: several things have no "one piece".
    pub each: Option<i64>,
    pub each_text: String,
    pub loss: bool,
    pub mark: EarnedMark,
    pub mark_text: String,
    /// Say "before ads" beside every figure of this row, and no button to keep, raise or stop.
    pub before_ads: bool,
    /// Why it is not sure or not known, and what changed it afterwards.
    pub notes: Vec<String>,
    /// What it is made of, in this order. A part without money is left out.
    pub parts: Vec<EarnedPart>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EarnedPart {
    /// `sales`, `refunds`, `fees`, `shipping`, `vouchers`, `tax`, `other`, `difference`, `ads`, `cost`.
    pub part: String,
    pub label: String,
    /// What goes out is below zero.
    pub amount: i64,
    pub text: String,
}

/// Does the month come to what was paid out?
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EarnedPayout {
    pub matches: bool,
    pub off: i64,
    pub words: String,
}

/// `GET /earned/{YYYY-MM}/{id}`: every line and every rule behind a figure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EarnedFrom {
    pub revision: u64,
    pub month: EarnedMonth,
    pub row: EarnedRow,
    /// By part, the newest first, at most 200 for each part.
    pub sources: Vec<EarnedSource>,
    /// What is not listed, so that the parts still add up.
    pub more: Vec<EarnedMore>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EarnedSource {
    pub part: String,
    pub amount: i64,
    pub text: String,
    pub words: String,
    /// `F001` and `Income!H6`: the file and the cell. `null` for a rule about what the owner said.
    pub file: Option<String>,
    pub cell: Option<String>,
    /// `cost`, `spread`, `share`, `payout_check` or `payout_total`. `null`: read as it is.
    pub rule: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EarnedMore {
    pub part: String,
    pub count: u64,
    pub amount: i64,
    pub text: String,
}

// ---- A correction of an earlier pay (T-DP-974) ----

/// The pay of a month that was said yes to cannot change. A mistake in it is fixed in a later
/// month: a line that adds or takes off, says which month it is for and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PayCorrection {
    pub id: u32,
    /// The id of the row on the pay list.
    pub person: String,
    pub name: String,
    /// `YYYY-MM`, the month whose pay was wrong, and in words.
    pub for_month: String,
    pub for_month_text: String,
    /// `true` adds to the pay it goes into; `false` takes off.
    pub adds: bool,
    pub amount: u64,
    pub amount_text: String,
    pub reason: String,
    /// The month whose pay it went into, `YYYY-MM`; `null` while it only waits.
    pub used_in: Option<String>,
}

/// `POST /pay/corrections`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewCorrection {
    pub person: String,
    /// `YYYY-MM`: a month whose pay was said yes to.
    pub for_month: String,
    pub adds: bool,
    /// Whole rupiah, at least Rp1.
    pub amount: u64,
    /// At most what is left of the 120 characters of a line after the words in front of it
    /// ("Fix for September 2027: ").
    pub reason: String,
}

/// `POST /pay/corrections/{n}`: takes away a correction that is not in a pay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeCorrection {
    pub remove: bool,
}
