//! What the owner answered before, and what the business says about itself (KEP-30; T-CN-954,
//! T-DP-957).
//!
//! An answer in the owner's own words is kept with its question, without who asked. When the same
//! question comes again, that answer is the first button on the card. "The same" is strict: the
//! same words that matter, in any order. One word more, such as "not", a day, or an order to Reeve,
//! and it is another question.
//!
//! An answer that says something from the facts, or an amount, is only right as long as that is so.
//! That is looked at each time it could be used, by comparing, so it does not matter how or when
//! something changed: an answer that is not right any more is not offered until the owner has looked.

use crate::api::{
    AddFact, AnswerClass, AnswerState, Answers, ChangeAnswer, ChangeClass, ChangeFact, ClassAction,
    Decide, Decision, DecisionKind, Draft, Fact as Line, Field, KnownFact, SavedAnswer, Tongue,
};
use crate::core::{Core, ANSWER_SECS};
use crate::decide::{choices, with_label};
use crate::leaving::Over;
use crate::parts::OWNER;
use crate::plan::Both;
use crate::plan_check::SUITE;
use crate::reopen::{Reply, REPLY};
use crate::state::{Closed, No, Trusted};
use crate::trust::{earns, Earner, Who, BY_ITSELF, CLASS};
use crate::words::{lang, moment, pick};
use reeve_api::requests::wib_timestamp;
use reeve_control::dispatch::MOCK_CHANNEL;
use reeve_control::limits::Level;
use reeve_control::outbox::{class_name, Ended, IdempotencyKey, ItemStatus, KeyParts, OutboxItem};
use reeve_control::outbox_gate::{Answer, PendingApproval, Submit};
use reeve_control::owner_question::question_id;
use reeve_control::reply_routing::{
    route_text, BusinessMemory, OwnerReason, ReplyPolicy, ReplyStanding, Route,
};
use reeve_control::schedule::wib_day;
use reeve_control::workflow_scope::{ApprovedScope, ScopeLimits};
use reeve_receipts::{append_checked, sha256_hex, short_id, Body, DecisionBody};
use reeve_verify::figures::{figures_in, Kind as FigureKind};
use reeve_verify::ledger_bridge::{append_audit, AuditResult};
use reeve_verify::sanitize::tag_untrusted;
use reeve_verify::validator::{passes, rupiah_in, Facts};
use reeve_verify::{verify_version_audit, Gate, Lang};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const DAY: u64 = 86_400;
/// More than this and the one that was given least makes room.
const MOST_ANSWERS: usize = 200;
const MOST_FACTS: usize = 100;
const LONGEST_QUESTION: usize = 300;
const LONGEST_ANSWER: usize = 600;

/// What a question is about. Trust is earned for each kind on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    Hours,
    Place,
    Facilities,
    Availability,
    Price,
    Bill,
    Other,
}

const CLASSES: [Class; 7] = [
    Class::Hours,
    Class::Place,
    Class::Facilities,
    Class::Availability,
    Class::Price,
    Class::Bill,
    Class::Other,
];

impl Class {
    pub(crate) fn id(self) -> &'static str {
        match self {
            Class::Hours => "hours",
            Class::Place => "place",
            Class::Facilities => "facilities",
            Class::Availability => "availability",
            Class::Price => "price",
            Class::Bill => "bill",
            Class::Other => "other",
        }
    }

    /// The kinds Reeve may answer by itself one day. Money never, and what it cannot place neither.
    pub(crate) fn rising() -> impl Iterator<Item = Class> {
        CLASSES.into_iter().filter(|c| c.rises())
    }

    fn rises(self) -> bool {
        !matches!(self, Class::Price | Class::Bill | Class::Other)
    }

    /// The name of this kind in the receipts, the scope and the outbox.
    pub(crate) fn workflow(self) -> String {
        format!("answers-{}", self.id())
    }

    pub(crate) fn of_workflow(id: &str) -> Option<Class> {
        CLASSES.into_iter().find(|c| c.workflow() == id)
    }

    pub(crate) fn of_id(id: &str) -> Option<Class> {
        CLASSES.into_iter().find(|c| c.id() == id)
    }

    /// What the owner says yes to: this kind, in this language, by the rules of [`fit_to_go`]. The
    /// answers themselves are not in it, because each had the owner's yes when it was written. By
    /// another way to the customers it is another version (T-WF-961).
    pub(crate) fn version(self, language: Tongue, channel: &str) -> String {
        // Raise the number when [`fit_to_go`] changes, so that the kind is looked at again.
        let mut what = format!("answers 2\n{}\n{}", self.id(), pick(language, "en", "id"));
        if channel != MOCK_CHANNEL {
            what += &format!("\n{channel}");
        }
        sha256_hex(what.as_bytes())
    }

    pub(crate) fn name(self) -> Both {
        let (en, id) = match self {
            Class::Hours => ("Opening hours", "Jam buka"),
            Class::Place => ("Address", "Alamat"),
            Class::Facilities => ("Facilities", "Fasilitas"),
            Class::Availability => ("What is available", "Yang tersedia"),
            Class::Price => ("Prices", "Harga"),
            Class::Bill => ("Bills and payments", "Tagihan dan pembayaran"),
            Class::Other => ("Other questions", "Pertanyaan lain"),
        };
        Both::new(en, id)
    }

    fn words(self) -> &'static [&'static str] {
        match self {
            Class::Hours => &[
                "open",
                "opening",
                "close",
                "closed",
                "closing",
                "hours",
                "buka",
                "tutup",
                "jam",
                "operasional",
            ],
            Class::Place => &[
                "where",
                "address",
                "location",
                "located",
                "map",
                "maps",
                "mana",
                "dimana",
                "alamat",
                "alamatnya",
                "lokasi",
                "lokasinya",
                "letak",
                "letaknya",
                "peta",
            ],
            Class::Facilities => &[
                "wifi",
                "parking",
                "park",
                "laundry",
                "kitchen",
                "bathroom",
                "ac",
                "facility",
                "facilities",
                "pets",
                "parkir",
                "parkiran",
                "dapur",
                "mandi",
                "fasilitas",
                "fasilitasnya",
                "hewan",
                "cuci",
            ],
            Class::Availability => &[
                "available",
                "vacant",
                "vacancy",
                "stock",
                "ready",
                "left",
                "kosong",
                "tersedia",
                "stok",
                "sisa",
            ],
            Class::Price => &[
                "price",
                "prices",
                "cost",
                "costs",
                "much",
                "fee",
                "rate",
                "discount",
                "cheaper",
                "harga",
                "harganya",
                "berapaan",
                "tarif",
                "biaya",
                "biayanya",
                "ongkir",
                "diskon",
                "murah",
                "nego",
                "rp",
                "rupiah",
                "free",
                "gratis",
                "charge",
                "charges",
                "expensive",
                "mahal",
                "promo",
                "idr",
                "dollar",
                "dollars",
                "perak",
                "ribu",
                "rb",
                "ribuan",
                "seribu",
                "juta",
                "jt",
                "jutaan",
                "sejuta",
                "thousand",
                "thousands",
                "million",
                "millions",
            ],
            Class::Bill => &[
                "bill",
                "invoice",
                "pay",
                "paid",
                "payment",
                "due",
                "owe",
                "deposit",
                "transfer",
                "tagihan",
                "bayar",
                "dibayar",
                "pembayaran",
                "lunas",
                "tempo",
                "denda",
                "cicil",
                "rekening",
                "dp",
                "half",
                "setengah",
                "separuh",
                "installment",
                "installments",
                "cicilan",
                "credit",
                "kredit",
                "cash",
                "tunai",
                "qris",
                "utang",
                "hutang",
            ],
            Class::Other => &[],
        }
    }

    /// Money wins over everything. Words of two kinds, or of none, are nothing Reeve can place.
    pub(crate) fn of(question: &str) -> Class {
        let words: BTreeSet<String> = all_words(question).into_iter().collect();
        let says = |c: Class| c.words().iter().any(|w| words.contains(*w));
        for money in [Class::Bill, Class::Price] {
            if says(money) {
                return money;
            }
        }
        // An amount in any spelling, in words, in another currency, or a percent is a question about a
        // price; a plain number is not.
        if figures_in(question).iter().any(|f| {
            matches!(
                f.kind,
                FigureKind::Money | FigureKind::Currency | FigureKind::Percent
            )
        }) || !rupiah_in(question).is_empty()
        {
            return Class::Price;
        }
        let mut fits = CLASSES.into_iter().filter(|c| says(*c));
        match (fits.next(), fits.next()) {
            (Some(one), None) => one,
            _ => Class::Other,
        }
    }
}

