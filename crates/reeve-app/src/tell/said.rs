//! Every word of a wish has a place (T-WF-956). A post or a notice is read word by word, and each
//! word ends up in exactly one of these:
//!
//! - the verb ("post", "remind me");
//! - the day, the date or the time of day (the first of each, no more);
//! - a small word that only fills the sentence ("please", "on my page");
//! - the text of the post or the notice;
//! - left over.
//!
//! The text of a post is only the phrase right after the word for posting. It stops at the first
//! border: a day or date, a comma, a colon, a full stop, a joiner, another verb the reader knows,
//! a word for the owner, or a number. What is left over is never put into the text and never
//! dropped in silence: it is a wish of its own, or it is quoted back to the owner, or, when it
//! holds a second day or date, nothing is set up and the owner is asked.

use super::repeat::{weekday, DRAFT, JOINERS, ME, POST, SEND, STOP, TELL};

/// The most words of a guess.
const GUESS_WORDS: usize = 12;

/// One word of the owner's sentence.
#[derive(Debug, Clone)]
pub(super) struct Tok {
    raw: String,
    /// Without the signs around it; in the owner's own letters.
    bare: String,
    low: String,
    /// The sign it ended with, if one of `, ; . ! ? :`.
    end: char,
}

pub(super) fn toks(words: &str) -> Vec<Tok> {
    words
        .split_whitespace()
        .map(|raw| {
            let bare = raw.trim_matches(|c: char| !c.is_alphanumeric() && c != '&');
            Tok {
                raw: raw.to_string(),
                low: bare.to_lowercase(),
                bare: bare.to_string(),
                end: raw
                    .chars()
                    .last()
                    .filter(|c| ",;.!?:".contains(*c))
                    .unwrap_or(' '),
            }
        })
        .filter(|t| !t.bare.is_empty())
        .collect()
}

/// Small words that only fill a sentence. At the edge of a text they are not part of it.
const SMALL: &[&str] = &[
    "a", "an", "the", "my", "our", "your", "to", "for", "on", "in", "at", "of", "please", "pls",
    "can", "could", "would", "you", "that", "is", "are", "tolong", "mohon", "ya", "dong", "deh",
    "nih", "aja", "saja", "bisa", "buat", "untuk", "di", "ke", "yang", "kita", "kak", "pada",
];

/// Words that start something else: a joiner, a "but", a "do not", an "if".
const BORDER: &[&str] = &[
    "sama", "atau", "or", "but", "tapi", "sambil", "while", "jangan", "dont", "don't", "lupa",
    "forget", "juga", "kalau", "jika", "if", "when", "karena", "because", "supaya", "agar", "biar",
    "except", "kecuali", "lagi",
];

/// More verbs the reader knows, next to the ones for posting, telling and drafting.
const VERBS: &[&str] = &[
    "check",
    "cek",
    "count",
    "hitung",
    "turn",
    "matikan",
    "nyalakan",
    "stop",
    "hentikan",
    "cancel",
    "batalkan",
    "delete",
    "hapus",
    "change",
    "ubah",
    "pay",
    "bayar",
    "bayarkan",
    "buy",
    "beli",
    "call",
    "telepon",
    "hubungi",
    "order",
    "pesan",
    "make",
    "bikin",
    "prepare",
    "siapin",
    "siapkan",
    "close",
    "tutup",
    "open",
    "buka",
    "update",
    "ganti",
    "remove",
    "add",
    "tambah",
    "tambahkan",
    "write",
    "tulis",
];

/// "buka" after "jam": the hours a place is open, no second wish.
fn hours_word(before: &str, low: &str) -> bool {
    matches!(before, "jam" | "hours") && matches!(low, "buka" | "tutup" | "open" | "close")
}

fn is_verb(low: &str) -> bool {
    POST.contains(&low)
        || TELL.contains(&low)
        || SEND.contains(&low)
        || DRAFT.contains(&low)
        || VERBS.contains(&low)
}

