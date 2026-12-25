//! The one offer Reeve makes when something earned it (KEP-30, T-WF-959, T-CN-955): what changes, what
//! stays, how to take it back. Only the owner code says yes, and only for this version.

use crate::api::{Decide, Decision, DecisionKind, Fact, Tongue, Trust, TrustLevel};
use crate::core::Core;
use crate::decide::{choices, NO_CODE};
use crate::parts::Place;
use crate::plan::Both;
use crate::plan_check::SUITE;
use crate::state::{Automation, Closed, No};
use crate::trust::{earns, needed, Earner, Who, BY_ITSELF, CLASS};
use crate::words::{both, lang, moment, pick};
use reeve_api::requests::wib_timestamp;
use reeve_control::autonomy::{
    keep_asking, promote, promote_answers, AutonomyError, Policy, RunOutcome,
};
use reeve_control::global_pause::PasskeyRecord;
use reeve_control::limits::Level;
use reeve_control::role::Role;
use reeve_verify::ledger_bridge::{append_decision, DecisionRecord};
use reeve_verify::OwnerDecision;

/// An offer waits this long. No answer keeps the asking, and the count.
const OFFER_SECS: u64 = 7 * 24 * 3_600;
/// The rulebook name on the owner's yes to a kind of question.
pub const RULEBOOK: &str = "answers";

pub(crate) const ASKS_AGAIN: (&str, &str) = (
    "Reeve asks you each time again.",
    "Reeve kembali bertanya setiap kali.",
);

/// What is counted, in words: for an automation and for answers. The number itself is [`needed`], and
/// what counts as one is `proof` in `reeve_control::autonomy`.
const COUNTED: [(&str, &str); 2] = [
    ("clean runs", "kali jalan bersih"),
    ("times the same answer", "kali jawaban yang sama"),
];

fn offer_id(earner: &Earner, at: u64) -> String {
    format!("trust-{}-{at}", earner.id)
}

fn offer_question(who: &Who, name: &Both) -> Both {
    let n = needed();
    match who {
        Who::Automation(_) => Both {
            en: format!(
                "{} ran cleanly {n} times. May it send the usual ones without asking?",
                name.en
            ),
            id: format!(
                "{} sudah {n} kali jalan bersih. Boleh mengirim yang biasa tanpa bertanya?",
                name.id
            ),
        },
        Who::Answers(_) => Both {
            en: format!(
                "{}: you gave the same answers {n} times. May Reeve give them without asking?",
                name.en
            ),
            id: format!(
                "{}: Anda {n} kali memberi jawaban yang sama. Boleh Reeve menjawabnya tanpa bertanya?",
                name.id
            ),
        },
    }
}

/// What the card says, for each who can earn it.
struct Words {
    changes: (&'static str, &'static str),
    stays: (&'static str, &'static str),
    back: (&'static str, &'static str),
    reason: (&'static str, &'static str),
    risk: (&'static str, &'static str),
    explain: (&'static str, &'static str),
}

const RUNS: Words = Words {
    changes: (
                        "The usual messages go out by themselves, ten minutes after you can see them on your day. In the morning Reeve first asks who has paid, so they go at 10:00 at the earliest.",
                        "Pesan yang biasa terkirim sendiri, sepuluh menit setelah terlihat di hari Anda. Paginya Reeve dulu bertanya siapa yang sudah bayar, jadi paling cepat pukul 10:00.",
                    ),
    stays: (
                        "Only these people, this message and this time; anything else still asks you.",
                        "Hanya orang, pesan, dan jam ini; selain itu tetap ditanyakan.",
                    ),
    back: (
                        "One press on your day takes it back, and so does your no or undo, or a customer who complains or says stop.",
                        "Satu tombol di hari Anda membatalkannya, begitu juga saat Anda menolak atau membatalkan pesan, atau pelanggan mengeluh atau minta berhenti.",
                    ),
    reason: (
        "You said yes to every message of the last {n} runs, and nobody complained.",
        "Anda menyetujui semua pesan dari {n} kali jalan terakhir, dan tidak ada yang mengeluh.",
    ),
    risk: (
        "If a payment is not marked, a reminder goes out that is not needed, unless you take it back in time.",
        "Jika pembayaran belum ditandai, pengingat yang tidak perlu bisa terkirim, kecuali Anda membatalkannya tepat waktu.",
    ),
    explain: (
        "Reeve counts the runs from its receipts. A changed automation, an undo, a no or a stop starts the count again. A new person, another amount, or somebody who wrote something is always a question.",
        "Reeve menghitung dari catatannya. Otomatisasi yang diubah, pembatalan, penolakan, atau permintaan berhenti memulai hitungan dari awal. Orang baru, jumlah yang berbeda, atau orang yang baru menulis selalu ditanyakan.",
    ),
};

