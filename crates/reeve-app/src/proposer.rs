//! From the owner's words to a plan (T-WF-951). [`Proposer`] is the only door: these rules stand
//! behind it today, a real model can stand there later (BR-023, KEP-18). What comes out is only a
//! proposal. It is a [`Plan`] that the checker and the owner have to pass, whoever wrote it.
//!
//! [`Rules`] is the smallest version that carries one whole run. Worker 1 builds the real one.

use crate::api::Tongue;
use crate::plan::{Both, Plan, FORMAT};
use reeve_verify::Lang;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Everything the owner said so far.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Told {
    pub words: String,
    /// Information only. It can never pick what Reeve does.
    pub pasted: Option<String>,
    /// Question id and the answer picked, in the order they were asked.
    pub answers: Vec<(String, String)>,
}

/// The business behind the words.
pub struct Business<'a> {
    /// The language its customers get.
    pub language: Tongue,
    /// The people list. A plan may name only these.
    pub people: &'a BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pick {
    pub answer: String,
    pub label: Both,
}

/// What came of the words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Heard {
    /// The first option is the recommended one.
    Question {
        id: String,
        question: Both,
        options: Vec<Pick>,
    },
    /// Nothing to do without people, with a due day.
    NeedsPeople {
        message: Both,
    },
    Plan {
        plan: Box<Plan>,
        goal: Both,
        /// For example a wish that cannot be granted yet.
        notes: Vec<Both>,
    },
    NotPossible {
        message: Both,
    },
}

pub trait Proposer: Send {
    fn hear(&self, told: &Told, business: &Business<'_>) -> Heard;
}

/// The first version: plain rules, no model.
pub struct Rules;

struct Kind {
    code: &'static str,
    words: &'static [&'static str],
    name: (&'static str, &'static str),
    thing: (&'static str, &'static str),
    yours: (&'static str, &'static str),
}

const KINDS: [Kind; 3] = [
    Kind {
        code: "rent",
        words: &[
            "rent", "tenant", "tenants", "sewa", "penyewa", "kos", "kost",
        ],
        name: ("Rent reminders", "Pengingat sewa"),
        thing: ("the rent", "sewa"),
        yours: ("your rent", "sewa Anda"),
    },
    Kind {
        code: "invoice",
        words: &["invoice", "invoices", "bill", "bills", "tagihan", "faktur"],
        name: ("Invoice reminders", "Pengingat tagihan"),
        thing: ("the invoice", "tagihan"),
        yours: ("your invoice", "tagihan Anda"),
    },
    Kind {
        code: "membership",
        words: &[
            "membership",
            "subscription",
            "fee",
            "langganan",
            "iuran",
            "keanggotaan",
        ],
        name: ("Membership reminders", "Pengingat iuran"),
        thing: ("the fee", "iuran"),
        yours: ("your fee", "iuran Anda"),
    },
];

const NUMBERS: [(&str, &str); 10] = [
    ("one", "satu"),
    ("two", "dua"),
    ("three", "tiga"),
    ("four", "empat"),
    ("five", "lima"),
    ("six", "enam"),
    ("seven", "tujuh"),
    ("eight", "delapan"),
    ("nine", "sembilan"),
    ("ten", "sepuluh"),
];

/// "three days", "3 hari", "a week": how many days before.
fn days_in(words: &[&str]) -> Option<u8> {
    let number = |w: &str| {
        let spelled = NUMBERS.iter().position(|(en, id)| *en == w || *id == w);
        w.parse::<u8>().ok().or(spelled.map(|n| n as u8 + 1))
    };
    words.windows(2).find_map(|pair| {
        let n = match pair[0] {
            "a" | "se" => Some(1),
            w => number(w),
        };
        match pair[1] {
            "day" | "days" | "hari" => n,
            "week" | "weeks" | "minggu" => n.and_then(|n| n.checked_mul(7)),
            _ => None,
        }
    })
}

impl Proposer for Rules {
    fn hear(&self, told: &Told, business: &Business<'_>) -> Heard {
        let lower = told.words.to_lowercase();
        let words: Vec<&str> = lower
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect();
        let answer = |id: &str| {
            let given = told.answers.iter().rev().find(|(q, _)| q == id);
            given.map(|(_, a)| a.as_str())
        };
        let says = |list: &[&str]| words.iter().any(|w| list.contains(w));
        if !says(&[
            "remind",
            "reminder",
            "reminders",
            "ingatkan",
            "pengingat",
            "ingetin",
        ]) {
            return Heard::NotPossible {
                message: Both::new(
                    "This version can only send reminders before something is due. Try: remind my tenants three days before the rent is due.",
                    "Versi ini baru bisa mengirim pengingat sebelum jatuh tempo. Coba: ingatkan penyewa saya tiga hari sebelum sewa jatuh tempo.",
                ),
            };
        }
        let kind = KINDS
            .iter()
            .find(|k| Some(k.code) == answer("thing"))
            .or_else(|| KINDS.iter().find(|k| says(k.words)));
        let Some(kind) = kind else {
            return Heard::Question {
                id: "thing".into(),
                question: Both::new(
                    "What should I remind them about?",
                    "Saya harus mengingatkan tentang apa?",
                ),
                options: KINDS
                    .iter()
                    .map(|k| Pick {
                        answer: k.code.into(),
                        label: Both::new(k.thing.0, k.thing.1),
                    })
                    .collect(),
            };
        };
        let days = answer("days")
            .and_then(|d| d.parse().ok())
            .or_else(|| days_in(&words));
        let Some(days_before) = days else {
            let option = |n: u8, en: &str, id: &str| Pick {
                answer: n.to_string(),
                label: Both::new(en, id),
            };
            return Heard::Question {
                id: "days".into(),
                question: Both::new(
                    "How many days before it is due?",
                    "Berapa hari sebelum jatuh tempo?",
                ),
                options: vec![
                    option(3, "Three days", "Tiga hari"),
                    option(1, "One day", "Satu hari"),
                    option(7, "One week", "Satu minggu"),
                ],
            };
        };
        if business.people.is_empty() {
            return Heard::NeedsPeople {
                message: Both::new(
                    "Who should get it? Add the people, with the day it is due and the amount.",
                    "Siapa yang menerimanya? Tambahkan orangnya, dengan tanggal jatuh tempo dan jumlahnya.",
                ),
            };
        }
        let (language, message) = match business.language {
            Tongue::En => (
                Lang::English,
                format!("Hello {{name}}, {} of {{amount}} is due on {{due_date}}. Please reply here if you have a question. (Made with AI assistance)", kind.yours.0),
            ),
            Tongue::Id => (
                Lang::Indonesian,
                format!("Halo {{name}}, {} sebesar {{amount}} jatuh tempo pada {{due_date}}. Silakan balas di sini jika ada pertanyaan. (Dibuat dengan bantuan AI)", kind.yours.1),
            ),
        };
        Heard::Plan {
            goal: Both {
                en: format!("Remind everyone who has not paid, {days_before} days before {} is due.", kind.thing.0),
                id: format!("Mengingatkan semua yang belum bayar, {days_before} hari sebelum {} jatuh tempo.", kind.thing.1),
            },
            plan: Box::new(Plan {
                format: FORMAT,
                id: format!("{}-reminders", kind.code),
                name: Both::new(kind.name.0, kind.name.1),
                thing: Both::new(kind.thing.0, kind.thing.1),
                days_before,
                minute: 8 * 60,
                language,
                message,
                people: business.people.clone(),
            }),
            notes: Vec::new(),
        }
    }
}
