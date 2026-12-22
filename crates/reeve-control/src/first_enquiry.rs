//! T-DP-946 (BP-2.2.1, F-DP-04, F-DP-09, SEQ-DP-04, BR-012, BR-013, BR-031): reply to a first
//! enquiry from the owner's own price list and calendar.
//!
//! **Steps.** (1) The safety screen of [`route_text`] runs first: a complaint, refund, angry tone,
//! order in the text, bad text or several questions go to the owner as before. (2) The language is
//! read from common words: English or Indonesian. Anything else (a third language, or a tie) goes
//! to the owner with a holding reply in both languages ([`OwnerReason::OtherLanguage`]). (3) The
//! question must name exactly one item on the owner's [`PriceList`] and ask for its price, its free
//! dates, or both. An item that is not on the list, a price asked for nothing on the list, an item
//! with no free date, or two items at once go to the owner (`NoMatch` or `Unclear`). Reeve starts
//! with an empty list (KEP-17), so it answers nothing until the owner has put facts in. (4) The
//! draft is written from the list and calendar only, in the customer's language, with the AI label,
//! and must pass the Validator (BR-012) with the listed prices as the only allowed figures. The
//! customer's words are never copied into the draft.
//!
//! **Approval.** The route is an ordinary [`Route::Draft`], so [`ReplyPolicy::release`] decides it:
//! a price always asks the owner ([`crate::reply_routing::ALWAYS_ASK_TOPICS`]); a calendar-only
//! reply may go out by itself after the clean runs of D-60, through [`crate::reply_routing::stage_auto_reply`]
//! and scoped dispatch (BR-031). Receipts use [`crate::reply_routing::record_route`].
//!
//! Mock data only, in memory. Library only: no network, no clock of its own (the calendar carries
//! the date it was read), no model calls.

use crate::reply_routing::{
    has, holding_reply, route_text, words, BusinessMemory, OwnerReason, ReplyPolicy, ReplyStanding,
    ReplySubject, Route, Topic,
};
use reeve_verify::{validator, Lang};

/// The AI label that ends each draft (BR-012; the Validator matches it in any case).
const LABEL_EN: &str = "Made with AI assistance.";
const LABEL_ID: &str = "Dibuat dengan bantuan AI.";

/// Most free dates named in one reply.
pub const MAX_DATES: usize = 3;
/// Longest draft the Validator accepts here, in characters.
pub const MAX_DRAFT: usize = 400;

/// One item the owner sells or rents, with the price the owner approved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceItem {
    id: String,
    keywords: Vec<String>,
    name_en: String,
    name_id: String,
    price: u32,
    unit_en: String,
    unit_id: String,
}

impl PriceItem {
    /// `keywords`: whole words (any language) that name the item. `price`: whole rupiah.
    pub fn new(
        id: &str,
        keywords: &[&str],
        (name_en, name_id): (&str, &str),
        price: u32,
        (unit_en, unit_id): (&str, &str),
    ) -> Self {
        PriceItem {
            id: id.to_string(),
            keywords: keywords
                .iter()
                .map(|k| words(k).join(" "))
                .filter(|k| !k.is_empty())
                .collect(),
            name_en: name_en.to_string(),
            name_id: name_id.to_string(),
            price,
            unit_en: unit_en.to_string(),
            unit_id: unit_id.to_string(),
        }
    }
}

/// The owner's price list. Starts empty.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PriceList {
    items: Vec<PriceItem>,
}

impl PriceList {
    pub fn new(items: Vec<PriceItem>) -> Self {
        PriceList { items }
    }
    fn prices(&self) -> Vec<i64> {
        self.items.iter().map(|i| i64::from(i.price)).collect()
    }
}

/// The owner's calendar: free dates per item, and the day it was read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Calendar {
    as_of: String,
    free: Vec<(String, String)>,
}

fn is_date(d: &str) -> bool {
    let b = d.as_bytes();
    let n = |r: std::ops::Range<usize>| d.get(r).and_then(|s| s.parse::<u32>().ok());
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && n(0..4).is_some()
        && n(5..7).is_some_and(|m| (1..=12).contains(&m))
        && n(8..10).is_some_and(|d| (1..=31).contains(&d))
}

impl Calendar {
    /// `as_of` and every date are `YYYY-MM-DD`; a bad date is left out (so it is never promised).
    pub fn new(as_of: &str, free: &[(&str, &str)]) -> Self {
        Calendar {
            as_of: if is_date(as_of) {
                as_of.to_string()
            } else {
                String::new()
            },
            free: free
                .iter()
                .filter(|(_, d)| is_date(d))
                .map(|(i, d)| (i.to_string(), d.to_string()))
                .collect(),
        }
    }
    fn first_free(&self, item: &str) -> Vec<&str> {
        let mut v: Vec<&str> = self
            .free
            .iter()
            .filter(|(i, _)| i == item)
            .map(|(_, d)| d.as_str())
            .collect();
        v.sort_unstable();
        v.dedup();
        v.truncate(MAX_DATES);
        v
    }
}