const ANSWERS: Words = Words {
    changes: (
        "When somebody asks one of these questions again, your answer goes out by itself, ten minutes after you can see it on your day.",
        "Jika ada yang menanyakan hal ini lagi, jawaban Anda terkirim sendiri, sepuluh menit setelah terlihat di hari Anda.",
    ),
    stays: (
        "Only your own answers, to the people on your list now, while your facts say the same; anything else still asks you.",
        "Hanya jawaban Anda sendiri, untuk orang yang sekarang ada di daftar, selama fakta Anda masih sama; selain itu tetap ditanyakan.",
    ),
    back: (
        "One press under your answers takes it back, and so does your undo or another answer, or a customer who complains or says stop.",
        "Satu tombol di daftar jawaban Anda membatalkannya, begitu juga saat Anda membatalkan atau mengganti jawaban, atau pelanggan mengeluh atau minta berhenti.",
    ),
    reason: (
        "You chose your earlier answer {n} times without changing it, and nobody complained.",
        "Anda memilih jawaban sebelumnya {n} kali tanpa mengubahnya, dan tidak ada yang mengeluh.",
    ),
    risk: (
        "If something changed and your facts do not say so yet, a customer gets an old answer, unless you take it back in time.",
        "Jika ada yang berubah dan fakta Anda belum diperbarui, pelanggan menerima jawaban lama, kecuali Anda membatalkannya tepat waktu.",
    ),
    explain: (
        "Reeve only repeats your words to the same question. Each kind of question is counted on its own, from the receipts. A price, a date, two questions at once or an unhappy customer is always a question.",
        "Reeve hanya mengulang kata-kata Anda untuk pertanyaan yang sama. Setiap jenis pertanyaan dihitung sendiri, dari catatannya. Harga, tanggal, dua pertanyaan sekaligus, atau pelanggan yang tidak senang selalu ditanyakan.",
    ),
};

impl Words {
    fn of(who: &Who) -> &'static Words {
        match who {
            Who::Automation(_) => &RUNS,
            Who::Answers(_) => &ANSWERS,
        }
    }
}

impl Core {
    /// The open offers: whose, and the id of the card.
    pub(crate) fn open_offers(&self) -> Vec<(Who, String)> {
        let all = self.everyone_who_earns().into_iter();
        all.filter_map(|who| {
            let at = self.trust_of(&who)?.offered?;
            let id = offer_id(&self.earner(&who)?, at);
            Some((who, id))
        })
        .collect()
    }

    fn offered_at(&self, who: &Who) -> Option<u64> {
        self.trust_of(who)?.offered
    }

    pub(crate) fn offer_deadlines(&self) -> Vec<u64> {
        let open = self.open_offers().into_iter();
        open.filter_map(|(who, _)| self.offered_at(&who))
            .map(|at| at + OFFER_SECS)
            .collect()
    }

