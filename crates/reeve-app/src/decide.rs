//! The decision inbox (T-CN-952, T-PL-956): what waits for the owner, and what their answer does.
//! Also what a customer writes, because that is where most questions come from.

use crate::answers::{Class, Saved};
use crate::api::{
    Bubble, Choice, Closed as ClosedView, Customer, Decide, Decision, DecisionKind, Decisions,
    Draft, ErrorCode, Fact, From, Person as Who, Tongue,
};
use crate::chat::Said;
use crate::core::{Core, ANSWER_SECS, CHAT_SOURCE};
use crate::leaving::{Back, Over};
use crate::owner_code::{CodeError, Present};
use crate::parts::{OWNER, PAGE};
use crate::plan::{Both, Plan};
use crate::reach::{not_agreed_words, Count};
use crate::reopen::REPLY;
use crate::say::{self, nothing_soon};
use crate::state::{Automation, Closed, No, Waiting};
use crate::trust::Who as Whose;
use crate::words::{both, clock, lang, moment, pick};
use reeve_api::requests::wib_timestamp;
use reeve_control::autonomy::RunOutcome;
use reeve_control::contact_stop::{stopped_messages, unsure_since, StoppedMessage};
use reeve_control::global_pause::PasskeyRecord;
use reeve_control::inbound_day::{Handled, Shop};
use reeve_control::inbound_gate::{sign, InboundEvent};
use reeve_control::limits::{ActionClass, Level};
use reeve_control::memory_facts::ReceiptBook;
use reeve_control::outbox::{IdempotencyKey, ItemStatus, KeyParts, UNDO_WINDOW_SECS};
use reeve_control::outbox_gate::{Answer, PendingApproval, Submit};
use reeve_control::owner_question::{Choice as Pick, QuestionError};
use reeve_control::reply_routing::{BusinessMemory, ReplyPolicy};
use reeve_control::role::Role;
use reeve_control::schedule::wib_day;
use reeve_control::stop_question::{self, StopAnswer, StopAnswerError, StopQuestion};
use reeve_control::unknown_answer::{answer_trail, AnswerTrail, Reply, UnknownAnswer};
use reeve_receipts::sha256_hex;
use reeve_receipts::short_id;
use reeve_verify::ledger_bridge::{append_decision, DecisionRecord};
use reeve_verify::validator::{Facts, AI_LABEL, AI_LABEL_EN};
use reeve_verify::{Gate, OwnerDecision};
use std::collections::{BTreeMap, BTreeSet};

/// The rulebook name on the owner's answers about a version.
pub const RULEBOOK: &str = "automation";
/// Written on an answer that needs no code, such as "not yet" and "stop".
pub(crate) const NO_CODE: &str = "owner-app-no-code";
const NOBODY: &str = "no-answer-in-24-hours";
const FREE: &str = "Rp0";
const NAME_IN_THE_WAY: [&str; 2] = [
    "This stopped because of a name on your lists. Your day says whose message it is.",
    "Ini berhenti karena ada nama di daftar Anda. Halaman hari Anda menyebut pesan siapa.",
];

pub fn run_decision(run_id: &str) -> String {
    format!("run-{}", short_id(&sha256_hex(run_id.as_bytes()), 16))
}

pub(crate) fn approve_id(a: &Automation, w: &Waiting) -> String {
    format!("approve-{}-{}", a.id, &w.version.hash[..8])
}

fn approve_question() -> Both {
    Both::new("Approve this automation?", "Setujui otomatisasi ini?")
}

fn asks_question(name: &str) -> Both {
    Both {
        en: format!("{name} wrote something. What do you want to answer?"),
        id: format!("{name} menulis sesuatu. Anda mau menjawab apa?"),
    }
}

/// With the time of their words in it: newer words are another question.
fn stop_id(q: &StopQuestion) -> String {
    let what = format!("{}\n{}", q.aliases.join(","), q.asked_at);
    format!("stop-{}", short_id(&sha256_hex(what.as_bytes()), 16))
}

fn unsure_question(name: &Both) -> Both {
    Both {
        en: format!(
            "It is not sure that the message to {} arrived. What now?",
            name.en
        ),
        id: format!("Belum pasti pesan ke {} sampai. Bagaimana?", name.id),
    }
}

/// A yes while everything is paused: nothing leaves, so no time is promised.
fn paused_yes(by_hand: bool) -> Both {
    if by_hand {
        return Both::new(
            "Reeve is paused, so nothing is prepared now. If you switch it on again today, it is ready for you then. On a later day, Reeve asks you again.",
            "Reeve sedang dijeda, jadi belum ada pesan yang disiapkan. Jika dinyalakan lagi hari ini, pesannya siap saat itu. Di hari lain, Reeve bertanya lagi.",
        );
    }
    Both::new(
        "Reeve is paused, so nothing leaves. If you switch it on again today, it goes then. On a later day, Reeve asks you again.",
        "Reeve sedang dijeda, jadi tidak ada yang terkirim. Jika dinyalakan lagi hari ini, pesan terkirim saat itu. Di hari lain, Reeve bertanya lagi.",
    )
}

fn from_pair((en, id): (&str, &str)) -> Both {
    Both::new(en, id)
}

/// Words that need no answer from anyone. Everything else goes to the owner: a question too many
/// is better than one that nobody sees.
fn needs_no_answer(text: &str) -> bool {
    const SMALL: [&str; 24] = [
        "ok", "oke", "okay", "okey", "baik", "siap", "sip", "ya", "iya", "yes", "noted", "thanks",
        "thank", "you", "terima", "kasih", "makasih", "trims", "tq", "thx", "kak", "pak", "bu",
        "min",
    ];
    let words: Vec<String> = text
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect();
    !words.is_empty() && !text.contains('?') && words.iter().all(|w| SMALL.contains(&w.as_str()))
}

/// One answer offered beside the owner's own words.
struct Offer {
    /// The words on the button, for the owner.
    button: (&'static str, &'static str),
    /// What the customer gets.
    text: (&'static str, &'static str),
}

const LATER: [Offer; 2] = [
    Offer {
        button: ("I will look at it", "Saya cek dulu"),
        text: (
            "Thank you for your message. We look at it and come back to you today.",
            "Terima kasih atas pesannya. Kami lihat dulu dan kabari lagi hari ini.",
        ),
    },
    Offer {
        button: ("Not possible", "Tidak bisa"),
        text: ("Sorry, that is not possible.", "Maaf, itu belum bisa."),
    },
];

const PAID: [Offer; 2] = [
    Offer {
        button: ("I will check the payment", "Saya cek pembayarannya"),
        text: (
            "Thank you. We check your payment and confirm it here.",
            "Terima kasih. Kami cek pembayarannya dan konfirmasi di sini.",
        ),
    },
    Offer {
        button: ("Ask for the proof", "Minta buktinya"),
        text: (
            "Thank you. We cannot see the payment yet. Can you send the proof here?",
            "Terima kasih. Pembayarannya belum terlihat. Bisa kirim buktinya di sini?",
        ),
    },
];

/// The two answers that fit what the customer wrote.
fn offers(text: &str) -> &'static [Offer; 2] {
    let lower = text.to_lowercase();
    let says = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    let paid = says(&[
        "sudah bayar",
        "sudah transfer",
        "udah bayar",
        "udah transfer",
        "paid",
        "transferred",
    ]);
    if paid && !says(&["unpaid", "not paid", "n't paid", "n\u{2019}t paid"]) {
        &PAID
    } else {
        &LATER
    }
}

/// The two answers in the customers' language.
pub(crate) fn suggestions(text: &str, language: Tongue) -> [String; 2] {
    let [first, second] = offers(text);
    [first, second].map(|o| with_label(pick(language, o.text.0, o.text.1), language))
}

pub(crate) fn with_label(text: &str, language: Tongue) -> String {
    let lower = text.to_lowercase();
    if [AI_LABEL, AI_LABEL_EN]
        .iter()
        .any(|l| lower.contains(&l.to_lowercase()))
    {
        return text.trim().to_string();
    }
    let label = pick(
        language,
        "(Made with AI assistance)",
        "(Dibuat dengan bantuan AI)",
    );
    format!("{} {label}", text.trim())
}

/// Whether the first answer on a card is what the owner answered before, and in which words.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Kept {
    No,
    Right(String, Class),
    /// It is, with what is so now. The owner has not seen these words before, so they prove nothing.
    New(String),
    /// It was, but nobody can say what is right now.
    NotRight,
}

/// Which automation may carry an answer to this customer.
struct Carrier {
    automation: String,
    version: String,
}

/// Said instead of a time, when the date in it will have passed before it may leave.
const TOO_LATE_BY_HAND: (&str, &str) = (
    "No message is prepared in the night, and by the morning its date has passed, so none will be.",
    "Pesan tidak disiapkan di malam hari, dan besok pagi tanggalnya sudah lewat, jadi tidak disiapkan.",
);
const TOO_LATE: (&str, &str) = (
    "Nothing goes out in the night, and by the morning its date has passed, so it will not be sent.",
    "Tidak ada yang terkirim di malam hari, dan besok pagi tanggalnya sudah lewat, jadi tidak akan dikirim.",
);

impl Core {
    // ---- the customer writes ----

    /// Takes in what is new in the chat. Doing it twice does nothing new.
    pub(crate) fn listen(&mut self, now: u64) -> Result<(), No> {
        while let Some(said) = self.chat.said().get(self.state.heard).cloned() {
            if said.from == From::Customer {
                self.take_in(self.state.heard, &said, now)?;
            }
            self.state.heard += 1;
        }
        Ok(())
    }