/// What the owner answered to one question.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Saved {
    pub id: String,
    pub class: Class,
    /// The words that matter, so that the same question is found again.
    pub words: BTreeSet<String>,
    pub question: String,
    /// The customers who asked it (their codes), so that an erase of one of them finds what was
    /// made from their words (T-PL-969).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub asked_by: BTreeSet<String>,
    /// The owner's words, without the label.
    pub answer: String,
    pub given: u32,
    /// The facts in it, as they were when the owner wrote or looked at it.
    pub says: Vec<KeptFact>,
    /// The card about it, once something in it changed.
    pub look: Option<Look>,
}

/// One thing the business says about itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeptFact {
    pub id: String,
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Look {
    /// Since when the card is open, or when it comes back.
    pub at: u64,
    pub open: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct AnswerBook {
    pub answers: Vec<Saved>,
    pub facts: Vec<KeptFact>,
    /// How many ids were given, so that none is given twice.
    pub answer_ids: u32,
    pub fact_ids: u32,
    /// What helps to count, for each kind on its own.
    pub trust: BTreeMap<Class, Trusted>,
    /// The questions that opened again, with the owner's words for them when those are not among the
    /// answers ([`crate::reopen`]). Only while they are open.
    pub reopened: BTreeMap<String, Option<Saved>>,
}

/// A time to come or a promise. An answer with one of these never goes out by itself.
const LATER: &str = "back tomorrow today tonight soon later next yesterday promise promised \
    guarantee guaranteed sure besok lusa kemarin nanti segera janji pasti jamin dijamin garansi \
    will shall akan ll gonna tmr tmrw bsk included termasuk week weeks month months year bulan \
    tahun monday tuesday wednesday thursday friday saturday sunday senin selasa rabu kamis jumat \
    sabtu minggu january february march april may june july august september october november \
    december januari februari maret mei juni juli agustus oktober desember refund kembali";

/// A figure in words. Like one in digits, it goes by itself only when a fact says it.
const FIGURES: &str = "two three four five six seven eight nine ten eleven twelve twenty thirty \
    forty fifty hundred hundreds dua tiga empat lima enam tujuh delapan sembilan sepuluh sebelas \
    belas puluh ratus ratusan seratus";

/// Why an answer never goes by itself, however often the owner gave it. Such an answer is not
/// counted and no offer is made for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Alone {
    Money,
    Later,
    Figure,
    Own,
    Name,
}

impl Alone {
    pub(crate) fn words(self) -> (&'static str, &'static str) {
        match self {
            Alone::Money => (
                "Always asks: it names money",
                "Selalu bertanya: menyebut uang",
            ),
            Alone::Later => (
                "Always asks: it names a time or a promise",
                "Selalu bertanya: menyebut waktu atau janji",
            ),
            Alone::Figure => (
                "Always asks: it names a number that is not in your facts",
                "Selalu bertanya: menyebut angka yang tidak ada di fakta Anda",
            ),
            Alone::Own => (
                "Always asks: the question is about their own things",
                "Selalu bertanya: pertanyaannya tentang urusan mereka sendiri",
            ),
            Alone::Name => (
                "Always asks: it names somebody on your lists",
                "Selalu bertanya: menyebut orang di daftar Anda",
            ),
        }
    }
}

/// The answer without what the facts say.
fn outside(answer: &str, says: &[KeptFact]) -> String {
    says.iter().fold(answer.to_string(), |text, fact| {
        put_in(&text, &fact.value, " ")
    })
}

/// What this question and answer hold that never goes by itself. What the facts say is theirs: the
/// rest may not name a figure, a time or a promise, and no part of it money.
pub(crate) fn never_alone(question: &str, answer: &str, says: &[KeptFact]) -> Option<Alone> {
    let money = |w: &String| {
        [Class::Price, Class::Bill]
            .iter()
            .any(|c| c.words().contains(&w.as_str()))
            || written_as_money(w)
    };
    if !amounts_in(answer).is_empty() || all_words(answer).iter().any(money) {
        return Some(Alone::Money);
    }
    let rest = all_words(&outside(answer, says));
    let listed = |list: &str, w: &String| list.split_whitespace().any(|n| n == w);
    if rest.iter().any(|w| listed(LATER, w)) {
        return Some(Alone::Later);
    }
    if rest
        .iter()
        .any(|w| w.chars().any(char::is_numeric) || listed(FIGURES, w))
    {
        return Some(Alone::Figure);
    }
    about_their_own(question).then_some(Alone::Own)
}

