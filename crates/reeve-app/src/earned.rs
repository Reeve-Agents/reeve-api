//! T-DP-758 (BP-5.8.2): what is left of the sales of a month, on the screen. The rule is in
//! [`reeve_control::book::earned`]; here are the words, and the way down from a figure to its rows.
//!
//! An unknown figure is `null` and "not known yet". It is never Rp0, and a loss has the word.

use crate::api::{
    Earned as View, EarnedFrom, EarnedMark, EarnedMonth, EarnedMore, EarnedPart, EarnedPayout,
    EarnedRow, EarnedSource, Tongue,
};
use crate::book_store::Book as Files;
use crate::core::Core;
use crate::pay::{month_key, parse_month};
use crate::plan::{day_words, month_word};
use crate::state::No;
use crate::words::{lang, pick};
use reeve_control::book::ads::Month;
use reeve_control::book::earned::{
    each, earned, sum, Earned, Entry, Mark, Missing, Open, Part, Source, Sum,
};
use reeve_control::book::line::{Kind, Origin, Way};
use reeve_control::cost_card::rupiah;
use std::collections::{BTreeMap, BTreeSet};

/// The ids of what is no thing.
const REST: &str = "rest";
const ALL: &str = "all";
/// So many lines are listed for each part.
const LISTED: usize = 200;

fn signed(n: i64, t: Tongue) -> String {
    let text = rupiah(n.unsigned_abs(), lang(t));
    match n < 0 {
        true => format!("-{text}"),
        false => text,
    }
}

/// "Rp9,400", "a loss of Rp1,200", "not known yet".
fn left_text(n: Option<i64>, t: Tongue) -> String {
    match n {
        None => pick(t, "not known yet", "belum tahu").into(),
        Some(n) if n < 0 => {
            let text = rupiah(n.unsigned_abs(), lang(t));
            format!("{} {text}", pick(t, "a loss of", "rugi"))
        }
        Some(n) => rupiah(n.unsigned_abs(), lang(t)),
    }
}

fn code(part: Part) -> &'static str {
    match part {
        Part::Sales => "sales",
        Part::Refunds => "refunds",
        Part::Fees => "fees",
        Part::Shipping => "shipping",
        Part::Vouchers => "vouchers",
        Part::Tax => "tax",
        Part::Other => "other",
        Part::Difference => "difference",
        Part::Ads => "ads",
        Part::Cost => "cost",
    }
}

fn label(part: Part, t: Tongue) -> String {
    let (en, id) = match part {
        Part::Sales => ("Sold", "Terjual"),
        Part::Refunds => ("Money given back", "Uang dikembalikan"),
        Part::Fees => ("Fees of the place", "Biaya tempat jualan"),
        Part::Shipping => ("Shipping", "Ongkir"),
        Part::Vouchers => ("Vouchers", "Voucher"),
        Part::Tax => ("Tax the place took", "Pajak yang dipotong"),
        Part::Other => (
            "Other, by its name in the file",
            "Lainnya, sesuai nama di file",
        ),
        Part::Difference => (
            "Not explained by the payout",
            "Tidak cocok dengan uang cair",
        ),
        Part::Ads => ("Ads", "Iklan"),
        Part::Cost => ("What it cost you", "Modal"),
    };
    pick(t, en, id).into()
}

fn month_of(m: Month, t: Tongue) -> EarnedMonth {
    EarnedMonth {
        month: month_key(m.year, m.month),
        text: format!("{} {}", month_word(m.month, lang(t)), m.year),
    }
}

