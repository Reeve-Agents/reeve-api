//! T-CN-751: the same text by email, for a person who prefers it. The text is the one of
//! `promise_text.rs` (or a reminder by hand), made by the same code and checked by the same
//! `Core::clear` that every way out passes. Only what happens after the owner's press differs:
//!
//! - The press (`POST /hand/{id}/email`) does not open a link. The text waits ten minutes, and the
//!   owner can take it back until it goes. Nobody else gets a text about the same money meanwhile.
//! - After ten minutes, and when the hours allow, `clear` is asked once more: if the money came in,
//!   the list changed, the person wrote STOP, or the way is chat again, nothing is sent.
//! - Reeve hands it to the mail server and says "handed over", never "arrived". A server that does
//!   not answer is "not known": it is not tried again, and the owner says what she finds.
//! - Practice only: without a mail server on this computer the mail is written to
//!   `practice-mail.jsonl` in the workspace folder, and a server address that is not on this
//!   computer is refused before any socket opens (`reeve-connectors`, `smtp_wire.rs`).
//!   `[AWAITING DECISION: live SMTP client with TLS, and who holds the mailbox password]`.
//!
//! A receipt holds the code of the message and a hash: no address, no name, no text.

use crate::api::{HandByEmail, HandEmailIn, HandEmailed, HandState, MailState, Tongue, Way, When};
use crate::core::Core;
use crate::hand::{HandKept, MailOut, Why};
use crate::leaving::{Not, Yet};
use crate::plan::Both;
use crate::state::No;
use crate::words::{both, clock, day, lang, pick};
use reeve_connectors::mail_out::{hand_over, EmailAddress, EmailMessage, Handed};
use reeve_control::outbox::UNDO_WINDOW_SECS;
use std::io::Write;

/// When a mail that the server could not take is tried again.
const RETRY_SECS: u64 = 300;
/// The file in the workspace folder where practice mail is kept, one JSON line each.
pub const PRACTICE_MAIL: &str = "practice-mail.jsonl";

impl Core {
    /// How a text about money reaches this person.
    pub(crate) fn way_of(&self, person: &str) -> Way {
        self.state
            .hand
            .ways
            .get(person)
            .copied()
            .unwrap_or_default()
    }

    /// Mail goes to a mail server on this computer (a test, or practice with a local server).
    pub fn use_mail_server(&mut self, url: Option<String>) {
        self.mail_server = url;
    }

    /// A way that cannot be kept is refused before anything is written.
    pub(crate) fn check_way(email: Option<&str>, way: Way) -> Result<(), No> {
        let valid = email.is_some_and(|e| EmailAddress::parse(e).is_ok());
        if way == Way::Email && !valid {
            return Err(No::not_accepted([
                "Write down a valid email address for this person first.",
                "Tulis dulu alamat email yang sah untuk orang ini.",
            ]));
        }
        Ok(())
    }

    pub(crate) fn keep_way(&mut self, person: &str, way: Way) {
        match way {
            Way::Chat => {
                self.state.hand.ways.remove(person);
            }
            Way::Email => {
                self.state.hand.ways.insert(person.to_string(), way);
            }
        }
    }

    /// Whether a text of this person waits for its mail.
    pub(crate) fn mail_waits_for(&self, person: &str) -> bool {
        self.state.hand.messages.iter().any(|m| {
            m.person == person
                && m.mail
                    .as_ref()
                    .is_some_and(|x| x.state == MailState::Waiting)
        })
    }

    /// The moments when a text by email goes, for the practice clock.
    pub(crate) fn mail_moments(&self) -> Vec<u64> {
        self.state
            .hand
            .messages
            .iter()
            .filter_map(|m| m.mail.as_ref())
            .filter(|x| x.state == MailState::Waiting)
            .map(|x| x.leaves_at)
            .collect()
    }

