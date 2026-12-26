//! T-CT-750 (INC-10): one text for one person about money that has not come in, sent by the owner's
//! own hands. Everything that is due from the person is in one text. Reeve writes it from the list,
//! plain code checks it, the owner may change it, and it goes to the channel by hand (`hand.rs`).
//! Reeve sends nothing here and never says that something was sent.
//!
//! No text is made without today's answer to "has it come in?" (`came_in.rs`), and none while an
//! earlier one may have reached the person in the last three days. The three days are of the number
//! and the email, not of the entry on the list: two entries can be one person. Both are looked at again when
//! the owner presses the button, because the money may have come in since the text was written.

use crate::api::{
    ErrorCode, HandState, LeftOut, MakeText, PromiseState, PromiseText, TextMade, Tongue,
};
use crate::came_in::may_ask;
use crate::core::Core;
use crate::hand::HandKept;
use crate::leaving::Over;
use crate::plan::{day_words, Both};
use crate::promises::{Promise, LOOK_FIRST};
use crate::state::No;
use crate::words::{both, day, lang, pick};
use reeve_control::amounts_in_text::{amounts_in, Is};
use reeve_control::cost_card::rupiah;
use reeve_control::schedule::wib_day;
use reeve_receipts::sha256_hex;
use reeve_verify::validator::{validate, Facts};
use std::collections::{BTreeMap, BTreeSet};

/// Days after a press in which the person gets no other text. Also when the owner has not said what
/// happened: not known counts as sent.
pub(crate) const REST_DAYS: u64 = 3;
const DAY: u64 = 86_400;
const MAX_TEXT: usize = 1_000;
/// Length, links, and numbers of cards, papers and phones. Amounts have a reader of their own.
const RULES: [&str; 3] = ["R19", "R22", "R24"];

/// Until when nobody with this number gets another text, and which message it is because of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Resting {
    pub until: u64,
    /// Its place in the kept messages.
    by: usize,
}

/// The owner opened it and did not say that it stayed unsent.
fn may_be_out(m: &HandKept) -> Option<u64> {
    // An email that waits its ten minutes goes after them: nobody gets another text meanwhile.
    let waiting = m.mail.as_ref().map(|x| x.staged_at);
    let last = matches!(m.state, HandState::Opened | HandState::Sent)
        .then_some(m.opened_at)
        .flatten();
    last.max(m.sent_at).max(waiting)
}

impl Core {
    /// What is due from one person now, the oldest day first.
    fn due_from(&self, person: &str, now: u64) -> Vec<&Promise> {
        let today = wib_day(now).0;
        let all = self.state.promises.promises.iter();
        let mut due: Vec<_> = all
            .filter(|p| p.person == person && may_ask(p, today) && !self.automation_has(p, now))
            .collect();
        due.sort_by_key(|p| (p.due, p.added));
        due
    }

    /// Texts about promises, the oldest first.
    fn promise_messages<'a>(&'a self, person: &'a str) -> impl Iterator<Item = &'a HandKept> {
        let all = self.state.hand.messages.iter();
        all.filter(move |m| m.person == person && !m.about.is_empty())
    }

    /// Everybody who rests now, with the last text that made it so. The days count for the number
    /// and the email, as a STOP does (`reach.rs`): the ones it was opened to, the ones its person
    /// has now, and every entry that shares one of them. `but` is a message that does not count.
    pub(crate) fn resting(&self, but: Option<&str>, now: u64) -> BTreeMap<String, Resting> {
        let all = self.state.hand.messages.iter().enumerate();
        let texts = all.filter(|(_, m)| !m.about.is_empty() && Some(m.id.as_str()) != but);
        let last = texts.filter_map(|(by, m)| {
            let until = may_be_out(m)? + REST_DAYS * DAY;
            (now < until).then_some((m, Resting { until, by }))
        });
        let last: Vec<_> = last.collect();
        let mut out: BTreeMap<String, Resting> = BTreeMap::new();
        if last.is_empty() {
            return out;
        }
        let addresses = self.addresses_of_all();
        for (m, rest) in last {
            let mut known: BTreeSet<&String> = m.to.iter().collect();
            let mut same = BTreeSet::from([m.person.as_str()]);
            loop {
                let before = (same.len(), known.len());
                for (alias, theirs) in &addresses {
                    if same.contains(alias) || theirs.iter().any(|a| known.contains(a)) {
                        same.insert(alias);
                        known.extend(theirs);
                    }
                }
                if (same.len(), known.len()) == before {
                    break;
                }
            }
            for alias in same {
                let kept = out.entry(alias.to_string()).or_insert(rest);
                if rest.until > kept.until {
                    *kept = rest;
                }
            }
        }
        out
    }

