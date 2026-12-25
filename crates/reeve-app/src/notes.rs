//! What Reeve brings to the owner only (T-PL-960): a notice or a draft, as a card in the decision
//! inbox. The card is where the text arrives. Nothing of it leaves the business, so there is no
//! outbox, no ten minutes and no connector here, and no way to hand the text to one.

use crate::api::{Decide, Decision, DecisionKind, Draft, Tongue};
use crate::core::{Core, ANSWER_SECS};
use crate::decide::choices;
use crate::parts::{What, When, OWNER};
use crate::plan::{Both, Item, Plan};
use crate::state::{Closed, No, Note};
use crate::words::{both, lang, moment, pick};
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{append_checked, sha256_hex, short_id, Body, DecisionBody};

/// A text nobody answers comes again the next day, and is shown this often at most.
const SHOWN_AT_MOST: u8 = 3;
const DAY: u64 = 86_400;

fn question(note: &Note) -> Both {
    let (en, id) = if note.draft {
        ("did you look at it?", "sudah Anda lihat?")
    } else {
        ("is this taken care of?", "sudah diurus?")
    };
    Both {
        en: format!("{}: {en}", note.name.en),
        id: format!("{}: {id}", note.name.id),
    }
}

impl Core {
    pub(crate) fn note_receipt(
        &mut self,
        id: &str,
        text: &str,
        action: &str,
        now: u64,
    ) -> Result<(), No> {
        let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
        let body = Body::Decision(DecisionBody {
            at: wib_timestamp(now as i64),
            workspace: "owner-inbox".into(),
            run_id: id.into(),
            agent: "owner-inbox".into(),
            conversation_id: id.into(),
            trace_hash: sha256_hex(text.as_bytes()),
            action: Some(action.into()),
            action_class: None,
            subject: None,
        });
        append_checked(ledger, &self.scanner, &body)
            .map(|_| ())
            .map_err(|e| No::stopped_by(&e))
    }

    /// What the receipts say about a note, last word last.
    pub(crate) fn note_trail(&self, id: &str) -> Vec<String> {
        let known = self.ledger.as_ref().map_or(&[][..], |l| l.store().known());
        let text = |e: &reeve_receipts::Entry, k: &str| {
            let value = e.fields().get(k).and_then(|v| v.as_str());
            value.unwrap_or("").to_string()
        };
        known
            .iter()
            .filter(|e| text(e, "conversation_id") == id)
            .map(|e| text(e, "action"))
            .collect()
    }

    /// Puts the text of a run in the inbox, once. A run that is looked at again after a program
    /// that ended half way finds its receipts and only does what is missing.
    pub(crate) fn bring(
        &mut self,
        plan: &Plan,
        run_id: &str,
        now: u64,
        item: Item,
    ) -> Result<(), No> {
        let id = format!("note-{}", short_id(&sha256_hex(run_id.as_bytes()), 16));
        let trail = self.note_trail(&id);
        let over = ["note_done", "note_closed"];
        if self.state.notes.iter().any(|n| n.id == id)
            || trail.iter().any(|a| over.contains(&a.as_str()))
        {
            return Ok(());
        }
        if trail.is_empty() {
            self.note_receipt(&id, &item.text, "note_shown", now)?;
        }
        let shortages = match plan.parts.when {
            When::Low { .. } => item.about.iter().cloned().collect(),
            _ => Default::default(),
        };
        if let Some(a) = self.state.automations.iter_mut().find(|a| a.id == plan.id) {
            a.told
                .extend(item.about.into_iter().filter(|a| a.starts_with("low-")));
        }
        self.state.notes.push(Note {
            id,
            automation: plan.id.clone(),
            name: plan.parts.name.clone(),
            draft: matches!(plan.parts.what, What::Draft { .. }),
            text: item.text,
            shortages,
            at: now,
            open: true,
            unanswered: 0,
        });
        Ok(())
    }

