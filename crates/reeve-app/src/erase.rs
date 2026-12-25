//! T-PL-969 (KEP-36): erase one customer. The plan is `docs/06-design/delivery/INC-4R-plan.md`,
//! "Erase one customer": what the screens read (what goes, what stays, what the copies do), and the
//! erase itself.
//!
//! The erase is one saved step: the tombstone, the desks, the lists and the pending mark `erasing`
//! are written together. What is in other files (the lines of the chat) is finished after it, and
//! again at every start and tick for whatever `erasing` still names, so a program that ends at any
//! point is finished at its next start.

use crate::api::{EraseCall, EraseView, ErrorCode, Fact, Person, Tongue};
use crate::core::Core;
use crate::leaving::Back;
use crate::plan::Both;
use crate::state::No;
use crate::words::pick;
use hmac::{Hmac, Mac};
use reeve_api::requests::wib_timestamp;
use reeve_control::memory_facts::ReceiptBook;
use reeve_control::role::Role;
use reeve_control::stop_question::StopAnswer;
use reeve_receipts::{append_checked, sha256_hex, Body, DecisionBody};
use serde_json::Value;
use sha2::Sha256;
use std::cell::Cell;
use std::collections::BTreeSet;

thread_local! {
    /// Test seam: the program ends after the step is saved and before the rest is finished.
    static END_BEFORE_FINISH: Cell<bool> = const { Cell::new(false) };
}

/// Test seam, like `backup_write::fail_at`: while on, an erase stops after its saved step.
pub fn end_before_finish(on: bool) {
    END_BEFORE_FINISH.with(|c| c.set(on));
}

