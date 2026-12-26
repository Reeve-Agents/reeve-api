//! Wishes that repeat or watch a number (T-WF-956): a post each Monday, a pay draft each month, a
//! notice to the owner, and "tell me when the flour is low". Each ends in one [`Parts`] value and
//! some notes. A reminder to customers is not here: it needs a due day (see `read.rs`).
//!
//! What this refuses, in plain words:
//! - The same text to customers each week or month. They would have to agree to that first, and
//!   Reeve does not keep that yet ([`Cannot::Repeat`]).
//! - A post on another app, or money that moves ([`Cannot::Later`], money in `read.rs`).
//! - A post, a draft or a notice that says nothing about when ([`Cannot::NoWhen`]).
//!
//! Notices and drafts go to the owner only, and a post goes to the owner's own page only. Texts
//! are never made up beyond the owner's own words: no number, no price, no link.

use super::read::{
    after_due, clock_of, days_before, has_any, tokens_of, Cannot, Clock, Doubt, Hm, Later, Note,
    Reading, Request,
};
use super::said::{self, Left, Said};
use crate::parts::{ListId, Parts, Place, Rows, Weekday, What, When, Whom, WEEK};
use crate::plan::Both;
use reeve_verify::Lang;
use std::collections::BTreeSet;

/// Words that move money. With one of these, this module reads nothing.
const MONEY: &[&str] = &[
    "charge",
    "debit",
    "withdraw",
    "refund",
    "transfer",
    "payout",
    "deduct",
    "potong",
    "tarik",
    "transferkan",
    "autopay",
    "wire",
];

/// Places other than the owner's own page.
const CHANNELS: &[&str] = &[
    "instagram",
    "ig",
    "facebook",
    "fb",
    "tiktok",
    "twitter",
    "youtube",
    "whatsapp",
    "wa",
    "telegram",
    "linkedin",
    "threads",
    "pinterest",
    "tokopedia",
    "shopee",
    "marketplace",
    "snapchat",
    "status",
    "story",
    "stories",
    "reels",
    "blog",
];

/// What a due reminder is about. With these words "every month" is the due day coming back, not
/// the same text again and again.
const DUE_THING: &[&str] = &[
    "rent",
    "sewa",
    "invoice",
    "tagihan",
    "renewal",
    "perpanjangan",
    "appointment",
    "janji",
    "due",
    "tempo",
    "kos",
    "kost",
    "membership",
];

pub(super) const POST: &[&str] = &[
    "put",
    "pasang",
    "taruh",
    "tampilkan",
    "post",
    "posting",
    "unggah",
    "upload",
    "publish",
    "terbitkan",
    "tayangkan",
    "share",
    "bagikan",
];

pub(super) const SEND: &[&str] = &["send", "kirim", "broadcast", "blast", "kirimkan", "message"];

const PEOPLE: &[&str] = &[
    "customer",
    "customers",
    "tenant",
    "tenants",
    "member",
    "members",
    "client",
    "clients",
    "everyone",
    "pelanggan",
    "penyewa",
    "anggota",
    "klien",
    "pembeli",
    "semua",
    "murid",
    "siswa",
];

const PAY: &[&str] = &[
    "salary", "salaries", "payroll", "wages", "gaji", "upah", "honor", "payslip", "pay",
];

pub(super) const DRAFT: &[&str] = &[
    "draft",
    "draf",
    "prepare",
    "siapin",
    "siapkan",
    "siapkanlah",
    "rekap",
];

/// Words that tell Reeve who gets it: the owner, as the object of a verb.
pub(super) const ME: &[&str] = &["me", "aku", "saya", "gue", "gw", "myself"];
pub(super) const TELL: &[&str] = &[
    "remind",
    "reminder",
    "tell",
    "notify",
    "warn",
    "alert",
    "ping",
    "know",
    "ingatkan",
    "mengingatkan",
    "ingetin",
    "ingatin",
    "kabari",
    "beritahu",
    "tau",
    "tahu",
    "kasih",
    "kasi",
    "infokan",
    "beri",
    "bilang",
];