    /// What the row of a text by email says.
    pub(crate) fn mail_words(&self, m: &HandKept, t: Tongue) -> String {
        let Some(mail) = &m.mail else {
            return String::new();
        };
        let at = |at: u64| format!("{}, {}", day(at, t).text, clock(at));
        match (mail.state, t) {
            (MailState::Waiting, Tongue::En) => format!(
                "Goes by email from {}. You can take it back until it goes.",
                at(mail.leaves_at)
            ),
            (MailState::Waiting, Tongue::Id) => format!(
                "Dikirim lewat email mulai {}. Anda bisa membatalkannya sampai terkirim.",
                at(mail.leaves_at)
            ),
            (MailState::Sent, Tongue::En) => format!(
                "Handed to the mail server on {}. Not known if it arrived.",
                at(m.sent_at.unwrap_or(mail.staged_at))
            ),
            (MailState::Sent, Tongue::Id) => format!(
                "Diserahkan ke server email pada {}. Belum diketahui apakah sampai.",
                at(m.sent_at.unwrap_or(mail.staged_at))
            ),
            (MailState::Unknown, Tongue::En) => "The mail server did not answer. It may be out already. Look in your mailbox and tell Reeve.".into(),
            (MailState::Unknown, Tongue::Id) => "Server email tidak menjawab. Mungkin sudah terkirim. Lihat kotak email Anda dan beri tahu Reeve.".into(),
        }
    }

