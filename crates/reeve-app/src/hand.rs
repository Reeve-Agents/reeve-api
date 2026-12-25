//! T-CN-980: the channel by hand (KEP-39). Reeve prepares the message; the owner presses one button,
//! WhatsApp opens with the approved text, and she sends it herself and tells Reeve what happened.
//! Reeve never says it sent a message, and never that one arrived.
//!
//! Plan: `docs/06-design/delivery/INC-4R-plan.md`, section "The channel by hand". The shapes are in
//! `api/hand*.json`. A name or a number is in the state and in the answer to a press, and nowhere
//! else: no receipt, log, error or file name. The link is made at the press and kept nowhere.
//!
//! - After the yes, a message that is due and still true leaves the outbox with the reason
//!   `by_hand` and becomes one [`HandKept`]. No connector is called and no "sent" receipt is made.
//! - Whether it may still go is asked again at the press, by the same function as for the outbox
//!   (`leaving.rs`). Only what a link needs (a number, a length) is looked at here.
//! - What is not true any more is closed with its reason. One that was opened stays "not known": it
//!   may be out.
//! - "Sent" and "came in" are facts of a day. Another press adds to them and clears nothing.
//! - Not answered is not known. Nothing here ever goes by itself.

use crate::api::{
    Hand, HandAnswer, HandAnswerIn, HandCameIn, HandFollow, HandMessage, HandOpenIn, HandOpened,
    HandOwes, HandPractice, HandState, MailState, Tongue, Way,
};
use crate::chat::Channel;
use crate::core::Core;
use crate::leaving::{Cleared, Leaving, Looked, Not, Over, Yet, LATE};
use crate::parts::{OWNER, PAGE};
use crate::plan::{month_word, Both};
use crate::state::No;
use crate::words::{both, lang, pick};
use reeve_control::cost_card::rupiah;
use reeve_control::limits::ActionClass;
use reeve_control::outbox::{ItemStatus, KeyParts, OutboxItem};
use reeve_control::schedule::{wib_day, Date};
use reeve_receipts::{append_checked, sha256_hex, short_id, Body, DecisionBody};
use serde::{Deserialize, Serialize};

/// The id of the channel in the versions, the scopes and the receipts.
pub const BY_HAND: &str = "by-hand";
/// The days after a message in which what comes in is counted.
pub const FOLLOW_DAYS: u32 = 14;
/// The longest text, in characters after it is written for a link. A starting value, not what
/// WhatsApp accepts. [AWAITING DATA: tune on what WhatsApp opens.]
pub const LINK_TEXT_MAX: usize = 1_500;
/// Days after "sent" before Reeve asks whether the money came in, and again after "not yet".
const ASK_AFTER_DAYS: u64 = 3;
const DAY: u64 = 86_400;

impl Channel {
    /// Messages to customers wait for the owner's hands.
    pub fn by_hand() -> Channel {
        Channel {
            id: BY_HAND,
            name: Both::new("WhatsApp, sent by hand", "WhatsApp, dikirim sendiri"),
        }
    }
}

/// One message that waits for the owner's hands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandKept {
    /// `hand-1`.
    pub id: String,
    /// The code of the person.
    pub person: String,
    /// Exactly the approved text. In the state only.
    pub text: String,
    /// The due date it is about, `YYYY-MM-DD`, and the amount in whole rupiah.
    pub due: String,
    pub amount: u64,
    /// Other things it is about (promises of somebody else's making). Then `due` is empty and the
    /// money is counted there, not here.
    #[serde(default)]
    pub about: Vec<String>,
    /// The hash of what the list said about them when the text was written.
    #[serde(default)]
    pub facts: String,
    /// The key of the message in the outbox it left, for the receipts.
    pub key: String,
    pub state: HandState,
    /// Unix seconds.
    pub opened_at: Option<u64>,
    pub answered_at: Option<u64>,
    pub came_in_at: Option<u64>,
    /// The last press that the owner said she sent: its time. Never cleared, so that a later press
    /// and "not sent" do not take back that it was said once.
    #[serde(default)]
    pub sent_at: Option<u64>,
    /// The presses before it that she said she sent, the oldest first.
    #[serde(default)]
    pub sent_before: Vec<u64>,
    /// The owner said "not yet" to "has it come in?" at this time.
    #[serde(default)]
    pub not_yet_at: Option<u64>,
    /// How many times the button was pressed.
    pub presses: u32,
    /// When it became ready. Its yes holds until the end of that day.
    #[serde(default)]
    pub ready_at: u64,
    /// The run whose message it is.
    #[serde(default)]
    pub from: Option<HandFrom>,
    #[serde(default)]
    pub closed: Option<HandClosed>,
    /// A text that goes by email (T-CN-751): when the owner pressed for it and where it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mail: Option<MailOut>,
    /// The words about how to stop that went under this text of the owner's lists, kept at the
    /// press: what was shown and sent stays what it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
    /// The numbers it was opened to, each as the code that is kept of an address. The days of rest
    /// are of the number, also after somebody else on the list has it.
    #[serde(default)]
    pub to: Vec<String>,
}

/// One text on its way by email.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MailOut {
    pub staged_at: u64,
    /// Not before this moment: ten minutes after the press, and then when the hours allow.
    pub leaves_at: u64,
    pub state: MailState,
}

/// What the message was in the outbox: enough to ask later whether it is still true.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandFrom {
    pub workflow: String,
    pub version: String,
    pub run: Option<String>,
    pub about: Option<String>,
    pub any_hour: bool,
}

/// It cannot be opened any more.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandClosed {
    /// The code of the reason, as in the receipts of the outbox.
    pub why: String,
    pub at: u64,
    /// What follows from it was done: asked again, or nothing to ask.
    pub done: bool,
}

/// The code of a message whose day is over.
const NEXT_DAY: &str = "next_day";

