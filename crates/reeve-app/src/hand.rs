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
//! - The checks of a person (number, permission, STOP, hours, length) are made again at the press.
//! - Not answered is not known. Nothing here ever goes by itself.

use crate::api::{
    Hand, HandAnswer, HandAnswerIn, HandCameIn, HandFollow, HandMessage, HandOpenIn, HandOpened,
    HandOwes, HandPractice, HandState, Tongue,
};
use crate::chat::Channel;
use crate::core::Core;
use crate::parts::{OWNER, PAGE};
use crate::plan::{month_word, Both};
use crate::state::No;
use crate::words::{lang, pick};
use reeve_control::cost_card::rupiah;
use reeve_control::outbox::{ItemStatus, OutboxItem};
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
    /// The key of the message in the outbox it left, for the receipts.
    pub key: String,
    pub state: HandState,
    /// Unix seconds.
    pub opened_at: Option<u64>,
    pub answered_at: Option<u64>,
    pub came_in_at: Option<u64>,
    /// The press that the owner said she sent: its time. Set on the answer "sent" and never
    /// cleared, so that a later press and "not sent" do not take back that it was said once.
    #[serde(default)]
    pub sent_at: Option<u64>,
    /// The owner said "not yet" to "has it come in?" at this time.
    #[serde(default)]
    pub not_yet_at: Option<u64>,
    /// How many times the button was pressed.
    pub presses: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct HandBook {
    pub messages: Vec<HandKept>,
    /// How many were made, so that no id is given twice.
    pub given: u32,
}

/// Why a message cannot be opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Why {
    LeftList,
    NoNumber,
    NoPermission,
    Stopped,
    MaybeStop,
    Night,
    TooLong,
}