const LOW: &[&str] = &[
    "habis", "menipis", "tipis", "hampir", "kurang", "low", "running", "runs", "below", "limit",
    "batas", "shortage", "almost", "sedikit", "tinggal",
];

/// Words that mean "any item" and not one of them.
const ANY: &[&str] = &[
    "any",
    "anything",
    "item",
    "items",
    "everything",
    "all",
    "every",
    "barang",
    "semua",
    "apa",
    "apapun",
    "setiap",
];

/// Words that are not the subject of the text: verbs, places and the words about when.
pub(super) const STOP: &[&str] = &[
    "a", "an", "the", "my", "our", "your", "me", "i", "to", "for", "on", "in", "at", "of", "and",
    "every", "each", "week", "weekly", "month", "monthly", "day", "daily", "post", "posting",
    "page", "tell", "remind", "reminder", "please", "can", "you", "that", "is", "are", "ingatkan",
    "aku", "saya", "kita", "tiap", "setiap", "hari", "minggu", "bulan", "tanggal", "tgl", "buat",
    "untuk", "di", "ke", "dan", "yang", "ya", "dong", "tolong", "halaman", "kasih", "tau", "tahu",
    "unggah", "upload", "publish", "share", "pagi", "sore", "siang", "malam", "jam",
];

/// How often.
enum When2 {
    Weekly(BTreeSet<Weekday>, Option<Weekday>),
    Monthly(u8),
}

pub(super) fn read(request: &Request, tokens: &[String], lower: &str) -> Option<Reading> {
    let mut reading = read_words(request, tokens, lower)?;
    // Pasted text is information only, and the owner is told so.
    if let (Reading::Parts { notes, .. }, Some(removed)) = (&mut reading, request.pasted_removed) {
        notes.push(Note::PastedInfoOnly { removed });
    }
    Some(reading)
}

fn read_words(request: &Request, tokens: &[String], lower: &str) -> Option<Reading> {
    if has_any(tokens, MONEY) {
        return None;
    }
    let again = recurrence(tokens);
    let people = has_any(tokens, PEOPLE);
    let post = has_any(tokens, POST);
    let to_me = tokens
        .windows(2)
        .any(|w| TELL.contains(&w[0].as_str()) && ME.contains(&w[1].as_str()))
        || tokens
            .windows(3)
            .any(|w| w[0] == "let" && w[1] == "me" && w[2] == "know");
    // A number that passes a limit.
    let due_thing = has_any(tokens, DUE_THING);
    if is_low(tokens, lower) && !people {
        return Some(low(request, tokens, lower));
    }
    if post {
        if has_any(tokens, CHANNELS) {
            return Some(Reading::Cannot(Cannot::Later(Later::Posts)));
        }
        if people && again.is_some() && !due_thing {
            return Some(Reading::Cannot(Cannot::Repeat));
        }
        return Some(match again {
            None => Reading::Cannot(Cannot::NoWhen),
            Some(again) => page_post(request, tokens, again),
        });
    }
    if has_any(tokens, PAY) && has_any(tokens, DRAFT) && !people {
        return Some(match again {
            None => Reading::Cannot(Cannot::NoWhen),
            Some(again) => pay_draft(request, tokens, lower, again),
        });
    }
    let sends = has_any(tokens, SEND) || (has_any(tokens, TELL) && !to_me);
    if let (true, true, Some(_), false) = (people, sends, &again, due_thing) {
        return Some(Reading::Cannot(Cannot::Repeat));
    }
    match (to_me, again) {
        (true, Some(again)) => Some(owner_notice(request, tokens, again)),
        _ => None,
    }
}

/// What one part of the words asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Intent {
    Low,
    Post,
    Draft,
    Notice,
    /// A reminder to people about a due day, or the same text to them again and again.
    People,
}