/// The verbs of the wishes themselves: posting, telling, sending, drafting.
fn is_core_verb(low: &str) -> bool {
    POST.contains(&low) || TELL.contains(&low) || SEND.contains(&low) || DRAFT.contains(&low)
}

fn small(low: &str) -> bool {
    SMALL.contains(&low)
}

fn has_digit(low: &str) -> bool {
    low.chars().any(|c| c.is_ascii_digit())
}

fn joiner(t: &Tok) -> bool {
    JOINERS.contains(&t.low.as_str()) || BORDER.contains(&t.low.as_str())
}

// ---- the day and the time ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mark {
    No,
    /// Part of a day, a date or "every ...".
    Day,
    /// Part of a time of day.
    Clock,
}

fn every_word(low: &str) -> bool {
    matches!(low, "every" | "each" | "tiap" | "setiap")
}

fn every_kind(low: &str) -> bool {
    every_word(low)
        || matches!(
            low,
            "weekly" | "daily" | "mingguan" | "harian" | "monthly" | "bulanan" | "everyday"
        )
}

fn day_name(low: &str, prev: Option<&str>, prev_is_day: bool) -> bool {
    const SHORT: &[&str] = &[
        "mon", "tue", "tues", "wed", "thu", "thur", "thurs", "fri", "sat", "sun", "jum",
    ];
    if low == "minggu" {
        return false;
    }
    if SHORT.contains(&low) {
        return prev_is_day || prev.is_some_and(|p| every_word(p) || matches!(p, "on" | "pada"));
    }
    let plural = low.len() > 3 && low.ends_with('s') && weekday(&low[..low.len() - 1]).is_some();
    weekday(low).is_some() || plural
}

fn ordinal(low: &str) -> bool {
    let digits = low.chars().take_while(char::is_ascii_digit).count();
    digits > 0 && matches!(&low[digits..], "st" | "nd" | "rd" | "th")
}

/// A time of day written as digits: its hour, and the tail after the hour and minutes.
fn clock_of(low: &str) -> Option<&str> {
    let digits = low.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 || digits > 2 {
        return None;
    }
    let mut rest = &low[digits..];
    let b = rest.as_bytes();
    if b.len() >= 3 && matches!(b[0], b':' | b'.') && b[1].is_ascii_digit() && b[2].is_ascii_digit()
    {
        rest = &rest[3..];
    }
    matches!(rest, "" | "am" | "pm" | "a.m" | "p.m").then_some(rest)
}

fn day_part(low: &str) -> bool {
    matches!(low, "am" | "pm" | "pagi" | "siang" | "sore" | "malam")
}

/// The words that say the part of the day a few words away from the hour at `i`, with the little words
/// between: "7 in the evening", "nanti malam jam 7", "at night 7 o'clock". Empty when there are none.
fn part_words(t: &[Tok], after: usize, lead: usize, marker: bool) -> Vec<usize> {
    const PARTS: [&str; 12] = [
        "pagi",
        "siang",
        "sore",
        "malam",
        "subuh",
        "morning",
        "noon",
        "afternoon",
        "evening",
        "night",
        "tonight",
        "midday",
    ];
    const SKIP: [&str; 10] = [
        "nanti", "besok", "sekitar", "around", "about", "in", "the", "at", "di", "pada",
    ];
    let mut found = Vec::new();
    let after = (after..t.len()).take(3);
    let before_from = if marker { lead.saturating_sub(1) } else { lead };
    let before = (0..before_from).rev().take(3);
    for side in [after.collect::<Vec<_>>(), before.collect::<Vec<_>>()] {
        let mut between = Vec::new();
        for k in side {
            let low = t[k].low.as_str();
            if PARTS.contains(&low) {
                found.extend(between);
                found.push(k);
                break;
            } else if SKIP.contains(&low) {
                between.push(k);
            } else {
                break;
            }
        }
    }
    found
}