/// Why the figure is not sure, in sentences.
fn notes(of: &[&Earned], s: &Sum, t: Tongue) -> Vec<String> {
    let mut out = Vec::new();
    let missing: BTreeSet<Missing> = of.iter().flat_map(|e| e.missing.iter().copied()).collect();
    for m in missing {
        let words = match m {
            Missing::Cost => pick(t, "What it costs you is not said yet for some or all of these sales.", "Modal untuk sebagian atau semua penjualan ini belum diisi."),
            Missing::Pieces => pick(t, "The file does not say how many pieces were sold, so the cost cannot be counted.", "File tidak menyebut berapa buah yang terjual, jadi modalnya tidak bisa dihitung."),
            Missing::Name => pick(t, "The files do not say what was sold. The order file of the place says it.", "File yang dibaca tidak menyebut apa yang terjual. File pesanan dari tempat itu menyebutnya."),
            Missing::Orders => pick(t, "Orders of this month are missing: there are fees, and no file has all the orders they are for. Add the order file.", "Pesanan bulan ini belum lengkap: biayanya ada, tapi belum ada file dengan semua pesanannya. Tambahkan file pesanan."),
            Missing::SameMoney => pick(t, "A file of this month may tell about the same money as another one. It is not counted until you say so.", "File bulan ini mungkin bercerita soal uang yang sama dengan file lain. File ini belum dihitung sampai Anda menjawab."),
            Missing::Payout => pick(t, "The payout does not come to what its lines say.", "Uang cair tidak sama dengan jumlah baris-barisnya."),
        };
        out.push(words.to_string());
    }
    let open: BTreeSet<Open> = of.iter().flat_map(|e| e.open.iter().copied()).collect();
    for o in open {
        let words = match o {
            Open::NotPaid => pick(t, "Part of it is not paid out yet, or no file says that it was, so it can still change.", "Sebagian belum cair, atau belum ada file yang menyebutnya cair, jadi angkanya masih bisa berubah."),
            Open::NoDetails => pick(t, "Without the details of the orders: no file says what was sold, so what it cost you is not in it.", "Tanpa rincian pesanan: belum ada file yang menyebut apa yang terjual, jadi modalnya belum terhitung."),
            Open::Gap => pick(t, "On some days of this month no file has an order.", "Ada hari di bulan ini yang tidak punya pesanan di file mana pun."),
            Open::Before => pick(t, "Fees of this month may belong to orders of the month before.", "Biaya bulan ini bisa jadi milik pesanan bulan sebelumnya."),
            Open::Adjustment => pick(t, "The payout took money away under a name of its own. It may be a refund that the order file has already.", "Uang cair dipotong dengan nama tersendiri. Bisa jadi itu pengembalian yang sudah ada di file pesanan."),
            Open::SameMoney => pick(t, "Another file of this place may tell about the same money. It is not counted until you say so.", "File lain dari tempat ini mungkin bercerita soal uang yang sama. File itu belum dihitung sampai Anda menjawab."),
        };
        out.push(words.to_string());
    }
    let mut late: BTreeMap<_, u64> = BTreeMap::new();
    for (day, n) in of.iter().flat_map(|e| &e.late) {
        *late.entry(*day).or_default() += n;
    }
    for (day, n) in late {
        let (day, n) = (day_words(day.date(), lang(t)), rupiah(n, lang(t)));
        out.push(match t {
            Tongue::En => format!(
                "A refund of {n} on {day}, after the payout, changed this month afterwards."
            ),
            Tongue::Id => format!(
                "Pengembalian {n} pada {day}, setelah uangnya cair, mengubah angka bulan ini."
            ),
        });
    }
    if s.before_ads {
        out.push(
            pick(
                t,
                "Before ads: what you spent on ads is not known for the whole month.",
                "Sebelum iklan: biaya iklan belum diketahui untuk sebulan penuh.",
            )
            .into(),
        );
    }
    out
}

/// One figure, for one thing or for several together.
fn row(id: String, name: String, pieces: Option<u64>, of: &[&Earned], t: Tongue) -> EarnedRow {
    let s = sum(of.iter().copied());
    let one = s.left.zip(pieces).and_then(|(n, of)| each(n, of));
    let (mark, mark_text) = match s.mark {
        Mark::Sure => (EarnedMark::Sure, pick(t, "Sure", "Pasti")),
        Mark::Provisional => (
            EarnedMark::Provisional,
            pick(t, "Can still change", "Sementara"),
        ),
        Mark::Unknown => (EarnedMark::Unknown, pick(t, "Not known", "Belum tahu")),
    };
    // Several things have no "one piece".
    let each_text = match id == ALL {
        true => String::new(),
        false => left_text(one, t),
    };
    let parts = s.parts.iter().map(|(part, n)| EarnedPart {
        part: code(*part).into(),
        label: label(*part, t),
        amount: *n,
        text: signed(*n, t),
    });
    EarnedRow {
        id,
        name,
        pieces,
        left: s.left,
        text: left_text(s.left, t),
        each: one,
        each_text,
        loss: s.left.is_some_and(|n| n < 0),
        mark,
        mark_text: mark_text.into(),
        before_ads: s.before_ads,
        notes: notes(of, &s, t),
        parts: parts.collect(),
    }
}