    /// The text went to another entry than this one.
    pub(crate) fn rest_of_other(&self, person: &str, rest: Resting) -> bool {
        let m = self.state.hand.messages.get(rest.by);
        m.is_some_and(|m| m.person != person)
    }

    /// Why this person gets no text now, and from which day.
    pub(crate) fn rest_words(&self, person: &str, rest: Resting) -> Both {
        let other = self.state.hand.messages.get(rest.by);
        let other = other.filter(|_| self.rest_of_other(person, rest));
        let phone = self.person(person).and_then(|p| p.phone.as_deref());
        let code = phone.map(|p| crate::erase::key_of(&self.state.chat_key, p));
        both(|t| {
            let on = day(rest.until, t).text;
            let Some(m) = other else {
                return match t {
                    Tongue::En => format!("A message to this person was opened less than three days ago. The next one can go from {on}."),
                    Tongue::Id => format!("Pesan untuk orang ini dibuka kurang dari tiga hari lalu. Berikutnya bisa mulai {on}."),
                };
            };
            let name = self.name_of(&m.person);
            let number = code.as_ref().is_some_and(|c| m.to.contains(c));
            match (t, number) {
                (Tongue::En, true) => format!("This number just got a message for {name}. The next one can go from {on}."),
                (Tongue::Id, true) => format!("Nomor ini baru dapat pesan untuk {name}. Berikutnya bisa mulai {on}."),
                (Tongue::En, false) => format!("{name} has the same number or email and just got a message. The next one can go from {on}."),
                (Tongue::Id, false) => format!("{name} memakai nomor atau email yang sama dan baru dapat pesan. Berikutnya bisa mulai {on}."),
            }
        })
    }

    /// Why no text may be made for this person now.
    fn no_text_for(&self, person: &str, now: u64) -> Option<No> {
        if self.paused() {
            return Some(No::changed([
                "Everything is paused, so Reeve prepares no message.",
                "Semua sedang dijeda, jadi Reeve tidak menyiapkan pesan.",
            ]));
        }
        if self.state.promises.look_first.contains(person) {
            return Some(No::changed(LOOK_FIRST));
        }
        if self.due_from(person, now).is_empty() {
            let mut all = self.state.promises.promises.iter();
            let theirs = |p: &&Promise| p.person == person && may_ask(p, wib_day(now).0);
            if let Some(why) = all.find(theirs).and_then(|p| self.why_it_waits(p, now)) {
                return Some(No::changed([&why.en, &why.id]));
            }
            return Some(No::changed([
                "Nothing is due from this person now.",
                "Tidak ada yang jatuh tempo dari orang ini sekarang.",
            ]));
        }
        if self.state.promises.answered != Some(wib_day(now).0) {
            return Some(No::changed([
                "First say what has come in today. Then Reeve prepares the message.",
                "Katakan dulu apa yang sudah masuk hari ini. Setelah itu Reeve menyiapkan teksnya.",
            ]));
        }
        let rest = self.resting(None, now).remove(person)?;
        let words = self.rest_words(person, rest);
        Some(No::changed([&words.en, &words.id]))
    }