    pub(crate) fn close_note(
        &mut self,
        n: usize,
        action: &str,
        answer: Both,
        now: u64,
    ) -> Result<(), No> {
        let note = self.state.notes[n].clone();
        self.note_receipt(&note.id, &note.text, action, now)?;
        self.close(Closed {
            id: note.id.clone(),
            kind: DecisionKind::ForYou,
            question: question(&note),
            answer,
            at: now,
            receipt: self.last_receipt(),
        });
        if action == "note_tomorrow" {
            let note = &mut self.state.notes[n];
            (note.open, note.at, note.unanswered) = (false, now + DAY, 0);
        } else {
            self.state.notes.remove(n);
        }
        Ok(())
    }

    /// Brings back what the owner wanted to see again, and what nobody answered.
    pub(crate) fn bring_again(&mut self, now: u64) -> Result<(), No> {
        self.close_old_notes(now)?;
        let mut n = 0;
        while let Some(note) = self.state.notes.get(n).cloned() {
            // What an erase left (T-PL-969) is not given up: it stays until it is done.
            if note.automation == crate::erase::NOTE {
                n += 1;
                continue;
            }
            let again = if note.open {
                note.at + ANSWER_SECS
            } else {
                note.at
            };
            if now < again {
                n += 1;
                continue;
            }
            let unanswered = note.unanswered + u8::from(note.open);
            if unanswered >= SHOWN_AT_MOST {
                self.close_note(n, "note_closed", no_answer(), now)?;
                self.tell_once(
                    now,
                    format!("note:{}", note.id),
                    Both {
                        en: format!(
                            "{}: no answer for three days, so Reeve stopped asking.",
                            note.name.en
                        ),
                        id: format!(
                            "{}: tiga hari tidak dijawab, jadi Reeve berhenti bertanya.",
                            note.name.id
                        ),
                    },
                );
                continue;
            }
            self.note_receipt(&note.id, &note.text, "note_shown_again", now)?;
            let note = &mut self.state.notes[n];
            (note.open, note.at, note.unanswered) = (true, now, unanswered);
            n += 1;
        }
        Ok(())
    }

    /// There is enough again, or the row is gone: the notice is not true any more.
    pub(crate) fn close_old_notes(&mut self, now: u64) -> Result<(), No> {
        let short: Vec<String> = self
            .state
            .lists
            .stock
            .iter()
            .filter(|r| r.low())
            .map(|r| r.shortage())
            .collect();
        while let Some(n) = self.state.notes.iter().position(|note| {
            !note.shortages.is_empty() && !note.shortages.iter().any(|s| short.contains(s))
        }) {
            let answer = Both::new("There is enough again", "Jumlahnya sudah cukup lagi");
            self.close_note(n, "note_closed", answer, now)?;
        }
        Ok(())
    }

    /// The automation was stopped, so nothing of it waits any more. Returns how many.
    pub(crate) fn drop_notes(
        &mut self,
        automation: &str,
        why: &Both,
        now: u64,
    ) -> Result<usize, No> {
        let mut dropped = 0;
        while let Some(n) = self
            .state
            .notes
            .iter()
            .position(|n| n.automation == automation)
        {
            self.close_note(n, "note_closed", why.clone(), now)?;
            dropped += 1;
        }
        Ok(dropped)
    }

    pub(crate) fn open_notes(&self) -> impl Iterator<Item = &Note> {
        self.state.notes.iter().filter(|n| n.open)
    }