/// Which words say the day, the date and the time of day.
pub(super) fn marks(t: &[Tok]) -> Vec<Mark> {
    let n = t.len();
    let mut m = vec![Mark::No; n];
    let low = |i: usize| t.get(i).map(|x| x.low.as_str());
    for i in 0..n {
        let (this, prev, next) = (
            t[i].low.as_str(),
            i.checked_sub(1).and_then(low),
            low(i + 1),
        );
        let day = day_name(this, prev, i > 0 && m[i - 1] == Mark::Day)
            || every_kind(this)
            || (matches!(this, "day" | "hari" | "week" | "minggu" | "month" | "bulan")
                && prev.is_some_and(every_word))
            || (this == "hari" && next.is_some_and(|x| x == "minggu" || day_name(x, None, true)))
            || (this == "minggu" && prev == Some("hari"))
            || matches!(this, "tanggal" | "tgl")
            || (this.len() <= 2
                && this.chars().all(|c| c.is_ascii_digit())
                && matches!(prev, Some("tanggal" | "tgl")))
            || ordinal(this);
        if day {
            m[i] = Mark::Day;
        }
    }
    for i in 0..n {
        if m[i] != Mark::No {
            continue;
        }
        let this = t[i].low.as_str();
        let next_day = m.get(i + 1) == Some(&Mark::Day);
        let after_day = i > 0 && m[i - 1] == Mark::Day;
        let day = match this {
            "on" | "pada" => next_day,
            "the" => low(i + 1).is_some_and(ordinal),
            "of" => after_day && ordinal(&t[i - 1].low) && next_day,
            _ => {
                JOINERS.contains(&this)
                    && after_day
                    && low(i + 1).is_some_and(|x| day_name(x, None, true))
            }
        };
        if day {
            m[i] = Mark::Day;
        }
    }
    // The first time of day only, as the clock reads it.
    for i in 0..n {
        if m[i] != Mark::No {
            continue;
        }
        let (this, prev, next) = (
            t[i].low.as_str(),
            i.checked_sub(1).and_then(low),
            low(i + 1),
        );
        if let Some(tail) = clock_of(this) {
            // "jam setengah 4": half past three, with "setengah" between the marker and the hour.
            let half = prev == Some("setengah")
                && i >= 2
                && matches!(t[i - 2].low.as_str(), "jam" | "pukul" | "at");
            let marker = prev.is_some_and(|p| matches!(p, "at" | "jam" | "pukul"))
                || (i > 0 && t[i - 1].raw == "@")
                || half;
            let lead = if half { i - 1 } else { i };
            let minutes = matches!(next, Some("lewat" | "lebih" | "kurang"))
                && low(i + 2).is_some_and(|x| x.chars().all(|c| c.is_ascii_digit()));
            let after = match (minutes, low(i + 3)) {
                (true, Some("menit")) => i + 4,
                (true, _) => i + 3,
                _ => i + 1,
            };
            let around = part_words(t, after, lead, marker);
            let part = !tail.is_empty() || next.is_some_and(day_part) || !around.is_empty();
            // "15.30": a dot after an hour that is only an hour on the 24 hour clock.
            let late = this
                .split_once('.')
                .is_some_and(|(h, _)| h.parse::<u32>().is_ok_and(|h| h >= 13));
            if this.contains(':') || late || marker || part {
                m[i] = Mark::Clock;
                for k in around {
                    if m[k] == Mark::No {
                        m[k] = Mark::Clock;
                    }
                }
                if marker && m[i - 1] == Mark::No {
                    m[i - 1] = Mark::Clock;
                }
                if half && m[i - 2] == Mark::No {
                    m[i - 2] = Mark::Clock;
                }
                // "jam 3 lewat 15 menit": the minutes after the hour belong to it.
                if minutes {
                    m[i + 1] = Mark::Clock;
                    m[i + 2] = Mark::Clock;
                    if matches!(low(i + 3), Some("menit")) {
                        m[i + 3] = Mark::Clock;
                    }
                }
                if tail.is_empty() && next.is_some_and(day_part) {
                    m[i + 1] = Mark::Clock;
                }
                return in_the(t, m);
            }
        }
    }
    in_the(t, m)
}