/// One wish: its own words, and what it asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Wish {
    text: String,
    intent: Intent,
    /// It names its own day or date.
    recurs: bool,
}

pub(super) const JOINERS: &[&str] = &[
    "and", "then", "also", "plus", "dan", "terus", "lalu", "sekalian", "serta", "kemudian", "&",
    "sama", "sambil",
];

fn is_to_me(tokens: &[String]) -> bool {
    tokens
        .windows(2)
        .any(|w| TELL.contains(&w[0].as_str()) && ME.contains(&w[1].as_str()))
        || tokens
            .windows(3)
            .any(|w| w[0] == "let" && w[1] == "me" && w[2] == "know")
}

fn intent(text: &str) -> Option<Intent> {
    let tokens = tokens_of(text);
    let lower = text.to_lowercase();
    let people = has_any(&tokens, PEOPLE);
    if is_low(&tokens, &lower) && !people {
        Some(Intent::Low)
    } else if has_any(&tokens, POST) {
        Some(Intent::Post)
    } else if has_any(&tokens, PAY) && has_any(&tokens, DRAFT) {
        Some(Intent::Draft)
    } else if is_to_me(&tokens) && recurrence(&tokens).is_some() {
        // A notice is a wish only with its own day or date: "tell me when flour" is half of one.
        Some(Intent::Notice)
    } else if (has_any(&tokens, TELL) || has_any(&tokens, SEND))
        && (people
            || has_any(&tokens, DUE_THING)
            || days_before(&tokens, &lower).is_some()
            || after_due(&tokens, &lower))
    {
        Some(Intent::People)
    } else {
        None
    }
}

/// The parts of the words that are each a wish: each has its own verb. A part with no verb of its
/// own ("and Thursday", "dan stok") belongs to the wish before it. Two parts about a number at its
/// limit are one wish about two things.
fn split(words: &str) -> Vec<Wish> {
    let mut parts: Vec<String> = Vec::new();
    let mut now: Vec<&str> = Vec::new();
    let close = |now: &mut Vec<&str>, parts: &mut Vec<String>| {
        if !now.is_empty() {
            parts.push(now.join(" "));
            now.clear();
        }
    };
    for word in words.split_whitespace() {
        let bare = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '&');
        if JOINERS.contains(&bare.to_lowercase().as_str()) {
            close(&mut now, &mut parts);
            continue;
        }
        now.push(word);
        if word.ends_with([',', ';', '.', '!', '?']) {
            close(&mut now, &mut parts);
        }
    }
    close(&mut now, &mut parts);
    let mut wishes: Vec<Wish> = Vec::new();
    let mut before = String::new();
    for part in parts {
        match (intent(&part), wishes.last_mut()) {
            (Some(Intent::Low), Some(last)) if last.intent == Intent::Low => {
                last.text = format!("{} {part}", last.text);
            }
            (Some(found), _) => {
                let text = format!("{before} {part}").trim().to_string();
                before.clear();
                wishes.push(Wish {
                    text,
                    intent: found,
                    recurs: false,
                });
            }
            (None, Some(last)) => last.text = format!("{} {part}", last.text),
            (None, None) => before = format!("{before} {part}"),
        }
    }
    for w in &mut wishes {
        w.recurs = recurrence(&tokens_of(&w.text)).is_some();
    }
    wishes
}

/// What the words hold: one wish, or several.
pub(super) enum Several {
    One,
    /// Only the first is set up, from its own words; `left` is what was left out.
    First {
        text: String,
        left: String,
    },
    /// The first says nothing of its own about when, and a later one does: which one is meant
    /// cannot be told safely. Nothing is set up.
    Ask,
}