impl HandKept {
    /// Every press that the owner said she sent, the oldest first.
    pub(crate) fn sends(&self) -> impl Iterator<Item = u64> + '_ {
        self.sent_before.iter().copied().chain(self.sent_at)
    }

    /// Nobody can have got it: never opened, or each time she said that it stayed.
    fn never_out(&self) -> bool {
        self.sends().next().is_none() && !matches!(self.state, HandState::Opened | HandState::Sent)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct HandBook {
    pub messages: Vec<HandKept>,
    /// How many were made, so that no id is given twice.
    pub given: u32,
    /// How a text reaches a person who is not on the usual way (T-CN-751).
    pub ways: std::collections::BTreeMap<String, Way>,
}

/// Why a message cannot be opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Why {
    /// It may not leave, by any way.
    Not(Not),
    NoNumber,
    TooLong,
    NoEmail,
}

impl Why {
    fn words(self, m: (&str, u64), hours: &crate::hours::Hours, t: Tongue) -> String {
        let (name, ready_at) = m;
        let (en, id) = match self {
            Why::Not(Not::Over(why)) => match why {
                Over::Paid => (
                    format!("{name} has paid."),
                    format!("{name} sudah bayar."),
                ),
                Over::LeftList => (
                    format!("{name} is not on the list any more."),
                    format!("{name} sudah tidak ada di daftar."),
                ),
                Over::Changed => (
                    "The name, day or amount in this message has changed.".into(),
                    "Nama, tanggal, atau jumlah di pesan ini sudah berubah.".into(),
                ),
                Over::Stopped => (
                    format!("{name} wrote STOP. Nothing goes to them."),
                    format!("{name} menulis STOP. Tidak ada yang dikirim kepada mereka."),
                ),
                Over::NoPermission => (
                    format!("{name} has no written permission to get messages."),
                    format!("{name} belum punya izin tertulis untuk menerima pesan."),
                ),
                Over::MaybeStop => (
                    "Words from this number may mean stop, and you have not said yet. Look at them first.".into(),
                    "Pesan dari nomor ini mungkin berarti berhenti, dan Anda belum menjawab. Lihat dulu.".into(),
                ),
                Over::Off => (
                    "Its automation was stopped or changed.".into(),
                    "Otomatisasinya dihentikan atau diubah.".into(),
                ),
                Over::Past => (
                    "The date in this message has passed.".into(),
                    "Tanggal di pesan ini sudah lewat.".into(),
                ),
                Over::Answer => (
                    "The answer or a fact in it has changed.".into(),
                    "Jawabannya atau fakta di dalamnya sudah berubah.".into(),
                ),
                Over::Named => (
                    "It names somebody on your lists.".into(),
                    "Teksnya menyebut orang di daftar Anda.".into(),
                ),
            },
            Why::Not(Not::Late) if ready_at == 0 => (
                "The day of this message is over.".into(),
                "Hari untuk pesan ini sudah lewat.".into(),
            ),
            Why::Not(Not::Late) => (
                format!("This message was for {}. Another day needs a new yes.", day_of(ready_at, Tongue::En)),
                format!("Pesan ini untuk {}. Untuk hari lain perlu persetujuan baru.", day_of(ready_at, Tongue::Id)),
            ),
            Why::Not(Not::Yet(yet)) => match yet {
                Yet::Paused => (
                    "Everything is paused. Start it again before you open a message.".into(),
                    "Semua sedang dijeda. Lanjutkan dulu sebelum membuka pesan.".into(),
                ),
                Yet::Restored => (
                    "Reeve was put back from a copy. First say what was sent since.".into(),
                    "Reeve dikembalikan dari salinan. Katakan dulu apa yang sudah terkirim sejak itu.".into(),
                ),
                Yet::OtherReeve => (
                    "Another Reeve may have taken over, so nothing leaves from here.".into(),
                    "Reeve lain mungkin sudah mengambil alih, jadi tidak ada yang keluar dari sini.".into(),
                ),
                Yet::MayStop => (
                    format!("Words from {name} may mean stop, and you have not said yet. Look at them first."),
                    format!("Kata-kata {name} mungkin berarti berhenti, dan Anda belum menjawab. Lihat dulu."),
                ),
                Yet::LookFirst => (
                    crate::promises::LOOK_FIRST[0].into(),
                    crate::promises::LOOK_FIRST[1].into(),
                ),
                // Said with the name and the day in `hand_words`.
                Yet::Rests(_) => (
                    "This number got a message in the last three days.".into(),
                    "Nomor ini dapat pesan dalam tiga hari terakhir.".into(),
                ),
                Yet::Night => (
                    format!(
                        "Messages are opened only from {} to {}.",
                        crate::hours::hhmm(hours.from),
                        crate::hours::hhmm(hours.until)
                    ),
                    format!(
                        "Pesan hanya dibuka dari pukul {} sampai {}.",
                        crate::hours::hhmm(hours.from),
                        crate::hours::hhmm(hours.until)
                    ),
                ),
            },
            Why::NoNumber => (
                format!("{name} has no valid phone number."),
                format!("{name} belum punya nomor telepon yang sah."),
            ),
            Why::NoEmail => (
                format!("{name} has no valid email address."),
                format!("{name} belum punya alamat email yang sah."),
            ),
            Why::TooLong => (
                format!("This message is too long for a WhatsApp link (more than {LINK_TEXT_MAX} characters). Shorten it."),
                format!("Pesan ini terlalu panjang untuk tautan WhatsApp (lebih dari {LINK_TEXT_MAX} karakter). Persingkat."),
            ),
        };
        match t {
            Tongue::En => en,
            Tongue::Id => id,
        }
    }
}

/// The text as a link carries it: every byte but a letter, a digit and `-_.~` is `%XX`.
pub fn link_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Whether a text fits a link. Counted after it is written for one, so that an emoji or a line
/// break counts as what it takes.
pub fn fits_a_link(text: &str) -> bool {
    link_text(text).len() <= LINK_TEXT_MAX
}

