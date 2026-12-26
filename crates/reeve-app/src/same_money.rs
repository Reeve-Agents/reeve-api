//! BR-034: the questions that only the owner can settle about money in more than one file, and the
//! answers. The rule is in [`reeve_control::book::once`]; until a question is answered the book counts
//! less rather than twice, and the figures of the month say so.
//!
//! A question about missing days can be put aside. It comes back when a new file changes the days,
//! because the days are in its id.

use crate::api::{
    BookAnswered, BookChoice, BookDays, BookQuestion, BookQuestionKind, BookQuestions, SayBook,
    Tongue,
};
use crate::core::Core;
use crate::plan::{day_words, Both};
use crate::state::No;
use crate::words::{both, lang, moment, pick};
use reeve_api::requests::wib_timestamp;
use reeve_control::book::line::Day;
use reeve_control::book::once::{Answers, Ask, NoOrders, Same, Taken};
use reeve_control::cost_card::rupiah;
use reeve_receipts::{append_checked, sha256_hex, short_id, Body, DecisionBody};
use serde::{Deserialize, Serialize};

/// The workspace of the receipts.
const RECEIPTS: &str = "owner-same-money";

/// What the state keeps.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Said {
    pub answers: Answers,
    /// The ids of questions that were put aside.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub later: Vec<String>,
}

impl Said {
    pub fn is_empty(&self) -> bool {
        *self == Said::default()
    }
}

fn id_of(parts: &[&str]) -> String {
    format!(
        "ask-{}",
        short_id(&sha256_hex(parts.join("\n").as_bytes()), 12)
    )
}

fn refund_id(place: &str, sum: &str, amount: u64) -> String {
    id_of(&["refund", place, sum, &amount.to_string()])
}

fn same_id(place: &str, one: &str, other: &str) -> String {
    let (a, b) = (one.min(other), one.max(other));
    id_of(&["same", place, a, b])
}

fn none_id(place: &str, from: Day, to: Day) -> String {
    id_of(&["none", place, &from.to_string(), &to.to_string()])
}

fn ask_id(ask: &Ask) -> String {
    match ask {
        Ask::Orders { place, days } => {
            let days: Vec<String> = days.iter().map(|(a, b)| format!("{a}/{b}")).collect();
            id_of(&["orders", place, &days.join(",")])
        }
        Ask::Refund { place, sum, line } => refund_id(place, sum, line.line.amount),
        Ask::SameMoney {
            place,
            first,
            later,
            ..
        } => same_id(place, first, later),
    }
}

/// The name of a place as the owner knows it. One that is not here keeps its code.
fn place_name(code: &str) -> &str {
    match code {
        "shopee" => "Shopee",
        "tokopedia" => "Tokopedia",
        "tiktok-shop" => "TikTok Shop",
        "lazada" => "Lazada",
        other => other,
    }
}

fn days_text(from: Day, to: Day, t: Tongue) -> String {
    let (a, b) = (
        day_words(from.date(), lang(t)),
        day_words(to.date(), lang(t)),
    );
    match from == to {
        true => a,
        false => format!("{a} {} {b}", pick(t, "to", "sampai")),
    }
}

impl Core {
    /// When a source was first read, for an owner who does not know its name.
    fn read_on(&self, source: &str, t: Tongue) -> String {
        let mut all = self.state.book.imports.iter();
        let first = all.find(|k| k.head.source == source);
        first.map_or_else(String::new, |k| moment(k.at, t).text)
    }

    fn ask_words(&self, ask: &Ask, t: Tongue) -> String {
        match ask {
            Ask::Orders { place, days } => {
                let days: Vec<String> = days.iter().map(|(a, b)| days_text(*a, *b, t)).collect();
                let days = days.join(pick(t, ", and ", ", dan "));
                let place = place_name(place);
                match t {
                    Tongue::En => format!("Add the order file of {place} for {days}. Payouts can hold orders of those days, and no file has them."),
                    Tongue::Id => format!("Tambahkan file pesanan {place} untuk {days}. Uang cair bisa berisi pesanan hari-hari itu, dan belum ada file yang memuatnya."),
                }
            }
            Ask::Refund { place, sum, line } => {
                let l = line.line;
                let name = l.name.as_deref().unwrap_or("");
                let (n, day) = (rupiah(l.amount, lang(t)), day_words(l.day.date(), lang(t)));
                let place = place_name(place);
                match t {
                    Tongue::En => format!("The payout {sum} of {place} on {day} took away {n}, called \"{name}\". Is that a refund that your order file has already?"),
                    Tongue::Id => format!("Pencairan {sum} dari {place} pada {day} dipotong {n}, namanya \"{name}\". Apakah itu pengembalian yang sudah ada di file pesanan Anda?"),
                }
            }
            Ask::SameMoney {
                place,
                first,
                later,
                from,
                to,
            } => {
                let place = place_name(place);
                let (a, b) = (self.read_on(first, t), self.read_on(later, t));
                let days = days_text(*from, *to, t);
                match t {
                    Tongue::En => format!("Two files of {place} may tell about the same money: the one you read on {a}, and the one you read on {b} ({days}). Is it the same money?"),
                    Tongue::Id => format!("Dua file dari {place} mungkin bercerita soal uang yang sama: yang Anda baca pada {a}, dan yang Anda baca pada {b} ({days}). Apakah uangnya sama?"),
                }
            }
        }
    }

