//! T-DP-756 (BP-5.8.2.1): the owner says what a thing costs. The rule and the sums are in
//! [`reeve_control::book::costs`]; here are the questions, the answers and what is kept of them.
//!
//! Nothing is filled in by itself: a price on a supplier bill is offered with the bill it stands on,
//! and Rp0 is asked about once more. "I do not know" is an answer, and is never Rp0.

use crate::api::{
    CostOffer, CostRow, ErrorCode, FileRead, SayThing, ThingName, ThingQuestion, ThingRow,
    ThingState, Things as View, Tongue,
};
use crate::bills::quantity_text;
use crate::core::Core;
use crate::erase::key_of;
use crate::plan::{day_words, Both};
use crate::promises::same_words;
use crate::state::No;
use crate::words::{day as day_at, lang, pick};
use reeve_api::requests::wib_timestamp;
use reeve_control::book::costs::{
    sold, to_ask, Cost, No as Refused, Says, Sold, Thing, Things, AGAIN_SECS, WINDOW_DAYS,
};
use reeve_control::book::line::Day;
use reeve_control::book::shares::Called;
use reeve_control::cost_card::rupiah;
use reeve_control::schedule::wib_day;
use reeve_control::supplier_bill::LineKind;
use reeve_receipts::{append_checked, short_id, Body, DecisionBody};
use std::collections::BTreeSet;

/// The workspace of the receipts.
const RECEIPTS: &str = "owner-things";
/// At most so many prices of supplier bills are offered for one thing.
const OFFERS: usize = 3;

fn signed(n: i64, t: Tongue) -> String {
    let text = rupiah(n.unsigned_abs(), lang(t));
    match n < 0 {
        true => format!("-{text}"),
        false => text,
    }
}

fn text_of(says: Says, t: Tongue) -> String {
    match says {
        Says::Rupiah(n) => rupiah(n, lang(t)),
        Says::NoCostOfItsOwn => pick(t, "no cost of its own", "tidak punya modal sendiri").into(),
    }
}

fn cost_row(c: &Cost, t: Tongue) -> CostRow {
    CostRow {
        from: c.from.to_string(),
        from_text: day_words(c.from.date(), lang(t)),
        amount: match c.says {
            Says::Rupiah(n) => Some(n),
            Says::NoCostOfItsOwn => None,
        },
        text: text_of(c.says, t),
    }
}

fn refused(no: Refused) -> No {
    match no {
        Refused::NotHere => No::not_here(),
        Refused::TooLarge => No::not_accepted([
            "That is more than Reeve can count. Look at the zeros.",
            "Itu lebih besar dari yang bisa dihitung Reeve. Periksa jumlah nolnya.",
        ]),
        Refused::Same => No::not_accepted([
            "This is already the same thing.",
            "Ini sudah barang yang sama.",
        ]),
        Refused::OnlyName => No::not_accepted([
            "This thing has no other name, so there is nothing to take apart.",
            "Barang ini tidak punya nama lain, jadi tidak ada yang dipisah.",
        ]),
    }
}

/// Everything one address can stand for: a thing the owner spoke about, or one that was only sold.
struct Known<'a> {
    sold: &'a [Sold<'a>],
    things: &'a Things,
}

impl Known<'_> {
    /// The first name of the thing with this id.
    fn name(&self, id: &str) -> Option<ThingName> {
        let kept = self.things.by_id(id).map(|t| &t.names[0]);
        let kept = kept.map(|n| (n.place.as_str(), n.name.as_str()));
        let in_book = || self.sold.iter().find(|s| s.id == id).map(|s| &s.names[0]);
        let (place, name) = kept.or_else(|| in_book().map(|c| (c.place, c.name)))?;
        Some(ThingName {
            place: place.into(),
            name: name.into(),
        })
    }
}

fn called(n: &ThingName) -> Called<'_> {
    Called {
        place: &n.place,
        name: &n.name,
    }
}

/// What the owner says, when it is exactly one thing.
enum Said {
    Cost(Cost),
    Unknown,
    SameAs(String),
    Apart(ThingName),
    TakeBack(Day),
}