const EN_WORDS: &[&str] = &[
    "the",
    "is",
    "are",
    "how",
    "much",
    "what",
    "do",
    "does",
    "you",
    "your",
    "have",
    "there",
    "can",
    "for",
    "of",
    "to",
    "a",
    "an",
    "i",
    "we",
    "it",
    "price",
    "cost",
    "available",
    "please",
    "hello",
    "hi",
    "thanks",
];
const ID_WORDS: &[&str] = &[
    "apa", "berapa", "harga", "ada", "yang", "untuk", "dan", "di", "ini", "itu", "bisa", "saya",
    "kami", "anda", "kamu", "tolong", "halo", "selamat", "terima", "kasih", "kosong", "tersedia",
    "biaya", "tarif", "dengan", "apakah", "mau", "ingin", "tanya",
];
const PRICE_WORDS: &[&str] = &[
    "price", "cost", "costs", "rate", "fee", "much", "harga", "berapa", "biaya", "tarif",
];
const FREE_WORDS: &[&str] = &[
    "available",
    "availability",
    "vacant",
    "vacancy",
    "free",
    "kosong",
    "tersedia",
    "ketersediaan",
];

/// English or Indonesian by common words. `None` for any other language, no clear winner, or text
/// with none of these words.
pub fn detect_language(text: &str) -> Option<Lang> {
    let w = words(text);
    let score = |list: &[&str]| w.iter().filter(|x| list.contains(&x.as_str())).count();
    let (en, id) = (score(EN_WORDS), score(ID_WORDS));
    match en.cmp(&id) {
        std::cmp::Ordering::Greater => Some(Lang::English),
        std::cmp::Ordering::Less => Some(Lang::Indonesian),
        std::cmp::Ordering::Equal => None,
    }
}

/// Both holding replies, for a customer whose language Reeve does not write in.
fn both_languages() -> String {
    format!(
        "{} / {}",
        holding_reply(Lang::English),
        holding_reply(Lang::Indonesian)
    )
}

fn rupiah(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    format!("Rp{out}")
}

fn to_owner(reason: OwnerReason, lang: Option<Lang>) -> Route {
    Route::ToOwner {
        reason,
        suggested: match lang {
            Some(l) => holding_reply(l),
            None => both_languages(),
        },
    }
}

/// Route one first enquiry. `order_flagged` is the gate's flag for text that tried to give an order.
pub fn answer_enquiry(
    list: &PriceList,
    calendar: &Calendar,
    policy: ReplyPolicy,
    standing: &ReplyStanding,
    text: &str,
    order_flagged: bool,
) -> Route {
    let lang = detect_language(text);
    // The safety screen first; only "no fact fits" continues (the list is the fact source here).
    let screen = route_text(
        &BusinessMemory::default(),
        policy,
        standing,
        text,
        order_flagged,
        lang.unwrap_or(Lang::English),
    );
    if let Route::ToOwner { reason, .. } = &screen {
        if *reason != OwnerReason::NoMatch {
            return screen;
        }
    }
    let Some(lang) = lang else {
        return to_owner(OwnerReason::OtherLanguage, None);
    };
    let padded = format!(" {} ", words(text).join(" "));
    let asks_price = PRICE_WORDS.iter().any(|w| has(&padded, w));
    let asks_free = FREE_WORDS.iter().any(|w| has(&padded, w));
    let named: Vec<&PriceItem> = list
        .items
        .iter()
        .filter(|i| i.keywords.iter().any(|k| has(&padded, k)))
        .collect();
    let item = match (named.as_slice(), asks_price || asks_free) {
        ([one], true) => *one,
        ([_, _, ..], _) => return to_owner(OwnerReason::Unclear, Some(lang)),
        _ => return to_owner(OwnerReason::NoMatch, Some(lang)),
    };
    let free = calendar.first_free(&item.id);
    if asks_free && (free.is_empty() || calendar.as_of.is_empty()) {
        return to_owner(OwnerReason::NoMatch, Some(lang));
    }
    let (name, unit, hello, free_word, asof, label) = match lang {
        Lang::English => (
            &item.name_en,
            &item.unit_en,
            "Hello, thank you for asking.",
            "Free dates",
            "calendar as of",
            LABEL_EN,
        ),
        Lang::Indonesian => (
            &item.name_id,
            &item.unit_id,
            "Halo, terima kasih sudah bertanya.",
            "Tanggal kosong",
            "kalender per",
            LABEL_ID,
        ),
    };
    let mut parts = vec![hello.to_string()];
    if asks_price {
        parts.push(format!("{name}: {} {unit}.", rupiah(item.price)));
    }
    if asks_free {
        parts.push(format!(
            "{free_word}: {} ({asof} {}).",
            free.join(", "),
            calendar.as_of
        ));
    }
    let mut answer = parts.join(" ");
    answer = format!("{answer} {label}");
    let facts = validator::Facts {
        prices: list.prices(),
        max_length: MAX_DRAFT,
        ..validator::Facts::default()
    };
    if !validator::passes(&answer, &facts) {
        return to_owner(OwnerReason::Unclear, Some(lang));
    }
    let topic = if asks_price {
        Topic::Price
    } else {
        Topic::Availability
    };
    let kind = match (asks_price, asks_free) {
        (true, true) => "price_free",
        (true, false) => "price",
        _ => "free",
    };
    Route::Draft {
        fact_id: format!("enquiry:{}:{kind}", item.id),
        topic,
        answer,
        release: policy.release(ReplySubject::Topic(topic), standing),
    }
}