/// The digits of a kept number, `+6281200000011` to `6281200000011`; none for a number that is not
/// in the form the program keeps.
fn digits_of(phone: &str) -> Option<String> {
    let digits = phone.strip_prefix('+')?;
    ((8..=15).contains(&digits.len()) && digits.chars().all(|c| c.is_ascii_digit()))
        .then(|| digits.to_string())
}

fn date_words(date: Date, t: Tongue) -> String {
    format!("{} {}", date.day, month_word(date.month, lang(t)))
}

fn day_of(at: u64, t: Tongue) -> String {
    date_words(wib_day(at).0, t)
}

fn iso(at: u64) -> String {
    wib_day(at).0.to_string()
}

impl Core {
    /// Messages wait for the owner's own hands: nothing is said to go out by itself (T-UX-980).
    pub(crate) fn by_hand(&self) -> bool {
        self.channel.id == BY_HAND
    }

    /// The message as every way out is asked about it. `None`: kept by an older Reeve, which did
    /// not write down where it came from.
    fn hand_leaving(&self, m: &HandKept) -> Option<Leaving> {
        // About things somebody owes: the list says if it is true, and no automation.
        let promises = (!m.about.is_empty()).then(|| (m.about.clone(), m.facts.clone()));
        let none = HandFrom {
            workflow: "promises".into(),
            version: String::new(),
            run: None,
            about: None,
            any_hour: false,
        };
        let from = m.from.as_ref().or(promises.as_ref().map(|_| &none))?;
        Some(Leaving {
            parts: KeyParts {
                workflow_id: from.workflow.clone(),
                version_hash: from.version.clone(),
                tenant_alias: m.person.clone(),
                action_class: ActionClass::OutboundMessage,
                due_slot: iso(m.ready_at),
            },
            run: from.run.clone(),
            about: from.about.clone(),
            text: self.hand_text(m),
            at: m.ready_at,
            any_hour: from.any_hour,
            promises,
            by_hand: Some(m.id.clone()),
        })
    }

    /// The text as it goes: a text about money has the words about how to stop under it when this
    /// address never got them. Shown before the press, measured, and sent: all the same text.
    pub(crate) fn hand_text(&self, m: &HandKept) -> String {
        // The text of an automation already has them, as it was approved.
        if m.about.is_empty() {
            return m.text.clone();
        }
        let base = self.without_stop_words(&m.text);
        let words = match &m.line {
            Some(words) => Some(words.clone()),
            None => self.stop_words_on(&m.person, self.way_of(&m.person)),
        };
        match words {
            Some(words) => format!("{base}\n{words}"),
            None => base,
        }
    }

    /// What a link needs, whatever is in the message.
    fn no_link(&self, person: &str, text: &str) -> Option<Why> {
        // By email there is no link: it needs an address, and the text is read at the press.
        if self.way_of(person) == Way::Email {
            let ok = self.person(person).and_then(|p| p.email.as_deref());
            return ok
                .and_then(|e| reeve_connectors::mail_out::EmailAddress::parse(e).ok())
                .is_none()
                .then_some(Why::NoEmail);
        }
        let number = self.person(person).and_then(|p| p.phone.as_deref());
        if number.and_then(digits_of).is_none() {
            return Some(Why::NoNumber);
        }
        (!fits_a_link(text)).then_some(Why::TooLong)
    }

    /// May this message be opened now? Asked for the list and again at the press.
    pub(crate) fn hand_clear(&self, m: &HandKept, now: u64) -> Result<Cleared, Why> {
        let closed = m.closed.as_ref();
        if let Some(why) = closed.and_then(|c| Over::of_code(&c.why)) {
            return Err(Why::Not(Not::Over(why)));
        }
        if closed.is_some() {
            return Err(Why::Not(Not::Late));
        }
        let leaving = self.hand_leaving(m).ok_or(Why::Not(Not::Late))?;
        let cleared = self.clear(&leaving, now).map_err(Why::Not)?;
        self.no_link(&m.person, &self.hand_text(m))
            .map_or(Ok(cleared), Err)
    }

    pub(crate) fn hand_why(&self, m: &HandKept, now: u64) -> Option<Why> {
        self.hand_clear(m, now).err()
    }

    pub(crate) fn hand_words(&self, m: &HandKept, why: Why) -> Both {
        if let Why::Not(Not::Yet(Yet::Rests(rest))) = why {
            return self.rest_words(&m.person, rest);
        }
        if !m.about.is_empty() {
            let words = match why {
                Why::Not(Not::Over(Over::Changed)) => Some((
                    "The list has changed since this message was written. Prepare it again.",
                    "Daftarnya sudah berubah sejak pesan ini ditulis. Siapkan lagi.",
                )),
                Why::Not(Not::Late) => Some((
                    "This message was for another day. First say what has come in today, then prepare it again.",
                    "Pesan ini untuk hari lain. Katakan dulu apa yang sudah masuk hari ini, lalu siapkan lagi.",
                )),
                _ => None,
            };
            if let Some((en, id)) = words {
                return Both::new(en, id);
            }
        }
        // Too long for a link: the words say where to shorten it, which is not at this button.
        if why == Why::TooLong {
            let answer = m.from.as_ref().is_some_and(|f| {
                matches!(
                    crate::trust::Who::of_workflow(&f.workflow),
                    crate::trust::Who::Answers(_)
                )
            });
            let (en, id) = if !m.about.is_empty() {
                (
                    format!("This message is too long for a WhatsApp link (more than {LINK_TEXT_MAX} characters). Prepare it again with fewer words."),
                    format!("Pesan ini terlalu panjang untuk tautan WhatsApp (lebih dari {LINK_TEXT_MAX} karakter). Siapkan lagi dengan kata yang lebih sedikit."),
                )
            } else if answer {
                (
                    format!("This answer is too long for a WhatsApp link (more than {LINK_TEXT_MAX} characters). It cannot be shortened here: write a shorter answer to the question."),
                    format!("Jawaban ini terlalu panjang untuk tautan WhatsApp (lebih dari {LINK_TEXT_MAX} karakter). Tidak bisa dipersingkat di sini: tulis jawaban yang lebih singkat untuk pertanyaannya."),
                )
            } else {
                (
                    format!("This message is too long for a WhatsApp link (more than {LINK_TEXT_MAX} characters), since the name, the amount or the business name changed. It cannot be shortened here: shorten the message in the automation."),
                    format!("Pesan ini terlalu panjang untuk tautan WhatsApp (lebih dari {LINK_TEXT_MAX} karakter), karena nama, jumlah, atau nama usaha berubah. Tidak bisa dipersingkat di sini: persingkat pesannya di otomatisasi."),
                )
            };
            return Both { en, id };
        }
        let (name, hours) = (self.name_of(&m.person), self.hours());
        both(|t| why.words((&name, m.ready_at), &hours, t))
    }