    fn take_in(&mut self, number: usize, said: &Said, now: u64) -> Result<(), No> {
        let name = self.name_of(&said.alias);
        let mut event = InboundEvent {
            sender: said.alias.clone(),
            source: CHAT_SOURCE.into(),
            event_id: format!("chat-{number}"),
            kind: "message".into(),
            at: now,
            body: said.text.clone(),
            signature: String::new(),
        };
        event.signature = sign(self.state.chat_key.as_bytes(), &event);
        let language = self.language();
        let facts = self.reply_facts(self.person(&said.alias).map(|p| p.amount));
        let offers = self.two_answers(None, &said.text, &facts);
        let memory = BusinessMemory::new(Vec::new());
        let nothing_approved = sha256_hex(b"customer-replies");
        let shop = Shop {
            workflow_id: "customer-replies",
            version_hash: &nothing_approved,
            memory: &memory,
            policy: ReplyPolicy::DEFAULT,
            facts: &facts,
            lang: lang(language),
            suggestions: [&offers[0], &offers[1]],
        };
        let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
        if needs_no_answer(&said.text) {
            self.day
                .gate
                .admit(ledger, &self.scanner, Some(now), &event)
                .map_err(|e| No::stopped_by(&e))?;
            self.tell(
                now,
                Both {
                    en: format!("{name} answered. Nothing to decide."),
                    id: format!("{name} membalas. Tidak ada yang perlu diputuskan."),
                },
            );
            return Ok(());
        }
        if crate::trust::objects(&said.text) {
            let whose = self.who_writes_to(&said.alias);
            self.setback(&whose, &event.event_id, RunOutcome::Complaint, now)?;
        }
        // The owner gave this answer often enough, and said that Reeve may give it (T-CN-955).
        if let Some(answer) = self.may_answer(&said.alias, &said.text, now) {
            let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
            self.day
                .gate
                .admit(ledger, &self.scanner, Some(now), &event)
                .map_err(|e| No::stopped_by(&e))?;
            return self.answer_alone(&said.alias, &event.event_id, answer, now);
        }
        let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
        let stopped_before = stopped_messages(ledger).map_or(0, |all| all.len());
        let done = self
            .day
            .handle(ledger, &self.scanner, Some(now), &shop, &event)
            .map_err(|e| No::stopped_by(&e))?;
        match done {
            Handled::ContactWord { open: false } => {
                let alias = said.alias.clone();
                self.take_back_for_stop(
                    &[alias],
                    now,
                    Both::new("The customer wrote STOP", "Pelanggan menulis STOP"),
                )?;
                self.tell(
                    now,
                    Both {
                        en: format!("{name} wrote STOP. Reeve sends them nothing until they write START."),
                        id: format!("{name} menulis STOP. Reeve tidak mengirim apa pun sampai mereka menulis START."),
                    },
                );
                self.tell_stopped(stopped_before, now);
            }
            Handled::ContactWord { open: true } => self.tell(
                now,
                Both {
                    en: format!("{name} wrote START. Reeve may write to them again."),
                    id: format!("{name} menulis START. Reeve boleh menulis lagi."),
                },
            ),
            Handled::OwnerAsked { .. } => self.tell(
                now,
                Both {
                    en: format!("{name} wrote something that waits for you"),
                    id: format!("{name} menulis sesuatu yang menunggu Anda"),
                },
            ),
            _ => self.tell_once(
                now,
                format!("not-taken-in:{number}"),
                Both {
                    en: format!(
                        "A message from {name} could not be taken in. Please read it in the chat."
                    ),
                    id: format!(
                        "Satu pesan dari {name} tidak bisa diproses. Mohon baca di obrolan."
                    ),
                },
            ),
        }
        Ok(())
    }

    /// The two answers offered for a question. When the owner answered the same one before, that
    /// answer is the first, with what is so now. `own` are other words of theirs for this one.
    pub(crate) fn two_answers(
        &self,
        own: Option<&Saved>,
        text: &str,
        facts: &Facts,
    ) -> [String; 2] {
        let usual = suggestions(text, self.language());
        let kept = own.or_else(|| self.same_question(text));
        let kept = kept.and_then(|a| self.words_now(a, facts));
        let kept = kept.map(|words| with_label(&words, self.language()));
        match kept {
            Some(kept) if !usual.contains(&kept) => {
                let [first, _] = usual;
                [kept, first]
            }
            _ => usual,
        }
    }

    /// Whether the first answer offered for an open question is one of the owner's, and if it is
    /// still right. The card was made when the question came in; a fact can change after that.
    fn kept_answer(&self, question: &str, text: &str) -> Kept {
        let Some((offered, _)) = self.day.questions.offer_of(question) else {
            return Kept::No;
        };
        let own = self.state.answers.reopened.get(question);
        let own = own.and_then(Option::as_ref);
        let usual = [Tongue::En, Tongue::Id].map(|t| suggestions(text, t));
        if own.is_none() && usual.iter().any(|two| two[0] == offered[0]) {
            return Kept::No;
        }
        let Some(kept) = own.or_else(|| self.same_question(text)) else {
            return Kept::NotRight;
        };
        let facts = self
            .asked_in(question)
            .and_then(|said| self.person(&said.alias))
            .map(|p| p.amount);
        let Some(now) = self.words_now(kept, &self.reply_facts(facts)) else {
            return Kept::NotRight;
        };
        let seen = own.is_none()
            && !self.outdated(kept)
            && with_label(&kept.answer, self.language()) == offered[0];
        if seen {
            Kept::Right(now, kept.class)
        } else {
            Kept::New(now)
        }
    }

    /// The chat line a question came from.
    fn asked_in(&self, question: &str) -> Option<&Said> {
        let id = self.day.questions.message_of(question)?;
        let number: usize = id.strip_prefix("chat-")?.parse().ok()?;
        self.chat.said().get(number)
    }

    pub(crate) fn question_deadlines(&self) -> Vec<u64> {
        let desk = &self.day.questions;
        let open = desk.open_ids().into_iter();
        open.filter_map(|id| desk.offer_of(id).map(|(_, at)| at))
            .collect()
    }

    // ---- nobody answered ----

    pub(crate) fn close_late_questions(&mut self, now: u64) -> Result<(), No> {
        let desk = &self.day.questions;
        let late: Vec<String> = desk
            .open_ids()
            .into_iter()
            .filter(|id| desk.offer_of(id).is_some_and(|(_, at)| now >= at))
            .map(str::to_string)
            .collect();
        if late.is_empty() {
            return Ok(());
        }
        let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
        self.day
            .questions
            .sweep(ledger, &self.scanner, Some(now))
            .map_err(|e| No::stopped_by(&e))?;
        for id in late {
            let answer = Both::new("No answer in 24 hours", "Tidak dijawab dalam 24 jam");
            self.close_question(&id, answer, now);
        }
        Ok(())
    }

    /// The open questions about words of these customers.
    pub(crate) fn questions_about(&self, aliases: &[String]) -> Vec<String> {
        let open = self.day.questions.open_ids();
        open.into_iter()
            .filter(|id| {
                self.asked_in(id)
                    .is_some_and(|said| aliases.contains(&said.alias))
            })
            .map(str::to_string)
            .collect()
    }

    /// While the owner has not said if they asked to stop, their words are one question, the
    /// "Did they ask us to stop?" card, and not a second one that only offers to close.
    fn behind_stop_question(&self, id: &str) -> bool {
        let stops = self.stop_questions();
        self.asked_in(id)
            .is_some_and(|said| stops.iter().any(|q| q.aliases.contains(&said.alias)))
    }

    /// The messages that a STOP ended since there were `before` of them, each as one line of the
    /// day: whom, and that it was not sent and why.
    fn tell_stopped(&mut self, before: usize, now: u64) {
        let all = self.ledger.as_ref().map(stopped_messages);
        let Some(Ok(all)) = all else {
            return;
        };
        for m in all.into_iter().skip(before) {
            self.tell_not_sent(&m, now);
        }
    }

    fn tell_not_sent(&mut self, m: &StoppedMessage, now: u64) {
        let name = self.name_of(&m.customer_alias);
        let text = |l: reeve_verify::Lang| {
            let said = m.owner_message(l);
            match said.strip_prefix(&m.customer_alias) {
                Some(rest) => format!("{name}{rest}"),
                None => said,
            }
        };
        self.tell(
            now,
            Both {
                en: text(reeve_verify::Lang::English),
                id: text(reeve_verify::Lang::Indonesian),
            },
        );
    }

    /// A STOP takes back what waits for these customers: a card to send, or a message in its ten
    /// minutes. Each one is a line of the day, in the words of the stop record.
    pub(crate) fn take_back_for_stop(
        &mut self,
        aliases: &[String],
        now: u64,
        why: Both,
    ) -> Result<(), No> {
        let cards = self.day.approvals.pending().iter().map(|p| &p.parts);
        let leaving = self.day.outbox.items().iter();
        let leaving = leaving
            .filter(|i| i.status == ItemStatus::Staged && now < i.due_at)
            .map(|i| &i.parts);
        let mut who: Vec<String> = cards
            .chain(leaving)
            .filter(|p| aliases.contains(&p.tenant_alias))
            .map(|p| p.tenant_alias.clone())
            .collect();
        who.sort();
        let taken = aliases.to_vec();
        self.take_back(
            now,
            move |p, _| taken.contains(&p.tenant_alias),
            why,
            Back::Stopped,
        )?;
        let at = wib_timestamp(now as i64);
        for alias in who {
            let m = StoppedMessage {
                customer_alias: alias,
                at: at.clone(),
            };
            self.tell_not_sent(&m, now);
        }
        Ok(())
    }