fn one_of(new: &SayThing, today: Day) -> Result<Said, No> {
    let first_day = || {
        let day = new.from.clone().and_then(|d| Day::try_from(d).ok());
        day.filter(|d| *d <= today).ok_or_else(|| {
            No::not_accepted([
                "Say since which day it costs that: today or a day before, written like 2027-03-17.",
                "Katakan sejak hari apa modalnya segitu: hari ini atau sebelumnya, ditulis seperti 2027-03-17.",
            ])
        })
    };
    let mut said = Vec::new();
    if let Some(n) = new.cost {
        let says = Says::Rupiah(n);
        said.push(Said::Cost(Cost {
            from: first_day()?,
            says,
        }));
    }
    if new.no_cost {
        let says = Says::NoCostOfItsOwn;
        said.push(Said::Cost(Cost {
            from: first_day()?,
            says,
        }));
    }
    if new.unknown {
        said.push(Said::Unknown);
    }
    said.extend(new.same_as.clone().map(Said::SameAs));
    said.extend(new.apart.clone().map(Said::Apart));
    if let Some(d) = &new.take_back {
        said.push(Said::TakeBack(
            Day::try_from(d.clone()).map_err(|_| No::not_here())?,
        ));
    }
    match (said.pop(), said.is_empty()) {
        (Some(one), true) => Ok(one),
        _ => Err(No::not_accepted([
            "Say one thing: what it costs, that you do not know, or that it is the same as another.",
            "Katakan satu hal: berapa modalnya, belum tahu, atau sama dengan barang lain.",
        ])),
    }
}

impl Core {
    /// `GET /things`. It changes nothing.
    pub fn things_view(&self, t: Tongue) -> Result<View, No> {
        let files = self.money_book()?;
        let book = files.book(&self.state.same_money.answers);
        let things = &self.state.things;
        let sold = sold(&book, things);
        let read = self.state.book.imports.last();
        let ask = to_ask(
            &sold,
            things,
            read.map_or(0, |k| k.at),
            self.now().unwrap_or(0),
        );
        let gone = things
            .0
            .iter()
            .filter(|k| sold.iter().all(|s| s.id != k.id));
        let end = sold.iter().map(|s| s.last).max();
        let rows = sold
            .iter()
            .map(|s| self.thing_row(Some(s), things.by_id(&s.id), &sold, t));
        Ok(View {
            revision: self.state.revision,
            questions: ask.iter().map(|s| self.thing_question(s, &sold, t)).collect(),
            things: rows
                .chain(gone.map(|k| self.thing_row(None, Some(k), &sold, t)))
                .collect(),
            file: read.map(|k| FileRead {
                read_text: day_at(k.at, t).text,
                first: k.sums.first.to_string(),
                first_text: day_words(k.sums.first.date(), lang(t)),
            }),
            sold_until: end.map(|d| d.to_string()),
            says: pick(
                t,
                "The cost is what you pay for one piece, the way it is sold in the file. What you do not know stays unknown, and is never counted as Rp0.",
                "Modal adalah yang Anda bayar untuk satu buah, seperti barang itu dijual di file. Yang belum Anda tahu tetap belum diketahui, dan tidak pernah dihitung Rp0.",
            )
            .into(),
        })
    }

    fn thing_question(&self, s: &Sold, all: &[Sold], t: Tongue) -> ThingQuestion {
        let Called { place, name } = s.names[0];
        // Two with the same words are told apart by their place.
        let twin = |o: &Sold| o.id != s.id && o.names.iter().any(|c| same_words(c.name, name));
        let name = match all.iter().any(twin) {
            true => format!("{name} ({place})"),
            false => name.to_string(),
        };
        let sales = signed(s.lately, t);
        ThingQuestion {
            id: s.id.clone(),
            words: match t {
                Tongue::En => format!("{name} sold for {sales} in the last {WINDOW_DAYS} days of your files. What does one piece cost you?"),
                Tongue::Id => format!("{name} terjual {sales} dalam {WINDOW_DAYS} hari terakhir di file Anda. Berapa modal satu buahnya?"),
            },
            first_day: s.first.to_string(),
            first_day_text: day_words(s.first.date(), lang(t)),
            offers: self.cost_offers(&s.names, t),
        }
    }