    pub(crate) fn hand_receipt(&mut self, m: &HandKept, action: &str, now: u64) -> Result<(), No> {
        let run = format!("hand-{}", short_id(&sha256_hex(m.key.as_bytes()), 16));
        // The code of the message and a hash of what happened: no name, no number, no text.
        let figures = format!("{action}|{}|{}|{:?}", m.id, m.presses, m.state);
        let ledger = self.ledger.as_mut().ok_or_else(No::stopped)?;
        let body = Body::Decision(DecisionBody {
            at: reeve_api::requests::wib_timestamp(now as i64),
            workspace: "owner-hand".into(),
            run_id: run.clone(),
            agent: "owner-hand".into(),
            conversation_id: run,
            trace_hash: sha256_hex(figures.as_bytes()),
            action: Some(action.into()),
            action_class: Some("outbound_message".into()),
            subject: None,
        });
        append_checked(ledger, &self.scanner, &body)
            .map(|_| ())
            .map_err(|e| No::stopped_by(&e))
    }

    pub(crate) fn hand_find(&self, id: &str) -> Result<usize, No> {
        self.state
            .hand
            .messages
            .iter()
            .position(|m| m.id == id)
            .ok_or_else(No::not_here)
    }

    /// Makes a message for the owner's hands about things somebody owes (T-CT-750). It is refused
    /// with the reason when it could not be opened now. Only the hours are left to the press.
    /// Returns the id.
    pub(crate) fn hand_make(
        &mut self,
        person: &str,
        text: String,
        about: Vec<String>,
        facts: String,
        amount: u64,
        now: u64,
    ) -> Result<String, No> {
        self.must_be_set_up()?;
        let id = format!("hand-{}", self.state.hand.given + 1);
        let kept = HandKept {
            id: id.clone(),
            person: person.to_string(),
            text,
            due: String::new(),
            amount,
            about,
            facts,
            key: format!("made-{id}"),
            state: HandState::Ready,
            opened_at: None,
            answered_at: None,
            came_in_at: None,
            sent_at: None,
            sent_before: Vec::new(),
            not_yet_at: None,
            presses: 0,
            ready_at: now,
            from: None,
            closed: None,
            mail: None,
            line: None,
            to: Vec::new(),
        };
        let why = self.hand_why(&kept, now);
        if let Some(why) = why.filter(|w| *w != Why::Not(Not::Yet(Yet::Night))) {
            let words = self.hand_words(&kept, why);
            return Err(No::not_accepted([&words.en, &words.id]));
        }
        self.state.hand.given += 1;
        self.state.hand.messages.push(kept);
        Ok(id)
    }

    /// Whether the owner will get a button for this message once it is ready. The hour is left out:
    /// it is looked at when the message is due and again at the press.
    pub(crate) fn hand_will_open(&self, item: &OutboxItem, now: u64) -> bool {
        let person = item.parts.tenant_alias.as_str();
        !self.may_have_stopped(person)
            && self.over(&self.leaving(item), now).is_none()
            && self.no_link(person, &item.text).is_none()
    }

    /// In this channel, a message that is due and still true is not sent: it becomes a message for
    /// the owner's hands, and leaves the outbox for that reason. What is for the owner or the page
    /// goes as before.
    pub(crate) fn take_by_hand(&mut self, _: &Looked, now: u64) -> Result<(), No> {
        let due: Vec<OutboxItem> = self
            .day
            .outbox
            .due(now)
            .into_iter()
            .filter(|i| {
                i.status == ItemStatus::Staged
                    && ![PAGE, OWNER].contains(&i.parts.tenant_alias.as_str())
            })
            .cloned()
            .collect();
        for item in due {
            let key = item.key.as_str().to_string();
            let m = self.leaving(&item);
            // Held, for example until the owner says what words that may mean stop meant.
            if self.clear(&m, now).is_err() {
                continue;
            }
            if !self.state.hand.messages.iter().any(|m| m.key == key) {
                let alias = item.parts.tenant_alias.clone();
                let Some(person) = self.person(&alias) else {
                    continue;
                };
                let due = item
                    .order_ref
                    .as_deref()
                    .and_then(|a| a.strip_prefix("due-"))
                    .and_then(|d| d.get(..10))
                    .unwrap_or_default()
                    .to_string();
                let amount = person.amount;
                self.state.hand.given += 1;
                let id = format!("hand-{}", self.state.hand.given);
                self.state.hand.messages.push(HandKept {
                    id,
                    person: alias,
                    text: item.text.clone(),
                    due,
                    amount,
                    about: Vec::new(),
                    facts: String::new(),
                    key,
                    state: HandState::Ready,
                    opened_at: None,
                    answered_at: None,
                    came_in_at: None,
                    not_yet_at: None,
                    sent_at: None,
                    sent_before: Vec::new(),
                    presses: 0,
                    ready_at: now,
                    from: Some(HandFrom {
                        workflow: m.parts.workflow_id,
                        version: m.parts.version_hash,
                        run: m.run,
                        about: m.about,
                        any_hour: m.any_hour,
                    }),
                    closed: None,
                    mail: None,
                    line: None,
                    to: Vec::new(),
                });
                // Kept before it leaves the outbox: a program that ends in between finds the
                // message in one of the two, never in neither.
                self.save()?;
            }
            self.end_message(&item, "by_hand", now)?;
        }
        Ok(())
    }