    /// The subject of every text by email, in the language of the plan: the business and what the
    /// mail is, in words for the person who gets it. The owner sees it before the press and it is the
    /// same one that goes.
    pub(crate) fn mail_subject(&self) -> String {
        let business = self
            .state
            .setup
            .as_ref()
            .map(|s| {
                s.business_name
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        let what = pick(self.language(), "payment reminder", "pengingat pembayaran");
        if business.is_empty() {
            what.to_string()
        } else {
            format!("{business}: {what}")
        }
    }

    /// What the owner sees before the press, and while it waits.
    pub(crate) fn by_email_row(&self, m: &HandKept, can_open: bool, t: Tongue) -> HandByEmail {
        let to = self
            .person(&m.person)
            .and_then(|p| p.email.as_deref())
            .and_then(|e| EmailAddress::parse(e).ok())
            .map(|a| a.as_str().to_string());
        let practice = self.has_practice_clock();
        HandByEmail {
            can_send: practice && can_open && to.is_some() && m.mail.is_none(),
            to,
            subject: self.mail_subject(),
            practice,
            says: pick(
                t,
                if practice {
                    "Practice: nothing really leaves. The email only stays on this computer."
                } else {
                    "Email goes out in practice only for now."
                },
                if practice {
                    "Latihan: tidak ada yang benar-benar keluar. Emailnya hanya tersimpan di komputer ini."
                } else {
                    "Email hanya dikirim dalam latihan untuk sekarang."
                },
            )
            .to_string(),
            leaves_at: m
                .mail
                .as_ref()
                .filter(|x| x.state == MailState::Waiting)
                .map(|x| At { at: x.leaves_at }.when(t)),
        }
    }

    fn mail_of(&self, m: &HandKept, text: &str, _t: Tongue) -> Result<(EmailMessage, String), No> {
        let to = self
            .person(&m.person)
            .and_then(|p| p.email.as_deref())
            .and_then(|e| EmailAddress::parse(e).ok())
            .ok_or_else(|| {
                No::not_accepted([
                    "This person has no valid email address.",
                    "Orang ini belum punya alamat email yang sah.",
                ])
            })?;
        let from = EmailAddress::parse("latihan@reeve.invalid").map_err(|_| No::not_here())?;
        let staged = m.mail.as_ref().map_or(0, |x| x.staged_at);
        let subject = self.mail_subject();
        let mail = EmailMessage {
            from,
            to,
            subject: subject.clone(),
            body: text.to_string(),
            message_id: format!("{}-{staged}", m.id),
        };
        // Built once now: an address or a text that cannot be sent is known at the press.
        mail.to_data().map_err(|_| {
            No::not_accepted([
                "This message cannot be sent as an email.",
                "Pesan ini tidak bisa dikirim sebagai email.",
            ])
        })?;
        Ok((mail, subject))
    }

    /// The owner presses: this text goes by email after ten minutes. Practice only for now.
    pub fn hand_email(
        &mut self,
        id: &str,
        _said: &HandEmailIn,
        t: Tongue,
        now: u64,
    ) -> Result<HandEmailed, No> {
        self.must_be_set_up()?;
        let at = self.hand_find(id)?;
        let m = self.state.hand.messages[at].clone();
        if !self.has_practice_clock() {
            return Err(No::not_accepted([
                "Email goes out in practice only for now.",
                "Email hanya dikirim dalam latihan untuk sekarang.",
            ]));
        }
        if self.way_of(&m.person) != Way::Email {
            return Err(No::not_accepted([
                "This person gets messages by chat. Set their way to email first.",
                "Orang ini menerima pesan lewat chat. Ubah dulu caranya menjadi email.",
            ]));
        }
        if m.mail.is_some() || matches!(m.state, HandState::Opened | HandState::Sent) {
            return Err(No::changed([
                "This message is on its way, or was opened or sent already.",
                "Pesan ini sedang dikirim, atau sudah dibuka atau dikirim.",
            ]));
        }
        let cleared = self.hand_clear(&m, now).map_err(|why| {
            let words = self.hand_words(&m, why);
            No::not_accepted([&words.en, &words.id])
        })?;
        let mut kept = m.clone();
        kept.line = (!kept.about.is_empty())
            .then(|| self.stop_words_on(&kept.person, Way::Email))
            .flatten();
        kept.mail = Some(MailOut {
            staged_at: now,
            leaves_at: now + UNDO_WINDOW_SECS,
            state: MailState::Waiting,
        });
        let (mail, _) = self.mail_of(&kept, cleared.text(), t)?;
        // The days of rest are of the address, as they are of a number (BR-032).
        let code = crate::erase::key_of(&self.state.chat_key, mail.to.as_str());
        if !kept.to.contains(&code) {
            kept.to.push(code);
        }
        self.hand_receipt(&kept, "hand_mail_staged", now)?;
        let leaves_at = now + UNDO_WINDOW_SECS;
        self.state.hand.messages[at] = kept;
        let name = self.name_of(&m.person);
        let when = At { at: leaves_at };
        Ok(HandEmailed {
            revision: self.state.revision,
            id: m.id,
            to: name,
            leaves_at: when.when(t),
            says: match t {
                Tongue::En => format!(
                    "It goes by email at {}. You can take it back until then.",
                    clock(leaves_at)
                ),
                Tongue::Id => format!(
                    "Dikirim lewat email pukul {}. Anda bisa membatalkannya sampai saat itu.",
                    clock(leaves_at)
                ),
            },
        })
    }

    /// The owner takes it back before it goes.
    pub fn hand_email_undo(&mut self, id: &str, now: u64) -> Result<Both, No> {
        self.must_be_set_up()?;
        let at = self.hand_find(id)?;
        let m = self.state.hand.messages[at].clone();
        if m.mail.as_ref().map(|x| x.state) != Some(MailState::Waiting) {
            return Err(No::changed([
                "It did not wait for its mail: it cannot be taken back.",
                "Pesan ini tidak menunggu dikirim: tidak bisa dibatalkan.",
            ]));
        }
        self.hand_receipt(&m, "hand_mail_undone", now)?;
        self.state.hand.messages[at].mail = None;
        self.state.hand.messages[at].line = None;
        Ok(Both::new(
            "Taken back. Nothing was sent.",
            "Dibatalkan. Tidak ada yang dikirim.",
        ))
    }

    /// What is due after its ten minutes goes now, if it is still right. Looked at every tick.
    pub(crate) fn send_due_mail(&mut self, now: u64) -> Result<(), No> {
        for at in 0..self.state.hand.messages.len() {
            let m = self.state.hand.messages[at].clone();
            let Some(mail) = m.mail.clone() else { continue };
            if mail.state != MailState::Waiting || now < mail.leaves_at {
                continue;
            }
            let name = self.names(&m.person);
            // The way was changed in the middle: it does not go, and nothing is sent twice.
            if self.way_of(&m.person) != Way::Email {
                self.hand_receipt(&m, "hand_mail_way_changed", now)?;
                self.state.hand.messages[at].mail = None;
                self.state.hand.messages[at].line = None;
                self.tell_once(
                    now,
                    format!("hand-mail-way:{}", m.id),
                    Both {
                        en: format!(
                            "The email to {} did not go: their way was changed to chat.",
                            name.en
                        ),
                        id: format!(
                            "Email untuk {} tidak dikirim: caranya diubah menjadi chat.",
                            name.id
                        ),
                    },
                );
                continue;
            }
            let cleared = match self.hand_clear(&m, now) {
                Ok(cleared) => cleared,
                // Not now (hours, a pause): it stays and is asked again.
                Err(Why::Not(Not::Yet(
                    Yet::Night | Yet::Paused | Yet::Restored | Yet::OtherReeve,
                ))) => continue,
                Err(why) => {
                    let words = self.hand_words(&m, why);
                    self.hand_receipt(&m, "hand_mail_held", now)?;
                    self.state.hand.messages[at].mail = None;
                    self.state.hand.messages[at].line = None;
                    self.tell_once(
                        now,
                        format!("hand-mail-held:{}", m.id),
                        both(|t| {
                            let name = pick(t, &name.en, &name.id);
                            match t {
                                Tongue::En => format!(
                                    "The email to {name} did not go. {}",
                                    words.get(lang(t))
                                ),
                                Tongue::Id => format!(
                                    "Email untuk {name} tidak dikirim. {}",
                                    words.get(lang(t))
                                ),
                            }
                        }),
                    );
                    continue;
                }
            };
            let text = cleared.text().to_string();
            let (mail_message, _) = self.mail_of(&m, &text, self.language())?;
            // On the disk before anything leaves: a program that ends in between finds "not known",
            // and never sends it again.
            let mut sending = m.clone();
            sending.state = HandState::Opened;
            sending.opened_at = Some(now);
            sending.presses += 1;
            if let Some(x) = sending.mail.as_mut() {
                x.state = MailState::Unknown;
            }
            self.hand_receipt(&sending, "hand_mail_sending", now)?;
            self.state.hand.messages[at] = sending.clone();
            self.save()?;
            match self.deliver(&mail_message, now) {
                Handed::Taken => {
                    let mut sent = sending;
                    sent.state = HandState::Sent;
                    sent.sent_at = Some(now);
                    sent.answered_at = Some(now);
                    if let Some(x) = sent.mail.as_mut() {
                        x.state = MailState::Sent;
                    }
                    self.hand_receipt(&sent, "hand_mail_handed_over", now)?;
                    self.state.hand.messages[at] = sent;
                    // Handed over: this address got the words about how to stop.
                    self.greet_on(&m.person, &text, Way::Email);
                    self.tell(
                        now,
                        Both {
                            en: format!("Handed to the mail server for {}. Reeve cannot see if it arrives.", name.en),
                            id: format!("Diserahkan ke server email untuk {}. Reeve tidak bisa melihat apakah sampai.", name.id),
                        },
                    );
                }
                // Nothing reached the server's mail step: safe to try again later.
                Handed::TryLater => {
                    let mut again = m;
                    if let Some(x) = again.mail.as_mut() {
                        x.leaves_at = now + RETRY_SECS;
                    }
                    self.state.hand.messages[at] = again;
                    self.tell_once(
                        now,
                        format!("hand-mail-retry:{}", self.state.hand.messages[at].id),
                        Both {
                            en: format!("The mail server did not take the email to {}. Reeve tries again in a few minutes.", name.en),
                            id: format!("Server email belum menerima email untuk {}. Reeve mencoba lagi beberapa menit lagi.", name.id),
                        },
                    );
                }
                Handed::Refused => {
                    self.state.hand.messages[at] = m.clone();
                    self.state.hand.messages[at].mail = None;
                    self.state.hand.messages[at].line = None;
                    self.tell_once(
                        now,
                        format!("hand-mail-refused:{}", m.id),
                        Both {
                            en: format!("The email to {} was refused. Nothing was sent. Send it by chat instead.", name.en),
                            id: format!("Email untuk {} ditolak. Tidak ada yang dikirim. Kirim lewat chat saja.", name.id),
                        },
                    );
                }
                // It may be out: it stays "not known", the owner says what she finds.
                Handed::MayBeOut => {
                    self.tell_once(
                        now,
                        format!("hand-mail-unknown:{}", m.id),
                        Both {
                            en: format!("The mail server did not answer for {}. The email may be out. Look in your mailbox and tell Reeve.", name.en),
                            id: format!("Server email tidak menjawab untuk {}. Email mungkin sudah terkirim. Lihat kotak email Anda dan beri tahu Reeve.", name.id),
                        },
                    );
                }
            }
        }
        Ok(())
    }

    /// Hands the mail to the server on this computer, or keeps it in the practice file.
    fn deliver(&mut self, mail: &EmailMessage, now: u64) -> Handed {
        if let Some(url) = self.mail_server.clone() {
            return hand_over(&url, mail);
        }
        let line = serde_json::json!({
            "at": now,
            "to": mail.to.as_str(),
            "subject": mail.subject,
            "text": mail.body,
        });
        let path = self.workspace.folder().join(PRACTICE_MAIL);
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path);
        let Ok(mut file) = file else {
            return Handed::TryLater;
        };
        match writeln!(file, "{line}") {
            Ok(()) => Handed::Taken,
            Err(_) => Handed::MayBeOut,
        }
    }
}

/// A moment, for an answer.
struct At {
    at: u64,
}

impl At {
    fn when(&self, t: Tongue) -> When {
        crate::words::moment(self.at, t)
    }
}