    fn book_question(&self, ask: &Ask, t: Tongue) -> BookQuestion {
        let id = ask_id(ask);
        let choice = |answer: &str, en: &str, id: &str| BookChoice {
            answer: answer.into(),
            text: pick(t, en, id).into(),
        };
        let (kind, place, days, choices) = match ask {
            Ask::Orders { place, days } => (
                BookQuestionKind::Orders,
                place,
                days.clone(),
                vec![
                    choice(
                        "none",
                        "There were no orders on those days",
                        "Tidak ada pesanan di hari-hari itu",
                    ),
                    choice("later", "Not now", "Nanti saja"),
                ],
            ),
            Ask::Refund { place, line, .. } => (
                BookQuestionKind::Refund,
                place,
                vec![(line.line.day, line.line.day)],
                vec![
                    choice(
                        "yes",
                        "Yes, the order file has it",
                        "Ya, sudah ada di file pesanan",
                    ),
                    choice("no", "No, it is something else", "Bukan, itu hal lain"),
                ],
            ),
            Ask::SameMoney {
                place, from, to, ..
            } => (
                BookQuestionKind::SameMoney,
                place,
                vec![(*from, *to)],
                vec![
                    choice("yes", "Yes, the same money", "Ya, uangnya sama"),
                    choice("no", "No, other money", "Bukan, uang yang lain"),
                ],
            ),
        };
        let days = days.into_iter().map(|(from, to)| BookDays {
            from: from.to_string(),
            to: to.to_string(),
            text: days_text(from, to, t),
        });
        BookQuestion {
            words: self.ask_words(ask, t),
            put_aside: self.state.same_money.later.contains(&id),
            id,
            kind,
            place: place.to_string(),
            place_text: place_name(place).into(),
            days: days.collect(),
            choices,
        }
    }

    /// `GET /book-questions`. It changes nothing.
    pub fn book_questions(&self, t: Tongue) -> Result<BookQuestions, No> {
        let files = self.money_book()?;
        let book = files.book(&self.state.same_money.answers);
        let questions = book.asks.iter().map(|a| self.book_question(a, t));
        Ok(BookQuestions {
            revision: self.state.revision,
            questions: questions.collect(),
            answered: self.answered(t),
            says: pick(
                t,
                "Reeve never counts the same money twice. Until you answer, it counts less and says so.",
                "Reeve tidak pernah menghitung uang yang sama dua kali. Sampai Anda menjawab, yang dihitung lebih sedikit, dan itu disebutkan.",
            )
            .into(),
        })
    }

    fn answered(&self, t: Tongue) -> Vec<BookAnswered> {
        let a = &self.state.same_money.answers;
        let none = a.no_orders.iter().map(|x| {
            let (place, days) = (place_name(&x.place), days_text(x.from, x.to, t));
            BookAnswered {
                id: none_id(&x.place, x.from, x.to),
                text: match t {
                    Tongue::En => format!("{place}: no orders on {days}"),
                    Tongue::Id => format!("{place}: tidak ada pesanan {days}"),
                },
            }
        });
        let refunds = a.refunds.iter().map(|x| {
            let (place, n) = (place_name(&x.place), rupiah(x.amount, lang(t)));
            let is = match x.in_orders {
                true => pick(
                    t,
                    "a refund that the order file has",
                    "pengembalian yang sudah ada di file pesanan",
                ),
                false => pick(t, "something else, it counts", "hal lain, ikut dihitung"),
            };
            BookAnswered {
                id: refund_id(&x.place, &x.sum, x.amount),
                text: format!("{place}, {}, {n}: {is}", x.sum),
            }
        });
        let same = a.same.iter().map(|x| {
            let [one, other] = &x.sources;
            let (a, b) = (self.read_on(one, t), self.read_on(other, t));
            let is = match x.same {
                true => pick(t, "the same money", "uang yang sama"),
                false => pick(
                    t,
                    "other money, both count",
                    "uang yang lain, dua-duanya dihitung",
                ),
            };
            let place = place_name(&x.place);
            BookAnswered {
                id: same_id(&x.place, one, other),
                text: match t {
                    Tongue::En => format!("{place}, the files you read on {a} and on {b}: {is}"),
                    Tongue::Id => {
                        format!("{place}, file yang Anda baca pada {a} dan pada {b}: {is}")
                    }
                },
            }
        });
        none.chain(refunds).chain(same).collect()
    }