    pub(crate) fn close_late_offers(&mut self, now: u64) {
        for (who, _) in self.open_offers() {
            if self
                .offered_at(&who)
                .is_some_and(|at| now >= at + OFFER_SECS)
            {
                let answer = Both::new("No answer in a week", "Tidak dijawab dalam seminggu");
                let Some(earner) = self.earner(&who) else {
                    continue;
                };
                // Not a no: the count stays, and the next clean run brings the offer again.
                self.close_offer(&who, &earner, answer, now);
                if let Some(trust) = self.trust_mut(&who) {
                    trust.silent = true;
                }
            }
        }
    }

    fn close_offer(&mut self, who: &Who, earner: &Earner, answer: Both, now: u64) {
        let closed = Closed {
            id: offer_id(earner, self.offered_at(who).unwrap_or(now)),
            kind: DecisionKind::MoreTrust,
            question: offer_question(who, &earner.name),
            answer,
            at: now,
            receipt: self.last_receipt(),
        };
        self.close(closed);
        if let Some(trust) = self.trust_mut(who) {
            trust.offered = None;
        }
    }

    fn refuse_offer(&mut self, who: &Who, now: u64) -> Result<(), No> {
        let earner = self.earner(who).ok_or_else(No::not_here)?;
        // The card of a yes that the program did not finish: a no takes that yes back, or the
        // card would come again with every new receipt.
        if self.half_a_yes(&earner.hash) {
            let run = format!("keep-asking-{now}");
            self.setback(std::slice::from_ref(who), &run, RunOutcome::AskAgain, now)?;
        }
        let ledger = self.ledger.as_mut().ok_or_else(No::stopped)?;
        keep_asking(
            ledger,
            &self.scanner,
            Some(now),
            NO_CODE,
            &earner.hash,
            CLASS,
        )
        .map_err(|e| No::stopped_by(&e))?;
        let label = Both::new("Keep asking me", "Tetap tanya saya");
        self.close_offer(who, &earner, label, now);
        Ok(())
    }

    pub(crate) fn answer_offer(&mut self, who: &Who, said: &Decide, now: u64) -> Result<Both, No> {
        match said.answer.as_str() {
            "approve" => self.trust_more(who, said.owner_code.as_deref(), now),
            "keep_asking" => {
                self.refuse_offer(who, now)?;
                Ok(Both::new(
                    "It keeps asking you. The count starts again.",
                    "Tetap bertanya kepada Anda. Hitungannya mulai lagi.",
                ))
            }
            _ => Err(No::not_accepted([
                "That is not one of the answers.",
                "Itu bukan salah satu jawabannya.",
            ])),
        }
    }