    /// Closes what is not true any more, and asks again where that is right. One that was opened
    /// waits for the owner's answer first: it may be out, and then there is nothing to ask.
    pub(crate) fn close_by_hand(&mut self, now: u64) -> Result<(), No> {
        for at in 0..self.state.hand.messages.len() {
            let mut m = self.state.hand.messages[at].clone();
            if m.closed.is_none() && m.state != HandState::Sent {
                let Some(Why::Not(not)) = self.hand_why(&m, now) else {
                    continue;
                };
                let (code, words) = match not {
                    Not::Yet(_) => continue,
                    Not::Late => (NEXT_DAY, None),
                    Not::Over(why) => (why.code(), Some(self.hand_words(&m, Why::Not(not)))),
                };
                self.hand_receipt(&m, "hand_closed", now)?;
                m.closed = Some(HandClosed {
                    why: code.into(),
                    at: now,
                    done: false,
                });
                // About a text from the list the owner reads there, unless it may be out.
                let tells = m.about.is_empty() || m.state == HandState::Opened;
                if let Some(words) = words.filter(|_| tells) {
                    self.tell_closed(&m, &words, now);
                }
                self.state.hand.messages[at] = m.clone();
            }
            let Some(closed) = m.closed.as_ref().filter(|c| !c.done) else {
                continue;
            };
            if m.state == HandState::Opened {
                continue;
            }
            // The card first: a program that ends in between asks under the same key.
            if let Some(leaving) = self
                .hand_leaving(&m)
                .filter(|l| l.promises.is_none() && m.never_out())
            {
                let over = Over::of_code(&closed.why);
                match over {
                    Some(Over::Changed) => self.ask_with_new_words(&leaving, &m.key, now)?,
                    // An answer to somebody who still waits for one.
                    Some(why) => {
                        let run = leaving.run.as_deref().unwrap_or_default();
                        let reply = self.reply_of(&leaving.parts, run, &m.text);
                        self.answer_over(reply, why, now)?;
                    }
                    // She said that she does not send it: not asked again by itself.
                    None if m.state == HandState::NotSent => {}
                    None if self.over(&leaving, now).is_none() => {
                        self.ask_for_today(&leaving, LATE, now)?;
                    }
                    None => {}
                }
            }
            if let Some(closed) = &mut self.state.hand.messages[at].closed {
                closed.done = true;
            }
        }
        Ok(())
    }

    fn tell_closed(&mut self, m: &HandKept, words: &Both, now: u64) {
        let name = self.name_of(&m.person);
        let out = (m.state == HandState::Opened)
            .then_some(m.opened_at)
            .flatten();
        let text = both(|t| {
            let out = match (out, t) {
                (None, _) => String::new(),
                (Some(at), Tongue::En) => {
                    format!(
                        " You opened it on {}. It may be out already.",
                        day_of(at, t)
                    )
                }
                (Some(at), Tongue::Id) => format!(
                    " Anda membukanya pada {}. Mungkin sudah terkirim.",
                    day_of(at, t)
                ),
            };
            let words = words.get(lang(t));
            match t {
                Tongue::En => format!("The message to {name} is closed. {words}{out}"),
                Tongue::Id => format!("Pesan untuk {name} ditutup. {words}{out}"),
            }
        });
        self.tell_once(now, format!("hand-closed:{}", m.id), text);
    }