    /// `POST /book-questions/{id}`.
    pub fn say_book(&mut self, id: &str, new: &SayBook, now: u64) -> Result<Both, No> {
        self.must_be_set_up()?;
        let mut said = self.state.same_money.clone();
        if new.answer == "take_back" {
            let a = &mut said.answers;
            let count = |a: &Answers| a.no_orders.len() + a.refunds.len() + a.same.len();
            let before = count(a);
            a.no_orders
                .retain(|x| none_id(&x.place, x.from, x.to) != id);
            a.refunds
                .retain(|x| refund_id(&x.place, &x.sum, x.amount) != id);
            a.same
                .retain(|x| same_id(&x.place, &x.sources[0], &x.sources[1]) != id);
            if count(a) == before {
                return Err(No::not_here());
            }
            self.same_money_receipt(&format!("{id}|taken back"), "same_money_taken_back", now)?;
            self.state.same_money = said;
            return Ok(Both::new(
                "Your answer is taken away. The question is there again.",
                "Jawaban Anda dihapus. Pertanyaannya muncul lagi.",
            ));
        }
        let files = self.money_book()?;
        let book = files.book(&said.answers);
        let open: Vec<String> = book.asks.iter().map(ask_id).collect();
        // What was put aside and is not asked any more is forgotten.
        said.later.retain(|x| open.contains(x));
        let ask = book.asks.iter().find(|a| ask_id(a) == id);
        let ask = ask.ok_or_else(No::not_here)?;
        let yes = new.answer == "yes";
        match (ask, new.answer.as_str()) {
            (Ask::Orders { .. }, "later") => {
                if !said.later.iter().any(|x| x == id) {
                    said.later.push(id.into());
                }
                self.state.same_money = said;
                return Ok(Both::new(
                    "Put aside. It comes back when a new file changes the days.",
                    "Disimpan dulu. Pertanyaan ini muncul lagi kalau file baru mengubah hari-harinya.",
                ));
            }
            (Ask::Orders { place, days }, "none") => {
                let place = place.to_string();
                said.answers
                    .no_orders
                    .extend(days.iter().map(|(from, to)| NoOrders {
                        place: place.clone(),
                        from: *from,
                        to: *to,
                    }));
            }
            (Ask::Refund { place, sum, line }, "yes" | "no") => said.answers.refunds.push(Taken {
                place: place.to_string(),
                sum: sum.to_string(),
                amount: line.line.amount,
                in_orders: yes,
            }),
            (
                Ask::SameMoney {
                    place,
                    first,
                    later,
                    ..
                },
                "yes" | "no",
            ) => said.answers.same.push(Same {
                place: place.to_string(),
                sources: [first.to_string(), later.to_string()],
                same: yes,
            }),
            _ => {
                return Err(No::not_accepted([
                    "Choose one of the answers of this question.",
                    "Pilih salah satu jawaban dari pertanyaan ini.",
                ]))
            }
        }
        let words = match (ask, yes) {
            (Ask::Orders { .. }, _) => (
                "Written down: no orders on those days.",
                "Dicatat: tidak ada pesanan di hari-hari itu.",
            ),
            (Ask::Refund { .. }, true) => (
                "Written down. It counts once, as your order file has it.",
                "Dicatat. Dihitung sekali, seperti di file pesanan Anda.",
            ),
            (Ask::Refund { .. }, false) => (
                "Written down. It counts under its own name.",
                "Dicatat. Dihitung dengan namanya sendiri.",
            ),
            (Ask::SameMoney { .. }, true) => {
                ("Written down. It counts once.", "Dicatat. Dihitung sekali.")
            }
            (Ask::SameMoney { .. }, false) => (
                "Written down. Both files count.",
                "Dicatat. Dua-duanya dihitung.",
            ),
        };
        self.same_money_receipt(&format!("{id}|{}", new.answer), "same_money_said", now)?;
        self.state.same_money = said;
        Ok(both(|t| pick(t, words.0, words.1).to_string()))
    }

    fn same_money_receipt(&mut self, figures: &str, action: &str, now: u64) -> Result<(), No> {
        let hash = sha256_hex(figures.as_bytes());
        let run = format!("same-money-{}", short_id(&hash, 16));
        let ledger = self.ledger.as_mut().ok_or_else(No::stopped)?;
        let body = Body::Decision(DecisionBody {
            at: wib_timestamp(now as i64),
            workspace: RECEIPTS.into(),
            run_id: run.clone(),
            agent: RECEIPTS.into(),
            conversation_id: run,
            trace_hash: hash,
            action: Some(action.into()),
            action_class: Some("money_change".into()),
            subject: None,
        });
        append_checked(ledger, &self.scanner, &body)
            .map(|_| ())
            .map_err(|e| No::stopped_by(&e))
    }
}