    fn close_question(&mut self, id: &str, answer: Both, now: u64) {
        self.state.answers.reopened.remove(id);
        let name = self
            .asked_in(id)
            .map(|s| self.name_of(&s.alias))
            .unwrap_or_default();
        self.close(Closed {
            id: format!("ask-{id}"),
            kind: DecisionKind::CustomerAsks,
            question: asks_question(&name),
            answer,
            at: now,
            receipt: self.last_receipt(),
        });
    }

    pub(crate) fn close_late_versions(&mut self, now: u64) -> Result<(), No> {
        for n in 0..self.state.automations.len() {
            let waiting = self.state.automations[n].waiting.as_ref();
            if waiting.is_some_and(|w| now >= w.asked_at + ANSWER_SECS) {
                self.not_yet(
                    n,
                    now,
                    NOBODY,
                    Both::new("No answer in 24 hours", "Tidak dijawab dalam 24 jam"),
                )?;
            }
        }
        Ok(())
    }

    /// Writes the owner's word about a version.
    pub(crate) fn write_decision(
        &mut self,
        version: &str,
        decision: OwnerDecision,
        by: &str,
        now: u64,
    ) -> Result<(), No> {
        let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
        append_decision(
            ledger,
            &self.scanner,
            &DecisionRecord {
                at: &wib_timestamp(now as i64),
                rulebook_id: RULEBOOK,
                version_hash: version,
                credential_id: by,
                decision,
            },
        )
        .map(|_| ())
        .map_err(|e| No::stopped_by(&e))
    }

    pub(crate) fn decline_without_code(&mut self, version: &str, now: u64) -> Result<(), No> {
        self.write_decision(version, OwnerDecision::Declined, NO_CODE, now)
    }

    pub(crate) fn not_yet_from_owner(&mut self, n: usize, now: u64) -> Result<(), No> {
        self.not_yet(n, now, NO_CODE, Both::new("Not yet", "Belum dulu"))
    }

    pub(crate) fn not_yet(&mut self, n: usize, now: u64, by: &str, answer: Both) -> Result<(), No> {
        let automation = self.state.automations[n].clone();
        let Some(waiting) = &automation.waiting else {
            return Ok(());
        };
        // The same version can be the approved one, when nothing in it changed. Then a "not yet"
        // must not switch that off.
        let runs = automation.runs().map(|v| &v.hash) == Some(&waiting.version.hash);
        if !runs {
            self.write_decision(&waiting.version.hash, OwnerDecision::Declined, by, now)?;
        }
        self.close(Closed {
            id: approve_id(&automation, waiting),
            kind: DecisionKind::ApproveAutomation,
            question: approve_question(),
            answer,
            at: now,
            receipt: self.last_receipt(),
        });
        self.state.automations[n].waiting = None;
        // Never approved: nothing of it is left to show.
        self.state
            .automations
            .retain(|a| a.approved.is_some() || a.waiting.is_some());
        Ok(())
    }

    // ---- the owner code ----

    /// One try. It is saved before anything else happens, so ending the program gives no new tries.
    pub(crate) fn check_code(&mut self, code: Option<&str>) -> Result<Present, No> {
        self.try_code(code, |core| core.save())
    }

    /// Only for when nothing can be written any more, and only to read.
    pub(crate) fn check_code_unsaved(&mut self, code: Option<&str>) -> Result<Present, No> {
        self.try_code(code, |_| Ok(()))
    }

    fn try_code(
        &mut self,
        code: Option<&str>,
        keep: impl FnOnce(&mut Core) -> Result<(), No>,
    ) -> Result<Present, No> {
        let real = self.real_now().ok_or_else(|| No::stopped())?;
        let Some(code) = code.filter(|c| !c.is_empty()) else {
            return Err(No::new(
                ErrorCode::CodeWrong,
                [
                    "Your owner code is needed for this.",
                    "Ini butuh kode pemilik Anda.",
                ],
                ["Enter your owner code.", "Masukkan kode pemilik Anda."],
            ));
        };
        let settings = self.state.setup.as_mut().ok_or_else(No::not_here)?;
        let tried = settings.owner_code.check(code, real);
        keep(self)?;
        tried.map_err(|why| match why {
            CodeError::Wrong { left } => No {
                code: ErrorCode::CodeWrong,
                message: Both::new(
                    "That is not your owner code.",
                    "Itu bukan kode pemilik Anda.",
                ),
                next: Both {
                    en: format!("Try again. Tries left: {left}."),
                    id: format!("Coba lagi. Sisa percobaan: {left}."),
                },
                why: None,
                field: None,
            },
            CodeError::Closed { until } => No {
                code: ErrorCode::CodeLocked,
                message: Both::new(
                    "Too many wrong codes. Nothing was changed.",
                    "Terlalu banyak kode salah. Tidak ada yang diubah.",
                ),
                next: try_again((until - real).div_ceil(60)),
                why: None,
                field: None,
            },
        })
    }

    // ---- the owner answers ----

    /// Carries out one answer. Each card can be answered once.
    pub fn decide(&mut self, id: &str, said: &Decide, now: u64) -> Result<Both, No> {
        if let Some(n) = self.state.automations.iter().position(|a| {
            let waiting = a.waiting.as_ref();
            waiting.is_some_and(|w| approve_id(a, w) == id)
        }) {
            return match said.answer.as_str() {
                "approve" => self.approve(n, said.owner_code.as_deref(), now),
                "not_yet" => {
                    self.not_yet_from_owner(n, now)?;
                    Ok(Both::new(
                        "Not approved. Nothing runs.",
                        "Belum disetujui. Tidak ada yang berjalan.",
                    ))
                }
                _ => Err(No::not_accepted([
                    "That is not one of the answers.",
                    "Itu bukan salah satu jawabannya.",
                ])),
            };
        }
        let cards: Vec<(IdempotencyKey, String)> = self
            .day
            .approvals
            .pending()
            .iter()
            .filter(|p| run_decision(&p.run_id) == id)
            .map(|p| (p.key.clone(), p.parts.tenant_alias.clone()))
            .collect();
        if !cards.is_empty() && said.answer == "paid" {
            return self.paid_on_run(id, said, now);
        }
        if !cards.is_empty() {
            return self.answer_run(id, cards, said, now);
        }
        if let Some(asked) = self.who_paid_with(id) {
            return self.answer_who_paid(asked, said, now);
        }
        if let Some((who, _)) = self.open_offers().into_iter().find(|(_, o)| o == id) {
            return self.answer_offer(&who, said, now);
        }
        let look = self.open_looks().find(|(_, look)| look == id);
        if let Some((n, _)) = look {
            return self.answer_look(n, said, now);
        }
        if self.open_notes().any(|n| n.id == id) {
            return self.answer_note(id, said, now);
        }
        // The card of a question: the question, and after a dash which words it showed.
        let card = id
            .strip_prefix("ask-")
            .map(|c| c.split_once('-').unwrap_or((c, "")));
        if let Some((question, _)) = card {
            if self.day.questions.open_ids().contains(&question) {
                if self.behind_stop_question(question) {
                    return Err(No::changed([
                        "Answer the question about stopping first.",
                        "Jawab dulu pertanyaan tentang berhenti.",
                    ]));
                }
                return self.answer_customer(question, id, said, now);
            }
        }
        if let Some(q) = self.stop_questions().iter().find(|q| stop_id(q) == id) {
            return self.answer_stop(q, said, now);
        }
        if let Some(key) = id.strip_prefix("unsure-") {
            let key = IdempotencyKey(key.to_string());
            if self.open_unsure().contains(&key) {
                return self.answer_unsure(&key, said, now);
            }
        }
        let base = card.map_or_else(|| id.to_string(), |(question, _)| format!("ask-{question}"));
        if self.state.closed.iter().any(|c| c.id == base) {
            return Err(No::changed([
                "This was already answered.",
                "Ini sudah dijawab.",
            ]));
        }
        Err(No::not_here())
    }