    fn hand_row(&self, m: &HandKept, now: u64, t: Tongue) -> HandMessage {
        let name = self.names(&m.person);
        let name = pick(t, &name.en, &name.id).to_string();
        let why = self.hand_why(m, now);
        let why_not = why.map(|w| self.hand_words(m, w).get(lang(t)).to_string());
        // Closed, and nobody can have got it: there is nothing more to say about it.
        let over = m
            .closed
            .as_ref()
            .filter(|_| m.state != HandState::Opened && m.state != HandState::Sent);
        let last_sent = m.sends().last();
        let day = |at: Option<u64>| at.map(|a| day_of(a, t)).unwrap_or_default();
        let money = rupiah(m.amount, lang(t));
        let about = if m.due.is_empty() {
            format!("{} {money}", pick(t, "Reminder:", "Pengingat:"))
        } else {
            let due = m
                .due
                .split('-')
                .filter_map(|p| p.parse::<u32>().ok())
                .collect::<Vec<_>>();
            match due[..] {
                [_, month, d] => format!(
                    "{} {money}, {} {d} {}",
                    pick(t, "Reminder:", "Pengingat:"),
                    pick(t, "due", "jatuh tempo"),
                    month_word(month, lang(t))
                ),
                _ => format!("{} {money}", pick(t, "Reminder:", "Pengingat:")),
            }
        };
        let state_words = match m.state {
            _ if m.mail.is_some() => self.mail_words(m, t),
            _ if over.is_some() => {
                let on = day(over.map(|c| c.at));
                let why = why_not.clone().unwrap_or_default();
                match t {
                    Tongue::En => format!("Closed on {on}. {why}"),
                    Tongue::Id => format!("Ditutup pada {on}. {why}"),
                }
            }
            // Only shown, never kept.
            HandState::Closed => String::new(),
            HandState::Ready if self.way_of(&m.person) == Way::Email && m.mail.is_none() => {
                if why.is_some() {
                    pick(t, "Ready, but it cannot be sent.", "Siap, tetapi belum bisa dikirim.")
                } else {
                    pick(t, "Ready. Not sent yet.", "Siap. Belum dikirim.")
                }
                .into()
            }
            HandState::Ready if why.is_some() => pick(
                t,
                "Ready, but it cannot be opened.",
                "Siap, tetapi belum bisa dibuka.",
            )
            .into(),
            HandState::Ready => {
                pick(t, "Ready. Nothing was opened yet.", "Siap. Belum dibuka.").into()
            }
            HandState::Opened if last_sent.is_some() => match t {
                Tongue::En => format!(
                    "You say you sent it on {}. Opened again on {}, not known if you sent it again.",
                    day(last_sent),
                    day(m.opened_at)
                ),
                Tongue::Id => format!(
                    "Anda bilang sudah mengirimnya pada {}. Dibuka lagi pada {}, belum diketahui apakah terkirim lagi.",
                    day(last_sent),
                    day(m.opened_at)
                ),
            },
            HandState::Opened => match t {
                Tongue::En => format!("Opened on {}. Not known if you sent it.", day(m.opened_at)),
                Tongue::Id => format!(
                    "Dibuka pada {}. Belum diketahui apakah Anda sudah mengirimnya.",
                    day(m.opened_at)
                ),
            },
            HandState::Sent => match t {
                Tongue::En => format!("You say you sent it on {}.", day(m.answered_at)),
                Tongue::Id => format!("Anda bilang sudah mengirimnya pada {}.", day(m.answered_at)),
            },
            HandState::NotSent => match t {
                Tongue::En => format!("You say you did not send it ({}).", day(m.answered_at)),
                Tongue::Id => format!("Anda bilang belum mengirimnya ({}).", day(m.answered_at)),
            },
            HandState::Later => match t {
                Tongue::En => format!("You will send it later (said on {}).", day(m.answered_at)),
                Tongue::Id => format!(
                    "Anda akan mengirimnya nanti (dikatakan pada {}).",
                    day(m.answered_at)
                ),
            },
        };
        let warns = (m.presses > 0 && matches!(m.state, HandState::Opened | HandState::Sent)).then(
            || match (m.state, t) {
                (HandState::Sent, Tongue::En) => format!(
                    "You said you sent this on {}. It may be out already.",
                    day(m.answered_at)
                ),
                (HandState::Sent, Tongue::Id) => format!(
                    "Anda bilang sudah mengirim ini pada {}. Mungkin sudah terkirim.",
                    day(m.answered_at)
                ),
                (_, Tongue::En) => format!(
                    "You opened this on {}. It may be out already.",
                    day(m.opened_at)
                ),
                (_, Tongue::Id) => format!(
                    "Anda membukanya pada {}. Mungkin sudah terkirim.",
                    day(m.opened_at)
                ),
            },
        );
        let asks = m.about.is_empty()
            && !self.hand_paid(m)
            && last_sent
                .map(|sent| sent.max(m.not_yet_at.unwrap_or(0)))
                .is_some_and(|since| now >= since + ASK_AFTER_DAYS * DAY);
        HandMessage {
            id: m.id.clone(),
            person: m.person.clone(),
            about,
            name: name.clone(),
            text: self.hand_text(m),
            state: over.map_or(m.state, |_| HandState::Closed),
            state_words,
            can_open: why.is_none() && m.mail.is_none(),
            why_not,
            mail: m.mail.as_ref().map(|x| x.state),
            by_email: (self.way_of(&m.person) == Way::Email || m.mail.is_some())
                .then(|| self.by_email_row(m, why.is_none(), t)),
            warns,
            opened_on: m.opened_at.map(iso),
            answered_on: m.answered_at.map(iso),
            question: match (m.state, m.mail.as_ref().map(|x| x.state)) {
                (HandState::Opened, None) => {
                    Some(pick(t, "Did you send it?", "Apakah Anda sudah mengirimnya?").into())
                }
                // The mail server did not answer: only the owner can look in the mailbox.
                (HandState::Opened, Some(MailState::Unknown)) => Some(
                    pick(
                        t,
                        "Did the email go out? Look in your mailbox.",
                        "Apakah emailnya terkirim? Lihat kotak email Anda.",
                    )
                    .into(),
                ),
                _ => None,
            },
            asks_came_in: asks.then(|| match t {
                Tongue::En => format!("Has {name} paid since you sent it?"),
                Tongue::Id => format!("Apakah {name} sudah membayar sejak Anda mengirimnya?"),
            }),
            came_in_on: m.came_in_at.map(iso),
        }
    }

    /// The messages that wait for the owner's hands, and what follows them.
    pub fn hand_view(&self, t: Tongue) -> Hand {
        let now = self.now().unwrap_or(0);
        let messages: Vec<HandMessage> = self
            .state
            .hand
            .messages
            .iter()
            .map(|m| self.hand_row(m, now, t))
            .collect();
        let open = u32::try_from(
            self.state
                .hand
                .messages
                .iter()
                .filter(|m| match m.state {
                    HandState::Sent => false,
                    HandState::Opened => true,
                    _ => m.closed.is_none(),
                })
                .count(),
        )
        .unwrap_or(u32::MAX);
        let by_email = messages.iter().any(|m| m.by_email.is_some());
        Hand {
            revision: self.state.revision,
            open,
            messages,
            follow: self.hand_follow(t),
            says: if by_email {
                pick(
                    t,
                    "Reeve prepares the message. You send it yourself in WhatsApp and tell Reeve, or you press for an email: it goes after ten minutes, and you can take it back until then. Reeve cannot see whether it arrived.",
                    "Reeve menyiapkan pesannya. Anda mengirimnya sendiri lewat WhatsApp lalu memberi tahu Reeve, atau menekan tombol email: email dikirim setelah sepuluh menit, dan Anda bisa membatalkannya sampai saat itu. Reeve tidak bisa melihat apakah sampai.",
                )
            } else {
                pick(
                    t,
                    "Reeve prepares the message. You send it yourself in WhatsApp and tell Reeve. Reeve cannot see whether it was sent or whether it arrived.",
                    "Reeve menyiapkan pesannya. Anda mengirimnya sendiri lewat WhatsApp lalu memberi tahu Reeve. Reeve tidak bisa melihat apakah pesan terkirim atau sampai.",
                )
            }
            .into(),
        }
    }