impl Why {
    fn words(self, name: &str, hours: &crate::hours::Hours, t: Tongue) -> String {
        match self {
            Why::LeftList => pick(
                t,
                "This person is not on the list any more.",
                "Orang ini sudah tidak ada di daftar.",
            )
            .into(),
            Why::NoNumber => match t {
                Tongue::En => format!("{name} has no valid phone number."),
                Tongue::Id => format!("{name} belum punya nomor telepon yang sah."),
            },
            Why::NoPermission => match t {
                Tongue::En => format!("{name} has no written permission to get messages."),
                Tongue::Id => format!("{name} belum punya izin tertulis untuk menerima pesan."),
            },
            Why::Stopped => match t {
                Tongue::En => format!("{name} wrote STOP. Nothing goes to them."),
                Tongue::Id => format!("{name} menulis STOP. Tidak ada yang dikirim kepada mereka."),
            },
            Why::MaybeStop => pick(
                t,
                "Words from this number may mean stop, and you have not said yet. Look at them first.",
                "Pesan dari nomor ini mungkin berarti berhenti, dan Anda belum menjawab. Lihat dulu.",
            )
            .into(),
            Why::Night => match t {
                Tongue::En => format!(
                    "Messages are opened only from {} to {}.",
                    crate::hours::hhmm(hours.from),
                    crate::hours::hhmm(hours.until)
                ),
                Tongue::Id => format!(
                    "Pesan hanya dibuka dari pukul {} sampai {}.",
                    crate::hours::hhmm(hours.from),
                    crate::hours::hhmm(hours.until)
                ),
            },
            Why::TooLong => match t {
                Tongue::En => format!(
                    "This message is too long for a WhatsApp link (more than {LINK_TEXT_MAX} characters). Shorten it."
                ),
                Tongue::Id => format!(
                    "Pesan ini terlalu panjang untuk tautan WhatsApp (lebih dari {LINK_TEXT_MAX} karakter). Persingkat."
                ),
            },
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
    /// Why this message cannot be opened now. `hours`: also looked at, as it is at the press.
    fn hand_why(&self, person: &str, text: &str, now: u64, hours: bool) -> Option<Why> {
        let Some(p) = self.person(person) else {
            return Some(Why::LeftList);
        };
        if p.agreed.is_none() {
            return Some(Why::NoPermission);
        }
        if self.has_stopped(person, now) {
            return Some(Why::Stopped);
        }
        if self.may_have_stopped_elsewhere(person) {
            return Some(Why::MaybeStop);
        }
        if p.phone.as_deref().and_then(digits_of).is_none() {
            return Some(Why::NoNumber);
        }
        if !fits_a_link(text) {
            return Some(Why::TooLong);
        }
        if hours && !self.hours().open(now) {
            return Some(Why::Night);
        }
        None
    }

    fn hand_receipt(&mut self, m: &HandKept, action: &str, now: u64) -> Result<(), No> {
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

    fn hand_find(&self, id: &str) -> Result<usize, No> {
        self.state
            .hand
            .messages
            .iter()
            .position(|m| m.id == id)
            .ok_or_else(No::not_here)
    }

    /// Makes a message for the owner's hands from outside an automation (a promise somebody keeps).
    /// It is refused with the reason when the person cannot be written to. The hours are looked
    /// at when the button is pressed. Returns the id.
    #[allow(dead_code)] // The promises of INC-10 make their messages with it.
    pub(crate) fn hand_make(
        &mut self,
        person: &str,
        text: String,
        about: Vec<String>,
        amount: u64,
        now: u64,
    ) -> Result<String, No> {
        self.must_be_set_up()?;
        if let Some(why) = self.hand_why(person, &text, now, false) {
            let name = self.name_of(person);
            let hours = self.hours();
            return Err(No::not_accepted([
                &why.words(&name, &hours, Tongue::En),
                &why.words(&name, &hours, Tongue::Id),
            ]));
        }
        self.state.hand.given += 1;
        let id = format!("hand-{}", self.state.hand.given);
        self.state.hand.messages.push(HandKept {
            id: id.clone(),
            person: person.to_string(),
            text,
            due: String::new(),
            amount,
            about,
            key: format!("made-{id}"),
            state: HandState::Ready,
            opened_at: None,
            answered_at: None,
            came_in_at: None,
            not_yet_at: None,
            sent_at: None,
            presses: 0,
        });
        Ok(id)
    }

    /// Whether the owner will get a button for this message once it is ready. The hour is left out:
    /// it is looked at when the message is due and again at the press.
    pub(crate) fn hand_will_open(&self, person: &str, text: &str, now: u64) -> bool {
        self.hand_why(person, text, now, false).is_none()
    }

    /// In this channel, a message that is due and still true is not sent: it becomes a message for
    /// the owner's hands, and leaves the outbox for that reason. What is for the owner or the page
    /// goes as before.
    pub(crate) fn take_by_hand(&mut self, now: u64) -> Result<(), No> {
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
                    key,
                    state: HandState::Ready,
                    opened_at: None,
                    answered_at: None,
                    came_in_at: None,
                    not_yet_at: None,
                    sent_at: None,
                    presses: 0,
                });
                // Kept before it leaves the outbox: a program that ends in between finds the
                // message in one of the two, never in neither.
                self.save()?;
            }
            self.end_message(&item, "by_hand", now)?;
        }
        Ok(())
    }

    fn hand_row(&self, m: &HandKept, now: u64, t: Tongue) -> HandMessage {
        let name = self.names(&m.person);
        let name = pick(t, &name.en, &name.id).to_string();
        let hours = self.hours();
        let why = self.hand_why(&m.person, &m.text, now, true);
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
            HandState::Ready if why.is_some() => pick(
                t,
                "Ready, but it cannot be opened.",
                "Siap, tetapi belum bisa dibuka.",
            )
            .into(),
            HandState::Ready => {
                pick(t, "Ready. Nothing was opened yet.", "Siap. Belum dibuka.").into()
            }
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
        let asks = m.state == HandState::Sent
            && m.about.is_empty()
            && m.came_in_at.is_none()
            && m.answered_at
                .zip(Some(m.not_yet_at.unwrap_or(0)))
                .is_some_and(|(sent, not_yet)| now >= sent.max(not_yet) + ASK_AFTER_DAYS * DAY);
        HandMessage {
            id: m.id.clone(),
            person: m.person.clone(),
            about,
            name: name.clone(),
            text: m.text.clone(),
            state: m.state,
            state_words,
            can_open: why.is_none(),
            why_not: why.map(|w| w.words(&name, &hours, t)),
            warns,
            opened_on: m.opened_at.map(iso),
            answered_on: m.answered_at.map(iso),
            question: (m.state == HandState::Opened)
                .then(|| pick(t, "Did you send it?", "Apakah Anda sudah mengirimnya?").into()),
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
                .filter(|m| m.state != HandState::Sent)
                .count(),
        )
        .unwrap_or(u32::MAX);
        Hand {
            revision: self.state.revision,
            open,
            messages,
            follow: self.hand_follow(t),
            says: pick(
                t,
                "Reeve prepares the message. You send it yourself in WhatsApp and tell Reeve. Reeve cannot see whether it was sent or whether it arrived.",
                "Reeve menyiapkan pesannya. Anda mengirimnya sendiri lewat WhatsApp lalu memberi tahu Reeve. Reeve tidak bisa melihat apakah pesan terkirim atau sampai.",
            )
            .into(),
        }
    }

    /// Who still owes after a message the owner says she sent, and what came in within 14 days.
    fn hand_follow(&self, t: Tongue) -> HandFollow {
        let mut still_open: Vec<HandOwes> = Vec::new();
        let mut came_in: Vec<HandOwes> = Vec::new();
        for m in &self.state.hand.messages {
            if m.state != HandState::Sent || !m.about.is_empty() || m.due.is_empty() {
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
                sent_on: m.answered_at.map(iso),
                came_in_on: m.came_in_at.map(iso),
            };
            match (m.came_in_at, m.answered_at) {
                (Some(back), Some(sent)) if back <= sent + u64::from(FOLLOW_DAYS) * DAY => {
                    came_in.push(owes)
                }
                (Some(_), _) => {}
                (None, _) if p.paid.contains(&m.due) => {}
                (None, _) => still_open.push(owes),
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
        let hours = self.hours();
        if let Some(why) = self.hand_why(&m.person, &m.text, now, true) {
            return Err(No::not_accepted([
                &why.words(&name, &hours, Tongue::En),
                &why.words(&name, &hours, Tongue::Id),
            ]));
        }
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
        let digits = self
            .person(&m.person)
            .and_then(|p| p.phone.as_deref())
            .and_then(digits_of)
            .ok_or_else(No::not_here)?;
        let mut kept = m.clone();
        kept.state = HandState::Opened;
        kept.opened_at = Some(now);
        kept.answered_at = None;
        kept.came_in_at = None;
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
                    text: m.text,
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
                link_text(&m.text)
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
                Both::new(
                    "Written down: later. The button stays.",
                    "Dicatat: nanti. Tombolnya tetap ada.",
                ),
            ),
        };
        let mut kept = m.clone();
        kept.state = state;
        kept.answered_at = Some(now);
        if said.answer == HandAnswer::Sent {
            kept.sent_at = kept.opened_at;
        }
        self.hand_receipt(&kept, action, now)?;
        self.state.hand.messages[at] = kept;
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
        if m.state != HandState::Sent || m.due.is_empty() {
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