    fn trust_more(&mut self, who: &Who, code: Option<&str>, now: u64) -> Result<Both, No> {
        let earner = self.earner(who).ok_or_else(No::not_here)?;
        if !self.may_offer(who) {
            return Err(No::changed([
                "Something changed since this offer, so it is not open any more.",
                "Ada yang berubah sejak tawaran ini, jadi tidak terbuka lagi.",
            ]));
        }
        let owner = self.check_code(code)?;
        let passkey = || {
            Some(PasskeyRecord {
                credential_id: owner.credential_id(),
            })
        };
        let half = self.half_a_yes(&earner.hash);
        let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
        let (scanner, at, hash) = (&self.scanner, Some(now), earner.hash.as_str());
        let stopped = |e: AutonomyError| No::stopped_by(&e);
        if !half {
            // Counts once more from the receipts, whatever the card said.
            let policy = Policy::default();
            match who {
                Who::Automation(_) => promote(
                    ledger,
                    scanner,
                    at,
                    Role::Owner,
                    passkey(),
                    SUITE,
                    hash,
                    CLASS,
                    Level::Ask,
                    &policy,
                )
                .map_err(stopped)?,
                Who::Answers(_) => {
                    // The first yes to this kind as a whole: until now each answer had its own.
                    append_decision(
                        ledger,
                        scanner,
                        &DecisionRecord {
                            at: &wib_timestamp(now as i64),
                            rulebook_id: RULEBOOK,
                            version_hash: hash,
                            credential_id: owner.credential_id(),
                            decision: OwnerDecision::Approved,
                        },
                    )
                    .map_err(|e| No::stopped_by(&e))?;
                    promote_answers(
                        ledger,
                        scanner,
                        at,
                        Role::Owner,
                        passkey(),
                        SUITE,
                        hash,
                        &policy,
                    )
                    .map_err(stopped)?
                }
            };
        }
        // The scope last: a program that ends in between still asks.
        let mut scope = earner.scope.clone();
        scope.limits.max_level = BY_ITSELF;
        self.book
            .approve(ledger, scanner, at, Role::Owner, passkey(), scope)
            .map_err(|e| No::stopped_by(&e))?;
        let label = Both::new("Yes, the usual ones", "Ya, yang biasa");
        self.close_offer(who, &earner, label, now);
        self.tell(
            now,
            Both {
                en: format!("{}: the usual ones may go by themselves", earner.name.en),
                id: format!("{}: yang biasa boleh terkirim sendiri", earner.name.id),
            },
        );
        let next = match who {
            Who::Automation(id) => {
                let plan = self.automation(id).and_then(|a| a.runs()?.plan());
                plan.and_then(|p| self.next_shown(&p, now))
            }
            Who::Answers(_) => None,
        };
        Ok(both(|t| {
            let say = pick(
                t,
                "The usual ones go out by themselves from now on, ten minutes after you can see them.",
                "Mulai sekarang yang biasa terkirim sendiri, sepuluh menit setelah terlihat oleh Anda.",
            );
            match next {
                Some(at) => format!(
                    "{say} {} {}.",
                    pick(t, "Next:", "Berikutnya:"),
                    moment(at, t).text
                ),
                None => say.into(),
            }
        }))
    }

    /// The owner's one press. No code: asking more is always allowed.
    pub(crate) fn ask_from_now_on(&mut self, who: &Who, now: u64) -> Result<Both, No> {
        if self.level_of(who) == Level::Ask {
            return Err(No::changed([
                "Reeve already asks you about this each time.",
                "Reeve memang selalu bertanya dulu untuk ini.",
            ]));
        }
        let whose = std::slice::from_ref(who);
        self.setback(
            whose,
            &format!("ask-again-{now}"),
            RunOutcome::AskAgain,
            now,
        )?;
        Ok(match self.back_to_asking(now)? {
            0 => Both::new(ASKS_AGAIN.0, ASKS_AGAIN.1),
            _ => Both::new(
                "Reeve asks you each time again. What was on its way waits in your decision inbox.",
                "Reeve kembali bertanya setiap kali. Yang sedang menunggu ada di kotak keputusan Anda.",
            ),
        })
    }

    // ---- showing it ----

    /// How much an automation asks, for the day. `None`: there is nothing to ask.
    pub(crate) fn trust_view(&self, a: &Automation, t: Tongue) -> Option<Trust> {
        let plan = a.runs()?.plan()?;
        if plan.parts.place == Place::Inbox {
            return None;
        }
        if !earns(&plan) {
            return Some(always_asks(t));
        }
        Some(self.trust_line(&Who::Automation(a.id.clone()), t))
    }