/// "in the morning", "at night", and "pagi" on its own: all of them are a time of day, and the
/// morning is where Reeve starts anyway.
fn in_the(t: &[Tok], mut m: Vec<Mark>) -> Vec<Mark> {
    for i in 0..t.len() {
        let l = |k: usize| t.get(i + k).map(|x| x.low.as_str());
        if m[i] == Mark::No
            && ((t[i].low == "in"
                && l(1) == Some("the")
                && matches!(l(2), Some("morning" | "afternoon" | "evening")))
                || (t[i].low == "at" && l(1) == Some("night")))
        {
            let len = if t[i].low == "in" { 3 } else { 2 };
            m[i..i + len].fill(Mark::Clock);
        }
        if m[i] == Mark::No && t[i].low == "pagi" {
            m[i] = Mark::Clock;
        }
    }
    m
}

/// The index of the run of day words each word belongs to. "Every Monday, every Friday" is two.
fn runs(t: &[Tok], m: &[Mark]) -> Vec<Option<usize>> {
    let weekday_word =
        |low: &str| weekday(low).is_some() || weekday(low.trim_end_matches('s')).is_some();
    let mut count = 0;
    let mut out = Vec::with_capacity(m.len());
    for (i, mark) in m.iter().enumerate() {
        if *mark != Mark::Day {
            out.push(None);
            continue;
        }
        let next = t.get(i + 1).map_or("", |x| x.low.as_str());
        let again = i > 0
            && every_word(&t[i].low)
            && (weekday_word(&t[i - 1].low)
                || t[i - 1].end != ' '
                || weekday_word(next)
                || matches!(next, "tanggal" | "tgl")
                || ordinal(next));
        if i == 0 || m[i - 1] != Mark::Day || again {
            count += 1;
        }
        out.push(Some(count - 1));
    }
    out
}

// ---- what was said ----

/// What was left over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Left {
    Nothing,
    /// Words that mean nothing to the reader. They are quoted back.
    Words(String),
    /// Words with a verb of their own: a wish to say again.
    Wish(String),
    /// A second day or date, and no wish of its own to go with it.
    TwoDays,
}