fn row_of(e: &Earned, name: Option<&str>, t: Tongue) -> EarnedRow {
    let id = e.thing.clone().unwrap_or_else(|| REST.into());
    let first = e.names.iter().next().map(|n| n.name);
    let none = pick(
        t,
        "Without a product in the files",
        "Tanpa nama barang di file",
    );
    let name = name.or(first).unwrap_or(none).to_string();
    let pieces = e.pieces.filter(|n| *n > 0);
    row(id, name, pieces, &[e], t)
}

fn total(all: &[Earned], month: &EarnedMonth, t: Tongue) -> EarnedRow {
    let of: Vec<&Earned> = all.iter().collect();
    row(ALL.into(), month.text.clone(), None, &of, t)
}

fn payout(all: &[Earned], t: Tongue) -> EarnedPayout {
    let entries = all.iter().flat_map(|e| &e.entries);
    let mut off = entries.filter(|x| x.part == Part::Difference).peekable();
    let matches = off.peek().is_none();
    let off: i64 = off.map(amount_of).sum();
    let open = all.iter().any(|e| e.open.contains(&Open::NotPaid));
    let words = match (matches, open) {
        (true, false) => pick(
            t,
            "Matches the payouts: yes, to the rupiah.",
            "Cocok dengan uang cair: ya, sampai rupiahnya.",
        )
        .into(),
        (true, true) => pick(
            t,
            "What was paid out matches to the rupiah. Some of it is not paid out yet.",
            "Yang sudah cair cocok sampai rupiahnya. Sebagian belum cair.",
        )
        .into(),
        (false, _) => format!(
            "{} {}.",
            pick(
                t,
                "Does not match the payouts. Not explained:",
                "Tidak cocok dengan uang cair. Yang tidak jelas:"
            ),
            signed(off, t)
        ),
    };
    EarnedPayout {
        matches,
        off,
        words,
    }
}

fn amount_of(x: &Entry) -> i64 {
    match x.way {
        Way::In => x.amount as i64,
        Way::Out => -(x.amount as i64),
    }
}

fn source(x: &Entry, files: &Files, t: Tongue) -> EarnedSource {
    let money = |n: u64| rupiah(n, lang(t));
    let (file, cell, rule, words) = match x.source {
        Source::Line(c) => {
            let l = c.line;
            let day = day_words(l.day.date(), lang(t));
            let mut words = day;
            if let Some(order) = &l.order {
                words += &format!(", {} {order}", pick(t, "order", "pesanan"));
            }
            if let Some(name) = l.name.as_ref().or(l.thing.as_ref()) {
                words += &format!(", {name}");
            }
            if matches!(l.kind, Kind::Difference | Kind::DifferenceMore) {
                words += pick(
                    t,
                    ", the payout against its lines",
                    ", uang cair dibanding baris-barisnya",
                );
            }
            let part = x.amount != l.amount;
            if part {
                let whole = money(l.amount);
                words += &match t {
                    Tongue::En => format!(", the share of {whole} by sales"),
                    Tongue::Id => format!(", bagian dari {whole} menurut penjualan"),
                };
            }
            let (cell, rule) = match &l.origin {
                Origin::Cell(at) => (at.clone(), part.then(|| "share".to_string())),
                Origin::Rule { name, cells } => (cells.join(", "), Some(name.clone())),
            };
            (files.ids.get(c.import).cloned(), Some(cell), rule, words)
        }
        Source::Cost {
            sale,
            pieces,
            each,
            since,
        } => {
            let (each, since) = (money(each), day_words(since.date(), lang(t)));
            let day = day_words(sale.line.day.date(), lang(t));
            let words = match t {
                Tongue::En => {
                    format!("{day}: {pieces} times {each}, the cost you wrote since {since}")
                }
                Tongue::Id => {
                    format!("{day}: {pieces} kali {each}, modal yang Anda isi sejak {since}")
                }
            };
            let cell = match &sale.line.origin {
                Origin::Cell(at) => Some(at.clone()),
                Origin::Rule { .. } => None,
            };
            (
                files.ids.get(sale.import).cloned(),
                cell,
                Some("cost".into()),
                words,
            )
        }
        Source::Ads {
            place,
            month,
            whole,
        } => {
            let (whole, month) = (money(whole), month_of(month, t).text);
            let words = match t {
                Tongue::En => {
                    format!("{whole} for ads of {place} in {month}, as you wrote, divided by sales")
                }
                Tongue::Id => format!(
                    "Iklan {place} {whole} bulan {month} yang Anda isi, dibagi menurut penjualan"
                ),
            };
            (None, None, Some("spread".into()), words)
        }
    };
    let amount = amount_of(x);
    EarnedSource {
        part: code(x.part).into(),
        amount,
        text: signed(amount, t),
        words,
        file,
        cell,
        rule,
    }
}