    fn approve(&mut self, n: usize, code: Option<&str>, now: u64) -> Result<Both, No> {
        let automation = self.state.automations[n].clone();
        let Some(waiting) = automation.waiting.clone() else {
            return Err(No::not_here());
        };
        let Some(plan) = waiting.version.plan() else {
            return Err(No::changed([
                "This version cannot be read any more. Please tell Reeve again what you want.",
                "Versi ini tidak bisa dibaca lagi. Mohon beri tahu Reeve lagi apa yang Anda mau.",
            ]));
        };
        // A message of the old version would be left behind: it belongs to another approval.
        let cards = self.day.approvals.pending().iter().map(|p| &p.parts);
        let waiting_out = self
            .day
            .outbox
            .items()
            .iter()
            // One that was taken back a moment ago waits for nothing.
            .filter(|i| i.due_at > now && i.status != ItemStatus::Undone)
            .map(|i| &i.parts);
        let mut open = cards.chain(waiting_out);
        // A new version that replaces the one before takes those messages back with its yes.
        let replaces_own = waiting.replaces.contains(&automation.id);
        if !replaces_own
            && open
                .any(|p| p.workflow_id == automation.id && p.version_hash != waiting.version.hash)
        {
            return Err(No::changed([
                "Messages of the version before this one are still waiting. Answer them or let them leave first.",
                "Pesan dari versi sebelumnya masih menunggu. Jawab dulu atau tunggu sampai terkirim.",
            ]));
        }
        let owner = self.check_code(code)?;
        let hash = waiting.version.hash.clone();
        // The "no" for the one before it comes first: it may be this same version.
        if let (true, Some(old)) = (automation.owes_decline, &automation.approved) {
            self.decline_without_code(&old.hash, now)?;
            self.state.automations[n].owes_decline = false;
        }
        self.write_decision(&hash, OwnerDecision::Approved, owner.credential_id(), now)?;
        let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
        self.book
            .approve(
                ledger,
                &self.scanner,
                Some(now),
                Role::Owner,
                Some(PasskeyRecord {
                    credential_id: owner.credential_id(),
                }),
                plan.scope(&hash),
            )
            .map_err(|e| No::stopped_by(&e))?;
        // What the old one has not sent leaves with it, and the ones it replaces stop: all in this
        // step, which saves the state once.
        self.take_over(&automation.id, &waiting, now)?;
        let n = self
            .state
            .automations
            .iter()
            .position(|a| a.id == automation.id)
            .ok_or_else(No::not_here)?;
        self.close(Closed {
            id: approve_id(&automation, &waiting),
            kind: DecisionKind::ApproveAutomation,
            question: approve_question(),
            answer: Both::new("Approved", "Disetujui"),
            at: now,
            receipt: self.last_receipt(),
        });
        let first = self.next_run(&plan, now);
        let a = &mut self.state.automations[n];
        a.approved = Some(waiting.version);
        a.waiting = None;
        a.stopped = false;
        a.time_asked = false;
        a.looked_until = now;
        a.trust = crate::state::Trusted::default();
        if self.state.telling.as_ref().map(|t| &t.id) == waiting.telling.as_ref() {
            self.settle_telling();
        }
        self.tell(
            now,
            Both {
                en: format!("You approved {}", plan.parts.name.en),
                id: format!("Anda menyetujui {}", plan.parts.name.id),
            },
        );
        // The yes is on the disk before anything of the old version is taken back.
        self.save()?;
        self.settle_replaced(now)?;
        let without = self.without_permission(&plan);
        let mut answer = both(|t| match first {
            Some(at) => format!(
                "{} {}.",
                pick(
                    t,
                    "Approved. The first run is on",
                    "Disetujui. Pertama kali pada"
                ),
                moment(at, t).text
            ),
            None => format!(
                "{} {}",
                pick(t, "Approved.", "Disetujui."),
                nothing_soon(&plan).get(lang(t))
            ),
        });
        if let Some(more) = without {
            answer = Both {
                en: format!("{} {}", answer.en, more.en),
                id: format!("{} {}", answer.id, more.id),
            };
        }
        Ok(answer)
    }

    /// The sentence about the people of a plan who have no permission yet, when there are any.
    fn without_permission(&self, plan: &Plan) -> Option<Both> {
        let people = plan.people();
        let without = people
            .iter()
            .filter(|a| self.person(a).is_some_and(|p| p.agreed.is_none()))
            .count();
        not_agreed_words(without, people.len())
    }

    fn answer_run(
        &mut self,
        id: &str,
        cards: Vec<(IdempotencyKey, String)>,
        said: &Decide,
        now: u64,
    ) -> Result<Both, No> {
        let send = match said.answer.as_str() {
            "send" => true,
            "dont_send" => false,
            _ => {
                return Err(No::not_accepted([
                    "That is not one of the answers.",
                    "Itu bukan salah satu jawabannya.",
                ]))
            }
        };
        if said
            .leave_out
            .iter()
            .any(|a| !cards.iter().any(|(_, to)| to == a))
        {
            return Err(No::changed([
                "One of the people you left out is not in this list any more.",
                "Salah satu orang yang Anda lewati sudah tidak ada di daftar ini.",
            ]));
        }
        let first = cards.first().map_or(String::new(), |(_, to)| to.clone());
        let on_page = first == PAGE;
        // Who can get it, seen before anything is answered: only they are counted.
        let pending = self.day.approvals.pending();
        let keys: Vec<&IdempotencyKey> = cards.iter().map(|(key, _)| key).collect();
        let mine = pending.iter().filter(|p| keys.contains(&&p.key));
        let (run, workflow) = mine
            .map(|p| (p.run_id.clone(), p.parts.workflow_id.clone()))
            .next()
            .unwrap_or_default();
        let to: Vec<String> = cards.iter().map(|(_, to)| to.clone()).collect();
        let reach = self.reach(&to, &run, &workflow, Tongue::En);
        let count = Count::of(&reach, cards.len(), self.by_hand());
        let gets: BTreeSet<String> = to
            .iter()
            .filter(|a| self.would_get(&run, &workflow, a, now))
            .cloned()
            .collect();
        let (yes, no): (Vec<_>, Vec<_>) = cards
            .into_iter()
            .partition(|(_, to)| send && !said.leave_out.contains(to));
        // A no to somebody who could not get it anyway says nothing about the text.
        if let Some((key, _)) = no.iter().find(|(_, to)| gets.contains(to)) {
            let run = self.run_of(key).0;
            let whose = self.who_ran(&run);
            self.setback(&whose, &run, RunOutcome::Override, now)?;
        }
        let mut going = 0;
        for (key, _) in &yes {
            going += usize::from(self.answer_card(key, now, Answer::SendIt)?);
        }
        for (key, _) in &no {
            // An answer that Reeve gave by itself: nobody asked the owner the question yet.
            let card = self.day.approvals.pending().iter().find(|p| p.key == *key);
            let reply = card.and_then(|p| self.reply_of(&p.parts, &p.run_id, &p.text));
            let reply = reply.filter(|r| self.day.questions.message_of(r.question()).is_none());
            self.answer_card(key, now, Answer::DontSend)?;
            if let Some(reply) = reply {
                self.open_again(reply.without_words(), now)?;
            }
        }
        let words = say::run(on_page, self.by_hand());
        if going == 0 && !yes.is_empty() {
            return Err(No::not_accepted(NAME_IN_THE_WAY));
        }
        // What cannot reach them ends now, and the day says why.
        for (_, to) in &yes {
            self.end_what_cannot_go(to, now)?;
        }
        let out = yes.iter().filter(|(_, to)| !gets.contains(to)).count();
        let (sent, all) = (going.saturating_sub(out), count.gets);
        let answer = match sent {
            0 => from_pair(words.no),
            n if n == all => from_pair(words.yes),
            _ if self.by_hand() => Both {
                en: format!("Get {sent} of {all} ready"),
                id: format!("Siapkan {sent} dari {all}"),
            },
            _ => Both {
                en: format!("Send {sent} of {all}"),
                id: format!("Kirim {sent} dari {all}"),
            },
        };
        self.close(Closed {
            id: id.into(),
            kind: DecisionKind::SendMessages,
            question: count.question(&first),
            answer,
            at: now,
            receipt: self.last_receipt(),
        });
        if sent == 0 {
            return Ok(from_pair(words.silent));
        }
        if self.paused() {
            return Ok(paused_yes(self.by_hand()));
        }
        let late = yes.iter().all(|(key, _)| {
            let item = self.day.outbox.get(key);
            item.is_some_and(|i| {
                let run = self.run_of_message(i).unwrap_or_default();
                self.too_late_by_then(&run, i.order_ref.as_deref(), now)
            })
        });
        if late {
            let (en, id) = if self.by_hand() {
                TOO_LATE_BY_HAND
            } else {
                TOO_LATE
            };
            return Ok(Both::new(en, id));
        }
        let due = yes.iter().filter_map(|(key, _)| self.day.outbox.get(key));
        let due = due.map(|i| i.due_at).max();
        let at = Core::leaves_words(due.unwrap_or(now + UNDO_WINDOW_SECS), now);
        // By hand nothing goes out: the messages become ready, and only some may have a button.
        if !on_page && self.channel.id == crate::hand::BY_HAND {
            let can_open = yes
                .iter()
                .filter(|(_, to)| gets.contains(to))
                .filter_map(|(key, _)| self.day.outbox.get(key))
                .filter(|i| self.hand_will_open(i, now))
                .count();
            return Ok(ready_by_hand(can_open, sent.saturating_sub(can_open), &at));
        }
        if on_page {
            return Ok(Both {
                en: format!("The post goes on your page {}. You can take it back until then.", at.en),
                id: format!("Unggahan akan tampil di halaman Anda {}. Anda bisa membatalkannya sampai saat itu.", at.id),
            });
        }
        Ok(Both {
            en: match sent {
                1 => format!(
                    "1 message will go out {}. You can take it back until then.",
                    at.en
                ),
                n => format!(
                    "{n} messages will go out {}. You can take them back until then.",
                    at.en
                ),
            },
            id: format!(
                "{sent} pesan akan terkirim {}. Anda bisa membatalkannya sampai saat itu.",
                at.id
            ),
        })
    }

    /// An answer travels inside the approval of an automation this customer is in (BR-031).
    fn carrier(&self, alias: &str) -> Option<Carrier> {
        self.state.automations.iter().find_map(|a| {
            let version = a.runs()?;
            let scope = self.book.scope_for(&a.id)?;
            let covers =
                scope.recipients.contains(alias) && scope.channels.contains(self.channel_now());
            (scope.version_hash == version.hash && covers).then(|| Carrier {
                automation: a.id.clone(),
                version: version.hash.clone(),
            })
        })
    }