    /// The words, in the language of the business.
    fn promise_words(&self, person: &str, due: &[&Promise]) -> String {
        let t = self.language();
        let business = self.state.setup.as_ref();
        let business = business.map_or("", |s| s.business_name.as_str());
        let name = self.name_of(person);
        // "album: Rp400.000, due 2 March 2027". With one thing a comma, because a colon is before it.
        let mark = if due.len() == 1 { "," } else { ":" };
        let line = |p: &&Promise| {
            let (open, day) = (rupiah(p.open(), lang(t)), day_words(p.due, lang(t)));
            let all = rupiah(p.amount, lang(t));
            let money = match (t, p.came() > 0) {
                (_, false) => open,
                (Tongue::En, true) => format!("{open} left of {all}"),
                (Tongue::Id, true) => format!("sisa {open} dari {all}"),
            };
            let due = pick(t, "due", "jatuh tempo");
            format!("{}{mark} {money}, {due} {day}", p.what)
        };
        let lines: Vec<String> = due.iter().map(line).collect();
        let hello = match t {
            Tongue::En => format!("Hello {name}, this is {business}."),
            Tongue::Id => format!("Halo {name}, ini {business}."),
        };
        let end = pick(
            t,
            "If you have already paid, please let us know. Thank you.",
            "Kalau sudah ditransfer, mohon kabari ya. Terima kasih.",
        );
        let intro = pick(t, "Not paid yet:", "Yang belum masuk:");
        let [one] = lines.as_slice() else {
            let sum = rupiah(due.iter().map(|p| p.open()).sum(), lang(t));
            let total = match t {
                Tongue::En => format!("Together {sum}."),
                Tongue::Id => format!("Totalnya {sum}."),
            };
            let lines: Vec<String> = lines.iter().map(|l| format!("- {l}")).collect();
            return format!("{hello} {intro}\n{}\n{total} {end}", lines.join("\n"));
        };
        format!("{hello} {intro} {one}. {end}")
    }

    /// Plain code reads the text once more. Every amount in it, in any way of writing, is on this
    /// person's list: one thing, its open rest, the total, or the owner's own words for the thing.
    /// A bare number that can be an account or an order is asked about once: `numbers` holds the
    /// answers. It stands in the question and in nothing Reeve keeps.
    fn check_promise_text(
        &self,
        text: &str,
        person: &str,
        due: &[&Promise],
        numbers: &BTreeMap<String, bool>,
    ) -> Result<(), No> {
        let mut allowed: Vec<u64> = due.iter().flat_map(|p| [p.open(), p.amount]).collect();
        allowed.push(due.iter().map(|p| p.open()).sum());
        let business = self.state.setup.as_ref();
        let business = business.map_or("", |s| s.business_name.as_str());
        let name = self.name_of(person);
        let own = due.iter().map(|p| p.what.as_str()).chain([business, &name]);
        let own: Vec<_> = own.flat_map(amounts_in).collect();
        let mut ask = None;
        for f in amounts_in(text) {
            if own.iter().any(|o| o.said == f.said && o.ways == f.ways) {
                continue;
            }
            let answer = numbers.get(&f.said);
            let listed = f.ways.iter().any(|n| allowed.contains(n));
            // "3 x 150.000" is an amount of its own.
            let together = f.times.filter(|n| !allowed.contains(n));
            let money = f.is != Is::Number || f.named || answer == Some(&true);
            if listed && together.is_none() {
                continue;
            }
            if !money && !listed {
                if answer.is_none() && ask.is_none() {
                    ask = Some(f.said);
                }
                continue;
            }
            let words = both(|t| {
                let n = match (together.filter(|_| listed), f.ways.first()) {
                    (Some(n), _) | (None, Some(&n)) => rupiah(n, lang(t)),
                    _ => f.said.clone(),
                };
                match t {
                    Tongue::En => {
                        format!("{n} is in the message and not on your list for this person.")
                    }
                    Tongue::Id => {
                        format!(
                            "{n} ada di pesan, tetapi tidak ada di daftar Anda untuk orang ini."
                        )
                    }
                }
            });
            return Err(No::not_accepted([&words.en, &words.id]));
        }
        let facts = Facts {
            max_length: MAX_TEXT,
            ..Facts::default()
        };
        let hits = validate(text, &facts, Some(&RULES));
        let Some(hit) = hits.first() else {
            let Some(number) = ask else {
                return Ok(());
            };
            let en = format!("Is {number} an amount of money?");
            let id = format!("Apakah {number} jumlah uang?");
            let mut no = No::new(ErrorCode::Asked, [&en, &id], ["", ""]);
            no.why = Some(number.into());
            return Err(no);
        };
        Err(No::not_accepted(match hit.rule {
            "R19" => [
                "The message is too long. Shorten it.",
                "Teksnya terlalu panjang. Persingkat.",
            ],
            "R22" => [
                "There is a web address in the message. Take it out.",
                "Ada alamat web di teksnya. Hapus dulu.",
            ],
            _ => [
                "There is a number in the message that looks like a phone, a card or an identity number. Take it out.",
                "Ada nomor di pesan yang mirip nomor HP, kartu, atau NIK. Hapus dulu.",
            ],
        }))
    }