pub(super) fn several(words: &str) -> Several {
    let all = split(words);
    let [first, rest @ ..] = all.as_slice() else {
        return Several::One;
    };
    if rest.is_empty() {
        return Several::One;
    }
    let repeats = matches!(first.intent, Intent::Post | Intent::Draft | Intent::Notice);
    if repeats && !first.recurs && rest.iter().any(|w| w.recurs) {
        return Several::Ask;
    }
    let left: Vec<&str> = rest.iter().map(|w| w.text.as_str()).collect();
    let mut left = left.join(" ");
    if left.chars().count() > 120 {
        left = left.chars().take(120).collect::<String>() + "...";
    }
    Several::First {
        text: first.text.clone(),
        left,
    }
}

/// A number at its limit: "running low", "almost out", "menipis". A due reminder never has these.
fn is_low(tokens: &[String], lower: &str) -> bool {
    const PHRASES: &[&str] = &[
        "out of",
        "almost out",
        "running out",
        "run out",
        "runs out",
        "kehabisan",
        "almost finished",
    ];
    (has_any(tokens, LOW) && stock_words(tokens)) || PHRASES.iter().any(|p| lower.contains(p))
}

fn stock_words(tokens: &[String]) -> bool {
    // "Running low", "almost out", "habis", "menipis": about a number at its limit. A reminder
    // about a due day never has these words, and "limit" alone is too weak.
    const NUMBER: &[&str] = &[
        "stock", "stok", "item", "barang", "habis", "menipis", "low", "out", "shortage", "sedikit",
        "finished", "empty", "kosong", "tinggal",
    ];
    has_any(tokens, NUMBER)
}

// ---- when ----

const MONTH_NAMES: &[&str] = &[
    "january",
    "february",
    "march",
    "april",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
    "januari",
    "februari",
    "maret",
    "juni",
    "juli",
    "agustus",
    "oktober",
    "desember",
];

fn recurrence(tokens: &[String]) -> Option<When2> {
    const MARK: &[&str] = &[
        "every", "each", "tiap", "setiap", "weekly", "mingguan", "monthly", "bulanan",
    ];
    let marked = has_any(tokens, MARK);
    let plural = |t: &str| t.ends_with('s') && weekday(t.trim_end_matches('s')).is_some();
    let mut days: BTreeSet<Weekday> = BTreeSet::new();
    for (i, t) in tokens.iter().enumerate() {
        let sunday = t == "minggu" && i > 0 && tokens[i - 1] == "hari";
        let named = if sunday {
            Some(Weekday::Sun)
        } else {
            weekday(t)
        };
        if let Some(day) = named {
            // "minggu" alone is "week". A short name only after "every" or "on".
            if marked || plural(t) {
                days.insert(day);
            }
        } else if plural(t) {
            days.extend(weekday(t.trim_end_matches('s')));
        }
    }
    if !days.is_empty() {
        return Some(When2::Weekly(days, None));
    }
    let every_day = tokens.windows(2).any(|w| {
        (matches!(w[0].as_str(), "every" | "each" | "tiap" | "setiap") && w[1] == "day")
            || (matches!(w[0].as_str(), "tiap" | "setiap") && w[1] == "hari")
    }) || has_any(tokens, &["daily", "harian", "everyday"]);
    if every_day {
        return Some(When2::Weekly(WEEK.into_iter().collect(), None));
    }
    // The last day: "akhir bulan", "end of the month". The month is as long as it is.
    let month_end = tokens
        .windows(2)
        .any(|w| w[0] == "akhir" && w[1] == "bulan")
        || tokens
            .windows(3)
            .any(|w| w[0] == "end" && w[1] == "of" && w[2] == "month")
        || tokens
            .windows(4)
            .any(|w| w[0] == "end" && w[1] == "of" && w[2] == "the" && w[3] == "month")
        || has_any(tokens, &["month-end", "monthend"]);
    if month_end {
        return Some(When2::Monthly(31));
    }
    // The day of the month: "tanggal 25", "day 28", "the 25th".
    let on_day = tokens.iter().enumerate().find_map(|(i, t)| {
        let tgl = i > 0 && matches!(tokens[i - 1].as_str(), "tanggal" | "tgl" | "day");
        let digits: String = t.chars().take_while(char::is_ascii_digit).collect();
        let rest = &t[digits.len()..];
        let ordinal = matches!(rest, "st" | "nd" | "rd" | "th");
        let n: u8 = digits.parse().ok()?;
        ((tgl && rest.is_empty()) || ordinal)
            .then_some(n)
            .filter(|n| (1..=31).contains(n))
    });
    let month = has_any(tokens, &["month", "bulan", "monthly", "bulanan"]);
    if let Some(day) = on_day {
        if marked || month {
            return Some(When2::Monthly(day));
        }
        // "on the 25th" with no month named is the 25th of every month.
        let named = tokens.iter().any(|t| MONTH_NAMES.contains(&t.as_str()));
        let the = tokens.windows(3).any(|w| {
            w[0] == "on" && w[1] == "the" && w[2].starts_with(|c: char| c.is_ascii_digit())
        });
        if the && !named && !has_any(tokens, &["may", "mei"]) {
            return Some(When2::Monthly(day));
        }
    }
    let every_week = tokens.windows(2).any(|w| {
        matches!(w[0].as_str(), "every" | "each" | "tiap" | "setiap")
            && matches!(w[1].as_str(), "week" | "minggu")
    }) || has_any(tokens, &["weekly", "mingguan"]);
    if every_week {
        return Some(When2::Weekly([Weekday::Mon].into(), Some(Weekday::Mon)));
    }
    None
}