    /// It is on the list as paid.
    fn hand_paid(&self, m: &HandKept) -> bool {
        self.person(&m.person)
            .is_some_and(|p| p.paid.contains(&m.due))
    }

    /// Who still owes after a message the owner says she sent, and what came in within 14 days.
    fn hand_follow(&self, t: Tongue) -> HandFollow {
        let mut still_open: Vec<HandOwes> = Vec::new();
        let mut came_in: Vec<HandOwes> = Vec::new();
        for m in &self.state.hand.messages {
            let Some(sent) = m.sends().last() else {
                continue;
            };
            if !m.about.is_empty() || m.due.is_empty() {
                continue;
            }
            let Some(p) = self.person(&m.person) else {
                continue;
            };
            let owes = HandOwes {
                person: m.person.clone(),
                name: p.name.clone(),
                amount: m.amount,
                amount_text: rupiah(m.amount, lang(t)),
                due: m.due.clone(),
                sent_on: Some(iso(sent)),
                came_in_on: m.came_in_at.map(iso),
            };
            // Marked as not paid again on the list: it is open again, whatever was said before.
            if !self.hand_paid(m) {
                still_open.push(HandOwes {
                    came_in_on: None,
                    ..owes
                });
                continue;
            }
            let window = u64::from(FOLLOW_DAYS) * DAY;
            let after = |back: u64| m.sends().any(|s| s <= back && back <= s + window);
            if m.came_in_at.is_some_and(after) {
                came_in.push(owes);
            }
        }
        let sum = |list: &[HandOwes]| list.iter().map(|o| o.amount).sum::<u64>();
        let (open_n, in_n) = (still_open.len(), came_in.len());
        let still_open_text = match (open_n, t) {
            (0, _) => pick(
                t,
                "Nothing is still open after a message.",
                "Tidak ada yang masih terbuka setelah pesan.",
            )
            .into(),
            (n, Tongue::En) => format!(
                "{} is still open for {n} {}.",
                rupiah(sum(&still_open), lang(t)),
                if n == 1 { "person" } else { "people" }
            ),
            (n, Tongue::Id) => format!(
                "{} masih terbuka untuk {n} orang.",
                rupiah(sum(&still_open), lang(t))
            ),
        };
        let came_in_text = match (in_n, t) {
            (0, _) => pick(
                t,
                "Nothing came in yet within 14 days after a message.",
                "Belum ada yang masuk dalam 14 hari setelah pesan.",
            )
            .into(),
            (n, Tongue::En) => format!(
                "{} came in within 14 days after a message, from {n} {}.",
                rupiah(sum(&came_in), lang(t)),
                if n == 1 { "person" } else { "people" }
            ),
            (n, Tongue::Id) => format!(
                "{} masuk dalam 14 hari setelah pesan, dari {n} orang.",
                rupiah(sum(&came_in), lang(t))
            ),
        };
        HandFollow {
            window_days: FOLLOW_DAYS,
            still_open,
            still_open_text,
            came_in,
            came_in_text,
        }
    }

    /// The owner presses the button. The link is made now, from the approved text, and is in this
    /// answer only. In practice mode there is no link, only a page that shows the message.
    pub fn hand_open(
        &mut self,
        id: &str,
        said: &HandOpenIn,
        t: Tongue,
        now: u64,
    ) -> Result<HandOpened, No> {
        self.must_be_set_up()?;
        let at = self.hand_find(id)?;
        let m = self.state.hand.messages[at].clone();
        let name = self.name_of(&m.person);
        if self.way_of(&m.person) == Way::Email || m.mail.is_some() {
            return Err(No::not_accepted([
                "This message goes by email, not by a link. Use the button for email.",
                "Pesan ini dikirim lewat email, bukan lewat tautan. Pakai tombol email.",
            ]));
        }
        let cleared = self.hand_clear(&m, now).map_err(|why| {
            let words = self.hand_words(&m, why);
            No::not_accepted([&words.en, &words.id])
        })?;
        if matches!(m.state, HandState::Opened | HandState::Sent) && !said.again {
            let day = |t| match (m.state, m.answered_at.or(m.opened_at)) {
                (_, Some(at)) => day_of(at, t),
                _ => String::new(),
            };
            return Err(No::changed([
                &format!(
                    "You already opened this on {}. It may be out already. Press again to open it anyway.",
                    day(Tongue::En)
                ),
                &format!(
                    "Anda sudah membukanya pada {}. Mungkin sudah terkirim. Tekan lagi untuk tetap membukanya.",
                    day(Tongue::Id)
                ),
            ]));
        }
        let phone = self.person(&m.person).and_then(|p| p.phone.clone());
        let phone = phone.ok_or_else(No::not_here)?;
        let digits = digits_of(&phone).ok_or_else(No::not_here)?;
        let mut kept = m.clone();
        let code = crate::erase::key_of(&self.state.chat_key, &phone);
        if !kept.to.contains(&code) {
            kept.to.push(code);
        }
        kept.state = HandState::Opened;
        kept.opened_at = Some(now);
        // What went under the text is kept with it.
        kept.line = (!kept.about.is_empty())
            .then(|| self.stop_words_on(&kept.person, Way::Chat))
            .flatten();
        // The answer to this press. What was said about an earlier one stays (`sent_at`).
        kept.answered_at = None;
        kept.presses += 1;
        self.hand_receipt(&kept, "hand_opened", now)?;
        self.state.hand.messages[at] = kept;
        let question = pick(t, "Did you send it?", "Apakah Anda sudah mengirimnya?").into();
        let revision = self.state.revision;
        if self.has_practice_clock() {
            return Ok(HandOpened {
                revision,
                id: m.id,
                link: None,
                practice: Some(HandPractice {
                    to: name,
                    text: cleared.text().into(),
                    says: pick(
                        t,
                        "Practice: nothing was opened outside Reeve.",
                        "Latihan: tidak ada yang dibuka di luar Reeve.",
                    )
                    .into(),
                }),
                question,
            });
        }
        Ok(HandOpened {
            revision,
            id: m.id,
            link: Some(format!(
                "https://wa.me/{digits}?text={}",
                link_text(cleared.text())
            )),
            practice: None,
            question,
        })
    }