    pub(crate) fn trust_line(&self, who: &Who, t: Tongue) -> Trust {
        let Some(earner) = self.earner(who) else {
            return always_asks(t);
        };
        let (clean, needed) = (self.clean(who, &earner.hash), needed());
        let alone = self.level_of(who) > Level::Ask;
        // A yes to the kind changes nothing while every answer of it is one that always asks.
        if let Who::Answers(class) = who {
            if let Some(why) = self.none_may_go(*class) {
                return Trust {
                    level: TrustLevel::AlwaysAsks,
                    clean,
                    needed,
                    text: pick(t, why.words().0, why.words().1).into(),
                    can_step_back: alone,
                };
            }
        }
        let (en, id) = COUNTED[usize::from(matches!(who, Who::Answers(_)))];
        let text = match (who, alone) {
            (Who::Automation(_), true) => (
                "Runs by itself, unusual ones still ask".to_string(),
                "Jalan sendiri, yang tidak biasa tetap bertanya".to_string(),
            ),
            (Who::Answers(_), true) => (
                "Answers by itself, unusual ones still ask".into(),
                "Menjawab sendiri, yang tidak biasa tetap bertanya".into(),
            ),
            // Nobody reads "21 of 20": from there on the line says what waits.
            (_, false) if clean >= needed && self.offered_at(who).is_some() => (
                format!("{clean} {en}. Reeve has an offer for you in your decisions."),
                format!("{clean} {id}. Ada tawaran Reeve di keputusan Anda."),
            ),
            (_, false) if clean >= needed => (
                format!("At least {needed} clean ones. Reeve still asks you each time."),
                format!("Sudah {needed} kali bersih atau lebih. Reeve tetap bertanya setiap kali."),
            ),
            (_, false) => (
                format!("{clean} of {needed} {en}"),
                format!("{clean} dari {needed} {id}"),
            ),
        };
        Trust {
            level: if alone {
                TrustLevel::ByItself
            } else {
                TrustLevel::Asks
            },
            clean,
            needed,
            text: pick(t, &text.0, &text.1).to_string(),
            can_step_back: alone,
        }
    }

    pub(crate) fn offer_card(&self, who: &Who, t: Tongue) -> Option<Decision> {
        let at = self.trust_of(who)?.offered?;
        let earner = self.earner(who)?;
        let words = Words::of(who);
        let fact = |label: (&str, &str), text: (&str, &str)| Fact {
            label: pick(t, label.0, label.1).into(),
            text: pick(t, text.0, text.1).into(),
        };
        let say = |en: &str, id: &str| pick(t, en, id).to_string();
        // Keep asking is what silence gives, so it never looks like the only safe button; the
        // recommended one is first, as on every card.
        let options = choices(
            t,
            &[
                ("approve", "Yes, the usual ones", "Ya, yang biasa"),
                ("keep_asking", "Keep asking me", "Tetap tanya saya"),
            ],
        );
        Some(Decision {
            id: offer_id(&earner, at),
            kind: DecisionKind::MoreTrust,
            question: offer_question(who, &earner.name).get(lang(t)).into(),
            about: vec![
                fact(("What changes", "Yang berubah"), words.changes),
                fact(("What stays", "Yang tetap"), words.stays),
                fact(("Taking it back", "Membatalkan"), words.back),
            ],
            messages: Vec::new(),
            reach: Vec::new(),
            unpaid: Vec::new(),
            first_words: None,
            customer: None,
            reason: say(words.reason.0, words.reason.1).replace("{n}", &needed().to_string()),
            impact: say(
                "You are asked less. Every message is still on your day and has a receipt.",
                "Anda lebih jarang ditanya. Setiap pesan tetap ada di hari Anda dan punya catatan.",
            ),
            risk: say(words.risk.0, words.risk.1),
            cost: "Rp0".into(),
            explain: say(words.explain.0, words.explain.1),
            options,
            needs_code: true,
            can_write: false,
            deadline: moment(at + OFFER_SECS, t),
            if_silent: say("It keeps asking you.", "Reeve tetap bertanya."),
            undo: say(
                "You can take it back at any time, without a code.",
                "Anda bisa membatalkannya kapan saja, tanpa kode.",
            ),
        })
    }
}

pub(crate) fn always_asks(t: Tongue) -> Trust {
    Trust {
        level: TrustLevel::AlwaysAsks,
        clean: 0,
        needed: needed(),
        text: pick(t, "Always asks", "Selalu bertanya").into(),
        can_step_back: false,
    }
}
