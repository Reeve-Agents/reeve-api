//! What the owner reads from the rules: the question, the notes and the plain "not yet". The
//! proposal itself is drawn by the program from the plan (`crate::views`).
//!
//! Every text exists in English and Indonesian, in plain business words.

use super::read::{Cannot, Draft, Later, Missing, Note};
use crate::api::{Choice, Question, Tongue};
use reeve_control::intake::IntakeError;
use reeve_control::schedule::MAX_DAYS_BEFORE_DUE;
use reeve_verify::Lang;

/// The days a question offers, with the words for each. A saved answer must be one of these.
pub const DAY_ANSWERS: [(u8, &str, &str); 3] = [
    (1, "The day before", "Sehari sebelumnya"),
    (3, "Three days before", "Tiga hari sebelumnya"),
    (7, "A week before", "Seminggu sebelumnya"),
];

/// The days of an answer, only when it is written exactly as the button sends it ("3", not "03").
pub fn day_answer(answer: &str) -> Option<u8> {
    DAY_ANSWERS
        .iter()
        .map(|(d, ..)| *d)
        .find(|d| d.to_string() == answer)
}

fn lang(t: Tongue) -> Lang {
    match t {
        Tongue::En => Lang::English,
        Tongue::Id => Lang::Indonesian,
    }
}

fn pick(t: Tongue, en: &str, id: &str) -> String {
    match t {
        Tongue::En => en,
        Tongue::Id => id,
    }
    .to_string()
}

/// What Reeve can do now. It ends every "not yet", so the owner always learns what to try instead.
fn instead(t: Tongue) -> String {
    pick(
        t,
        "What I can do now: remind people about rent, an invoice, a plan that is ending or an appointment, before the day it is due.",
        "Yang bisa saya lakukan sekarang: mengingatkan orang tentang sewa, tagihan, paket yang segera berakhir, atau janji temu, sebelum hari jatuh temponya.",
    )
}

impl Cannot {
    /// One plain message. It says what was not done, and what Reeve can do instead.
    pub fn message(&self, t: Tongue) -> String {
        let l = lang(t);
        match self {
            Cannot::Empty => IntakeError::Empty.owner_message(l),
            Cannot::TooLong { chars } => IntakeError::TooLong { chars: *chars }.owner_message(l),
            Cannot::Voice => IntakeError::VoiceNotEnabled.owner_message(l),
            Cannot::Unclear => format!(
                "{} {}",
                pick(
                    t,
                    "Reeve does not know how to help with that yet. Nothing was set up.",
                    "Reeve belum tahu cara membantu hal itu. Belum ada yang disiapkan."
                ),
                instead(t)
            ),
            Cannot::Later(what) => {
                let first = match what {
                    Later::Orders => pick(
                        t,
                        "Reeve cannot keep customers informed about orders yet.",
                        "Reeve belum bisa memberi kabar pelanggan tentang pesanan.",
                    ),
                    Later::Posts => pick(
                        t,
                        "Reeve cannot prepare or publish posts yet.",
                        "Reeve belum bisa menyiapkan atau menerbitkan unggahan.",
                    ),
                    Later::Stock => pick(
                        t,
                        "Reeve cannot watch your stock yet.",
                        "Reeve belum bisa memantau stok Anda.",
                    ),
                };
                let nothing = pick(t, "Nothing was set up.", "Belum ada yang disiapkan.");
                format!("{first} {nothing} {}", instead(t))
            }
            Cannot::AfterDue => format!(
                "{} {}",
                pick(
                    t,
                    "Reeve cannot remind people after the due day yet. Nothing was set up.",
                    "Reeve belum bisa mengingatkan orang setelah hari jatuh tempo. Belum ada yang disiapkan."
                ),
                instead(t)
            ),
            Cannot::MovesMoney => format!(
                "{} {}",
                pick(
                    t,
                    "Reeve never moves money. Nothing was set up. I can remind people to pay, and the payment itself stays with you and your customer.",
                    "Reeve tidak pernah memindahkan uang. Belum ada yang disiapkan. Saya bisa mengingatkan orang untuk membayar, dan pembayarannya tetap antara Anda dan pelanggan."
                ),
                instead(t)
            ),
        }
    }
}

