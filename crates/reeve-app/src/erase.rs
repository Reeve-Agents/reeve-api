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
use crate::erase_files::windows_of;
use crate::erase_words::{digits_of, Who};
use crate::leaving::{Back, Leaving, Over};
use crate::plan::Both;
use crate::state::No;
use crate::words::pick;
use hmac::{Hmac, Mac};
use reeve_api::requests::wib_timestamp;
use reeve_control::memory_facts::ReceiptBook;
use reeve_control::outbox::{ItemStatus, OutboxItem};
use reeve_control::outbox_gate::Answer;
use reeve_control::role::Role;
use reeve_control::stop_question::StopAnswer;
use reeve_receipts::{append_checked, sha256_hex, Body, DecisionBody};
use serde_json::Value;
use sha2::Sha256;
use std::cell::Cell;
use std::collections::BTreeSet;

/// The `automation` of the notes that an erase leaves on the desk. They stay until they are done.
pub(crate) const NOTE: &str = "erase";

thread_local! {
    /// Test seam: the program ends after the step is saved and before the rest is finished.
    static END_BEFORE_FINISH: Cell<bool> = const { Cell::new(false) };
    /// Test seam: the code of a STOP is the fast one only, as an older Reeve kept it.
    static FAST_CODES: Cell<bool> = const { Cell::new(false) };
}

/// Test seam: while on, an erase keeps the fast code of a STOP, as an older Reeve did.
pub fn keep_fast_codes(on: bool) {
    FAST_CODES.with(|c| c.set(on));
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
                pick(t, "What others wrote about them", "Yang ditulis orang lain tentang mereka"),
                pick(
                    t,
                    "In what other people wrote, their name, number and email become [dihapus]. A message that waits to leave and names them is closed and made again without them.",
                    "Di tulisan orang lain, nama, nomor dan email mereka menjadi [dihapus]. Pesan yang menunggu dikirim dan menyebut mereka ditutup dan dibuat lagi tanpa mereka.",
                )
                .into(),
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
        let books = self.book_files_with(&person.name).len();
        let mut stays = vec![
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
                    "If they had written STOP, that stays as a slow code made from their number, so nobody writes to them again. The number cannot be read back from the code. Whoever has the files could test one single number (a tenth of a second for each), but not list all of them.",
                    "Jika mereka pernah menulis STOP, itu tetap sebagai kode lambat dari nomor mereka, supaya tidak ada yang menulis lagi. Nomor tidak bisa dibaca dari kode itu. Siapa pun yang punya file bisa mencoba satu nomor saja (sepersepuluh detik untuk tiap nomor), tetapi tidak bisa mendaftar semuanya.",
                )
                .into(),
            ),
        ];
        if books > 0 {
            stays.push(fact(
                pick(t, "Imported files", "Berkas yang diimpor"),
                if en {
                    format!("{books} imported file(s) of your book hold their name in the name of a thing. A file of the book never changes: take it out of your book and read it in again.")
                } else {
                    format!("{books} berkas buku Anda memuat nama mereka di nama sebuah barang. Berkas buku tidak pernah diubah: keluarkan dari buku Anda lalu baca ulang.")
                },
            ));
        }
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

/// What stands where a name, a number or an email of somebody who is erased stood, in what others
/// wrote.
const GONE: &str = "[dihapus]";

/// What an erase gives back: what to say, and what to look for afterwards.
pub(crate) struct Erased {
    pub done: Both,
    who: Who,
    windows: Vec<String>,
}

impl Core {
    /// Who is looked for: the name, the numbers and the emails they had, and the names of other
    /// people that hold theirs.
    fn who_of(&self, person: &crate::plan::Person) -> Who {
        let mut emails: Vec<String> = person.email.iter().cloned().collect();
        let mut numbers: Vec<String> = person.phone.iter().map(|p| digits_of(p)).collect();
        for old in &person.was {
            if old.contains('@') {
                emails.push(old.clone());
            } else {
                numbers.push(digits_of(old));
            }
        }
        let mut who = Who {
            name: person.name.clone(),
            numbers: numbers.into_iter().filter(|n| n.len() >= 7).collect(),
            emails,
            protect: Vec::new(),
        };
        let others = self.state.people.iter().chain(&self.state.gone);
        let others = others.filter(|o| o.alias != person.alias && !o.erased);
        let names = others.map(|o| o.name.clone());
        let names = names.chain(self.state.lists.names.iter().cloned());
        let holders: Vec<String> = names
            .filter(|n| *n != person.name && who.is_in(n))
            .collect();
        who.protect = holders;
        who
    }