/// Whether this answer may go to this question by itself. The same question, one of a kind that may
/// rise, and nothing in the answer but words and facts that are still so. Asked for each message,
/// and checked with planted mistakes ([`crate::answer_check`]) before a kind can earn anything.
pub(crate) fn fit_to_go(class: Class, question: &str, a: &Saved, book: &AnswerBook) -> bool {
    let kind = class.rises() && a.class == class && Class::of(question) == class;
    let same = is_common(question) && words_that_matter(question) == a.words;
    kind && same
        && book.changed(a).is_empty()
        && never_alone(question, &a.answer, &a.says).is_none()
}

fn all_words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// Words that never change what is asked. Everything else counts: "not", every day and number, and
/// "morning" and "night" too.
const SMALL: &str = "halo hallo hai hi hello hey assalamualaikum permisi excuse sorry maaf tolong \
    please mohon thanks thank terima kasih makasih kak kakak pak bapak bu ibu mas mbak mba min \
    admin gan sis bro bang ya yah dong sih kah nih deh kok lah a an the is are do does you your i \
    me we my our to of at in on for and there it mau tanya nanya ask want would like know apa \
    apakah itu ini di yang kalau saya aku";

/// "Good morning" says nothing about the question; "open in the morning?" does.
const GREETINGS: [&str; 7] = [
    "selamat pagi",
    "selamat siang",
    "selamat sore",
    "selamat malam",
    "good morning",
    "good afternoon",
    "good evening",
];

pub(crate) fn words_that_matter(text: &str) -> BTreeSet<String> {
    let text = format!(" {} ", all_words(text).join(" "));
    let text = GREETINGS.iter().fold(text, |text, greeting| {
        text.replace(&format!(" {greeting} "), " ")
    });
    text.split_whitespace()
        .filter(|w| !SMALL.split_whitespace().any(|s| s == *w))
        .map(str::to_string)
        .collect()
}

/// "Rp5", "5k", "20rb", "2jt", and thousands: "5000", and the "000" of "5.000".
fn written_as_money(word: &str) -> bool {
    let digits = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit());
    word.ends_with("000")
        || word.strip_prefix("rp").is_some_and(digits)
        || ["k", "rb", "jt"]
            .iter()
            .any(|unit| word.strip_suffix(unit).is_some_and(digits))
}

/// "Is my order ready?" and "pesanan saya sudah ready?" are about their own things. What was true
/// for one customer is not true for the next, so no answer to it goes by itself.
fn about_their_own(question: &str) -> bool {
    let text = format!(" {} ", all_words(question).join(" "));
    let text = GREETINGS.iter().fold(text, |text, greeting| {
        text.replace(&format!(" {greeting} "), " ")
    });
    let words: Vec<&str> = text.split_whitespace().collect();
    let small = |w: &str| SMALL.split_whitespace().any(|s| s == w);
    words.iter().enumerate().any(|(n, w)| match *w {
        "my" | "mine" => true,
        // "Saya mau tanya" is politeness; "pesanan saya" is their order.
        "saya" | "aku" | "gue" => n > 0 && !small(words[n - 1]),
        _ => false,
    })
}

/// A question another answer may be used for: one question, no order, no complaint, no refund.
pub(crate) fn is_common(text: &str) -> bool {
    let route = route_text(
        &BusinessMemory::new(Vec::new()),
        ReplyPolicy::DEFAULT,
        &ReplyStanding::none(),
        text,
        false,
        Lang::English,
    );
    let plain = matches!(
        route,
        Route::ToOwner {
            reason: OwnerReason::NoMatch,
            ..
        }
    );
    // Text that gives orders to Reeve stays a question for the owner, whatever else is in it.
    plain
        && !tag_untrusted(text).is_flagged()
        && text.chars().count() <= LONGEST_QUESTION
        && !text.contains('\n')
}

/// Where a value stands in a text, as a whole: "08:00" is not in "108:00" or in "08:001".
fn places_of(text: &str, value: &str) -> Vec<(usize, usize)> {
    let low = |c: char| c.to_lowercase().next().unwrap_or(c);
    let text: Vec<(usize, char)> = text.char_indices().map(|(i, c)| (i, low(c))).collect();
    let value: Vec<char> = value.trim().chars().map(low).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while !value.is_empty() && i + value.len() <= text.len() {
        let end = i + value.len();
        let same = text[i..end].iter().map(|(_, c)| c).eq(value.iter());
        if same && !joined(&text, i, end) {
            let last = text[end - 1];
            out.push((text[i].0, last.0 + last.1.len_utf8()));
            i = end;
        } else {
            i += 1;
        }
    }
    out
}

/// The part from `from` to `to` goes on to the left or right, as in a longer word or number.
fn joined(text: &[(usize, char)], from: usize, to: usize) -> bool {
    let at = |i: usize| text.get(i).map(|(_, c)| *c);
    let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
    let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    let mark = |c: Option<char>| matches!(c, Some('.' | ',' | ':' | '-' | '/'));
    let before = from.checked_sub(1).and_then(at);
    let before2 = from.checked_sub(2).and_then(at);
    let (first, last) = (at(from), at(to - 1));
    (word(before) && word(first))
        || (word(at(to)) && word(last))
        || (digit(first) && mark(before) && digit(before2))
        || (digit(last) && mark(at(to)) && digit(at(to + 1)))
}

fn put_in(text: &str, old: &str, new: &str) -> String {
    let mut out = String::new();
    let mut from = 0;
    for (a, b) in places_of(text, old) {
        out.push_str(&text[from..a]);
        out.push_str(new);
        from = b;
    }
    out.push_str(&text[from..]);
    out
}

fn amounts_in(text: &str) -> BTreeSet<i64> {
    rupiah_in(text).into_iter().map(|a| a as i64).collect()
}

fn look_id(a: &Saved, look: &Look) -> String {
    format!("answer-{}-{}", a.id, look.at)
}

fn look_question(a: &Saved) -> Both {
    Both {
        en: format!(
            "Something in your answer to \"{}\" changed. Is it still right?",
            a.question
        ),
        id: format!(
            "Ada yang berubah di jawaban Anda untuk \"{}\". Apakah masih benar?",
            a.question
        ),
    }
}