pub(super) fn weekday(t: &str) -> Option<Weekday> {
    Some(match t {
        "monday" | "mon" | "senin" => Weekday::Mon,
        "tuesday" | "tue" | "tues" | "selasa" => Weekday::Tue,
        "wednesday" | "wed" | "rabu" => Weekday::Wed,
        "thursday" | "thu" | "thur" | "thurs" | "kamis" => Weekday::Thu,
        "friday" | "fri" | "jumat" | "jum" => Weekday::Fri,
        "saturday" | "sat" | "sabtu" => Weekday::Sat,
        "sunday" | "sun" => Weekday::Sun,
        _ => return None,
    })
}

/// The time of day, and what to tell when it is moved.
fn minute(lower: &str, notes: &mut Vec<Note>) -> u16 {
    let at = match clock_of(lower) {
        Clock::At(t) if t.secs() < Hm::EARLIEST.secs() => {
            notes.push(Note::EarlyTimeMoved);
            Hm::EARLIEST
        }
        Clock::At(t) => t,
        // Nobody is asked here: the likely time is taken, and the owner is told which and why.
        Clock::Either(a, b) => {
            notes.push(Note::TimeAssumed {
                took: a.text(),
                other: b.text(),
            });
            if a.secs() < Hm::EARLIEST.secs() {
                notes.push(Note::EarlyTimeMoved);
                Hm::EARLIEST
            } else {
                a
            }
        }
        Clock::None => Hm::EARLIEST,
    };
    u16::from(at.hour) * 60 + u16::from(at.minute)
}

fn when(again: When2, notes: &mut Vec<Note>) -> When {
    match again {
        When2::Weekly(on, assumed) => {
            notes.extend(assumed.map(Note::DayAssumed));
            When::Weekly { on }
        }
        When2::Monthly(on) => When::Monthly { on },
    }
}

// ---- the texts ----

fn label(lang: Lang) -> &'static str {
    match lang {
        Lang::English => "(Made with AI assistance)",
        Lang::Indonesian => "(Dibuat dengan bantuan AI)",
    }
}

fn capital(text: &str) -> String {
    let mut letters = text.chars();
    match letters.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), letters.as_str()),
        None => String::new(),
    }
}