    /// When something happens to a note by itself.
    pub(crate) fn note_moments(&self) -> impl Iterator<Item = u64> + '_ {
        let at = |n: &Note| if n.open { n.at + ANSWER_SECS } else { n.at };
        self.state.notes.iter().map(at)
    }

    pub(crate) fn answer_note(&mut self, id: &str, said: &Decide, now: u64) -> Result<Both, No> {
        let n = self.state.notes.iter().position(|n| n.open && n.id == id);
        let n = n.ok_or_else(No::not_here)?;
        match said.answer.as_str() {
            "done" => {
                self.close_note(n, "note_done", Both::new("Done", "Sudah"), now)?;
                Ok(Both::new("Noted.", "Dicatat."))
            }
            "tomorrow" => {
                let label = Both::new("Again tomorrow", "Besok lagi");
                self.close_note(n, "note_tomorrow", label, now)?;
                Ok(both(|t| {
                    format!(
                        "{} {}.",
                        pick(t, "You see this again on", "Anda melihatnya lagi pada"),
                        moment(now + DAY, t).text
                    )
                }))
            }
            _ => Err(No::not_accepted([
                "That is not one of the answers.",
                "Itu bukan salah satu jawabannya.",
            ])),
        }
    }

    pub(crate) fn note_card(&self, note: &Note, t: Tongue) -> Decision {
        let low = !note.shortages.is_empty();
        let reason = match (note.draft, low) {
            (true, _) => pick(
                t,
                "Reeve prepared this for you, as you approved.",
                "Reeve menyiapkan ini untuk Anda, seperti yang Anda setujui.",
            ),
            (_, true) => pick(
                t,
                "A number in your stock list is at its limit.",
                "Satu angka di daftar stok Anda sudah di batasnya.",
            ),
            _ => pick(
                t,
                "It is the day you chose for this.",
                "Hari ini hari yang Anda pilih untuk ini.",
            ),
        };
        let (risk, explain) = if note.draft {
            (
                pick(
                    t,
                    "The amounts are the ones in your list. If one is wrong there, it is wrong here.",
                    "Jumlahnya dari daftar Anda. Jika salah di sana, di sini juga salah.",
                ),
                pick(
                    t,
                    "Reeve reads your list and adds it up. It pays nobody and shows this to nobody but you.",
                    "Reeve membaca daftar Anda dan menjumlahkannya. Reeve tidak membayar siapa pun dan hanya menunjukkannya kepada Anda.",
                ),
            )
        } else if low {
            (
                pick(
                    t,
                    "The number is the one you wrote. Reeve does not count your stock.",
                    "Angkanya yang Anda tulis. Reeve tidak menghitung stok Anda.",
                ),
                pick(
                    t,
                    "Reeve looks at your stock list once a day and compares each number with its limit. You hear about a shortage once, and again only after there was enough.",
                    "Reeve melihat daftar stok Anda sekali sehari dan membandingkan tiap angka dengan batasnya. Satu kekurangan diberitahukan sekali, dan baru lagi setelah jumlahnya sempat cukup.",
                ),
            )
        } else {
            (
                pick(
                    t,
                    "It is as right as the lists it comes from.",
                    "Isinya sebenar daftar asalnya.",
                ),
                pick(
                    t,
                    "The message is the one you approved. Reeve fills in the day and the numbers.",
                    "Teksnya yang Anda setujui. Reeve mengisi tanggal dan angkanya.",
                ),
            )
        };
        let last = note.unanswered + 1 >= SHOWN_AT_MOST;
        Decision {
            id: note.id.clone(),
            kind: DecisionKind::ForYou,
            question: question(note).get(lang(t)).into(),
            about: Vec::new(),
            reach: Vec::new(),
            unpaid: Vec::new(),
            first_words: None,
            messages: vec![Draft {
                to: self.who(OWNER, t),
                text: note.text.clone(),
            }],
            customer: None,
            reason: reason.into(),
            impact: pick(
                t,
                "Nothing leaves your business.",
                "Tidak ada yang keluar dari usaha Anda.",
            )
            .into(),
            risk: risk.into(),
            cost: "Rp0".into(),
            explain: explain.into(),
            options: choices(
                t,
                &[
                    ("done", "Done", "Sudah"),
                    ("tomorrow", "Tell me again tomorrow", "Ingatkan lagi besok"),
                ],
            ),
            needs_code: false,
            can_write: false,
            deadline: moment(note.at + ANSWER_SECS, t),
            if_silent: if last {
                pick(
                    t,
                    "Reeve stops asking about this one.",
                    "Reeve berhenti bertanya tentang yang ini.",
                )
            } else {
                pick(
                    t,
                    "You are asked again the next day, three times at most.",
                    "Anda ditanya lagi besok, paling banyak tiga kali.",
                )
            }
            .into(),
            undo: pick(
                t,
                "There is nothing to take back.",
                "Tidak ada yang perlu dibatalkan.",
            )
            .into(),
        }
    }
}

fn no_answer() -> Both {
    Both::new("No answer for three days", "Tidak dijawab tiga hari")
}