    /// What Reeve itself says (the lines of the day, what was closed, the notes) names them by
    /// their code afterwards. What the owner and others wrote about them has `[dihapus]` in its
    /// place. A text that waits to leave is not in this list: it is never edited (see
    /// [`Core::reissue_naming`]).
    fn tidy_texts(&mut self, who: &Who, alias: &str) {
        // The answers to the last presses may name them, and nobody waits for one of those any more.
        self.state.presses.clear();
        let own = |t: &str| who.clean(t, alias);
        let words = |t: &str| who.clean(t, GONE);
        let both = |b: &mut Both, f: &dyn Fn(&str) -> String| {
            b.en = f(&b.en);
            b.id = f(&b.id);
        };
        let state = &mut self.state;
        for line in &mut state.lines {
            both(&mut line.text, &own);
        }
        for closed in &mut state.closed {
            both(&mut closed.question, &own);
            both(&mut closed.answer, &own);
        }
        for note in &mut state.notes {
            note.text = own(&note.text);
            both(&mut note.name, &own);
        }
        if let Some(telling) = &mut state.telling {
            telling.words = words(&telling.words);
        }
        state.rest = state.rest.take().map(|r| words(&r));
        for a in &mut state.automations {
            if let Some(w) = &mut a.waiting {
                w.telling = w.telling.take().map(|t| words(&t));
            }
        }
        for p in &mut state.promises.promises {
            p.what = words(&p.what);
            // The name each part kept: their code for theirs, as the month page says it.
            let mine = p.person == alias;
            for part in &mut p.parts {
                let named = part.named.take();
                part.named = named.map(|n| if mine { alias.to_string() } else { words(&n) });
            }
        }
        for typed in &mut state.month.typed {
            typed.note = words(&typed.note);
        }
        state.things.rename(words);
        for p in state.people.iter_mut().chain(&mut state.gone) {
            if p.alias != alias {
                if let Some(agreed) = &mut p.agreed {
                    agreed.words = agreed.words.take().map(|w| words(&w));
                }
            }
        }
    }

    /// A text that waits to leave for somebody else and names the person who is erased is never
    /// edited: it is closed as changed, and made new or asked again, with the lists as they are
    /// now. Looked at: messages in their ten minutes, cards that wait for a yes, texts that wait
    /// for the owner's hands, and mail in its ten minutes.
    fn reissue_naming(&mut self, who: &Who, alias: &str, now: u64) -> Result<(), No> {
        let why = Over::Changed;
        let waiting: Vec<OutboxItem> = self
            .day
            .outbox
            .items()
            .iter()
            .filter(|i| matches!(i.status, ItemStatus::Staged | ItemStatus::Failed))
            .filter(|i| i.parts.tenant_alias != alias && who.is_in(&i.text))
            .cloned()
            .collect();
        for item in waiting {
            let reply = self.reply_in(&item);
            let leaving = self.leaving(&item);
            let key = item.key.as_str().to_string();
            self.end_message(&item, why.code(), now)?;
            self.tell_over(&item, why, now);
            match reply {
                // Whoever asked waits for an answer again; the words that named somebody are not offered.
                Some(reply) => self.answer_over(Some(reply), Over::Answer, now)?,
                None => self.ask_with_new_words(&leaving, &key, now)?,
            }
        }
        let cards: Vec<_> = self
            .day
            .approvals
            .pending()
            .iter()
            .filter(|p| p.parts.tenant_alias != alias && who.is_in(&p.text))
            .map(|p| {
                let key = p.key.clone();
                let reply = self.reply_of(&p.parts, &p.run_id, &p.text);
                let leaving = Leaving {
                    parts: p.parts.clone(),
                    run: Some(p.run_id.clone()),
                    about: p.order_ref.clone(),
                    text: p.text.clone(),
                    at: p.asked_at,
                    any_hour: false,
                    promises: None,
                    by_hand: None,
                };
                (key, reply, leaving)
            })
            .collect();
        for (key, reply, leaving) in cards {
            let words = Both::new(
                "It named somebody who was erased",
                "Menyebut orang yang sudah dihapus",
            );
            self.close_runs(std::slice::from_ref(&key), now, words, Answer::Replaced)?;
            match reply {
                // Whoever asked waits for an answer again; the words that named somebody are not offered.
                Some(reply) => self.answer_over(Some(reply), Over::Answer, now)?,
                None => self.ask_with_new_words(&leaving, key.as_str(), now)?,
            }
        }
        for at in 0..self.state.hand.messages.len() {
            let m = self.state.hand.messages[at].clone();
            let waits = m.person != alias
                && m.closed.is_none()
                && matches!(
                    m.state,
                    crate::api::HandState::Ready
                        | crate::api::HandState::Opened
                        | crate::api::HandState::Later
                );
            let mail_waits = m
                .mail
                .as_ref()
                .is_some_and(|x| x.state == crate::api::MailState::Waiting);
            if !(waits || mail_waits) || !who.is_in(&m.text) {
                continue;
            }
            self.hand_receipt(&m, "hand_closed", now)?;
            let kept = &mut self.state.hand.messages[at];
            if mail_waits {
                kept.mail = None;
                kept.line = None;
            }
            kept.closed = Some(crate::hand::HandClosed {
                why: why.code().into(),
                at: now,
                done: false,
            });
        }
        Ok(())
    }