/// The language the owner wrote in, when it shows; otherwise the one of the business.
fn words_lang(tokens: &[String], app: Lang) -> Lang {
    const ID: &[&str] = &[
        "tiap",
        "setiap",
        "aku",
        "saya",
        "kasih",
        "tau",
        "tolong",
        "yang",
        "dan",
        "ke",
        "di",
        "untuk",
        "buat",
        "kalau",
        "posting",
        "ingatkan",
        "jumat",
        "senin",
        "selasa",
        "rabu",
        "kamis",
        "sabtu",
        "minggu",
        "kue",
        "gaji",
        "stok",
        "tanggal",
        "jam",
        "pagi",
        "sore",
        "mau",
        "habis",
        "siapin",
        "siapkan",
        "unggah",
        "pelanggan",
        "penyewa",
        "sewa",
        "terus",
        "lalu",
        "sekalian",
        "ya",
        "dong",
        "cek",
        "kas",
        "halaman",
        "kabari",
        "beritahu",
    ];
    const EN: &[&str] = &[
        "every", "each", "the", "my", "me", "and", "to", "tell", "remind", "post", "our", "on",
        "when", "is", "of", "for", "please", "let", "know", "monday", "friday", "page", "promo",
        "count", "cash", "check", "prepare", "salary", "draft",
    ];
    let score = |list: &[&str]| tokens.iter().filter(|t| list.contains(&t.as_str())).count();
    match score(ID).cmp(&score(EN)) {
        std::cmp::Ordering::Greater => Lang::Indonesian,
        std::cmp::Ordering::Less => Lang::English,
        std::cmp::Ordering::Equal => app,
    }
}

fn pick(lang: Lang, en: &str, id: &str) -> String {
    match lang {
        Lang::English => en,
        Lang::Indonesian => id,
    }
    .to_string()
}

fn both_of(en: &str, id: &str) -> Both {
    Both::new(en, id)
}

/// The most words a post may have before Reeve asks what it should say.
const MOST_WORDS: usize = 12;

/// When a post or a notice cannot be set up from the words as they are: a second day or date is
/// left over, or the text of the post is empty or too long to be sure of. Nothing is set up, and
/// the owner gets the best guess as a sentence to press.
fn doubt(got: &Said, lang: Lang, post: bool, dictated: bool) -> Option<Reading> {
    let phrase = |own: Vec<String>| {
        if own.is_empty() && post {
            let from_left = got.guess_text.clone();
            if from_left.is_empty() {
                pick(
                    lang,
                    "something new at our shop",
                    "ada yang baru di toko kami",
                )
            } else {
                from_left
            }
        } else {
            own.join(" ")
        }
    };
    let (why, own) = match (&got.left, got.text.len()) {
        (Left::TwoDays, _) => (Doubt::TwoDays, got.text.clone()),
        (_, 0) if post && !dictated => (Doubt::Empty, Vec::new()),
        (_, k) if k > MOST_WORDS => (Doubt::Long, got.text[..MOST_WORDS].to_vec()),
        _ => return None,
    };
    Some(Reading::Cannot(Cannot::AskText {
        why,
        guess: got.sentence(&phrase(own)),
    }))
}

/// What was left over, as a note: a wish of its own, or words that were not used. `with` is the
/// whole text of the post with these words put back where they stood: one press for the owner.
fn left_note(left: &Left, with: Option<String>) -> Option<Note> {
    match left {
        Left::Wish(left) => Some(Note::SecondWish { left: left.clone() }),
        Left::Words(words) => Some(Note::Unused {
            words: words.clone(),
            with,
        }),
        Left::Nothing | Left::TwoDays => None,
    }
}

/// The text of a post made from the owner's words about it, with the AI label.
fn post_text(topic: &str, lang: Lang) -> String {
    format!(
        "{}. {} {}",
        capital(topic),
        pick(lang, "Come and see us!", "Mampir dan lihat sendiri!"),
        label(lang)
    )
}