    /// Prices on supplier bills for a line with the same words: of each supplier the newest one.
    fn cost_offers(&self, names: &[Called], t: Tongue) -> Vec<CostOffer> {
        let mut bills: Vec<_> = self.state.bills.bills.iter().collect();
        bills.sort_by(|a, b| (b.bill.bill_date, &b.id).cmp(&(a.bill.bill_date, &a.id)));
        let mut suppliers = BTreeSet::new();
        let mut out = Vec::new();
        for k in bills {
            let mut lines = k.bill.lines.iter();
            let line = lines.find(|l| {
                l.kind == LineKind::Goods
                    && l.unit_price > 0
                    && names.iter().any(|n| same_words(n.name, &l.what))
            });
            let Some(line) = line else { continue };
            if out.len() == OFFERS || !suppliers.insert(&k.supplier_code) {
                continue;
            }
            let amount = line.unit_price.unsigned_abs();
            let amount_text = rupiah(amount, lang(t));
            let unit = match line.unit.is_empty() {
                true => pick(t, "piece", "buah"),
                false => &line.unit,
            };
            let on = day_words(k.bill.bill_date, lang(t));
            let many = quantity_text(line.qty_milli, &line.unit, t);
            out.push(CostOffer {
                bill: k.id.clone(),
                amount,
                words: match t {
                    Tongue::En => format!(
                        "{amount_text} for one {unit}, on the bill of {} of {on} ({many})",
                        k.bill.supplier
                    ),
                    Tongue::Id => format!(
                        "{amount_text} per {unit}, di tagihan {} tanggal {on} ({many})",
                        k.bill.supplier
                    ),
                },
                amount_text,
            });
        }
        out
    }

    fn thing_row(&self, s: Option<&Sold>, k: Option<&Thing>, all: &[Sold], t: Tongue) -> ThingRow {
        let mut names: Vec<ThingName> = Vec::new();
        let kept = k.iter().flat_map(|k| &k.names);
        let kept = kept.map(|n| (n.place.as_str(), n.name.as_str()));
        let in_book = s.iter().flat_map(|s| &s.names).map(|c| (c.place, c.name));
        for (place, name) in kept.chain(in_book) {
            if !names.iter().any(|n| n.place == place && n.name == name) {
                names.push(ThingName {
                    place: place.into(),
                    name: name.into(),
                });
            }
        }
        let id = s.map(|s| &s.id).or(k.map(|k| &k.id)).cloned();
        let id = id.unwrap_or_default();
        let last = k.and_then(|k| k.costs.last());
        let unknown = k.and_then(|k| k.unknown_at);
        let (state, text) = match (last.map(|c| c.says), unknown) {
            (Some(says), _) => {
                let none = says == Says::NoCostOfItsOwn;
                let state = if none {
                    ThingState::NoCost
                } else {
                    ThingState::Cost
                };
                (state, text_of(says, t))
            }
            (None, Some(_)) => (
                ThingState::Unknown,
                pick(t, "you do not know yet", "belum Anda tahu").into(),
            ),
            (None, None) => (
                ThingState::NotSaid,
                pick(t, "not said yet", "belum diisi").into(),
            ),
        };
        // The same words in another place are offered, never joined.
        let like = all.iter().filter(|o| {
            let same = |c: &Called| names.iter().any(|n| same_words(&n.name, c.name));
            o.id != id && o.names.iter().any(same)
        });
        let lately = s.map_or(0, |s| s.lately);
        ThingRow {
            sold: lately,
            sold_text: signed(lately, t),
            first_day: s.map(|s| s.first.to_string()),
            last_day: s.map(|s| s.last.to_string()),
            state,
            text,
            costs: k
                .iter()
                .flat_map(|k| &k.costs)
                .map(|c| cost_row(c, t))
                .collect(),
            asked_again: unknown
                .filter(|_| last.is_none())
                .map(|at| day_at(at + AGAIN_SECS, t).text),
            like: like.map(|o| o.id.clone()).collect(),
            names,
            id,
        }
    }