    /// The owner says what happened to it.
    pub fn hand_answer(&mut self, id: &str, said: &HandAnswerIn, now: u64) -> Result<Both, No> {
        self.must_be_set_up()?;
        let at = self.hand_find(id)?;
        let m = &self.state.hand.messages[at];
        if m.state != HandState::Opened {
            return Err(No::not_accepted(match m.state {
                HandState::Ready => [
                    "Press the button first. Then you can say what happened.",
                    "Tekan tombolnya dulu. Setelah itu Anda bisa mengatakan apa yang terjadi.",
                ],
                _ => [
                    "You already answered this one. Press the button again if you want to send it again.",
                    "Anda sudah menjawab yang ini. Tekan tombolnya lagi kalau mau mengirimnya lagi.",
                ],
            }));
        }
        let gone = self
            .hand_why(m, now)
            .is_some_and(|w| matches!(w, Why::Not(Not::Over(_) | Not::Late)));
        let (action, state, words) = match said.answer {
            HandAnswer::Sent => (
                "hand_said_sent",
                HandState::Sent,
                Both::new(
                    "Written down: you say you sent it. Reeve cannot see whether it arrived.",
                    "Dicatat: Anda bilang sudah mengirimnya. Reeve tidak bisa melihat apakah pesannya sampai.",
                ),
            ),
            HandAnswer::NotSent => (
                "hand_said_not_sent",
                HandState::NotSent,
                Both::new(
                    "Written down: you did not send it.",
                    "Dicatat: Anda belum mengirimnya.",
                ),
            ),
            HandAnswer::Later => (
                "hand_said_later",
                HandState::Later,
                if gone {
                    Both::new(
                        "Written down: you did not send it. This message is not right any more, so its button is gone.",
                        "Dicatat: Anda belum mengirimnya. Pesan ini sudah tidak tepat, jadi tombolnya hilang.",
                    )
                } else {
                    Both::new(
                        "Written down: later. The button stays today. After that Reeve asks you again, if it is still right.",
                        "Dicatat: nanti. Tombolnya tetap ada hari ini. Setelah itu Reeve bertanya lagi, kalau isinya masih tepat.",
                    )
                },
            ),
        };
        let mut kept = m.clone();
        kept.state = state;
        kept.answered_at = Some(now);
        if said.answer == HandAnswer::Sent {
            kept.sent_before.extend(kept.sent_at);
            kept.sent_at = kept.opened_at;
        }
        self.hand_receipt(&kept, action, now)?;
        // What the owner says she sent: that address got the words about how to stop.
        let sent = (said.answer == HandAnswer::Sent).then(|| {
            (
                kept.person.clone(),
                self.hand_text(&kept),
                kept.mail.is_some(),
            )
        });
        self.state.hand.messages[at] = kept;
        if let Some((person, text, by_mail)) = sent {
            let way = if by_mail { Way::Email } else { Way::Chat };
            self.greet_on(&person, &text, way);
        }
        Ok(words)
    }

    /// Some days after "sent": did the money come in?
    pub fn hand_came_in(&mut self, id: &str, said: &HandCameIn, now: u64) -> Result<Both, No> {
        self.must_be_set_up()?;
        let at = self.hand_find(id)?;
        let m = self.state.hand.messages[at].clone();
        if !m.about.is_empty() {
            return Err(No::not_accepted([
                "The money for this message is written down on the promise, not here.",
                "Uang untuk pesan ini dicatat pada janjinya, bukan di sini.",
            ]));
        }
        if m.sends().next().is_none() || m.due.is_empty() {
            return Err(No::not_accepted([
                "Say that you sent it first. Then you can say whether the money came in.",
                "Katakan dulu bahwa Anda sudah mengirimnya. Setelah itu Anda bisa mengatakan apakah uangnya masuk.",
            ]));
        }
        if m.came_in_at.is_some() {
            return Err(No::not_accepted([
                "You already said that the money came in.",
                "Anda sudah mengatakan bahwa uangnya masuk.",
            ]));
        }
        let name = self.name_of(&m.person);
        let mut kept = m.clone();
        if said.paid {
            kept.came_in_at = Some(now);
            self.hand_receipt(&kept, "hand_said_came_in", now)?;
            self.mark_paid(&m.person, &m.due, now)?;
            self.state.hand.messages[at] = kept;
            Ok(Both {
                en: format!("Written down: {name} paid."),
                id: format!("Dicatat: {name} sudah membayar."),
            })
        } else {
            kept.not_yet_at = Some(now);
            self.hand_receipt(&kept, "hand_said_not_yet", now)?;
            self.state.hand.messages[at] = kept;
            Ok(Both {
                en: format!(
                    "Written down: {name} has not paid yet. Reeve asks again in a few days."
                ),
                id: format!(
                    "Dicatat: {name} belum membayar. Reeve bertanya lagi beberapa hari lagi."
                ),
            })
        }
    }
}