fn page_post(request: &Request, tokens: &[String], again: When2) -> Reading {
    let lang = request.lang();
    let said = words_lang(tokens, lang);
    let Some(got) = said::post(request.words()) else {
        return Reading::Cannot(Cannot::Unclear);
    };
    // What the page may not say is refused at the words, also when it stands in what was not used.
    let claims = crate::claims::public(request.words());
    if !claims.is_empty() && !request.dictated() {
        return Reading::Cannot(Cannot::PageClaim(claims));
    }
    if let Some(ask) = doubt(&got, said, true, request.dictated()) {
        return ask;
    }
    // The day is the one the words of this wish say, and not one from the words left over.
    let again = recurrence(&tokens_of(&got.when())).unwrap_or(again);
    let mut notes = vec![Note::TextFromWords];
    let with = match (&got.left, got.adjacent) {
        (Left::Words(words), true) => Some(post_text(
            &format!("{} {}", got.text.join(" "), words.to_lowercase()),
            said,
        )),
        _ => None,
    };
    notes.extend(left_note(&got.left, with));
    let minute = minute(&got.when().to_lowercase(), &mut notes);
    let message = post_text(&got.text.join(" "), said);
    Reading::Parts {
        parts: Parts {
            name: both_of("Posts on your page", "Unggahan di halaman Anda"),
            when: when(again, &mut notes),
            minute,
            whom: Whom::Page,
            what: What::Text { message },
            place: Place::Page,
        },
        notes,
    }
}

fn owner_notice(request: &Request, tokens: &[String], again: When2) -> Reading {
    let lang = request.lang();
    let said = words_lang(tokens, lang);
    let Some(got) = said::notice(request.words()) else {
        return Reading::Cannot(Cannot::Unclear);
    };
    if let Some(ask) = doubt(&got, said, false, false) {
        return ask;
    }
    // The day is the one the words of this wish say, and not one from the words left over.
    let again = recurrence(&tokens_of(&got.when())).unwrap_or(again);
    let mut notes = vec![Note::TextFromWords];
    notes.extend(left_note(&got.left, None));
    let minute = minute(&got.when().to_lowercase(), &mut notes);
    let topic = got.text.join(" ");
    let message = match topic.is_empty() {
        true => pick(
            said,
            "Your reminder from Reeve.",
            "Pengingat Anda dari Reeve.",
        ),
        false => format!("{} {topic}.", pick(said, "Reminder:", "Pengingat:")),
    };
    Reading::Parts {
        parts: Parts {
            name: both_of("Reminders for you", "Pengingat untuk Anda"),
            when: when(again, &mut notes),
            minute,
            whom: Whom::Owner,
            what: What::Text {
                message: format!("{message} {}", label(said)),
            },
            place: Place::Inbox,
        },
        notes,
    }
}

fn pay_draft(request: &Request, tokens: &[String], lower: &str, again: When2) -> Reading {
    let lang = words_lang(tokens, request.lang());
    let mut notes = Vec::new();
    let minute = minute(lower, &mut notes);
    let message = match lang {
        Lang::English => format!(
            "Pay draft {{date}}\n{{rows}}\nTotal: {{total}}\n{}",
            label(lang)
        ),
        Lang::Indonesian => format!(
            "Draf gaji {{date}}\n{{rows}}\nTotal: {{total}}\n{}",
            label(lang)
        ),
    };
    Reading::Parts {
        parts: Parts {
            name: both_of("Pay draft", "Draf gaji"),
            when: when(again, &mut notes),
            minute,
            whom: Whom::Owner,
            what: What::Draft {
                message,
                rows: Rows {
                    list: ListId::Pay,
                    only: BTreeSet::new(),
                },
            },
            place: Place::Inbox,
        },
        notes,
    }
}