    /// Why no answer can go to this customer now.
    pub(crate) fn cannot_write(&self, alias: &str, now: u64) -> Option<Both> {
        if self.may_have_stopped(alias) || self.may_have_stopped_elsewhere(alias) {
            return Some(Both::new(
                "Their words may mean stop. Answer that question first.",
                "Kata-kata mereka mungkin berarti berhenti. Jawab pertanyaan itu dulu.",
            ));
        }
        if self.has_stopped(alias, now) {
            return Some(Both::new(
                "They wrote STOP, so Reeve may not write to them until they write START.",
                "Mereka menulis STOP, jadi Reeve tidak boleh menulis sampai mereka menulis START.",
            ));
        }
        self.carrier(alias).is_none().then(|| {
            Both::new(
                "They are not in an automation you approved, so Reeve may not write to them.",
                "Mereka tidak ada di otomatisasi yang Anda setujui, jadi Reeve tidak boleh menulis kepada mereka.",
            )
        })
    }

    // ---- words that may mean stop (KEP-26) ----

    /// Their words may mean stop, and the owner has not said yet.
    pub(crate) fn may_have_stopped(&self, alias: &str) -> bool {
        let ledger = self.ledger.as_ref();
        ledger.is_some_and(|l| unsure_since(l, alias).is_ok_and(|at| at.is_some()))
    }

    pub(crate) fn stop_questions(&self) -> Vec<StopQuestion> {
        let ledger = self.ledger.as_ref();
        ledger
            .and_then(|l| self.day.stops.open(l).ok())
            .unwrap_or_default()
    }

    fn answer_stop(&mut self, q: &StopQuestion, said: &Decide, now: u64) -> Result<Both, No> {
        let (answer, label, done) = match said.answer.as_str() {
            "they_stop" => (
                StopAnswer::Stop,
                Both::new("Yes, stop", "Ya, berhenti"),
                Both::new(
                    "Reeve sends them nothing until they write START.",
                    "Reeve tidak mengirim apa pun kepada mereka sampai mereka menulis START.",
                ),
            ),
            "go_on" => (
                StopAnswer::GoOn,
                Both::new("No, go on", "Tidak, lanjutkan"),
                Both::new(
                    "Reeve goes on. What was waiting can leave.",
                    "Reeve melanjutkan. Yang tertunda bisa terkirim.",
                ),
            ),
            _ => {
                return Err(No::not_accepted([
                    "That is not one of the answers.",
                    "Itu bukan salah satu jawabannya.",
                ]))
            }
        };
        if answer == StopAnswer::Stop {
            let whose = q.aliases.iter().flat_map(|a| self.who_writes_to(a));
            let whose: Vec<Whose> = whose.collect();
            self.setback(&whose, &stop_id(q), RunOutcome::Complaint, now)?;
        }
        let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
        let stopped_before = stopped_messages(ledger).map_or(0, |all| all.len());
        let mut book = ReceiptBook {
            ledger,
            scanner: &self.scanner,
            now: Some(now),
        };
        self.day
            .stops
            .answer(&mut book, q, answer, Role::Owner)
            .map_err(|why| match why {
                StopAnswerError::NotWaiting => {
                    No::changed(["This was already answered.", "Ini sudah dijawab."])
                }
                e => No::stopped_by(&e),
            })?;
        if answer == StopAnswer::Stop {
            self.take_back_for_stop(
                &q.aliases,
                now,
                Both::new("The customer asked to stop", "Pelanggan minta berhenti"),
            )?;
            // Their words were the question; with "yes, stop" there is nothing left to answer.
            for question in self.questions_about(&q.aliases) {
                let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
                self.day
                    .questions
                    .no_answer(ledger, &self.scanner, Some(now), &question, Role::Owner)
                    .map_err(|e| No::stopped_by(&e))?;
                self.close_question(
                    &question,
                    Both::new("They asked to stop", "Mereka minta berhenti"),
                    now,
                );
            }
        }
        self.tell_stopped(stopped_before, now);
        self.close(Closed {
            id: stop_id(q),
            kind: DecisionKind::CustomerAsks,
            question: both(|t| stop_question::card(q, lang(t)).question),
            answer: label,
            at: now,
            receipt: self.last_receipt(),
        });
        Ok(done)
    }

    fn stop_card(&self, q: &StopQuestion, t: Tongue) -> Decision {
        // The same words as on every other channel, with the name in place of the code.
        let named = StopQuestion {
            aliases: q.aliases.iter().map(|a| self.name_of(a)).collect(),
            ..q.clone()
        };
        let card = stop_question::card(&named, lang(t));
        let alias = q.aliases.first().map_or("", String::as_str);
        let asked = crate::views::seconds(&q.asked_at).unwrap_or_default();
        Decision {
            id: stop_id(q),
            kind: DecisionKind::CustomerAsks,
            question: card.question,
            about: Vec::new(),
            messages: Vec::new(),
            reach: Vec::new(),
            unpaid: Vec::new(),
            first_words: None,
            customer: Some(Customer {
                person: self.who(alias, t),
                wrote: q.words.clone().unwrap_or_default(),
                before: Vec::new(),
                suggestions: Vec::new(),
                from_before: false,
            }),
            reason: card.reason,
            impact: card.impact,
            risk: card.risk,
            cost: FREE.into(),
            explain: card.explain_first,
            options: choices(
                t,
                &[
                    ("they_stop", "Yes, stop", "Ya, berhenti"),
                    ("go_on", "No, go on", "Tidak, lanjutkan"),
                ],
            ),
            needs_code: false,
            can_write: false,
            deadline: moment(asked + ANSWER_SECS, t),
            if_silent: format!("{}.", card.silence_after),
            undo: pick(
                t,
                "Only the customer can open contact again after a stop.",
                "Setelah berhenti, hanya pelanggan yang bisa membuka kontak lagi.",
            )
            .into(),
        }
    }

    /// The name of the card. Words that changed since it was made give it another name, so that a
    /// press on a screen from before the change never sends words that the screen did not show.
    fn ask_id(question: &str, kept: &Kept) -> String {
        match kept {
            Kept::New(now) => format!("ask-{question}-{}", &sha256_hex(now.as_bytes())[..8]),
            _ => format!("ask-{question}"),
        }
    }

    fn answer_customer(
        &mut self,
        question: &str,
        card: &str,
        said: &Decide,
        now: u64,
    ) -> Result<Both, No> {
        let asked = self.asked_in(question).cloned().ok_or_else(No::not_here)?;
        if said.answer == "no_reply" {
            let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
            self.day
                .questions
                .no_answer(ledger, &self.scanner, Some(now), question, Role::Owner)
                .map_err(|e| No::stopped_by(&e))?;
            self.close_question(
                question,
                Both::new("No answer needed", "Tidak perlu dijawab"),
                now,
            );
            return Ok(Both::new(
                "Closed. Nothing is sent.",
                "Ditutup. Tidak ada yang dikirim.",
            ));
        }
        let kept = self.kept_answer(question, &asked.text);
        let seen = card == Core::ask_id(question, &kept);
        if said.answer == "first" && (kept == Kept::NotRight || !seen) {
            return Err(No::changed([
                "Something in that answer changed, so it is not used. Please look at it first.",
                "Ada yang berubah di jawaban itu, jadi tidak dipakai. Mohon dilihat dulu.",
            ]));
        }
        let (pick_, label) = match said.answer.as_str() {
            "first" => match &kept {
                Kept::New(now) => (Pick::Own(with_label(now, self.language())), None),
                _ => (Pick::First, None),
            },
            "second" => (Pick::Second, None),
            "own_words" => {
                let text = said.text.as_deref().unwrap_or("").trim();
                if text.is_empty() {
                    return Err(No::not_accepted([
                        "Write your answer first.",
                        "Tulis jawaban Anda dulu.",
                    ]));
                }
                let own = with_label(text, self.language());
                // By hand the answer travels in a link, with the line about STOP when the address is
                // new. It is checked here, where the owner can still write it shorter.
                if self.channel.id == crate::hand::BY_HAND
                    && !crate::hand::fits_a_link(
                        &self.with_stop_line(&own, crate::words::lang(self.language())),
                    )
                {
                    return Err(No::not_accepted([
                        &format!(
                            "Your answer is too long for a WhatsApp link (more than {} characters, with the line about STOP). Write it shorter.",
                            crate::hand::LINK_TEXT_MAX
                        ),
                        &format!(
                            "Jawaban Anda terlalu panjang untuk tautan WhatsApp (lebih dari {} karakter, dengan baris tentang STOP). Tulis lebih singkat.",
                            crate::hand::LINK_TEXT_MAX
                        ),
                    ]));
                }
                (Pick::Own(own), Some(text.to_string()))
            }
            _ => {
                return Err(No::not_accepted([
                    "That is not one of the answers.",
                    "Itu bukan salah satu jawabannya.",
                ]))
            }
        };
        if let Some(why) = self.cannot_write(&asked.alias, now) {
            return Err(No {
                message: why,
                ..No::not_accepted(["", ""])
            });
        }
        let carrier = self.carrier(&asked.alias).ok_or_else(No::not_here)?;
        let facts = self.reply_facts(self.person(&asked.alias).map(|p| p.amount));
        let language = lang(self.language());
        let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
        let answered = self
            .day
            .questions
            .answer(ledger, &self.scanner, Some(now), question, Role::Owner, pick_, &facts, language)
            .map_err(|why| match why {
                QuestionError::BadAnswer => No::not_accepted([
                    "This message has an amount, a link or a claim that Reeve cannot check. The only amount it knows is the one on your people list.",
                    "Pesan ini memuat jumlah, tautan, atau klaim yang tidak bisa diperiksa Reeve. Jumlah yang dikenal hanya yang ada di daftar orang.",
                ]),
                QuestionError::Receipt(e) => No::stopped_by(&e),
                _ => No::changed(["This question is not open any more.", "Pertanyaan ini sudah tidak terbuka."]),
            })?;
        let run_id = format!("reply-{question}");
        let at = wib_timestamp(now as i64);
        Gate::new(&facts)
            .check(ledger, &self.scanner, &at, &run_id, &answered.reply)
            .map_err(|e| No::stopped_by(&e))?;
        let submit = Submit {
            run_id: &run_id,
            parts: KeyParts {
                workflow_id: carrier.automation,
                version_hash: carrier.version,
                tenant_alias: asked.alias.clone(),
                action_class: ActionClass::OutboundMessage,
                due_slot: wib_day(now).0.to_string(),
            },
            text: &answered.reply,
            supplied_key: None,
            level: Level::Ask,
            unusual: false,
            lang: language,
            subject: "answer",
            recipient: "customer",
        };
        // An answer to a question that opened again is another message than the one that ended.
        let about = match self.times_reopened(question) {
            0 => run_id.clone(),
            n => format!("{run_id}-again-{n}"),
        };
        let asked_key = self.submit_once(now, &submit, &about)?;
        if let Kept::Right(words, class) = &kept {
            let who = Whose::Answers(*class);
            if said.answer == "first" {
                self.note_message(&who, &run_id, (asked.alias.clone(), Vec::new()), None, now);
                self.not_a_step(*class, &run_id, &asked.text, words);
            } else {
                // Not what Reeve would have said.
                self.setback(&[who], &run_id, RunOutcome::OtherAnswer, now)?;
            }
        }
        match (&label, &kept) {
            (Some(own), _) => self.keep_answer(&asked.text, &asked.alias, own, now)?,
            // Pressed under these words, so the owner has looked at them.
            (None, Kept::Right(words, _) | Kept::New(words))
                if said.answer == "first" && self.same_question(&asked.text).is_some() =>
            {
                self.keep_answer(&asked.text, &asked.alias, words, now)?;
            }
            _ => {}
        }
        self.close_question(
            question,
            label.map_or_else(
                || Both {
                    en: answered.reply.clone(),
                    id: answered.reply.clone(),
                },
                |own| Both {
                    en: own.clone(),
                    id: own,
                },
            ),
            now,
        );
        // The card is on the disk before the yes, so an answer cannot get lost between the two.
        self.save()?;
        let Some(key) = asked_key else {
            return Ok(Both::new(
                "An answer to this had already left before Reeve was interrupted. Nothing more is sent.",
                "Jawaban untuk ini sudah terkirim sebelum Reeve terputus. Tidak ada lagi yang dikirim.",
            ));
        };
        // The owner chose this exact text for this customer: that is the yes.
        if !self.answer_card(&key, now, Answer::SendIt)? {
            return Err(No::not_accepted(NAME_IN_THE_WAY));
        }
        let at = clock(now + UNDO_WINDOW_SECS);
        Ok(Both {
            en: format!("Your answer will go out at {at}. You can take it back until then."),
            id: format!(
                "Jawaban Anda akan terkirim pukul {at}. Anda bisa membatalkannya sampai saat itu."
            ),
        })
    }