    /// "Rina says this is wrong: foto nikah. The message leaves it out."
    fn left_out_of(&self, person: &str, t: Tongue) -> Option<String> {
        let all = self.state.promises.promises.iter();
        let wrong: Vec<&str> = all
            .filter(|p| p.person == person && p.state() == PromiseState::Disputed)
            .map(|p| p.what.as_str())
            .collect();
        let name = self.name_of(person);
        (!wrong.is_empty()).then(|| match t {
            Tongue::En => format!(
                "{name} says this is wrong: {}. The message leaves it out.",
                wrong.join(", ")
            ),
            Tongue::Id => format!(
                "Kata {name} ini tidak benar: {}. Teksnya tidak menyebut itu.",
                wrong.join(", ")
            ),
        })
    }

    /// The same for everybody on the list, in the order of the list.
    pub(crate) fn left_out(&self, t: Tongue) -> Vec<LeftOut> {
        let people = self.state.people.iter();
        let row = |p: &crate::plan::Person| {
            Some(LeftOut {
                person: p.alias.clone(),
                words: self.left_out_of(&p.alias, t)?,
            })
        };
        people.filter_map(row).collect()
    }

    /// The owner just marked this thing as wrong. A text that is ready is written again without
    /// it, or taken away when nothing else is due. One that was opened may be out already.
    pub(crate) fn text_without(&mut self, p: &Promise, now: u64) -> Option<Both> {
        let named = |m: &HandKept| m.person == p.person && m.about.contains(&p.id);
        let all = &self.state.hand.messages;
        let out = all.iter().any(|m| named(m) && m.state == HandState::Opened);
        let ready = all
            .iter()
            .position(|m| named(m) && m.state == HandState::Ready && m.closed.is_none());
        if let Some(n) = ready {
            let due = self.due_from(&p.person, now);
            let about: Vec<String> = due.iter().map(|p| p.id.clone()).collect();
            let amount = due.iter().map(|p| p.open()).sum();
            let text = self.promise_words(&p.person, &due);
            let facts = self.promise_facts(&p.person, &due);
            if about.is_empty() {
                self.state.hand.messages.remove(n);
            } else {
                let m = &mut self.state.hand.messages[n];
                (m.text, m.about, m.facts, m.amount) = (text, about, facts, amount);
            }
        }
        match (out, ready) {
            (true, _) => Some(Both::new(
                "A message that you opened names it. It may be out already.",
                "Ada pesan yang sudah Anda buka dan menyebut ini. Mungkin sudah terkirim.",
            )),
            (false, Some(_)) => Some(Both::new(
                "The message that was ready does not name it any more. Read it again.",
                "Pesan yang sudah siap tidak menyebut ini lagi. Baca lagi pesannya.",
            )),
            (false, None) => None,
        }
    }

    /// Writes the text for one person and puts it where the owner sends it by hand. With `text`: in
    /// the owner's words. An earlier one that never went out is replaced, so there is one.
    pub fn promise_text(&mut self, said: &MakeText, t: Tongue, now: u64) -> Result<TextMade, No> {
        self.must_be_set_up()?;
        let person = said.person.as_str();
        self.person(person).ok_or_else(No::not_here)?;
        if let Some(no) = self.no_text_for(person, now) {
            return Err(no);
        }
        let due = self.due_from(person, now);
        let text = match said.text.as_deref().map(str::trim) {
            None => self.promise_words(person, &due),
            Some("") => {
                return Err(No::not_accepted([
                    "The message is empty.",
                    "Teksnya kosong.",
                ]))
            }
            // The words about how to stop are Reeve's, put under the text: not checked as theirs.
            Some(own) => self.without_stop_words(own),
        };
        if text.is_empty() {
            return Err(No::not_accepted([
                "The message is empty.",
                "Teksnya kosong.",
            ]));
        }
        self.check_promise_text(&text, person, &due, &said.numbers)?;
        let about: Vec<String> = due.iter().map(|p| p.id.clone()).collect();
        let facts = self.promise_facts(person, &due);
        let open = due.iter().map(|p| p.open()).sum();
        let id = self.hand_make(person, text.clone(), about, facts, open, now)?;
        self.state.hand.messages.retain(|m| {
            let mine = m.person == person && !m.about.is_empty() && m.id != id;
            // Whatever was opened once stays, so that a day on which it was sent is never lost.
            !(mine && m.state == HandState::Ready && m.opened_at.is_none())
        });
        let message = if self.way_of(person) == crate::api::Way::Email {
            Both::new(
                "The message is ready. Read it, then press Send by email. It goes after ten minutes, and you can take it back until then.",
                "Teksnya siap. Baca dulu, lalu tekan Kirim lewat email. Email dikirim setelah sepuluh menit, dan Anda bisa membatalkannya sampai saat itu.",
            )
        } else {
            Both::new(
                "The message is ready. Read it, then open it in your chat app and send it yourself.",
                "Teksnya siap. Baca dulu, lalu buka di aplikasi chat Anda dan kirim sendiri.",
            )
        };
        Ok(TextMade {
            revision: self.state.revision,
            id,
            text,
            left_out: self.left_out_of(person, t),
            message: message.get(lang(t)).into(),
        })
    }