impl Core {
    /// The first name the owner knows a thing by.
    fn name_of_thing(&self, e: &Earned) -> Option<&str> {
        let kept = self.state.things.by_id(e.thing.as_deref()?)?;
        Some(&kept.names[0].name)
    }

    /// `GET /earned` and `GET /earned/{month}`. It changes nothing.
    pub fn earned_view(&self, month: Option<&str>, t: Tongue) -> Result<View, No> {
        let files = self.money_book()?;
        let book = files.book(&self.state.same_money.answers);
        let all = earned(&book, &self.state.things, &self.state.ads);
        let shown = match month {
            Some(m) => Some(asked(m)?),
            // The newest month with a sale: a fee alone is no month to look at first.
            None => {
                let sold =
                    |of: &[Earned]| of.iter().any(|e| sum([e]).parts.contains_key(&Part::Sales));
                let newest = all.iter().rfind(|(_, of)| sold(of));
                newest.or(all.iter().next_back()).map(|(m, _)| *m)
            }
        };
        let of = shown.map(|m| all.get(&m).ok_or_else(No::not_here));
        let of: Option<&Vec<Earned>> = of.transpose()?;
        let month = shown.map(|m| month_of(m, t));
        let rows = of.into_iter().flatten();
        Ok(View {
            revision: self.state.revision,
            months: all.keys().rev().map(|m| month_of(*m, t)).collect(),
            things: rows.map(|e| row_of(e, self.name_of_thing(e), t)).collect(),
            total: of.zip(month.as_ref()).map(|(of, m)| total(of, m, t)),
            payout: of.map(|of| payout(of, t)),
            month,
            says: pick(
                t,
                "What is left after everything that Reeve knows of: fees, refunds, shipping, tax the place took, ads and what it cost you. It is not a tax figure. An order counts in the month in which it was sold.",
                "Sisa setelah semua yang Reeve tahu: biaya, pengembalian, ongkir, pajak yang dipotong, iklan, dan modal. Ini bukan angka pajak. Pesanan dihitung di bulan terjualnya.",
            )
            .into(),
        })
    }

    /// `GET /earned/{month}/{id}`: what is behind a figure.
    pub fn earned_from(&self, month: &str, id: &str, t: Tongue) -> Result<EarnedFrom, No> {
        let files = self.money_book()?;
        let book = files.book(&self.state.same_money.answers);
        let all = earned(&book, &self.state.things, &self.state.ads);
        let key = asked(month)?;
        let of = all.get(&key).ok_or_else(No::not_here)?;
        let month = month_of(key, t);
        let mine = |e: &&Earned| match id {
            ALL => true,
            REST => e.thing.is_none(),
            _ => e.thing.as_deref() == Some(id),
        };
        let mine: Vec<&Earned> = of.iter().filter(mine).collect();
        let row = match (id, mine.first()) {
            (ALL, _) => total(of, &month, t),
            (_, Some(e)) => row_of(e, self.name_of_thing(e), t),
            _ => return Err(No::not_here()),
        };
        let mut parts: BTreeMap<Part, Vec<&Entry>> = BTreeMap::new();
        for x in mine.iter().flat_map(|e| &e.entries) {
            parts.entry(x.part).or_default().push(x);
        }
        let (mut sources, mut more) = (Vec::new(), Vec::new());
        for (part, mut of) in parts {
            of.sort_by_key(|x| match x.source {
                Source::Line(c) | Source::Cost { sale: c, .. } => {
                    (std::cmp::Reverse(Some(c.line.day)), c.import, c.row)
                }
                Source::Ads { .. } => (std::cmp::Reverse(None), 0, 0),
            });
            let rest = of.split_off(of.len().min(LISTED));
            sources.extend(of.into_iter().map(|x| source(x, &files, t)));
            if !rest.is_empty() {
                let amount: i64 = rest.iter().map(|x| amount_of(x)).sum();
                more.push(EarnedMore {
                    part: code(part).into(),
                    count: rest.len() as u64,
                    amount,
                    text: signed(amount, t),
                });
            }
        }
        Ok(EarnedFrom {
            revision: self.state.revision,
            month,
            row,
            sources,
            more,
        })
    }
}

fn asked(month: &str) -> Result<Month, No> {
    let (year, month) = parse_month(month)?;
    Ok(Month { year, month })
}
