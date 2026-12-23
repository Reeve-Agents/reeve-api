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
    after_due, days_before, has_any, number, time_of, tokens_of, Cannot, Hm, Later, Note, Reading,
    Request,
};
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

const POST: &[&str] = &[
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

const SEND: &[&str] = &["send", "kirim", "broadcast", "blast", "kirimkan", "message"];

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

const DRAFT: &[&str] = &[
    "draft",
    "draf",
    "prepare",
    "siapin",
    "siapkan",
    "siapkanlah",
    "rekap",
];

/// Words that tell Reeve who gets it: the owner, as the object of a verb.
const ME: &[&str] = &["me", "aku", "saya", "gue", "gw", "myself"];
const TELL: &[&str] = &[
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
const STOP: &[&str] = &[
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
    if let Reading::Parts { notes, .. } = &mut reading {
        if wishes(tokens, lower) > 1 {
            notes.push(Note::SecondWish);
        }
    }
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
            Some(again) => page_post(request, tokens, lower, again),
        });
    }
    if has_any(tokens, PAY) && has_any(tokens, DRAFT) && !people {
        return Some(match again {
            None => Reading::Cannot(Cannot::NoWhen),
            Some(again) => pay_draft(request, lower, again),
        });
    }
    let sends = has_any(tokens, SEND) || (has_any(tokens, TELL) && !to_me);
    if let (true, true, Some(_), false) = (people, sends, &again, due_thing) {
        return Some(Reading::Cannot(Cannot::Repeat));
    }
    match (to_me, again) {
        (true, Some(again)) => Some(owner_notice(request, tokens, lower, again)),
        _ => None,
    }
}

/// How many different wishes the words hold: a post, a pay draft, a number at its limit, a
/// reminder about a due day. Only the first is set up, and the owner is told.
pub(super) fn wishes(tokens: &[String], lower: &str) -> usize {
    let due = days_before(tokens, lower).is_some() || after_due(tokens, lower);
    let kinds = [
        has_any(tokens, POST),
        has_any(tokens, PAY) && has_any(tokens, DRAFT),
        is_low(tokens, lower),
        due,
    ];
    kinds.iter().filter(|k| **k).count()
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
    // The day of the month: "tanggal 25", "the 25th".
    let on_day = tokens.iter().enumerate().find_map(|(i, t)| {
        let tgl = i > 0 && matches!(tokens[i - 1].as_str(), "tanggal" | "tgl");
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

fn weekday(t: &str) -> Option<Weekday> {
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
    let at = match time_of(lower) {
        Some(t) if t.secs() < Hm::EARLIEST.secs() => {
            notes.push(Note::EarlyTimeMoved);
            Hm::EARLIEST
        }
        Some(t) => t,
        None => Hm::EARLIEST,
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

/// The owner's own words about the subject, without the verbs and the words about when. No word
/// with a digit: Reeve never makes up a number. At most six words.
fn subject(words: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for w in words.split(|c: char| !c.is_alphanumeric()) {
        let low = w.to_lowercase();
        let skip = w.is_empty()
            || STOP.contains(&low.as_str())
            || weekday(&low).is_some()
            || weekday(low.trim_end_matches('s')).is_some()
            || TELL.contains(&low.as_str())
            || ME.contains(&low.as_str())
            || w.chars().any(|c| c.is_ascii_digit())
            || number(&low).is_some();
        if !skip && out.len() < 6 {
            out.push(low);
        }
    }
    let text = out.join(" ");
    let mut letters = text.chars();
    match letters.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), letters.as_str()),
        None => String::new(),
    }
}

/// The words the text is made from: all of them, or, when they hold two wishes, the first part.
fn clause(words: &str, tokens: &[String], lower: &str) -> String {
    if wishes(tokens, lower) < 2 {
        return words.to_string();
    }
    let mut out: Vec<&str> = Vec::new();
    for w in words.split_whitespace() {
        let low = w.to_lowercase();
        if matches!(
            low.trim_matches(|c: char| !c.is_alphanumeric()),
            "and" | "then" | "also" | "dan" | "lalu" | "terus" | "serta" | "kemudian"
        ) {
            break;
        }
        out.push(w);
    }
    out.join(" ")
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

fn page_post(request: &Request, tokens: &[String], lower: &str, again: When2) -> Reading {
    let lang = request.lang();
    let mut notes = vec![Note::TextFromWords];
    let minute = minute(lower, &mut notes);
    let topic = subject(&clause(request.words(), tokens, lower));
    let message = match topic.is_empty() {
        true => pick(
            lang,
            "There is something new at our shop. Come and see us!",
            "Ada yang baru di toko kami. Mampir dan lihat sendiri!",
        ),
        false => format!(
            "{topic}. {}",
            pick(lang, "Come and see us!", "Mampir dan lihat sendiri!")
        ),
    };
    Reading::Parts {
        parts: Parts {
            name: both_of("Posts on your page", "Unggahan di halaman Anda"),
            when: when(again, &mut notes),
            minute,
            whom: Whom::Page,
            what: What::Text {
                message: format!("{message} {}", label(lang)),
            },
            place: Place::Page,
        },
        notes,
    }
}

fn owner_notice(request: &Request, tokens: &[String], lower: &str, again: When2) -> Reading {
    let lang = request.lang();
    let mut notes = vec![Note::TextFromWords];
    let minute = minute(lower, &mut notes);
    let topic = subject(&clause(request.words(), tokens, lower));
    let message = match topic.is_empty() {
        true => pick(
            lang,
            "Your reminder from Reeve.",
            "Pengingat Anda dari Reeve.",
        ),
        false => format!("{} {topic}.", pick(lang, "Reminder:", "Pengingat:")),
    };
    Reading::Parts {
        parts: Parts {
            name: both_of("Reminders for you", "Pengingat untuk Anda"),
            when: when(again, &mut notes),
            minute,
            whom: Whom::Owner,
            what: What::Text {
                message: format!("{message} {}", label(lang)),
            },
            place: Place::Inbox,
        },
        notes,
    }
}

fn pay_draft(request: &Request, lower: &str, again: When2) -> Reading {
    let lang = request.lang();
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
    let lang = request.lang();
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