    /// Everything a text takes from the lists: the name, and each thing with its day and its
    /// amounts. Only the hash is kept.
    fn promise_facts(&self, person: &str, due: &[&Promise]) -> String {
        let mut all = self.name_of(person);
        for p in due {
            let (id, what, day) = (&p.id, &p.what, p.due);
            all += &format!("\n{id}|{what}|{day}|{}|{}", p.amount, p.open());
        }
        sha256_hex(all.as_bytes())
    }

    /// Why a text that names these things, as `facts` has them, is not right any more. Asked by the
    /// one question for every way out (`leaving.rs`).
    pub(crate) fn promises_over(
        &self,
        person: &str,
        ids: &[String],
        facts: &str,
        now: u64,
    ) -> Option<Over> {
        let due = self.due_from(person, now);
        if self.promise_facts(person, &due) == facts {
            return None;
        }
        let all = &self.state.promises.promises;
        let mut named = all.iter().filter(|p| ids.contains(&p.id));
        let paid = due.is_empty() && named.all(|p| p.state() == PromiseState::Paid);
        Some(if paid { Over::Paid } else { Over::Changed })
    }

    /// The last text about this promise, for its row.
    pub(crate) fn last_text(&self, p: &Promise, t: Tongue) -> Option<PromiseText> {
        let m = self
            .promise_messages(&p.person)
            .filter(|m| m.about.contains(&p.id))
            .last()?;
        let on = |at: Option<u64>| at.map(|a| day(a, t).text).unwrap_or_default();
        let state = match m.state {
            HandState::Opened | HandState::Sent => m.state,
            _ if m.closed.is_some() => HandState::Closed,
            _ => m.state,
        };
        let words = match (state, t) {
            // By email it is not the owner's word: Reeve handed it over, or does not know.
            _ if m.mail.is_some() && state != HandState::Closed => {
                match (m.mail.as_ref().map(|x| x.state), t) {
                    (Some(crate::api::MailState::Waiting), _) => {
                        pick(t, "Waits to go by email", "Menunggu dikirim lewat email").into()
                    }
                    (Some(crate::api::MailState::Sent), Tongue::En) => {
                        format!("Handed to the mail server on {}", on(m.sent_at))
                    }
                    (_, Tongue::En) => "Email: not known if it went out".into(),
                    (Some(crate::api::MailState::Sent), Tongue::Id) => {
                        format!("Diserahkan ke server email {}", on(m.sent_at))
                    }
                    (_, Tongue::Id) => "Email: belum tahu apakah terkirim".into(),
                }
            }
            (HandState::Closed, _) => pick(
                t,
                "Message is not right any more",
                "Pesan sudah tidak tepat",
            )
            .into(),
            (HandState::Ready, _) => pick(t, "Message is ready", "Pesan siap").into(),
            (HandState::Opened, Tongue::En) => {
                format!("Opened on {}, not known if sent", on(m.opened_at))
            }
            (HandState::Opened, Tongue::Id) => {
                format!("Dibuka {}, belum tahu terkirim atau belum", on(m.opened_at))
            }
            (HandState::Sent, Tongue::En) => format!("You said you sent it on {}", on(m.sent_at)),
            (HandState::Sent, Tongue::Id) => format!("Anda bilang mengirimnya {}", on(m.sent_at)),
            (HandState::NotSent, _) => {
                pick(t, "You did not send it", "Tidak jadi Anda kirim").into()
            }
            (HandState::Later, _) => pick(t, "You send it later", "Anda kirim nanti").into(),
        };
        Some(PromiseText {
            id: m.id.clone(),
            state,
            words,
        })
    }
}