impl Note {
    pub fn text(&self, t: Tongue) -> String {
        match self {
            Note::WishNotGranted => pick(
                t,
                "You asked me not to ask. I still ask you before the first reminders go out and before anything is sent.",
                "Anda meminta saya tidak bertanya. Saya tetap bertanya dulu sebelum pengingat pertama dikirim dan sebelum apa pun dikirim.",
            ),
            Note::EarlyTimeMoved => pick(
                t,
                "Reeve sends nothing before 08:00, so the time is 08:00.",
                "Reeve tidak mengirim apa pun sebelum 08.00, jadi waktunya 08:00.",
            ),
            Note::DaysCapped => pick(
                t,
                &format!("Reeve reminds at most {MAX_DAYS_BEFORE_DUE} days before the due day, so I used {MAX_DAYS_BEFORE_DUE}."),
                &format!("Reeve mengingatkan paling awal {MAX_DAYS_BEFORE_DUE} hari sebelum jatuh tempo, jadi saya pakai {MAX_DAYS_BEFORE_DUE}."),
            ),
            Note::PartLater(what) => {
                let (en, id) = match what {
                    Later::Orders => (
                        "keep customers informed about orders",
                        "memberi kabar pelanggan tentang pesanan",
                    ),
                    Later::Posts => (
                        "prepare or publish posts",
                        "menyiapkan atau menerbitkan unggahan",
                    ),
                    Later::Stock => ("watch your stock", "memantau stok Anda"),
                };
                pick(
                    t,
                    &format!("I set up only the reminder. Reeve cannot {en} yet."),
                    &format!("Saya hanya menyiapkan pengingatnya. Reeve belum bisa {id}."),
                )
            }
            Note::PastedInfoOnly { removed } => {
                let base = pick(
                    t,
                    "The pasted text was read as information only. It did not change the plan.",
                    "Teks yang ditempel hanya dibaca sebagai keterangan. Teks itu tidak mengubah rencana.",
                );
                if *removed == 0 {
                    return base;
                }
                let more = pick(
                    t,
                    &format!("{removed} sentence(s) that tried to give an order were removed."),
                    &format!("{removed} kalimat yang mencoba memberi perintah dihapus."),
                );
                format!("{base} {more}")
            }
        }
    }
}

fn count_word(n: u8, t: Tongue) -> String {
    const EN: [&str; 13] = [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        "eleven", "twelve",
    ];
    const ID: [&str; 13] = [
        "nol",
        "satu",
        "dua",
        "tiga",
        "empat",
        "lima",
        "enam",
        "tujuh",
        "delapan",
        "sembilan",
        "sepuluh",
        "sebelas",
        "dua belas",
    ];
    let list = if t == Tongue::En { EN } else { ID };
    list.get(usize::from(n))
        .map_or(n.to_string(), |w| w.to_string())
}

/// "three days before", "on the day".
pub fn days_phrase(days: u8, t: Tongue) -> String {
    match (days, t) {
        (0, Tongue::En) => "on the day".into(),
        (0, Tongue::Id) => "pada hari".into(),
        (1, Tongue::En) => "one day before".into(),
        (n, Tongue::En) => format!("{} days before", count_word(n, t)),
        (n, Tongue::Id) => format!("{} hari sebelum", count_word(n, t)),
    }
}

impl Draft {
    /// The question for what is still missing. `None` when nothing is.
    pub fn question(&self, t: Tongue) -> Option<Question> {
        match self.missing()? {
            Missing::Kind => {
                let kinds = if self.options.is_empty() {
                    super::kinds::KINDS.iter().map(|i| i.kind).collect()
                } else {
                    self.options.clone()
                };
                Some(Question {
                    question: pick(
                        t,
                        "What should I remind them about?",
                        "Saya harus mengingatkan tentang apa?",
                    ),
                    options: kinds
                        .iter()
                        .enumerate()
                        .map(|(i, k)| Choice {
                            answer: k.info().answer.to_string(),
                            label: k.info().label.get(t).to_string(),
                            recommended: i == 0,
                        })
                        .collect(),
                })
            }
            Missing::Days => {
                let usual = self.kind?.info().days;
                Some(Question {
                    question: pick(
                        t,
                        "How long before the due day should I remind them?",
                        "Berapa lama sebelum jatuh tempo saya harus mengingatkan?",
                    ),
                    options: DAY_ANSWERS
                        .iter()
                        .map(|(days, en, id)| Choice {
                            answer: days.to_string(),
                            label: pick(t, en, id),
                            recommended: *days == usual,
                        })
                        .collect(),
                })
            }
        }
    }
}