impl AnswerBook {
    /// What in this answer is not so any more: the fact as it was, and as it is now.
    fn changed<'a>(&'a self, a: &'a Saved) -> Vec<(&'a KeptFact, Option<&'a KeptFact>)> {
        a.says
            .iter()
            .map(|said| (said, self.facts.iter().find(|f| f.id == said.id)))
            .filter(|(said, now)| now.is_none_or(|f| f.value != said.value))
            .collect()
    }

    pub(crate) fn facts_in(&self, answer: &str) -> Vec<KeptFact> {
        let all = self.facts.iter();
        all.filter(|f| !places_of(answer, &f.value).is_empty())
            .cloned()
            .collect()
    }

    /// The same answer with what is so now. `None`: there is no safe way to write it.
    pub(crate) fn rewritten(&self, a: &Saved) -> Option<String> {
        let changed = self.changed(a);
        if changed.is_empty() {
            return None;
        }
        let mut text = a.answer.clone();
        for (said, now) in &changed {
            let now = now.as_ref()?;
            // Two facts with one old value: nobody can tell which of them is meant.
            if changed
                .iter()
                .filter(|(s, _)| s.value == said.value)
                .count()
                > 1
            {
                return None;
            }
            text = put_in(&text, &said.value, &now.value);
        }
        (text != a.answer).then_some(text)
    }
}