    /// The practice mail: what went to them is emptied, and what names them in mail to others is
    /// changed. Written beside the old file and renamed.
    fn tidy_mail_file(&self, who: &Who, alias: &str, emails: &[String]) -> std::io::Result<()> {
        let path = self
            .workspace
            .folder()
            .join(crate::hand_mail::PRACTICE_MAIL);
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Ok(());
        };
        let mut out = String::new();
        let mut changed = false;
        for line in text.lines() {
            let Ok(Value::Object(mut mail)) = serde_json::from_str::<Value>(line) else {
                out.push_str(line);
                out.push('\n');
                continue;
            };
            let to = mail
                .get("to")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_lowercase();
            if emails.contains(&to) {
                mail.insert("to".into(), Value::String(alias.into()));
                mail.insert("subject".into(), Value::String(String::new()));
                mail.insert("text".into(), Value::String(String::new()));
                changed = true;
            } else {
                for field in ["to", "subject", "text"] {
                    let old = mail
                        .get(field)
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let new = who.clean(&old, GONE);
                    if new != old {
                        mail.insert(field.into(), Value::String(new));
                        changed = true;
                    }
                }
            }
            out.push_str(&Value::Object(mail).to_string());
            out.push('\n');
        }
        if !changed {
            return Ok(());
        }
        let next = path.with_extension("jsonl.erasing");
        std::fs::write(&next, out)?;
        std::fs::File::open(&next)?.sync_all()?;
        std::fs::rename(&next, &path)
    }

    /// The erase of one customer (T-PL-969). One saved step; the rest follows from the mark
    /// `erasing`. It looks for them in every file afterwards, and says that all is gone only when
    /// nothing is found.
    pub fn erase_call(&mut self, alias: &str, said: &EraseCall, now: u64) -> Result<Both, No> {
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

        let erased = self.erase_now(alias, person, now, &BTreeSet::new())?;
        if END_BEFORE_FINISH.with(Cell::get) {
            return Ok(erased.done);
        }
        self.finish_erasing()?;
        self.verify_erased(alias, erased, now)
    }

    /// Looks in every file for what was erased. Once more when something is found, and when it
    /// is still there the owner is told which kind of file holds it, and the desk keeps a note.
    pub(crate) fn verify_erased(
        &mut self,
        alias: &str,
        erased: Erased,
        now: u64,
    ) -> Result<Both, No> {
        let Erased { done, who, windows } = erased;
        let mut left = self.files_that_hold(&who, &windows, alias);
        if !left.is_empty() {
            self.tidy_texts(&who, alias);
            self.chat
                .edit_others(alias, &|t| who.clean(t, GONE))
                .map_err(|e| No::stopped_by(&e))?;
            self.chat
                .erase_words_of(alias)
                .map_err(|e| No::stopped_by(&e))?;
            self.save()?;
            left = self.files_that_hold(&who, &windows, alias);
        }
        if left.is_empty() {
            return Ok(done);
        }
        let books = self.book_files_with(&who.name).len();
        let kinds = |pick: fn(&crate::erase_files::Kept) -> &'static str| -> String {
            let mut all: Vec<String> = left
                .iter()
                .map(|k| match k.name {
                    "book" => format!("{} ({books})", pick(k)),
                    _ => pick(k).to_string(),
                })
                .collect();
            all.dedup();
            all.join(", ")
        };
        let en = format!(
            "{alias} is mostly erased, but something of them is still in: {}. Look there and take it out by hand.",
            kinds(|k| k.says.0)
        );
        let id = format!(
            "{alias} sebagian besar sudah dihapus, tetapi masih ada yang tersisa di: {}. Lihat di sana dan hapus sendiri.",
            kinds(|k| k.says.1)
        );
        self.state.notes.push(crate::state::Note {
            id: format!("note-erase-{alias}"),
            automation: NOTE.into(),
            name: Both::new("Erase", "Hapus"),
            draft: false,
            text: en.clone(),
            shortages: BTreeSet::new(),
            at: now,
            open: true,
            unanswered: 0,
        });
        self.save()?;
        Ok(Both { en, id })
    }

    /// The erase itself, after the checks: also for a restore that erases again whom the owner
    /// erased since the copy, with the keyed codes the file next to the copy holds.
    pub(crate) fn erase_now(
        &mut self,
        alias: &str,
        person: crate::plan::Person,
        now: u64,
        more_keys: &BTreeSet<String>,
    ) -> Result<Erased, No> {
        // Words that may mean stop, and a STOP that was written, stay as a code of the address.
        let stopped = self.has_stopped(alias, now)
            || self.may_have_stopped(alias)
            || self.may_have_stopped_elsewhere(alias);
        let who = self.who_of(&person);
        let own_words = self.chat.words_of(alias);
        let windows = windows_of(&own_words);
        let mut addresses: BTreeSet<String> = person.phone.iter().cloned().collect();
        addresses.extend(person.email.iter().cloned());
        addresses.extend(person.was.iter().cloned());
        let mut keys: BTreeSet<String> = person.keys.clone();
        keys.extend(more_keys.iter().cloned());
        if stopped {
            // The code that is kept is the slow one: the number cannot be listed from the files.
            let key = self.state.chat_key.clone();
            for a in &addresses {
                let fast = key_of(&key, a);
                if FAST_CODES.with(Cell::get) {
                    keys.insert(fast);
                } else {
                    keys.insert(self.stop_codes.get(&key, &fast, self.stop_cost()));
                }
            }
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

        // What belongs to them, found by their code: their questions, the answers made from
        // them, their texts by hand, the addresses that were greeted.
        let lines = self.chat.lines_of(alias);
        let events: BTreeSet<String> = lines.iter().map(|n| format!("chat-{n}")).collect();
        let ids: BTreeSet<String> = events
            .iter()
            .map(|e| reeve_control::owner_question::question_id(e))
            .collect();
        self.day.forget_customer(alias, &events);
        // What only they asked is gone; what others asked as well stays.
        let book = &mut self.state.answers;
        book.answers.retain_mut(|a| {
            let theirs = a.asked_by.remove(alias);
            !(theirs && a.asked_by.is_empty())
        });
        book.reopened.retain(|id, _| !ids.contains(id));
        let hand = &mut self.state.hand.messages;
        hand.retain(|m| m.person != alias || m.state == crate::api::HandState::Sent);
        for kept in hand.iter_mut().filter(|m| m.person == alias) {
            kept.text.clear();
            kept.to.clear();
            kept.line = None;
        }
        self.state.greeted.retain(|a| !addresses.contains(a));

        // What others wrote that names them, and what waits to leave for others that names them.
        self.reissue_naming(&who, alias, now)?;
        let edit = |t: &str| who.clean(t, GONE);
        self.day.edit_others_words(alias, &events, &edit);
        self.chat
            .edit_others(alias, &edit)
            .map_err(|e| No::stopped_by(&e))?;
        let mails: Vec<String> = addresses.iter().map(|a| a.to_lowercase()).collect();
        self.tidy_mail_file(&who, alias, &mails)
            .map_err(|e| No::stopped_by(&e))?;
        self.tidy_texts(&who, alias);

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
        let done = Both {
            en: format!(
                "{} is erased. Their name, numbers and words are gone. The receipts without a name stay, and so does a STOP, if they had one.",
                person.name
            ),
            id: format!(
                "{} sudah dihapus. Nama, nomor dan kata-katanya hilang. Catatan bukti tanpa nama tetap ada, begitu juga STOP jika ada.",
                person.name
            ),
        };
        Ok(Erased { done, who, windows })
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
            if note && !self.write_erased(&alias, now, now) {
                self.state.erased_note.insert(alias.clone(), now);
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
    fn the_key_of_an_address_depends_on_the_key_and_the_address_only() {
        let a = key_of("one", "+6281200000001");
        assert_eq!(a, key_of("one", "+6281200000001"));
        assert_ne!(a, key_of("two", "+6281200000001"));
        assert_ne!(a, key_of("one", "+6281200000002"));
        assert!(!a.contains("812"));
    }
}