/// The code kept for an address of somebody who stopped: made with the key of this Reeve, so the
/// address cannot be read back from it. A number can be guessed, though: whoever has the file and
/// the key could test one.
pub(crate) fn key_of(chat_key: &str, address: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(chat_key.as_bytes()).expect("any length is a key");
    mac.update(format!("address\n{address}").as_bytes());
    mac.finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

impl Core {
    /// The person, from the list or from those taken off it.
    fn erasable(&self, alias: &str) -> Option<&crate::plan::Person> {
        let all = self.state.people.iter().chain(&self.state.gone);
        all.into_iter().find(|p| p.alias == alias)
    }

    /// How many lines of the chat are theirs.
    fn chat_lines_of(&self, alias: &str) -> usize {
        self.chat.said().iter().filter(|s| s.alias == alias).count()
    }

    /// How many messages and questions of theirs wait.
    fn waiting_of(&self, alias: &str) -> usize {
        let items = self.day.outbox.items().iter();
        let sending = items
            .filter(|i| i.parts.tenant_alias == alias)
            .filter(|i| {
                matches!(
                    i.status,
                    reeve_control::outbox::ItemStatus::Staged
                        | reeve_control::outbox::ItemStatus::Failed
                )
            })
            .count();
        let cards = self
            .day
            .approvals
            .pending()
            .iter()
            .filter(|p| p.parts.tenant_alias == alias)
            .count();
        sending + cards + self.questions_about(&[alias.to_string()]).len()
    }

    /// What erasing this person does, before anything is done.
    pub fn erase_view(&self, alias: &str, t: Tongue) -> Result<EraseView, No> {
        let person = self.erasable(alias).ok_or_else(No::not_here)?;
        let fact = |label: &str, text: String| Fact {
            label: label.to_string(),
            text,
        };
        let count = |n: usize, one: &str, many: &str, none: &str| match n {
            0 => none.to_string(),
            1 => one.to_string(),
            n => many.replace("{n}", &n.to_string()),
        };
        let lines = self.chat_lines_of(alias);
        let waiting = self.waiting_of(alias);
        let en = matches!(t, Tongue::En);
        let goes = vec![
            fact(
                pick(t, "Name and numbers", "Nama dan nomor"),
                pick(
                    t,
                    "The name, the phone number, the email and the other addresses they had, and what they agreed to.",
                    "Nama, nomor telepon, email dan alamat lain yang pernah mereka punya, dan persetujuan mereka.",
                )
                .into(),
            ),
            fact(
                pick(t, "The chat", "Obrolan"),
                if en {
                    count(
                        lines,
                        "1 line of the chat loses its words.",
                        "{n} lines of the chat lose their words.",
                        "Nothing was written in the chat.",
                    )
                } else {
                    count(
                        lines,
                        "1 baris obrolan kehilangan isinya.",
                        "{n} baris obrolan kehilangan isinya.",
                        "Tidak ada yang ditulis di obrolan.",
                    )
                },
            ),
            fact(
                pick(t, "What waits", "Yang menunggu"),
                if en {
                    count(
                        waiting,
                        "1 message or question for them is taken back. It does not leave.",
                        "{n} messages or questions for them are taken back. They do not leave.",
                        "Nothing waits for them.",
                    )
                } else {
                    count(
                        waiting,
                        "1 pesan atau pertanyaan untuk mereka ditarik kembali. Tidak dikirim.",
                        "{n} pesan atau pertanyaan untuk mereka ditarik kembali. Tidak dikirim.",
                        "Tidak ada yang menunggu untuk mereka.",
                    )
                },
            ),
            fact(
                pick(t, "Saved answers", "Jawaban tersimpan"),
                pick(
                    t,
                    "An answer that you saved from their own question goes too. The others stay.",
                    "Jawaban yang Anda simpan dari pertanyaan mereka sendiri ikut hilang. Yang lain tetap.",
                )
                .into(),
            ),
        ];
        let stays = vec![
            fact(
                pick(t, "The receipts", "Catatan bukti"),
                pick(
                    t,
                    "What was asked, approved and sent to their code stays as proof, without a name or a number. Nobody can tell who it was from the code.",
                    "Apa yang ditanyakan, disetujui dan dikirim ke kode mereka tetap sebagai bukti, tanpa nama atau nomor. Dari kode itu tidak ada yang bisa tahu siapa mereka.",
                )
                .into(),
            ),
            fact(
                pick(t, "A STOP", "STOP"),
                pick(
                    t,
                    "If they had written STOP, that stays as a code made from their number, so nobody writes to them again. The number cannot be read back from the code, but whoever has the file and Reeve's key could test a number.",
                    "Jika mereka pernah menulis STOP, itu tetap sebagai kode dari nomor mereka, supaya tidak ada yang menulis lagi. Nomor tidak bisa dibaca dari kode itu, tetapi siapa pun yang punya file dan kunci Reeve bisa mencoba sebuah nomor.",
                )
                .into(),
            ),
        ];
        let blocked = (self.owes_promises(alias) > 0).then(|| {
            pick(
                t,
                "Something from this person has not come in yet. Write down that it came, or let it go. Then erase.",
                "Masih ada uang yang belum masuk dari orang ini. Catat uangnya masuk, atau lepas dulu. Setelah itu hapus.",
            )
            .to_string()
        });
        Ok(EraseView {
            revision: self.state.revision,
            person: Person {
                alias: person.alias.clone(),
                name: self.name_of(&person.alias),
            },
            goes,
            stays,
            copies: pick(
                t,
                "The locked copies cannot be changed. They hold this person until they are replaced: at most 8 weeks. If you put a copy back before that, Reeve erases them again before anything else.",
                "Salinan terkunci tidak bisa diubah. Salinan itu menyimpan orang ini sampai diganti: paling lama 8 minggu. Jika Anda memulihkan salinan sebelum itu, Reeve menghapus mereka lagi sebelum yang lain.",
            )
            .to_string(),
            blocked,
            needs_code: true,
        })
    }
}

/// What is looked for in the state and what it is changed to.
struct Needles {
    code: String,
    names: Vec<String>,
    /// Numbers: compared by their digits, however they were written.
    numbers: Vec<String>,
    emails: Vec<String>,
    /// Words of the chat of this person, long enough to be theirs and nobody else's.
    words: Vec<String>,
}

/// Digits of a phone number with the country as `0`: `+6281200000011` and `081200000011` match.
fn digits_of(s: &str) -> String {
    let digits: String = s.chars().filter(char::is_ascii_digit).collect();
    match digits.strip_prefix("62") {
        Some(rest) => format!("0{rest}"),
        None => digits,
    }
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric()
}

/// Replaces every whole-word occurrence of `needle` (any case) in `text`.
fn replace_words(text: &str, needle: &str, with: &str) -> String {
    let want: Vec<char> = needle.chars().flat_map(char::to_lowercase).collect();
    if want.is_empty() {
        return text.to_string();
    }
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let mut j = i;
        let mut k = 0;
        while j < chars.len() && k < want.len() {
            let lower: Vec<char> = chars[j].1.to_lowercase().collect();
            if lower.len() != 1 || lower[0] != want[k] {
                break;
            }
            j += 1;
            k += 1;
        }
        let before_ok = i == 0 || !is_word_char(chars[i - 1].1);
        let after_ok = j >= chars.len() || !is_word_char(chars[j].1);
        let edge = |c: char| !is_word_char(c);
        let free_before = before_ok || edge(want[0]);
        let free_after = after_ok || edge(want[want.len() - 1]);
        if k == want.len() && free_before && free_after {
            out.push_str(with);
            i = j;
        } else {
            out.push(chars[i].1);
            i += 1;
        }
    }
    out
}