    /// Sends nobody is sure about and nobody has answered for.
    pub(crate) fn open_unsure(&self) -> Vec<IdempotencyKey> {
        let Some(ledger) = &self.ledger else {
            return Vec::new();
        };
        let keys = self.unsure.open_keys().into_iter();
        keys.filter(|key| answer_trail(ledger, key) != Some(AnswerTrail::Held))
            .cloned()
            .collect()
    }

    fn answer_unsure(&mut self, key: &IdempotencyKey, said: &Decide, now: u64) -> Result<Both, No> {
        let (answer, label, done) = match said.answer.as_str() {
            "hold" => (
                UnknownAnswer::HoldIt,
                Both::new("Leave it", "Biarkan"),
                Both::new(
                    "Left as it is. Nothing is sent.",
                    "Dibiarkan. Tidak ada yang dikirim.",
                ),
            ),
            "it_was_sent" => (
                UnknownAnswer::ItWasSent,
                Both::new("It arrived", "Sudah sampai"),
                Both::new("Noted as sent.", "Dicatat sebagai terkirim."),
            ),
            "send_again" => (
                UnknownAnswer::SendItAgain,
                Both::new("Send it again", "Kirim lagi"),
                Both::new(
                    "It will go out again in ten minutes. You can take it back until then.",
                    "Akan dikirim lagi dalam sepuluh menit. Anda bisa membatalkannya sampai saat itu.",
                ),
            ),
            _ => {
                return Err(No::not_accepted([
                    "That is not one of the answers.",
                    "Itu bukan salah satu jawabannya.",
                ]))
            }
        };
        let name = self.names(&self.alias_of(key));
        let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
        self.unsure
            .answer(
                &mut self.day.outbox,
                ledger,
                &self.scanner,
                Some(now),
                Reply {
                    key,
                    role: Role::Owner,
                    answer,
                },
            )
            .map_err(|e| No::stopped_by(&e))?;
        self.wait_for_the_morning();
        let again = self.day.outbox.items().iter();
        let again = again.filter(|i| i.resend_of.as_ref() == Some(key));
        let done = match (answer, again.map(|i| i.due_at).max()) {
            (UnknownAnswer::SendItAgain, Some(due)) if due > now + UNDO_WINDOW_SECS => {
                let at = Core::leaves_words(due, now);
                Both {
                    en: format!(
                        "It will go out again {}. You can take it back until then.",
                        at.en
                    ),
                    id: format!(
                        "Akan dikirim lagi {}. Anda bisa membatalkannya sampai saat itu.",
                        at.id
                    ),
                }
            }
            _ => done,
        };
        // No time is promised for what the last look before leaving will end anyway.
        let done = match (answer, self.over_at_once(key, now)) {
            (UnknownAnswer::SendItAgain, Some(why)) => {
                let (en, id) = why.words();
                Both {
                    en: format!("It will not go out: {en}."),
                    id: format!("Tidak akan dikirim: {id}."),
                }
            }
            _ => done,
        };
        self.close(Closed {
            id: format!("unsure-{}", key.as_str()),
            kind: DecisionKind::NotSureItArrived,
            question: unsure_question(&name),
            answer: label,
            at: now,
            receipt: self.last_receipt(),
        });
        Ok(done)
    }

    /// Why the message that was just queued again cannot leave.
    fn over_at_once(&self, earlier: &IdempotencyKey, now: u64) -> Option<Over> {
        let mut all = self.day.outbox.items().iter();
        let again = all.find(|i| i.resend_of.as_ref() == Some(earlier))?;
        self.over(&self.leaving(again), now)
    }

    // ---- showing the inbox ----

    pub fn open_decisions(&self) -> usize {
        let versions = self
            .state
            .automations
            .iter()
            .filter(|a| a.waiting.is_some());
        let runs: std::collections::BTreeSet<&str> = self
            .day
            .approvals
            .pending()
            .iter()
            .map(|p| p.run_id.as_str())
            .collect();
        versions.count()
            + runs.len()
            + self
                .day
                .questions
                .open_ids()
                .iter()
                .filter(|id| !self.behind_stop_question(id))
                .count()
            + self.stop_questions().len()
            + self.open_unsure().len()
            + self.open_notes().count()
            + self.open_offers().len()
            + self.open_who_paid_cards()
            + self.open_looks().count()
    }

    pub(crate) fn who(&self, alias: &str, t: Tongue) -> Who {
        let name = match alias {
            PAGE => pick(t, "Your page", "Halaman Anda").into(),
            OWNER => pick(t, "You", "Anda").into(),
            _ => self.name_of(alias),
        };
        Who {
            alias: alias.to_string(),
            name,
        }
    }

    pub(crate) fn bubble(said: &Said, t: Tongue) -> Bubble {
        Bubble {
            from: said.from,
            text: said.text.clone(),
            when: moment(said.at, t),
        }
    }

    pub fn decisions(&self, t: Tongue) -> Decisions {
        let mut open: Vec<Decision> = Vec::new();
        for a in &self.state.automations {
            if let Some(card) = a.waiting.as_ref().and_then(|w| self.version_card(a, w, t)) {
                open.push(card);
            }
        }
        let mut runs: BTreeMap<&str, Vec<&PendingApproval>> = BTreeMap::new();
        for p in self.day.approvals.pending() {
            runs.entry(&p.run_id).or_default().push(p);
        }
        open.extend(
            runs.into_iter()
                .map(|(run, cards)| self.run_card(run, &cards, t)),
        );
        open.extend(self.stop_questions().iter().map(|q| self.stop_card(q, t)));
        for id in self.day.questions.open_ids() {
            if !self.behind_stop_question(id) {
                open.extend(self.customer_card(id, t));
            }
        }
        open.extend(
            self.open_unsure()
                .iter()
                .map(|key| self.unsure_card(key, t)),
        );
        open.extend(self.who_paid_cards(t));
        open.extend(self.open_notes().map(|n| self.note_card(n, t)));
        let offers = self.open_offers().into_iter();
        open.extend(offers.filter_map(|(who, _)| self.offer_card(&who, t)));
        open.extend(self.open_looks().filter_map(|(n, _)| self.look_card(n, t)));
        open.sort_by_key(|d| d.deadline.at);
        let closed = self.state.closed.iter().rev().take(20).map(|c| ClosedView {
            id: c.id.clone(),
            kind: c.kind,
            question: c.question.get(lang(t)).into(),
            answer: c.answer.get(lang(t)).into(),
            when: moment(c.at, t),
            receipt: c.receipt,
        });
        Decisions {
            revision: self.state.revision,
            title: pick(t, "Your decisions", "Keputusan Anda").into(),
            summary: waiting_words(open.len(), t),
            closed: closed.collect(),
            open,
        }
    }