#[derive(Debug, Clone)]
pub(super) struct Said {
    /// The owner's verb as written, for the guess.
    verb: String,
    /// The words that belong to the verb, in the owner's letters.
    pub text: Vec<String>,
    /// The day and the time as the owner wrote them, for the guess.
    when: String,
    pub left: Left,
    /// What the text could be, when it is empty.
    pub guess_text: String,
    /// The words that were not used stand right behind the text, in one piece: they can be put
    /// back where they were.
    pub adjacent: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Role {
    Open,
    Verb,
    Small,
    Time,
    Text,
}

/// How many words from `i` say "on my page".
fn place_len(t: &[Tok], i: usize) -> usize {
    let low = |k: usize| t.get(i + k).map(|x| x.low.as_str());
    let mut k = 0;
    if low(k).is_some_and(|w| matches!(w, "on" | "in" | "at" | "di" | "ke" | "pada")) {
        k += 1;
    }
    if low(k).is_some_and(|w| matches!(w, "my" | "our" | "your" | "the" | "a" | "an")) {
        k += 1;
    }
    if low(k).is_some_and(|w| matches!(w, "page" | "halaman")) {
        k += 1;
        if low(k).is_some_and(|w| matches!(w, "saya" | "aku" | "kami" | "kita" | "ku" | "anda")) {
            k += 1;
        }
        return k;
    }
    0
}

fn joined(t: &[Tok], idx: &[usize]) -> String {
    let words: Vec<&str> = idx.iter().map(|&i| t[i].bare.as_str()).collect();
    words.join(" ")
}

/// What the words hold, word by word. `post` says whether the verb is one for posting; otherwise
/// the verb is "remind me" and its kin, and the rule for the text is softer: everything between
/// the first and the last word that matters is the owner's own text.
fn account(words: &str, post: bool) -> Option<Said> {
    let t = toks(words);
    let n = t.len();
    let m = marks(&t);
    let run = runs(&t, &m);
    let mut role = vec![Role::Open; n];
    for i in 0..n {
        let first_day = run[i] == Some(0);
        if m[i] == Mark::Clock || first_day {
            role[i] = Role::Time;
        }
    }
    // A run of only "weekly" or "bulanan" says again what the first run said: it is not a day.
    let redundant = |r: usize| {
        (0..n)
            .filter(|&i| run[i] == Some(r))
            .all(|i| every_kind(&t[i].low) && !every_word(&t[i].low))
    };
    for i in 0..n {
        if run[i].is_some_and(|r| r > 0 && redundant(r)) {
            role[i] = Role::Time;
        }
    }
    let second_day = (0..n).any(|i| run[i].is_some_and(|r| r > 0) && role[i] != Role::Time);
    // The verb.
    let (v, verb_end) = if post {
        let v = t.iter().position(|x| POST.contains(&x.low.as_str()))?;
        (v, v + 1)
    } else {
        let at = |i: usize| t.get(i).map(|x| x.low.as_str());
        let v = (0..n).find(|&i| TELL.contains(&t[i].low.as_str()) || at(i) == Some("let"))?;
        let mut e = v;
        if at(v) == Some("let") && at(v + 1) == Some("me") && at(v + 2) == Some("know") {
            e = v + 3;
        } else {
            while e < n && TELL.contains(&t[e].low.as_str()) {
                e += 1;
            }
            if e < n && ME.contains(&t[e].low.as_str()) {
                e += 1;
            }
        }
        (v, e)
    };
    role[v..verb_end].fill(Role::Verb);
    // Before the verb: only the day, the time and small words are accounted for.
    for i in 0..v {
        if role[i] == Role::Open && small(&t[i].low) {
            role[i] = Role::Small;
        }
    }
    let mut text: Vec<usize> = Vec::new();
    let mut i = verb_end;
    if post {
        // Small words and "on my page", then the phrase up to its first border.
        while i < n && role[i] == Role::Open && m[i] == Mark::No {
            let p = place_len(&t, i);
            if p > 0 {
                role[i..i + p].fill(Role::Small);
                i += p;
            } else if small(&t[i].low)
                || (POST.contains(&t[i].low.as_str()) && i > verb_end && small(&t[i - 1].low))
            {
                // "a post" is the thing itself, not another verb.
                role[i] = Role::Small;
                i += 1;
            } else {
                break;
            }
        }
        while i < n && role[i] == Role::Open {
            let word = &t[i];
            let border = m[i] != Mark::No
                || joiner(word)
                || (if text.is_empty() {
                    // At the start the common words that may be a verb or not ("open", "call")
                    // are the owner's text.
                    is_core_verb(&word.low)
                } else {
                    // "jam buka" and "opening hours" are the owner's text, not a second verb.
                    is_verb(&word.low) && !hours_word(&t[text[text.len() - 1]].low, &word.low)
                })
                || ME.contains(&word.low.as_str())
                || has_digit(&word.low)
                || word.end == ':'
                || place_len(&t, i) > 0;
            if border {
                break;
            }
            text.push(i);
            i += 1;
            if matches!(word.end, ',' | ';' | '.' | '!' | '?') {
                break;
            }
        }
        while text.last().is_some_and(|&k| small(&t[k].low)) {
            text.pop();
        }
        for &k in &text {
            role[k] = Role::Text;
        }
        // Small words right after the phrase, "on my page" and the like.
        let mut j = text.last().map_or(i, |&k| k + 1);
        while j < n {
            if role[j] != Role::Open {
                j += 1;
                continue;
            }
            let p = place_len(&t, j);
            if p > 0 {
                role[j..j + p].fill(Role::Small);
                j += p;
            } else if small(&t[j].low) {
                role[j] = Role::Small;
                j += 1;
            } else {
                break;
            }
        }
    } else {
        // The owner's own words, from the first that matters to the last, up to a second verb.
        let cut = (verb_end..n)
            .find(|&k| {
                let w = t[k].low.as_str();
                POST.contains(&w)
                    || SEND.contains(&w)
                    || (TELL.contains(&w)
                        && t.get(k + 1).is_some_and(|x| ME.contains(&x.low.as_str())))
            })
            .unwrap_or(n);
        // A second day or date ends the text too.
        let cut = (verb_end..cut)
            .find(|&k| run[k].is_some_and(|r| r > 0))
            .unwrap_or(cut);
        let open: Vec<usize> = (0..cut)
            .filter(|&k| role[k] == Role::Open && m[k] == Mark::No)
            .collect();
        let edge = |k: usize| small(&t[k].low) || STOP.contains(&t[k].low.as_str());
        if let (Some(a), Some(b)) = (
            open.iter().position(|&k| !edge(k)),
            open.iter().rposition(|&k| !edge(k)),
        ) {
            text = open[a..=b].to_vec();
        }
        for &k in &open {
            role[k] = if text.contains(&k) {
                Role::Text
            } else {
                Role::Small
            };
        }
    }
    // What is left: words nothing took, and the second day.
    let open: Vec<usize> = (0..n).filter(|&k| role[k] == Role::Open).collect();
    let left = if open.is_empty() {
        Left::Nothing
    } else if open.iter().any(|&k| is_verb(&t[k].low)) {
        let first = open
            .iter()
            .position(|&k| !joiner(&t[k]))
            .map_or(open[0], |p| open[p]);
        let from: Vec<usize> = (first..n).filter(|&k| role[k] == Role::Open).collect();
        Left::Wish(joined(&t, &from))
    } else if second_day {
        Left::TwoDays
    } else {
        Left::Words(joined(&t, &open))
    };
    let when: Vec<usize> = (0..n).filter(|&k| role[k] == Role::Time).collect();
    let guess_text = match &left {
        Left::Words(w) if text.is_empty() => {
            let skip = w
                .split_whitespace()
                .take_while(|x| JOINERS.contains(&x.to_lowercase().as_str()))
                .count();
            w.split_whitespace()
                .skip(skip)
                .take(GUESS_WORDS)
                .collect::<Vec<_>>()
                .join(" ")
        }
        _ => String::new(),
    };
    let adjacent = matches!(left, Left::Words(_))
        && text.last().is_some_and(|&last| {
            open.first() == Some(&(last + 1)) && open.windows(2).all(|w| w[1] == w[0] + 1)
        });
    Some(Said {
        verb: joined(&t, &(v..verb_end).collect::<Vec<_>>()),
        text: text.iter().map(|&k| t[k].bare.to_lowercase()).collect(),
        when: joined(&t, &when),
        left,
        guess_text,
        adjacent,
    })
}

/// The text of a post: only what the owner said right after the word for posting.
pub(super) fn post(words: &str) -> Option<Said> {
    account(words, true)
}

/// The text of a notice to the owner.
pub(super) fn notice(words: &str) -> Option<Said> {
    account(words, false)
}

impl Said {
    /// The day and the time of day these words say, as written.
    pub fn when(&self) -> String {
        self.when.clone()
    }

    /// The sentence that would say it right: the verb, the text and the day, as the owner wrote
    /// them. Pressing it fills the box.
    pub fn sentence(&self, text: &str) -> String {
        [self.verb.as_str(), text, self.when.as_str()]
            .iter()
            .filter(|p| !p.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Words that say only a verb for posting and a day, and nothing about what to post: the part of a
/// dictated sentence that comes before the text.
pub(super) fn only_the_day(words: &str) -> bool {
    post(words).is_some_and(|said| {
        said.text.is_empty() && said.left == Left::Nothing && !said.when.is_empty()
    })
}