/// Replaces a number however it is written: runs of digits with spaces, dashes, dots, brackets and
/// a plus.
fn replace_numbers(text: &str, number: &str, with: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let joins = |c: char| matches!(c, ' ' | '-' | '.' | '(' | ')' | '+');
    while i < chars.len() {
        if chars[i].is_ascii_digit() || chars[i] == '+' || chars[i] == '(' {
            let mut j = i;
            while j < chars.len() && (chars[j].is_ascii_digit() || joins(chars[j])) {
                j += 1;
            }
            // Not the spaces and dots that follow the number.
            while j > i && !chars[j - 1].is_ascii_digit() {
                j -= 1;
            }
            let run: String = chars[i..j].iter().collect();
            if j > i && digits_of(&run) == number {
                out.push_str(with);
                i = j;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

impl Needles {
    fn clean(&self, text: &str) -> String {
        let mut text = text.to_string();
        for words in &self.words {
            if text.contains(words.as_str()) {
                text = text.replace(words.as_str(), "(erased)");
            }
        }
        for name in &self.names {
            text = replace_words(&text, name, &self.code);
        }
        for email in &self.emails {
            text = replace_words(&text, email, &self.code);
        }
        for number in &self.numbers {
            text = replace_numbers(&text, number, &self.code);
        }
        text
    }

    fn walk(&self, value: &mut Value) {
        match value {
            Value::String(text) => {
                let cleaned = self.clean(text);
                if cleaned != *text {
                    *text = cleaned;
                }
            }
            Value::Array(all) => all.iter_mut().for_each(|v| self.walk(v)),
            Value::Object(map) => {
                let all = std::mem::take(map);
                for (key, mut one) in all {
                    self.walk(&mut one);
                    map.insert(self.clean(&key), one);
                }
            }
            _ => {}
        }
    }
}

/// What the state keeps outside of its lists of people: the keys that are not touched.
/// The list of the book holds hashes and codes, and has to stay equal to its files.
const UNTOUCHED: [&str; 6] = ["people", "gone", "chat_key", "setup", "backup", "book"];

impl Core {
    /// The same normalised words as the saved answers use, for "is this their question".
    fn is_their_question(question: &str, words: &[String]) -> bool {
        let q = question.trim().to_lowercase();
        words.iter().any(|w| {
            let w = w.trim().to_lowercase();
            let (short, long) = if q.len() <= w.len() {
                (&q, &w)
            } else {
                (&w, &q)
            };
            short.chars().count() >= 12 && long.contains(short.as_str())
        })
    }

    /// Their whole name, and each word of it that nobody else on the lists has in their name
    /// ("Halo Sari" is theirs; "Contoh" may be somebody else's too).
    fn names_to_take_out(&self, person: &crate::plan::Person) -> Vec<String> {
        let others = self.state.people.iter().chain(&self.state.gone);
        let others: Vec<&crate::plan::Person> =
            others.filter(|p| p.alias != person.alias).collect();
        let mut names = Vec::new();
        if person.name.chars().count() >= 2 {
            names.push(person.name.clone());
        }
        for word in person.name.split(|c: char| !c.is_alphanumeric()) {
            let shared = others.iter().any(|o| {
                let theirs = o.name.split(|c: char| !c.is_alphanumeric());
                theirs.into_iter().any(|w| w.eq_ignore_ascii_case(word))
            });
            if word.chars().count() >= 3 && !shared && !names.iter().any(|n| n == word) {
                names.push(word.to_string());
            }
        }
        names
    }

    fn needles_of(&self, person: &crate::plan::Person) -> Needles {
        let own = self.chat.words_of(&person.alias);
        let long = own.into_iter().filter(|w| w.chars().count() >= 12);
        let mut emails: Vec<String> = person.email.iter().cloned().collect();
        let mut numbers: Vec<String> = person.phone.iter().map(|p| digits_of(p)).collect();
        for old in &person.was {
            if old.contains('@') {
                emails.push(old.clone());
            } else {
                numbers.push(digits_of(old));
            }
        }
        Needles {
            code: person.alias.clone(),
            names: self.names_to_take_out(person),
            numbers: numbers.into_iter().filter(|n| n.len() >= 7).collect(),
            emails,
            words: long.collect(),
        }
    }

    /// Goes through every string of the state and takes out their name, their addresses and what
    /// they wrote. The lists of people are not touched here.
    fn clean_state(&mut self, needles: &Needles) -> Result<(), No> {
        let broken = |e: &dyn std::fmt::Display| No::stopped_for(format!("erase: {e}"));
        let mut value = serde_json::to_value(&self.state).map_err(|e| broken(&e))?;
        if let Value::Object(top) = &mut value {
            for (key, one) in top.iter_mut() {
                if !UNTOUCHED.contains(&key.as_str()) {
                    needles.walk(one);
                }
            }
        }
        self.state = serde_json::from_value(value).map_err(|e| broken(&e))?;
        Ok(())
    }

    /// The erase of one customer (T-PL-969). One saved step; the rest follows from the mark
    /// `erasing`.
    pub(crate) fn erase_call(
        &mut self,
        alias: &str,
        said: &EraseCall,
        now: u64,
    ) -> Result<Both, No> {
        self.must_be_set_up()?;
        let person = self.erasable(alias).ok_or_else(No::not_here)?.clone();
        if person.erased {
            return Err(No::changed([
                "They are erased already.",
                "Mereka sudah dihapus.",
            ]));
        }
        // What does not fit is said before the code is tried: it costs no try.
        if self.owes_promises(alias) > 0 {
            return Err(No::new(
                ErrorCode::Changed,
                [
                    "Something from this person has not come in yet.",
                    "Masih ada uang yang belum masuk dari orang ini.",
                ],
                [
                    "Write down that it came, or let it go. Then erase.",
                    "Catat uangnya masuk, atau lepas dulu. Setelah itu hapus.",
                ],
            ));
        }
        self.check_code(said.owner_code.as_deref())?;

        let done = self.erase_now(alias, person, now, &BTreeSet::new())?;
        if !END_BEFORE_FINISH.with(Cell::get) {
            self.finish_erasing()?;
        }
        Ok(done)
    }

    /// The erase itself, after the checks: also for a restore that erases again whom the owner
    /// erased since the copy, with the keyed codes the file next to the copy holds.
    pub(crate) fn erase_now(
        &mut self,
        alias: &str,
        person: crate::plan::Person,
        now: u64,
        more_keys: &BTreeSet<String>,
    ) -> Result<Both, No> {
        // Words that may mean stop, and a STOP that was written, stay as a code of the address.
        let stopped = self.has_stopped(alias, now)
            || self.may_have_stopped(alias)
            || self.may_have_stopped_elsewhere(alias);
        let needles = self.needles_of(&person);
        let mut addresses: BTreeSet<String> = person.phone.iter().cloned().collect();
        addresses.extend(person.email.iter().cloned());
        addresses.extend(person.was.iter().cloned());
        let mut keys: BTreeSet<String> = person.keys.clone();
        keys.extend(more_keys.iter().cloned());
        if stopped {
            let key = &self.state.chat_key;
            keys.extend(addresses.iter().map(|a| key_of(key, a)));
        }

        // Their open "did they ask us to stop?" question is answered as a stop: nobody writes to
        // them, and its words go.
        let questions = self.stop_questions_of(alias);
        for q in questions {
            let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
            let mut book = ReceiptBook {
                ledger,
                scanner: &self.scanner,
                now: Some(now),
            };
            self.day
                .stops
                .answer(&mut book, &q, StopAnswer::Stop, Role::Owner)
                .map_err(|e| No::stopped_by(&e))?;
            self.take_back_for_stop(
                &q.aliases,
                now,
                Both::new("The customer asked to stop", "Pelanggan minta berhenti"),
            )?;
        }
        self.take_back(
            now,
            |p, _| p.tenant_alias == alias,
            Both::new("Erased at your request", "Dihapus atas permintaan Anda"),
            Back::LeftList,
        )?;
        // What they asked and nobody has answered is closed, with its receipt.
        for question in self.questions_about(&[alias.to_string()]) {
            let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
            self.day
                .questions
                .no_answer(ledger, &self.scanner, Some(now), &question, Role::Owner)
                .map_err(|e| No::stopped_by(&e))?;
        }

        // Their words, wherever the desks and the answers kept them.
        let lines = self.chat.lines_of(alias);
        let events: BTreeSet<String> = lines.iter().map(|n| format!("chat-{n}")).collect();
        let ids: BTreeSet<String> = events
            .iter()
            .map(|e| reeve_control::owner_question::question_id(e))
            .collect();
        self.day.forget_customer(alias, &events);
        let words = self.chat.words_of(alias);
        let book = &mut self.state.answers;
        book.answers
            .retain(|a| !Core::is_their_question(&a.question, &words));
        book.reopened.retain(|id, kept| {
            !ids.contains(id)
                && kept
                    .as_ref()
                    .is_none_or(|k| !Core::is_their_question(&k.question, &words))
        });
        // A message that waits for the owner's hands is no longer wanted. What she said she sent
        // stays as a fact about money, without its text and number.
        let hand = &mut self.state.hand.messages;
        hand.retain(|m| m.person != alias || m.state == crate::api::HandState::Sent);
        for kept in hand.iter_mut().filter(|m| m.person == alias) {
            kept.text.clear();
            kept.to.clear();
        }
        let gone_addresses = &addresses;
        self.state.greeted.retain(|a| !gone_addresses.contains(a));
        for closed in &mut self.state.closed {
            let names_them = |t: &str| t.contains(alias) || t.contains(&person.name);
            if closed.kind == crate::api::DecisionKind::CustomerAsks
                && (names_them(&closed.question.en) || names_them(&closed.question.id))
            {
                closed.question = Both::new(
                    "A question from a customer (erased)",
                    "Pertanyaan dari seorang pelanggan (dihapus)",
                );
            }
        }
        self.clean_state(&needles)?;

        // Only the code is left of them, and the keys of the addresses of somebody who stopped.
        let mut tomb = person.clone();
        tomb.name = alias.to_string();
        tomb.paid_kept
            .values_mut()
            .for_each(|k| k.name = alias.to_string());
        tomb.phone = None;
        tomb.email = None;
        tomb.was = BTreeSet::new();
        if let Some(agreed) = &mut tomb.agreed {
            agreed.words = None;
        }
        tomb.erased = true;
        tomb.keys = keys;
        self.state.people.retain(|p| p.alias != alias);
        self.state.gone.retain(|p| p.alias != alias);
        self.state.gone.push(tomb);
        if !self.state.erasing.iter().any(|a| a == alias) {
            self.state.erasing.push(alias.to_string());
        }
        self.know_names();
        self.erase_receipt(alias, lines.len(), now)?;
        // The step is on the disk before anything outside the state is changed.
        self.save()?;
        Ok(Both {
            en: format!(
                "{} is erased. Their name, numbers and words are gone. The receipts without a name stay, and so does a STOP, if they had one.",
                person.name
            ),
            id: format!(
                "{} sudah dihapus. Nama, nomor dan kata-katanya hilang. Catatan bukti tanpa nama tetap ada, begitu juga STOP jika ada.",
                person.name
            ),
        })
    }

    /// The questions "did they ask us to stop?" that name this person.
    fn stop_questions_of(&self, alias: &str) -> Vec<reeve_control::stop_question::StopQuestion> {
        let all = self.stop_questions().into_iter();
        all.filter(|q| q.aliases.iter().any(|a| a == alias))
            .collect()
    }

    fn erase_receipt(&mut self, alias: &str, lines: usize, now: u64) -> Result<(), No> {
        let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
        let body = Body::Decision(DecisionBody {
            at: wib_timestamp(now as i64),
            workspace: "erase".into(),
            run_id: format!("erase-{alias}"),
            agent: "erase".into(),
            conversation_id: alias.into(),
            trace_hash: sha256_hex(format!("person_erased\n{alias}\n{lines}").as_bytes()),
            action: Some("person_erased".into()),
            action_class: None,
            subject: None,
        });
        append_checked(ledger, &self.scanner, &body)
            .map(|_| ())
            .map_err(|e| No::stopped_by(&e))
    }

    /// What is left to do after the saved step, for everybody named in `erasing`: the words in
    /// the chat file, and the note in the folder of the copies. Doing it again changes nothing.
    /// Called at every tick.
    pub(crate) fn finish_erasing(&mut self) -> Result<(), No> {
        self.finish_erasing_with(true)
    }

    /// The same; `note` is false for a restore, which reads that note and does not write it.
    pub(crate) fn finish_erasing_with(&mut self, note: bool) -> Result<(), No> {
        if self.state.erasing.is_empty() {
            return Ok(());
        }
        let now = self.now().unwrap_or_default();
        for alias in self.state.erasing.clone() {
            self.chat
                .erase_words_of(&alias)
                .map_err(|e| No::stopped_by(&e))?;
            if note {
                self.write_erased(&alias, now);
            }
        }
        self.state.erasing.clear();
        self.save()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_taken_out_as_a_whole_word_in_any_case() {
        let t = "Halo SARI, ini sari contoh. Bukan Sarinah atau Asari.";
        assert_eq!(
            replace_words(t, "Sari Contoh", "K01"),
            "Halo SARI, ini K01. Bukan Sarinah atau Asari."
        );
        assert_eq!(
            replace_words(t, "Sari", "K01"),
            "Halo K01, ini K01 contoh. Bukan Sarinah atau Asari."
        );
        assert_eq!(
            replace_words("a@example.test!", "a@example.test", "K01"),
            "K01!"
        );
        assert_eq!(replace_words("nothing here", "", "K01"), "nothing here");
    }

    #[test]
    fn a_number_is_taken_out_however_it_was_written() {
        let n = digits_of("+6281200000001");
        assert_eq!(n, "081200000001");
        for written in [
            "+62 812-0000-0001",
            "0812-0000-0001",
            "081200000001",
            "(0812) 0000 0001",
            "62812 0000 0001",
        ] {
            let text = format!("call {written}. Thanks");
            assert_eq!(
                replace_numbers(&text, &n, "K01"),
                "call K01. Thanks",
                "{written}"
            );
        }
        // Another number, an amount and a date stay.
        let other = "Rp1.500.000 on 2027-02-01, or 0812-0000-0002";
        assert_eq!(replace_numbers(other, &n, "K01"), other);
    }

    #[test]
    fn the_key_of_an_address_depends_on_the_key_and_the_address_only() {
        let a = key_of("one", "+6281200000001");
        assert_eq!(a, key_of("one", "+6281200000001"));
        assert_ne!(a, key_of("two", "+6281200000001"));
        assert_ne!(a, key_of("one", "+6281200000002"));
        assert!(!a.contains("812"));
    }
}