    fn version_card(&self, a: &Automation, w: &Waiting, t: Tongue) -> Option<Decision> {
        let mut card = self.version_card_of(a, w, t)?;
        card.about.extend(self.replace_lines(w, t));
        Some(card)
    }

    fn version_card_of(&self, a: &Automation, w: &Waiting, t: Tongue) -> Option<Decision> {
        let plan = w.version.plan()?;
        let now = self.now().unwrap_or_default();
        let fact = |en: &str, id: &str, text: String| Fact {
            label: pick(t, en, id).into(),
            text,
        };
        let name = |alias: &String| {
            let name = self.name_of(alias);
            if self.has_stopped(alias, now) {
                let why = pick(
                    t,
                    "wrote STOP, gets nothing",
                    "menulis STOP, tidak menerima apa pun",
                );
                return format!("{name} ({why})");
            }
            if self.person(alias).is_some_and(|p| p.agreed.is_none()) {
                let why = pick(
                    t,
                    "not agreed yet, gets nothing",
                    "belum setuju, tidak menerima apa pun",
                );
                return format!("{name} ({why})");
            }
            name
        };
        let names: Vec<String> = plan.people().iter().map(name).collect();
        let words = say::approval(plan.parts.place, &names.join(", "), self.by_hand());
        let first = self.next_run(&plan, now);
        let mut about = Vec::from_iter(self.time_line(&a.id, &plan, t));
        about.extend([
            fact(
                "What it does",
                "Yang dilakukan",
                say::what_it_does(&plan, t),
            ),
            fact("For", "Untuk", words.readers.get(lang(t)).into()),
        ]);
        about.extend(self.channel_line(&plan, t));
        let warn = self.may_mean_somebody(&plan, t);
        about.extend(warn.map(|w| fact("Check", "Periksa", w)));
        about.extend([
            fact("Text", "Teks", plan.message().to_string()),
            fact(
                "Checked",
                "Diperiksa",
                pick(
                    t,
                    "A separate checker planted {p} mistakes and found {c}.",
                    "Pemeriksa terpisah menanam {p} kesalahan dan menemukan {c}.",
                )
                .replace("{p}", &w.planted.to_string())
                .replace("{c}", &w.caught.to_string()),
            ),
        ]);
        about.extend(Core::figures_line(&plan, t).map(|line| fact("Figures", "Angka", line)));
        Some(Decision {
            id: approve_id(a, w),
            kind: DecisionKind::ApproveAutomation,
            question: approve_question().get(lang(t)).into(),
            about,
            messages: Vec::new(),
            reach: self.reach(plan.people(), "", &plan.id, t),
            unpaid: Vec::new(),
            first_words: (!plan.people().is_empty())
                .then(|| self.first_words(plan.language))
                .flatten(),
            customer: None,
            reason: words.reason.get(lang(t)).into(),
            impact: {
                let when = match first {
                    Some(at) => format!(
                        "{} {}.",
                        pick(t, "The first run is on", "Pertama kali pada"),
                        moment(at, t).text
                    ),
                    None => nothing_soon(&plan).get(lang(t)).into(),
                };
                match self.without_permission(&plan) {
                    Some(more) => format!("{when} {}", more.get(lang(t))),
                    None => when,
                }
            },
            risk: words.risk.get(lang(t)).into(),
            cost: FREE.into(),
            explain: words.explain.get(lang(t)).into(),
            options: choices(
                t,
                &[
                    ("approve", "Approve", "Setujui"),
                    ("not_yet", "Not yet", "Belum dulu"),
                ],
            ),
            needs_code: true,
            can_write: false,
            deadline: moment(w.asked_at + ANSWER_SECS, t),
            if_silent: pick(t, "Nothing runs.", "Tidak ada yang berjalan.").into(),
            undo: pick(
                t,
                "You can stop it at any time.",
                "Anda bisa menghentikannya kapan saja.",
            )
            .into(),
        })
    }

    fn run_card(&self, run: &str, cards: &[&PendingApproval], t: Tongue) -> Decision {
        let asked = cards.iter().map(|c| c.asked_at).min().unwrap_or_default();
        let first = cards.first().map_or("", |c| c.parts.tenant_alias.as_str());
        let words = say::run(first == PAGE, self.by_hand());
        let say = |(en, id): (&str, &str)| pick(t, en, id).to_string();
        // An answer to a customer goes at any hour.
        let night = (!run.starts_with(REPLY))
            .then(|| self.night_words(t))
            .flatten();
        let late = self.now().is_some_and(|now| {
            cards
                .iter()
                .all(|c| self.too_late_by_then(run, c.order_ref.as_deref(), now))
        });
        let too_late = if self.by_hand() {
            TOO_LATE_BY_HAND
        } else {
            TOO_LATE
        };
        let night = night.map(|words| if late { say(too_late) } else { words });
        let undo = match night {
            Some(_) => (
                "You can take it back until then.",
                "Anda bisa membatalkannya sampai saat itu.",
            ),
            None => (
                "You have ten minutes to take it back.",
                "Anda punya sepuluh menit untuk membatalkannya.",
            ),
        };
        // Only those who can get it are counted and promised (T-PL-966).
        let workflow = cards.first().map_or("", |c| c.parts.workflow_id.as_str());
        let to = cards.iter().map(|c| &c.parts.tenant_alias);
        let reach = self.reach(to, run, workflow, t);
        let count = Count::of(&reach, cards.len(), self.by_hand());
        let partly = count.gets < count.all;
        let mut options = choices(
            t,
            &[
                ("send", words.yes.0, words.yes.1),
                ("dont_send", words.no.0, words.no.1),
            ],
        );
        if count.gets == 0 {
            // No yes to give: writing down that they agreed comes first.
            options = choices(t, &[("dont_send", "Not today", "Jangan hari ini")]);
            options[0].recommended = false;
        }
        Decision {
            id: run_decision(run),
            kind: DecisionKind::SendMessages,
            question: count.question(first).get(lang(t)).into(),
            about: self
                .late_run(run, t)
                .map(|text| Fact {
                    label: pick(t, "Late", "Terlambat").into(),
                    text,
                })
                .into_iter()
                .chain(self.why_asked(run, cards, t))
                .chain(self.name_warning(run, t))
                .collect(),
            reach,
            unpaid: self.unpaid_on(run, cards, t),
            first_words: None,
            messages: cards
                .iter()
                .map(|c| Draft {
                    to: self.who(&c.parts.tenant_alias, t),
                    text: c.text.clone(),
                })
                .collect(),
            customer: None,
            reason: night.clone().unwrap_or_else(|| say(words.reason)),
            impact: if partly {
                count.impact(night, t)
            } else {
                night.unwrap_or_else(|| say(words.impact))
            },
            risk: say(words.risk),
            cost: FREE.into(),
            explain: say(words.explain),
            options,
            needs_code: false,
            can_write: false,
            deadline: moment(asked + ANSWER_SECS, t),
            if_silent: say(words.silent),
            undo: say(undo),
        }
    }

    /// Why a card comes a second time, or comes at all when the others went by themselves.
    /// On the card of a post with a word that is also a name.
    fn name_warning(&self, run: &str, t: Tongue) -> Option<Fact> {
        let (plan, _) = self.plan_of_run(run)?;
        Some(Fact {
            label: pick(t, "Check", "Periksa").into(),
            text: self.may_mean_somebody(&plan, t)?,
        })
    }

    fn why_asked(&self, run: &str, cards: &[&PendingApproval], t: Tongue) -> Vec<Fact> {
        let why = |c: &&PendingApproval| {
            let about = c.order_ref.as_deref().unwrap_or("");
            let words = if about.contains(crate::leaving::LATE) {
                (
                    "This could not leave on its day, so Reeve asks you again.",
                    "Ini tidak sempat terkirim pada harinya, jadi Reeve bertanya lagi.",
                )
            } else if about.contains(crate::leaving::NEW) {
                (
                    "The name, day or amount changed after your yes, so Reeve asks you again with the new message.",
                    "Nama, tanggal, atau jumlahnya berubah setelah Anda setuju, jadi Reeve bertanya lagi dengan pesan yang baru.",
                )
            } else if about.contains(crate::trust::ASK) {
                (
                    "This was on its way by itself. Reeve asks you before each message again.",
                    "Ini tadinya akan terkirim sendiri. Sekarang Reeve bertanya lagi untuk setiap pesan.",
                )
            } else {
                self.why_unusual(run, &c.parts.tenant_alias)?.words()
            };
            Some(Fact {
                label: self.who(&c.parts.tenant_alias, t).name,
                text: pick(t, words.0, words.1).into(),
            })
        };
        cards.iter().filter_map(why).collect()
    }

    /// "Waiting since Monday 25 January, 21:00", when Reeve was not running for some of the time:
    /// the question is still here, and the owner sees how long it has been.
    fn waited_longer(&self, asked: &Said, deadline: u64, t: Tongue) -> Vec<Fact> {
        if deadline <= asked.at.saturating_add(ANSWER_SECS + 60) {
            return Vec::new();
        }
        vec![Fact {
            label: pick(t, "Waiting since", "Menunggu sejak").into(),
            text: moment(asked.at, t).text,
        }]
    }