fn low(request: &Request, tokens: &[String], lower: &str) -> Reading {
    let lang = words_lang(tokens, request.lang());
    let mut notes = Vec::new();
    let minute = minute(lower, &mut notes);
    let joined = format!(" {} ", tokens.join(" "));
    let named: BTreeSet<String> = request
        .stock()
        .iter()
        .filter(|(_, name)| {
            let name = tokens_of(name).join(" ");
            !name.is_empty() && joined.contains(&format!(" {name} "))
        })
        .map(|(id, _)| id.clone())
        .collect();
    if named.is_empty() && !has_any(tokens, ANY) {
        notes.push(Note::AllRowsWatched { named: true });
    } else if named.is_empty() {
        notes.push(Note::AllRowsWatched { named: false });
    }
    let message = match lang {
        Lang::English => format!("Running out:\n{{rows}}\n {}", label(lang)),
        Lang::Indonesian => format!("Hampir habis:\n{{rows}}\n {}", label(lang)),
    };
    Reading::Parts {
        parts: Parts {
            name: both_of("Stock notice", "Pemberitahuan stok"),
            when: When::Low {
                rows: Rows {
                    list: ListId::Stock,
                    only: named,
                },
            },
            minute,
            whom: Whom::Owner,
            what: What::Text { message },
            place: Place::Inbox,
        },
        notes,
    }
}

// ---- a text the owner dictates ----

/// "post every Monday: Fresh bread is here, order now!": the words about the post, and the text,
/// which is the owner's own and stays as it is, letter for letter.
pub(super) struct Dictated {
    pub said: String,
    pub text: String,
}

/// A text after a colon, or between quotation marks, for a post whose words say no text of their
/// own. The colon of a time of day ("9:30") has no space after it and is not one.
pub(super) fn dictated(words: &str) -> Option<Dictated> {
    let quoted = [
        ('"', '"'),
        ('\u{201c}', '\u{201d}'),
        ('\u{201e}', '\u{201c}'),
    ]
    .into_iter()
    .find_map(|(open, close)| {
        let a = words.find(open)?;
        let inner = &words[a + open.len_utf8()..];
        let b = inner.find(close)?;
        let said = format!("{} {}", &words[..a], &inner[b + close.len_utf8()..]);
        Some((said, inner[..b].to_string()))
    });
    let found = quoted.or_else(|| {
        let at = words
            .char_indices()
            .find(|(i, c)| *c == ':' && words[i + 1..].starts_with(char::is_whitespace))?
            .0;
        Some((words[..at].to_string(), words[at + 1..].to_string()))
    });
    let (said, text) = found?;
    let (said, text) = (said.trim().to_string(), text.trim().to_string());
    (!text.is_empty() && said::only_the_day(&said)).then_some(Dictated { said, text })
}

/// The post of `reading` with the owner's text in it, as it was dictated. Reeve only adds the AI
/// label. A reading that is not a post on the page stays as it is.
pub(super) fn with_dictated(reading: Reading, d: &Dictated, request: &Request) -> Reading {
    let Reading::Parts {
        mut parts,
        mut notes,
    } = reading
    else {
        return reading;
    };
    if parts.whom != Whom::Page || !matches!(parts.what, What::Text { .. }) {
        return Reading::Parts { parts, notes };
    }
    let lang = words_lang(&tokens_of(&d.said), request.lang());
    let room = crate::plan::MAX_TEXT - label(lang).encode_utf16().count() - 1;
    if d.text.encode_utf16().count() > room {
        // Never cut by itself: the owner is shown how much fits.
        let mut cut = String::new();
        for word in d.text.split_whitespace() {
            let more = format!("{cut} {word}");
            if more.trim().encode_utf16().count() > room {
                break;
            }
            cut = more.trim().to_string();
        }
        return Reading::Cannot(Cannot::AskText {
            why: Doubt::Long,
            guess: format!("{}: {cut}", d.said),
        });
    }
    parts.what = What::Text {
        message: format!("{} {}", d.text, label(lang)),
    };
    notes.retain(|n| !matches!(n, Note::TextFromWords | Note::Unused { .. }));
    notes.push(Note::TextAsSaid);
    Reading::Parts { parts, notes }
}