impl Core {
    fn answer_receipt(&mut self, id: &str, text: &str, action: &str, now: u64) -> Result<(), No> {
        let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
        let body = Body::Decision(DecisionBody {
            at: wib_timestamp(now as i64),
            workspace: "answers".into(),
            run_id: id.into(),
            agent: "answers".into(),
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

    // ---- is it right ----

    /// The amounts Reeve knows: in the facts and on the people list.
    fn known_amounts(&self) -> BTreeSet<i64> {
        let facts = self.state.answers.facts.iter();
        let people = self.state.people.iter();
        facts
            .flat_map(|f| amounts_in(&f.value))
            .chain(people.filter_map(|p| i64::try_from(p.amount).ok()))
            .collect()
    }

    /// Something in it changed since the owner wrote or looked at it.
    pub(crate) fn outdated(&self, a: &Saved) -> bool {
        !self.state.answers.changed(a).is_empty()
            || !amounts_in(&a.answer).is_subset(&self.known_amounts())
    }

    /// The figures a text to this customer may name: their own amount, and what the facts say.
    pub(crate) fn reply_facts(&self, amount: Option<u64>) -> Facts {
        let own = amount.and_then(|a| i64::try_from(a).ok());
        let facts = self.state.answers.facts.iter();
        Facts {
            prices: facts
                .flat_map(|f| amounts_in(&f.value))
                .chain(own)
                .collect::<BTreeSet<i64>>()
                .into_iter()
                .collect(),
            max_length: 1_000,
            ..Facts::default()
        }
    }

    /// The answer the owner gave to this question before, also when it is not right any more.
    pub(crate) fn same_question(&self, question: &str) -> Option<&Saved> {
        if !is_common(question) {
            return None;
        }
        let words = words_that_matter(question);
        let mut all = self.state.answers.answers.iter();
        all.find(|a| !words.is_empty() && a.words == words)
    }

    /// The answer the owner gave to this question before, when it may be offered to this customer.
    pub(crate) fn answer_from_before(&self, question: &str, facts: &Facts) -> Option<&Saved> {
        let one = self.same_question(question)?;
        (!self.outdated(one) && passes(&with_label(&one.answer, self.language()), facts))
            .then_some(one)
    }

    // ---- keeping ----

    /// Keeps what the owner just answered in own words. Nothing about the customer goes with it: a
    /// question or answer with a name in it is not kept at all.
    pub(crate) fn keep_answer(
        &mut self,
        question: &str,
        asked_by: &str,
        answer: &str,
        now: u64,
    ) -> Result<(), No> {
        let words = words_that_matter(question);
        let names = |t: &str| !self.scanner.scan_str(t).is_empty();
        if words.is_empty() || !is_common(question) || names(question) || names(answer) {
            return Ok(());
        }
        if answer.chars().count() > LONGEST_ANSWER {
            return Ok(());
        }
        let says = self.state.answers.facts_in(answer);
        let book = &mut self.state.answers;
        if let Some(a) = book.answers.iter_mut().find(|a| a.words == words) {
            a.asked_by.insert(asked_by.to_string());
            if a.answer == answer {
                a.given += 1;
            } else {
                (a.answer, a.given) = (answer.to_string(), 1);
            }
            (a.says, a.look) = (says, None);
            let id = a.id.clone();
            return self.answer_receipt(&id, answer, "answer_saved", now);
        }
        if book.answers.len() >= MOST_ANSWERS {
            let least = book.answers.iter().enumerate().min_by_key(|(_, a)| a.given);
            if let Some(n) = least.map(|(n, _)| n) {
                book.answers.remove(n);
            }
        }
        book.answer_ids += 1;
        let id = format!("answer-{}", book.answer_ids);
        book.answers.push(Saved {
            id: id.clone(),
            class: Class::of(question),
            words,
            question: question.trim().to_string(),
            asked_by: BTreeSet::from([asked_by.to_string()]),
            answer: answer.to_string(),
            given: 1,
            says,
            look: None,
        });
        self.answer_receipt(&id, answer, "answer_saved", now)
    }

    /// Opens a card for each answer that is not right any more, and closes the ones that are right
    /// again.
    pub(crate) fn look_at_answers(&mut self, now: u64) {
        for n in 0..self.state.answers.answers.len() {
            let old = self.outdated(&self.state.answers.answers[n]);
            let a = &mut self.state.answers.answers[n];
            match &mut a.look {
                look @ Some(_) if !old => *look = None,
                look @ None if old => {
                    *look = Some(Look {
                        at: now,
                        open: true,
                    })
                }
                // "Later" brings it back; nobody answering for a day does not.
                Some(look) if look.open && now >= look.at + ANSWER_SECS => {
                    *look = Look {
                        at: u64::MAX,
                        open: false,
                    };
                }
                Some(look) if !look.open && now >= look.at => {
                    *look = Look {
                        at: now,
                        open: true,
                    }
                }
                _ => {}
            }
        }
    }

    pub(crate) fn open_looks(&self) -> impl Iterator<Item = (usize, String)> + '_ {
        let all = self.state.answers.answers.iter().enumerate();
        all.filter_map(|(n, a)| {
            let look = a.look.as_ref().filter(|l| l.open)?;
            Some((n, look_id(a, look)))
        })
    }

    /// When a card about an answer closes or comes back.
    pub(crate) fn look_moments(&self) -> impl Iterator<Item = u64> + '_ {
        let looks = self
            .state
            .answers
            .answers
            .iter()
            .filter_map(|a| a.look.as_ref());
        looks
            .map(|l| if l.open { l.at + ANSWER_SECS } else { l.at })
            .filter(|at| *at != u64::MAX)
    }

    pub(crate) fn look_card(&self, n: usize, t: Tongue) -> Option<Decision> {
        let book = &self.state.answers;
        let a = book.answers.get(n)?;
        let look = a.look.as_ref()?;
        let line = |en: &str, id: &str, text: String| Line {
            label: pick(t, en, id).into(),
            text,
        };
        let mut about = Vec::new();
        for (said, now) in book.changed(a) {
            about.push(line(
                "Before",
                "Sebelumnya",
                format!("{}: {}", said.name, said.value),
            ));
            about.push(line(
                "Now",
                "Sekarang",
                match now {
                    Some(f) => format!("{}: {}", f.name, f.value),
                    None => format!(
                        "{}: {}",
                        said.name,
                        pick(
                            t,
                            "not in your facts any more",
                            "tidak ada lagi di fakta Anda"
                        )
                    ),
                },
            ));
        }
        if about.is_empty() {
            about.push(line(
                "Changed",
                "Berubah",
                pick(
                    t,
                    "No list of yours has the amount in this answer any more.",
                    "Jumlah di jawaban ini tidak ada lagi di daftar Anda.",
                )
                .into(),
            ));
        }
        let draft = |en: &str, id: &str, text: String| Draft {
            to: crate::api::Person {
                alias: OWNER.into(),
                name: pick(t, en, id).into(),
            },
            text,
        };
        let mut messages = vec![draft("Old answer", "Jawaban lama", a.answer.clone())];
        let new = book.rewritten(a);
        let mut options = vec![
            ("own_words", "Write it myself", "Tulis sendiri"),
            ("later", "Later", "Nanti"),
            ("remove", "Remove it", "Hapus"),
        ];
        if let Some(new) = new {
            messages.push(draft("New answer", "Jawaban baru", new));
            options.insert(0, ("use_new", "Use the new answer", "Pakai jawaban baru"));
        }
        let say = |en: &str, id: &str| pick(t, en, id).to_string();
        Some(Decision {
            id: look_id(a, look),
            kind: DecisionKind::LookAtAnswer,
            question: look_question(a).get(lang(t)).into(),
            about,
            messages,
            reach: Vec::new(),
            unpaid: Vec::new(),
            first_words: None,
            customer: None,
            reason: say(
                "The answer says something that you changed.",
                "Jawabannya menyebut sesuatu yang Anda ubah.",
            ),
            impact: say(
                "Reeve does not use the answer until you have looked at it.",
                "Reeve tidak memakai jawaban ini sampai Anda melihatnya.",
            ),
            risk: say(
                "A wrong answer sends a customer the wrong way.",
                "Jawaban yang salah membuat pelanggan salah langkah.",
            ),
            cost: "Rp0".into(),
            explain: say(
                "Reeve only swaps the part that changed. The rest are your words.",
                "Reeve hanya mengganti bagian yang berubah. Sisanya kata-kata Anda.",
            ),
            options: choices(t, &options),
            needs_code: false,
            can_write: true,
            deadline: moment(look.at + ANSWER_SECS, t),
            if_silent: say("The answer is not used.", "Jawaban ini tidak dipakai."),
            undo: say(
                "You can change it at any time.",
                "Anda bisa mengubahnya kapan saja.",
            ),
        })
    }

    pub(crate) fn answer_look(&mut self, n: usize, said: &Decide, now: u64) -> Result<Both, No> {
        let a = self
            .state
            .answers
            .answers
            .get(n)
            .cloned()
            .ok_or_else(No::not_here)?;
        let look = a.look.clone().ok_or_else(No::not_here)?;
        let (label, done) = match said.answer.as_str() {
            "use_new" => {
                let new = self.state.answers.rewritten(&a).ok_or_else(|| {
                    No::changed([
                        "There is no new answer to use any more.",
                        "Jawaban barunya sudah tidak ada.",
                    ])
                })?;
                self.set_answer(n, &new, now)?;
                (
                    Both::new("Use the new answer", "Pakai jawaban baru"),
                    Both::new(
                        "Changed. Reeve offers this answer from now on.",
                        "Diubah. Reeve menawarkan jawaban ini mulai sekarang.",
                    ),
                )
            }
            "own_words" => {
                self.set_answer(n, said.text.as_deref().unwrap_or(""), now)?;
                (
                    Both::new("Written again", "Ditulis ulang"),
                    Both::new(
                        "Changed. Reeve offers this answer from now on.",
                        "Diubah. Reeve menawarkan jawaban ini mulai sekarang.",
                    ),
                )
            }
            "later" => {
                self.state.answers.answers[n].look = Some(Look {
                    at: now + DAY,
                    open: false,
                });
                (
                    Both::new("Later", "Nanti"),
                    Both::new(
                        "Not used until then. You see this again tomorrow.",
                        "Tidak dipakai sampai saat itu. Anda melihatnya lagi besok.",
                    ),
                )
            }
            "remove" => {
                self.answer_receipt(&a.id, &a.answer, "answer_removed", now)?;
                self.state.answers.answers.remove(n);
                (
                    Both::new("Removed", "Dihapus"),
                    Both::new("Removed.", "Dihapus."),
                )
            }
            _ => {
                return Err(No::not_accepted([
                    "That is not one of the answers.",
                    "Itu bukan salah satu jawabannya.",
                ]))
            }
        };
        self.close(Closed {
            id: look_id(&a, &look),
            kind: DecisionKind::LookAtAnswer,
            question: look_question(&a),
            answer: label,
            at: now,
            receipt: self.last_receipt(),
        });
        Ok(done)
    }

    /// The owner's new words for an answer. They are looked at like every text of theirs.
    fn set_answer(&mut self, n: usize, text: &str, now: u64) -> Result<(), No> {
        let text = text.trim();
        if text.is_empty() || text.chars().count() > LONGEST_ANSWER {
            return Err(No::not_accepted([
                "Write an answer of 1 to 600 letters.",
                "Tulis jawaban 1 sampai 600 huruf.",
            ]));
        }
        if !self.scanner.scan_str(text).is_empty() {
            return Err(No::not_accepted([
                "This answer names somebody on your lists. Everybody who asks would read it.",
                "Jawaban ini menyebut orang di daftar Anda. Semua yang bertanya akan membacanya.",
            ]));
        }
        if !amounts_in(text).is_subset(&self.known_amounts()) {
            return Err(No::not_accepted([
                "This answer has an amount that is not in your facts or on your people list. Add it there first.",
                "Jawaban ini memuat jumlah yang tidak ada di fakta atau daftar orang. Tambahkan dulu di sana.",
            ]));
        }
        let says = self.state.answers.facts_in(text);
        let a = self
            .state
            .answers
            .answers
            .get_mut(n)
            .ok_or_else(No::not_here)?;
        (a.answer, a.says, a.look) = (text.to_string(), says, None);
        let id = a.id.clone();
        self.answer_receipt(&id, text, "answer_changed", now)
    }

    // ---- the page with answers and facts ----

    pub fn answers_view(&self, t: Tongue) -> Answers {
        let book = &self.state.answers;
        let view = |a: &Saved| {
            let old = self.outdated(a);
            SavedAnswer {
                id: a.id.clone(),
                question: a.question.clone(),
                answer: a.answer.clone(),
                state: if old {
                    AnswerState::LookAgain
                } else {
                    AnswerState::InUse
                },
                state_text: match (old, self.why_never(a)) {
                    (true, _) => pick(t, "Waits for your look", "Menunggu Anda lihat").into(),
                    (false, Some(why)) => pick(t, why.words().0, why.words().1).into(),
                    (false, None) => pick(t, "In use", "Dipakai").into(),
                },
                given: a.given,
            }
        };
        let classes = CLASSES.into_iter().filter_map(|class| {
            let of = book.answers.iter().filter(|a| a.class == class);
            let answers: Vec<SavedAnswer> = of.map(view).collect();
            (!answers.is_empty()).then(|| AnswerClass {
                id: class.id().into(),
                name: class.name().get(lang(t)).into(),
                trust: self.trust_line(&Who::Answers(class), t),
                answers,
            })
        });
        let fact = |f: &KeptFact| {
            let says = |a: &&Saved| a.says.iter().any(|s| s.id == f.id);
            KnownFact {
                id: f.id.clone(),
                name: f.name.clone(),
                value: f.value.clone(),
                used_in: book
                    .answers
                    .iter()
                    .filter(says)
                    .map(|a| a.id.clone())
                    .collect(),
            }
        };
        Answers {
            revision: self.state.revision,
            classes: classes.collect(),
            facts: book.facts.iter().map(fact).collect(),
        }
    }

    // ---- by itself (T-CN-955) ----

    /// This kind of question as something that earns trust. The scope covers the people of the
    /// automations that are on now, and nobody else.
    pub(crate) fn answers_earner(&self, class: Class) -> Option<Earner> {
        let on = self
            .state
            .automations
            .iter()
            .filter_map(|a| a.runs()?.plan());
        let people: BTreeSet<String> = on
            .filter(earns)
            .flat_map(|p| p.people().iter().cloned().collect::<Vec<_>>())
            .filter(|alias| self.person(alias).is_some())
            .collect();
        if !class.rises() || people.is_empty() {
            return None;
        }
        let hash = class.version(self.language(), self.channel_now());
        let people: Vec<&str> = people.iter().map(String::as_str).collect();
        Some(Earner {
            id: class.workflow(),
            scope: ApprovedScope::new(
                &class.workflow(),
                "answers",
                &hash,
                &[class_name(CLASS)],
                &[self.channel_now()],
                &people,
                ScopeLimits {
                    // One answer, and once more when the owner sends an unsure one again.
                    max_messages: 2,
                    max_amount: 0,
                    max_level: Level::Ask,
                },
            ),
            hash,
            name: class.name(),
        })
    }

    /// A kind earns something only after its rule was checked with planted mistakes. The check is
    /// made once for each version and is in the receipts. False: it missed one.
    pub(crate) fn answers_checked(
        &mut self,
        class: Class,
        hash: &str,
        now: u64,
    ) -> Result<bool, No> {
        let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
        if verify_version_audit(ledger.store().known(), hash, SUITE).is_ok() {
            return Ok(true);
        }
        let checked = crate::answer_check::check(class);
        if !checked.passed() {
            return Ok(false);
        }
        append_audit(
            ledger,
            &self.scanner,
            &AuditResult {
                at: &wib_timestamp(now as i64),
                run_id: &format!("check-{}", short_id(hash, 12)),
                version_hash: hash,
                passed: true,
                score: 100,
                counts: Some((checked.planted, checked.caught)),
                suite_version: Some(SUITE),
            },
        )
        .map(|_| true)
        .map_err(|e| No::stopped_by(&e))
    }

    /// The kind and the text, when Reeve may answer this customer without a question.
    pub(crate) fn may_answer(&self, alias: &str, text: &str, now: u64) -> Option<(Class, String)> {
        let facts = self.reply_facts(self.person(alias)?.amount.into());
        let a = self.answer_from_before(text, &facts)?;
        let who = Who::Answers(a.class);
        let earner = self.earner(&who)?;
        let covered = self.book.scope_for(&earner.id);
        let covered = covered.is_some_and(|s| s.recipients.contains(alias));
        // Nothing is put on its way in a pause, and only to somebody the owner could answer too.
        let calm = !self.paused()
            && self.cannot_write(alias, now).is_none()
            && !self.something_open(alias);
        (self.level_of(&who) == BY_ITSELF
            && covered
            && calm
            && !self.answered_today(&earner.id, alias, now)
            && self.why_never(a).is_none()
            && fit_to_go(a.class, text, a, &self.state.answers))
        .then(|| (a.class, with_label(&a.answer, self.language())))
    }

    /// Somebody who asks the same again on one day did not get what they need. From the receipts:
    /// what left before the program started again is not on the desks any more.
    fn answered_today(&self, workflow: &str, alias: &str, now: u64) -> bool {
        let Some(ledger) = self.ledger.as_ref() else {
            return true;
        };
        let today = wib_day(now).0.to_string();
        let parts = KeyParts {
            workflow_id: workflow.into(),
            // Not part of the key of a message about one thing.
            version_hash: "0".repeat(64),
            tenant_alias: alias.into(),
            action_class: CLASS,
            due_slot: today.clone(),
        };
        ledger.store().known().iter().any(|e| {
            let text = |k: &str| e.fields().get(k).and_then(|v| v.as_str());
            text("event") == Some("outbox_staged")
                && text("at").is_some_and(|at| at.starts_with(&today))
                && text("run_id").is_some_and(|run| {
                    let key = IdempotencyKey::derive_for_order(&parts, run);
                    key.is_ok_and(|key| text("operation_id") == Some(key.as_str()))
                })
        })
    }

    /// The first word of a name on the lists, such as a first name, that is in this text, as it
    /// stands on the list. Keeping and offering such an answer is the owner's choice; sending it
    /// unasked is not.
    pub(crate) fn name_word_in(&self, text: &str) -> Option<String> {
        let people = self.state.people.iter().chain(&self.state.gone);
        let mut names = people.map(|p| &p.name).chain(&self.state.lists.names);
        let small = |w: &str| SMALL.split_whitespace().any(|s| s == w);
        let words: BTreeSet<String> = all_words(text).into_iter().collect();
        names.find_map(|name| {
            let parts = name.split(|c: char| !c.is_alphanumeric());
            parts.map(str::to_string).find(|part| {
                let low = part.to_lowercase();
                low.chars().count() > 2 && !small(&low) && words.contains(&low)
            })
        })
    }

    /// Why this answer to this question never goes by itself. A word of a name in a fact, such as
    /// a street, is the business's own; anywhere else it is somebody.
    fn why_never_with(&self, question: &str, answer: &str, says: &[KeptFact]) -> Option<Alone> {
        never_alone(question, answer, says).or_else(|| {
            let named = self.name_word_in(&outside(answer, says));
            named.map(|_| Alone::Name)
        })
    }

    /// The same for a kept answer. `None`: it may, once the kind is allowed to.
    pub(crate) fn why_never(&self, a: &Saved) -> Option<Alone> {
        self.why_never_with(&a.question, &a.answer, &a.says)
    }

    /// Why no kept answer of this kind could go by itself. `None`: one could, or there is none yet.
    pub(crate) fn none_may_go(&self, class: Class) -> Option<Alone> {
        let all = self.state.answers.answers.iter();
        let mut of = all.filter(|a| a.class == class).peekable();
        let first = self.why_never(of.peek()?)?;
        of.all(|a| self.why_never(a).is_some()).then_some(first)
    }

    /// The owner gave this answer to this question. When it could never go by itself, it is not a
    /// step towards that.
    pub(crate) fn not_a_step(&mut self, class: Class, run_id: &str, question: &str, words: &str) {
        let says = self.state.answers.facts_in(words);
        let never = self.why_never_with(question, words, &says).is_some();
        if let Some(trust) = self.trust_mut(&Who::Answers(class)) {
            for run in trust.runs.iter_mut().filter(|r| never && r.id == run_id) {
                run.spoiled = true;
            }
        }
    }

    /// Puts an answer in its ten minutes without a question.
    pub(crate) fn answer_alone(
        &mut self,
        alias: &str,
        event: &str,
        (class, text): (Class, String),
        now: u64,
    ) -> Result<(), No> {
        let who = Who::Answers(class);
        let earner = self.earner(&who).ok_or_else(|| No::stopped())?;
        let run_id = format!("{REPLY}{}", question_id(event));
        let facts = self.reply_facts(self.person(alias).map(|p| p.amount));
        let language = lang(self.language());
        let ledger = self.ledger.as_mut().ok_or_else(|| No::stopped())?;
        Gate::new(&facts)
            .check(
                ledger,
                &self.scanner,
                &wib_timestamp(now as i64),
                &run_id,
                &text,
            )
            .map_err(|e| No::stopped_by(&e))?;
        let submit = Submit {
            run_id: &run_id,
            parts: KeyParts {
                workflow_id: earner.id,
                version_hash: earner.hash,
                tenant_alias: alias.into(),
                action_class: CLASS,
                due_slot: wib_day(now).0.to_string(),
            },
            text: &text,
            supplied_key: None,
            level: BY_ITSELF,
            unusual: false,
            lang: language,
            subject: "answer",
            recipient: "customer",
        };
        self.submit_once(now, &submit, &run_id)?;
        self.note_message(&who, &run_id, (alias.into(), Vec::new()), None, now);
        let (name, what) = (self.name_of(alias), class.name());
        let at = Core::leaves_words(self.leaves_when(now), now);
        self.tell(
            now,
            Both {
                en: format!(
                    "{name} asked something you answered before ({}). Your answer goes out {}.",
                    what.en, at.en
                ),
                id: format!(
                    "{name} menanyakan hal yang pernah Anda jawab ({}). Jawaban Anda terkirim {}.",
                    what.id, at.id
                ),
            },
        );
        Ok(())
    }

    /// An answer that goes by itself is looked at once more when it leaves.
    pub(crate) fn answer_still_right(&self, class: Class, text: &str) -> bool {
        let mut all = self.state.answers.answers.iter();
        all.any(|a| {
            a.class == class && !self.outdated(a) && with_label(&a.answer, self.language()) == text
        })
    }

    pub fn change_class(&mut self, id: &str, new: &ChangeClass, now: u64) -> Result<Both, No> {
        self.must_be_set_up()?;
        let class = Class::of_id(id).ok_or_else(No::not_here)?;
        match new.action {
            ClassAction::AskAgain => self.ask_from_now_on(&Who::Answers(class), now),
        }
    }

    pub fn change_answer(&mut self, id: &str, new: &ChangeAnswer, now: u64) -> Result<Both, No> {
        self.must_be_set_up()?;
        let n = self.state.answers.answers.iter().position(|a| a.id == id);
        let n = n.ok_or_else(No::not_here)?;
        match (&new.text, new.remove) {
            (Some(text), false) => {
                self.set_answer(n, text, now)?;
                Ok(Both::new(
                    "Changed. Reeve offers this answer from now on.",
                    "Diubah. Reeve menawarkan jawaban ini mulai sekarang.",
                ))
            }
            (None, true) => {
                let a = self.state.answers.answers.remove(n);
                self.answer_receipt(&a.id, &a.answer, "answer_removed", now)?;
                Ok(Both::new("Removed.", "Dihapus."))
            }
            _ => Err(No::not_accepted([
                "Change one thing at a time.",
                "Ubah satu hal dulu.",
            ])),
        }
    }

    fn check_fact(name: Option<&str>, value: &str) -> Result<(), No> {
        let fits = |t: &str, most: usize| {
            let t = t.trim();
            !t.is_empty() && t.chars().count() <= most && !t.chars().any(char::is_control)
        };
        let name_fits = name.is_none_or(|n| fits(n, 80));
        if name_fits && fits(value, 200) {
            return Ok(());
        }
        Err(No::not_accepted([
            "Write a name of up to 80 letters and what is so in up to 200.",
            "Tulis nama sampai 80 huruf dan isinya sampai 200 huruf.",
        ])
        .at(if name_fits { Field::Value } else { Field::Name }))
    }

    pub fn add_fact(&mut self, new: &AddFact, now: u64) -> Result<Both, No> {
        self.must_be_set_up()?;
        Core::check_fact(Some(&new.name), &new.value)?;
        let (name, value) = (new.name.trim(), new.value.trim());
        let book = &mut self.state.answers;
        if book
            .facts
            .iter()
            .any(|f| f.name.to_lowercase() == name.to_lowercase())
        {
            return Err(No::not_accepted([
                "You already have a fact with this name. Change that one.",
                "Sudah ada fakta dengan nama ini. Ubah yang itu.",
            ])
            .at(Field::Name));
        }
        if book.facts.len() >= MOST_FACTS {
            return Err(No::not_accepted([
                "There is room for 100 facts. Remove one first.",
                "Hanya ada tempat untuk 100 fakta. Hapus satu dulu.",
            ]));
        }
        book.fact_ids += 1;
        let fact = KeptFact {
            id: format!("fact-{}", book.fact_ids),
            name: name.into(),
            value: value.into(),
        };
        // Answers that already say it are tied to it from now on.
        for a in &mut book.answers {
            if !places_of(&a.answer, value).is_empty() {
                a.says.push(fact.clone());
            }
        }
        let id = fact.id.clone();
        book.facts.push(fact);
        self.answer_receipt(&id, value, "fact_added", now)?;
        self.look_at_answers(now);
        Ok(Both::new("Noted.", "Dicatat."))
    }

    /// An answer that says a fact which changes now is not right any more, on its way or on a card.
    /// It is ended at once, so it does not matter what the owner does with the kept answer after
    /// that. Returns the questions, to open them again once the fact is changed.
    fn stop_answers_with(&mut self, value: &str, now: u64) -> Result<Vec<Reply>, No> {
        let says_it = |about: &Option<String>, text: &str| {
            let about = about.as_deref().unwrap_or("");
            about.starts_with(REPLY) && !places_of(text, value).is_empty()
        };
        let cards: Vec<PendingApproval> = self
            .day
            .approvals
            .pending()
            .iter()
            .filter(|p| says_it(&p.order_ref, &p.text))
            .cloned()
            .collect();
        let waiting: Vec<OutboxItem> = self
            .day
            .outbox
            .items()
            .iter()
            .filter(|i| i.status == ItemStatus::Staged && says_it(&i.order_ref, &i.text))
            .cloned()
            .collect();
        let mut replies = Vec::new();
        for card in cards {
            replies.extend(self.reply_of(&card.parts, &card.run_id, &card.text));
            let why = Both::new("A fact in it changed", "Ada fakta di dalamnya yang berubah");
            let how = Answer::Ended(Ended::AnswerChanged);
            self.close_runs(&[card.key], now, why, how)?;
        }
        for item in waiting {
            replies.extend(self.reply_in(&item));
            self.end_message(&item, Over::Answer.code(), now)?;
            self.tell_over(&item, Over::Answer, now);
        }
        Ok(replies)
    }

    pub fn change_fact(&mut self, id: &str, new: &ChangeFact, now: u64) -> Result<Both, No> {
        self.must_be_set_up()?;
        let n = self.state.answers.facts.iter().position(|f| f.id == id);
        let n = n.ok_or_else(No::not_here)?;
        let before = self.open_looks().count();
        let ended = self.stop_answers_with(&self.state.answers.facts[n].value.clone(), now)?;
        let (action, text, done) = match (&new.value, new.remove) {
            (Some(value), false) => {
                Core::check_fact(None, value)?;
                self.state.answers.facts[n].value = value.trim().into();
                (
                    "fact_changed",
                    value.trim().to_string(),
                    Both::new("Changed.", "Diubah."),
                )
            }
            (None, true) => {
                let f = self.state.answers.facts.remove(n);
                ("fact_removed", f.value, Both::new("Removed.", "Dihapus."))
            }
            _ => {
                return Err(No::not_accepted([
                    "Change one thing at a time.",
                    "Ubah satu hal dulu.",
                ]))
            }
        };
        self.answer_receipt(id, &text, action, now)?;
        self.look_at_answers(now);
        for reply in ended {
            self.open_again(reply, now)?;
        }
        Ok(match self.open_looks().count().saturating_sub(before) {
            0 => done,
            1 => Both {
                en: format!(
                    "{} One answer says the old one, so please look at it.",
                    done.en
                ),
                id: format!(
                    "{} Satu jawaban masih menyebut yang lama, mohon dilihat.",
                    done.id
                ),
            },
            n => Both {
                en: format!(
                    "{} {n} answers say the old one, so please look at them.",
                    done.en
                ),
                id: format!(
                    "{} {n} jawaban masih menyebut yang lama, mohon dilihat.",
                    done.id
                ),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Money wins over everything, and words of two kinds are nothing Reeve can place.
    #[test]
    fn a_question_is_of_one_kind_or_of_none() {
        for (question, class) in [
            ("Buka jam berapa?", Class::Hours),
            ("What time do you close?", Class::Hours),
            ("Alamatnya di mana?", Class::Place),
            ("Ada parkir?", Class::Facilities),
            ("Is a room still available?", Class::Availability),
            ("Harga kamar kosong berapa?", Class::Price),
            ("Jam buka dan harganya?", Class::Price),
            ("Is Rp500.000 enough for parking?", Class::Price),
            ("Kapan tagihan saya jatuh tempo?", Class::Bill),
            ("Where can I pay the price?", Class::Bill),
            ("Where is the parking?", Class::Other),
            ("Boleh bawa kucing?", Class::Other),
        ] {
            assert_eq!(Class::of(question), class, "{question}");
        }
    }

    /// T-WF-961: another way to the customers is another version. The practice chat keeps the one
    /// that is in the receipts of today.
    #[test]
    fn a_kind_is_another_version_by_another_channel() {
        let here = Class::Hours.version(Tongue::En, MOCK_CHANNEL);
        assert_eq!(here, sha256_hex(b"answers 2\nhours\nen"));
        assert_ne!(here, Class::Hours.version(Tongue::En, "mock-two"));
    }
}