    fn customer_card(&self, id: &str, t: Tongue) -> Option<Decision> {
        let asked = self.asked_in(id)?;
        let (texts, deadline) = self.day.questions.offer_of(id)?;
        let name = self.name_of(&asked.alias);
        let blocked = self.cannot_write(&asked.alias, self.now().unwrap_or_default());
        let kept = self.kept_answer(id, &asked.text);
        let options = if blocked.is_some() {
            choices(t, &[("no_reply", "Close it", "Tutup")])
        } else {
            let [first, second] = offers(&asked.text).each_ref().map(|o| o.button);
            let own = ("own_words", "Write my own answer", "Tulis jawaban sendiri");
            let none = ("no_reply", "No answer needed", "Tidak perlu dijawab");
            let two = match &kept {
                Kept::No => vec![("first", first.0, first.1), ("second", second.0, second.1)],
                Kept::Right(..) => vec![
                    ("first", "Answer this again", "Jawab ini lagi"),
                    ("second", first.0, first.1),
                ],
                Kept::New(_) => vec![
                    (
                        "first",
                        "Answer with these words",
                        "Jawab dengan kata-kata ini",
                    ),
                    ("second", first.0, first.1),
                ],
                // Not offered before the owner has looked at it.
                Kept::NotRight => vec![("second", first.0, first.1)],
            };
            choices(t, &[two, vec![own, none]].concat())
        };
        let before = self.before(&asked.alias, &asked.id);
        Some(Decision {
            id: Core::ask_id(id, &kept),
            kind: DecisionKind::CustomerAsks,
            question: asks_question(&name).get(lang(t)).into(),
            about: self.waited_longer(asked, deadline, t),
            messages: Vec::new(),
            reach: Vec::new(),
            unpaid: Vec::new(),
            first_words: None,
            customer: Some(Customer {
                person: self.who(&asked.alias, t),
                wrote: asked.text.clone(),
                before: before.into_iter().map(|s| Core::bubble(s, t)).collect(),
                suggestions: match blocked {
                    Some(_) => Vec::new(),
                    // The two keep their places; the one that is not right is not shown.
                    None => match &kept {
                        Kept::NotRight => vec![String::new(), texts[1].clone()],
                        Kept::New(now) => {
                            vec![with_label(now, self.language()), texts[1].clone()]
                        }
                        _ => texts.to_vec(),
                    },
                },
                from_before: blocked.is_none() && matches!(kept, Kept::Right(..)),
            }),
            reason: match &blocked {
                Some(why) => why.get(lang(t)).into(),
                None if self.state.answers.reopened.contains_key(id) => match kept {
                    Kept::New(_) | Kept::Right(..) => pick(
                        t,
                        "The answer to this did not leave, so the question is open again. The first button has your words with what is so now.",
                        "Jawaban untuk ini tidak jadi terkirim, jadi pertanyaannya terbuka lagi. Tombol pertama berisi kata-kata Anda dengan keadaan sekarang.",
                    ),
                    _ => pick(
                        t,
                        "The answer to this did not leave, so the question is open again.",
                        "Jawaban untuk ini tidak jadi terkirim, jadi pertanyaannya terbuka lagi.",
                    ),
                }
                .into(),
                None if matches!(kept, Kept::New(_)) => pick(
                    t,
                    "You answered the same question before, and something in it changed. The first button has your words with what is so now.",
                    "Anda pernah menjawab pertanyaan yang sama, dan ada yang berubah di dalamnya. Tombol pertama berisi kata-kata Anda dengan keadaan sekarang.",
                )
                .into(),
                None if matches!(kept, Kept::Right(..)) => pick(
                    t,
                    "You answered the same question before. The first button is that answer, in your words.",
                    "Anda pernah menjawab pertanyaan yang sama. Tombol pertama adalah jawaban itu, dengan kata-kata Anda.",
                )
                .into(),
                None => pick(
                    t,
                    "Reeve does not answer customers by itself. This is yours to say.",
                    "Reeve tidak menjawab pelanggan sendiri. Ini Anda yang menentukan.",
                )
                .into(),
            },
            impact: pick(
                t,
                "Your answer will go out ten minutes after you choose it.",
                "Jawaban Anda akan terkirim sepuluh menit setelah Anda memilih.",
            )
            .into(),
            risk: pick(t, "No answer leaves the customer waiting.", "Tanpa jawaban, pelanggan terus menunggu.").into(),
            cost: FREE.into(),
            explain: pick(
                t,
                "Reeve does not decide about money or dates for you. If they paid, mark it in your people list too.",
                "Reeve tidak memutuskan soal uang atau tanggal untuk Anda. Jika mereka sudah bayar, tandai juga di daftar orang.",
            )
            .into(),
            options,
            needs_code: false,
            can_write: blocked.is_none(),
            deadline: moment(deadline, t),
            if_silent: pick(t, "Nothing is sent.", "Tidak ada yang dikirim.").into(),
            undo: pick(t, "You have ten minutes to take it back.", "Anda punya sepuluh menit untuk membatalkannya.").into(),
        })
    }

    fn unsure_card(&self, key: &IdempotencyKey, t: Tongue) -> Decision {
        let item = self.day.outbox.get(key);
        let alias = self.alias_of(key);
        Decision {
            id: format!("unsure-{}", key.as_str()),
            kind: DecisionKind::NotSureItArrived,
            question: unsure_question(&self.names(&alias)).get(lang(t)).into(),
            about: Vec::new(),
            reach: Vec::new(),
            unpaid: Vec::new(),
            first_words: None,
            messages: item
                .map(|i| Draft {
                    to: self.who(&alias, t),
                    text: i.text.clone(),
                })
                .into_iter()
                .collect(),
            customer: None,
            reason: pick(
                t,
                "Reeve was cut off while it was sending. Look in the chat: if the message is there, it arrived.",
                "Reeve terputus saat mengirim. Lihat di obrolan: jika pesannya ada, berarti sudah sampai.",
            )
            .into(),
            impact: pick(t, "Nothing more goes out until you decide.", "Tidak ada yang dikirim lagi sampai Anda memutuskan.").into(),
            risk: pick(t, "Sending again can mean they get it twice.", "Mengirim lagi bisa berarti mereka menerimanya dua kali.").into(),
            cost: FREE.into(),
            explain: pick(
                t,
                "Reeve writes down that it starts to send, sends, and writes down the answer. The last part is missing here.",
                "Reeve mencatat mulai mengirim, mengirim, lalu mencatat jawabannya. Bagian terakhir tidak ada di sini.",
            )
            .into(),
            options: choices(
                t,
                &[
                    ("hold", "Leave it", "Biarkan"),
                    ("it_was_sent", "It arrived", "Sudah sampai"),
                    ("send_again", "Send it again", "Kirim lagi"),
                ],
            ),
            needs_code: false,
            can_write: false,
            deadline: moment(item.map_or(0, |i| i.due_at) + ANSWER_SECS, t),
            if_silent: pick(t, "Nothing is sent again.", "Tidak ada yang dikirim lagi.").into(),
            undo: pick(t, "A message that is sent again can be taken back for ten minutes.", "Pesan yang dikirim lagi bisa dibatalkan selama sepuluh menit.").into(),
        }
    }
}

/// The yes on the channel by hand: what will be ready, and what has no button.
fn ready_by_hand(can_open: usize, cannot: usize, at: &Both) -> Both {
    let ready = match can_open {
        0 => Both::new(
            "Yes, written down. No message can be opened yet.",
            "Disetujui. Belum ada pesan yang bisa dibuka.",
        ),
        n => {
            let (noun, them) = if n == 1 {
                ("message", "it")
            } else {
                ("messages", "them")
            };
            Both {
                en: format!(
                    "{n} {noun} will be ready {} for you to send in WhatsApp. You can take {them} back until then.",
                    at.en
                ),
                id: format!(
                    "{n} pesan akan siap {} untuk Anda kirim lewat WhatsApp. Anda bisa membatalkannya sampai saat itu.",
                    at.id
                ),
            }
        }
    };
    if cannot == 0 {
        return ready;
    }
    Both {
        en: format!(
            "{} {cannot} cannot be opened yet: the list of messages to send says why.",
            ready.en
        ),
        id: format!(
            "{} {cannot} pesan belum bisa dibuka: alasannya ada di daftar pesan untuk dikirim.",
            ready.id
        ),
    }
}

/// How long to wait after too many wrong codes.
pub(crate) fn try_again(minutes: u64) -> Both {
    let unit = if minutes == 1 { "minute" } else { "minutes" };
    Both {
        en: format!("Try again after {minutes} {unit}."),
        id: format!("Coba lagi setelah {minutes} menit."),
    }
}

pub(crate) fn waiting_words(n: usize, t: Tongue) -> String {
    match (n, t) {
        (0, _) => pick(t, "Nothing waits for you.", "Tidak ada yang menunggu Anda.").into(),
        (1, Tongue::En) => "1 thing waits for you.".into(),
        (n, Tongue::En) => format!("{n} things wait for you."),
        (n, Tongue::Id) => format!("{n} hal menunggu Anda."),
    }
}

/// The first one is the recommended one.
pub(crate) fn choices(t: Tongue, all: &[(&str, &str, &str)]) -> Vec<Choice> {
    all.iter()
        .enumerate()
        .map(|(n, (answer, en, id))| Choice {
            answer: (*answer).into(),
            label: pick(t, en, id).into(),
            recommended: n == 0,
        })
        .collect()
}