    /// `POST /things/{id}`: one answer of the owner about one thing.
    pub fn say_thing(&mut self, id: &str, new: &SayThing, now: u64) -> Result<Both, No> {
        self.must_be_set_up()?;
        let today = Day::new(wib_day(now).0).ok_or_else(No::stopped)?;
        let said = one_of(new, today)?;
        if new.cost == Some(0) && !new.nothing {
            let mut no = No::new(
                ErrorCode::Asked,
                [
                    "It costs you nothing? Say \"I do not know\" when you are not sure.",
                    "Modalnya memang Rp0? Pilih \"Belum tahu\" kalau belum pasti.",
                ],
                ["", ""],
            );
            no.why = Some("nothing".into());
            return Err(no);
        }
        let files = self.money_book()?;
        let mut things = self.state.things.clone();
        let (me, other) = {
            let book = files.book(&self.state.same_money.answers);
            let known = Known {
                sold: &sold(&book, &things),
                things: &things,
            };
            let other = match &said {
                Said::SameAs(id) => Some(known.name(id).ok_or_else(No::not_here)?),
                _ => None,
            };
            (known.name(id).ok_or_else(No::not_here)?, other)
        };
        let costs = things.by_id(id).is_some_and(|t| !t.costs.is_empty());
        let (action, figures, words) = match (&said, &other) {
            (Said::Cost(c), _) => {
                things.say(called(&me), *c, now).map_err(refused)?;
                let from = |t| day_words(c.from.date(), lang(t));
                let (en, id) = (from(Tongue::En), from(Tongue::Id));
                match c.says {
                    Says::Rupiah(n) => (
                        "thing_cost",
                        format!("{n}|{}", c.from),
                        Both {
                            en: format!("Written down: {} for one, since {en}. Sales before that day stay as they were.", text_of(c.says, Tongue::En)),
                            id: format!("Dicatat: {} per buah, sejak {id}. Penjualan sebelum hari itu tetap seperti semula.", text_of(c.says, Tongue::Id)),
                        },
                    ),
                    Says::NoCostOfItsOwn => (
                        "thing_no_cost",
                        format!("none|{}", c.from),
                        Both {
                            en: format!("Written down: it has no cost of its own, since {en}."),
                            id: format!("Dicatat: tidak punya modal sendiri, sejak {id}."),
                        },
                    ),
                }
            }
            (Said::Unknown, _) => {
                things.say_unknown(called(&me), now);
                let words = match costs {
                    true => Both::new(
                        "Written down. The cost you said before stays.",
                        "Dicatat. Modal yang pernah Anda isi tetap berlaku.",
                    ),
                    false => Both::new(
                        "Written down as not known. Reeve asks again in 30 days, and until then it says so.",
                        "Dicatat sebagai belum tahu. Reeve bertanya lagi 30 hari lagi, dan sampai itu menyebutnya belum tahu.",
                    ),
                };
                ("thing_unknown", String::new(), words)
            }
            (Said::SameAs(_), other) => {
                let other = other.as_ref().ok_or_else(No::not_here)?;
                things
                    .join(called(&me), called(other), now)
                    .map_err(refused)?;
                (
                    "things_joined",
                    self.thing_code(&other.place, &other.name),
                    Both::new(
                        "From now on they count as one thing. You can take them apart again.",
                        "Mulai sekarang dihitung sebagai satu barang. Anda bisa memisahkannya lagi.",
                    ),
                )
            }
            (Said::Apart(name), _) => {
                things.apart(id, called(name), now).map_err(refused)?;
                (
                    "things_apart",
                    self.thing_code(&name.place, &name.name),
                    Both::new(
                        "They are two things again, each with the cost it had.",
                        "Sekarang dua barang lagi, masing-masing dengan modalnya semula.",
                    ),
                )
            }
            (Said::TakeBack(day), _) => {
                things.take_back(id, *day).map_err(refused)?;
                (
                    "thing_cost_taken_back",
                    day.to_string(),
                    Both::new("That cost is taken away.", "Modal itu dihapus."),
                )
            }
        };
        self.thing_receipt(&me, &figures, action, now)?;
        self.state.things = things;
        Ok(words)
    }

    /// The name of a thing can hold the name of a customer, so no receipt has it, and not its plain
    /// hash either, which could be guessed: it is made with the key of this Reeve.
    fn thing_code(&self, place: &str, name: &str) -> String {
        key_of(&self.state.chat_key, &format!("thing\n{place}\n{name}"))
    }

    fn thing_receipt(
        &mut self,
        of: &ThingName,
        figures: &str,
        action: &str,
        now: u64,
    ) -> Result<(), No> {
        let code = self.thing_code(&of.place, &of.name);
        let run = format!("thing-{}", short_id(&code, 16));
        let figures = format!("{code}|{action}|{figures}");
        let body = Body::Decision(DecisionBody {
            at: wib_timestamp(now as i64),
            workspace: RECEIPTS.into(),
            run_id: run.clone(),
            agent: RECEIPTS.into(),
            conversation_id: run,
            trace_hash: key_of(&self.state.chat_key, &figures),
            action: Some(action.into()),
            action_class: Some("money_change".into()),
            subject: None,
        });
        let ledger = self.ledger.as_mut().ok_or_else(No::stopped)?;
        append_checked(ledger, &self.scanner, &body)
            .map(|_| ())
            .map_err(|e| No::stopped_by(&e))
    }
}
