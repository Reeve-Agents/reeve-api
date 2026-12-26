//! The check of a card (T-CN-755, second PR): the one place that decides whether a card is good.
//! `scripts/checks/check-cards.mjs` only runs this code. A card is refused by the name of the part
//! that is wrong, with a sentence for a builder; nothing is repaired and nothing is guessed.
//!
//! The age of the terms is not a refusal: a card whose terms were read more than 90 days ago still
//! reads, and makes no change until it is read again (`Verdict::changing`). The day comes in as a
//! number, so that the clock is Reeve's own at run time and never `npm run check`'s.

use super::{
    Ask, Card, Change, Cost, Count, FileRead, Lane, Money, Read, Recorded, Right, Speed, Terms,
    Usual, Way, WayKind, Word, FIELDS, PARTS,
};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeSet;
use std::fmt;
use std::path::Path;

/// Terms that were read longer ago than this stop every change.
pub const TERMS_DAYS: i64 = 90;

/// The most characters of an id (it is also the name of a folder).
pub const ID_MAX: usize = 64;

/// Words that say that a field holds a person, whatever else its name says.
const PERSON_WORDS: [&str; 19] = [
    "phone",
    "telp",
    "hp",
    "handphone",
    "email",
    "mail",
    "address",
    "alamat",
    "note",
    "catatan",
    "buyer",
    "pembeli",
    "customer",
    "recipient",
    "receiver",
    "penerima",
    "contact",
    "kontak",
    "username",
];

/// "name" and "nama" say it only when the name is not the name of a thing.
const NAME_WORDS: [&str; 2] = ["name", "nama"];

/// Words that make a "name" the name of a thing, a place or a service and not of a person.
const THING_WORDS: [&str; 20] = [
    "product",
    "produk",
    "item",
    "barang",
    "warehouse",
    "gudang",
    "provider",
    "carrier",
    "courier",
    "kurir",
    "shipping",
    "shop",
    "store",
    "toko",
    "sku",
    "category",
    "kategori",
    "variation",
    "brand",
    "channel",
];

/// Words that make a heading a figure: a person's name is never an amount.
const MONEY_WORDS: [&str; 22] = [
    "fee", "fees", "amount", "price", "total", "subtotal", "paid", "refund", "discount", "voucher",
    "rebate", "cost", "charge", "tax", "taxes", "harga", "biaya", "jumlah", "potongan", "ongkir",
    "ongkos", "tarif",
];

/// One reason for refusing a card: the part, as named in `PARTS` (or `card` for what is wrong with
/// the file as a whole), and a sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub part: &'static str,
    pub why: String,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.part, self.why)
    }
}

/// What the check says about one card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    /// The card, when the file could be read as one.
    pub card: Option<Card>,
    /// Empty: the card is good.
    pub refusals: Vec<Refusal>,
    /// Things to know that refuse nothing (a card that is due).
    pub notes: Vec<String>,
    /// Headings of the card that no real file has shown (`read[].file.unseen`), by the name of the
    /// thing and the heading. The card may read and show; the screen says so. It changes nothing.
    pub unseen: Vec<(String, String)>,
    /// Reading may start: the card is good and its lane is not off.
    pub reading: bool,
    /// A change may be made: the card is good, it may read, and its terms are 90 days old at most.
    pub changing: bool,
}

impl Verdict {
    pub fn accepted(&self) -> bool {
        self.refusals.is_empty()
    }
}

/// A day as the number of days since 1970-01-01, or `None` for a day that does not exist.
pub fn parse_day(text: &str) -> Option<i64> {
    let b = text.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let digits = |from: usize, to: usize| -> Option<i64> {
        let part = &text[from..to];
        part.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| part.parse().ok())?
    };
    let (y, m, d) = (digits(0, 4)?, digits(5, 7)?, digits(8, 10)?);
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let longest = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    if !(1..=longest).contains(&d) {
        return None;
    }
    Some(days_from_civil(y, m, d))
}

/// Howard Hinnant's algorithm.
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn part_of(field: &str) -> &'static str {
    match field {
        "id" | "version" | "lane" => PARTS[0],
        other => PARTS
            .iter()
            .find(|p| **p == other)
            .copied()
            .unwrap_or("card"),
    }
}

fn read_as<'de, T: Deserialize<'de>>(v: &'de Value) -> Result<(), String> {
    T::deserialize(v).map(|_| ()).map_err(|e| e.to_string())
}

/// Reads one field of the file as what it should be, alone, so that the part that is wrong is named.
fn typed(field: &str, v: &Value) -> Result<(), String> {
    match field {
        "id" | "gone" => read_as::<String>(v),
        "version" => read_as::<u32>(v),
        "lane" => read_as::<Lane>(v),
        "right" => read_as::<Right>(v),
        "way" => read_as::<Way>(v),
        "asks" => read_as::<Vec<Ask>>(v),
        "read" => read_as::<Vec<Read>>(v),
        "change" => read_as::<Vec<Change>>(v),
        "count" => read_as::<Count>(v),
        "money" => read_as::<Money>(v),
        "usual" => read_as::<Usual>(v),
        "speed" => read_as::<Speed>(v),
        "cost" => read_as::<Cost>(v),
        "terms" => read_as::<Terms>(v),
        "recorded" => read_as::<Recorded>(v),
        "words" => read_as::<Vec<Word>>(v),
        _ => Ok(()),
    }
}

fn refuse(part: &'static str, why: impl Into<String>) -> Refusal {
    Refusal {
        part,
        why: why.into(),
    }
}

/// The text of a card file, read as a card, or the parts that are missing or have the wrong form.
fn parse(text: &str) -> Result<Card, Vec<Refusal>> {
    let value: Value = serde_json::from_str(text)
        .map_err(|e| vec![refuse("card", format!("the file is not JSON: {e}"))])?;
    let Some(object) = value.as_object() else {
        return Err(vec![refuse("card", "the file is not one object")]);
    };
    let mut refusals = Vec::new();
    for key in object.keys() {
        if !FIELDS.contains(&key.as_str()) {
            refusals.push(refuse("card", format!("`{key}` is not a part of a card")));
        }
    }
    for field in FIELDS {
        match object.get(field) {
            // Left out by a place with no figures or no calls: decided with the rest below.
            None if matches!(field, "money" | "speed") => {}
            None => refusals.push(refuse(part_of(field), format!("`{field}` is missing"))),
            Some(v) => {
                if let Err(why) = typed(field, v) {
                    refusals.push(refuse(part_of(field), format!("`{field}`: {why}")));
                }
            }
        }
    }
    if !refusals.is_empty() {
        return Err(refusals);
    }
    serde_json::from_value(value).map_err(|e| vec![refuse("card", e.to_string())])
}

/// Lower case letters, digits and dashes, from a letter.
fn is_slug(text: &str, most: usize) -> bool {
    let mut chars = text.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && text.len() <= most
        && !text.ends_with('-')
        && !text.contains("--")
        && text
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// `https://` and a whole host: lower case labels, at least two, no wildcard, no user, and no
/// path unless `path` says that one may follow.
fn address_problem(url: &str, path: bool) -> Option<String> {
    let Some(rest) = url.strip_prefix("https://") else {
        return Some(format!("`{url}` does not start with https://"));
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, after) = rest.split_at(end);
    if url.contains('*') {
        return Some(format!("`{url}` has a wildcard"));
    }
    if !path && !(after.is_empty() || after == "/") {
        return Some(format!("`{url}` is not a whole host: it has a path"));
    }
    if authority.contains('@') {
        return Some(format!("`{url}` has a user in it"));
    }
    let (host, port) = match authority.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    };
    if port.is_some_and(|p| p.is_empty() || p.len() > 5 || !p.bytes().all(|c| c.is_ascii_digit())) {
        return Some(format!("`{url}` has a port that is not a number"));
    }
    let labels: Vec<&str> = host.split('.').collect();
    let label = |l: &&str| {
        !l.is_empty()
            && l.len() <= 63
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
    };
    if labels.len() < 2 || !labels.iter().all(label) {
        return Some(format!("`{url}` has no whole, lower case host"));
    }
    None
}

/// Whether a name of a field says that it can hold a person.
pub fn looks_like_a_person(name: &str) -> bool {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut last_lower = false;
    for c in name.chars() {
        if !c.is_ascii_alphanumeric() {
            words.push(std::mem::take(&mut word));
            last_lower = false;
            continue;
        }
        // `customerName` is two words.
        if c.is_ascii_uppercase() && last_lower {
            words.push(std::mem::take(&mut word));
        }
        last_lower = c.is_ascii_lowercase();
        word.push(c.to_ascii_lowercase());
    }
    words.push(word);
    // "Shipping Fee Paid by Buyer" is money that a buyer paid, not a buyer: a heading with a word of
    // money in it holds an amount.
    let has = |list: &[&str]| words.iter().any(|w| list.contains(&w.as_str()));
    if has(&MONEY_WORDS) {
        return false;
    }
    has(&PERSON_WORDS) || (has(&NAME_WORDS) && !has(&THING_WORDS))
}

fn blank(text: &str) -> bool {
    text.trim().is_empty()
}

/// The card, the folder with the folders of recorded answers (`None`: not looked at), and the day.
fn rules(
    card: &Card,
    folder: Option<&Path>,
    today: i64,
    out: &mut Vec<Refusal>,
) -> (Vec<String>, Vec<(String, String)>) {
    let mut notes = Vec::new();
    let mut unseen = Vec::new();
    let id_part = PARTS[0];

    // id, version, lane: three fields.
    if !is_slug(&card.id, ID_MAX) {
        out.push(refuse(
            id_part,
            format!(
                "`id` is lower case letters, digits and single dashes, from a letter, at most {ID_MAX} characters"
            ),
        ));
    }
    if card.version == 0 {
        out.push(refuse(id_part, "`version` starts at 1"));
    }
    if card.lane == Lane::YourFiles && !matches!(card.way.kind, WayKind::File | WayKind::Hand) {
        out.push(refuse(
            id_part,
            "`lane` 1 is what the owner downloads or types: the way is a file or by hand",
        ));
    }

    // right
    if blank(&card.right.who) || blank(&card.right.proof) {
        out.push(refuse("right", "`who` and `proof` are sentences"));
    }

    // way
    let way = &card.way;
    match way.kind {
        WayKind::File => {
            if way.form.is_none() {
                out.push(refuse("way", "a file has a `form`: xlsx, csv or either"));
            }
        }
        _ if way.form.is_some() => {
            out.push(refuse("way", "only a file has a `form`"));
        }
        _ => {}
    }
    match way.kind {
        WayKind::Key | WayKind::Bridge if way.addresses.is_empty() => {
            out.push(refuse(
                "way",
                "a way that calls says which addresses it may call",
            ));
        }
        WayKind::File | WayKind::Hand if !way.addresses.is_empty() => {
            out.push(refuse("way", "a file and a way by hand call no address"));
        }
        _ => {}
    }
    for address in &way.addresses {
        if let Some(why) = address_problem(address, false) {
            out.push(refuse("way", why));
        }
    }
    let mut ids = BTreeSet::new();
    for demand in &way.demands {
        if !is_slug(&demand.id, ID_MAX) || blank(&demand.text) || !ids.insert(demand.id.as_str()) {
            out.push(refuse(
                "way",
                format!(
                    "demand `{}` has a name that is not one, is twice, or has no sentence",
                    demand.id
                ),
            ));
        }
    }

    // asks
    let mut settled = BTreeSet::new();
    let mut ask_ids = BTreeSet::new();
    for ask in &card.asks {
        if blank(&ask.question) || ask.answers.len() < 2 || ask.answers.iter().any(|a| blank(a)) {
            out.push(refuse(
                "asks",
                format!(
                    "question `{}` has a sentence and at least two answers",
                    ask.id
                ),
            ));
        }
        if !is_slug(&ask.id, ID_MAX) || !ask_ids.insert(ask.id.as_str()) {
            out.push(refuse(
                "asks",
                format!(
                    "question `{}` has a name that is not one or is twice",
                    ask.id
                ),
            ));
        }
        for s in &ask.settles {
            if ids.contains(s.as_str()) {
                settled.insert(s.as_str());
            } else {
                out.push(refuse(
                    "asks",
                    format!(
                        "question `{}` settles `{s}`, which is no demand of the place",
                        ask.id
                    ),
                ));
            }
        }
    }
    for demand in &way.demands {
        if !settled.contains(demand.id.as_str()) {
            out.push(refuse(
                "asks",
                format!("the demand `{}` has no question", demand.id),
            ));
        }
    }

    // read
    let mut kept_names = BTreeSet::new();
    let mut money_kept = false;
    let mut things = BTreeSet::new();
    for thing in &card.read {
        if !is_slug(&thing.thing, ID_MAX) || !things.insert(thing.thing.as_str()) {
            out.push(refuse(
                "read",
                format!(
                    "thing `{}` has a name that is not one or is twice",
                    thing.thing
                ),
            ));
        }
        if thing.keep.is_empty() {
            out.push(refuse("read", format!("`{}` keeps no field", thing.thing)));
        }
        for kept in &thing.keep {
            kept_names.insert(kept.name.as_str());
            money_kept |= matches!(kept.kind, super::KeptKind::Money);
            if matches!(kept.kind, super::KeptKind::Person) || looks_like_a_person(&kept.name) {
                out.push(refuse(
                    "read",
                    format!(
                        "`{}` of `{}` can hold a person: it goes in `drop`, never in `keep`",
                        kept.name, thing.thing
                    ),
                ));
            }
            if thing.drop.contains(&kept.name) {
                out.push(refuse(
                    "read",
                    format!(
                        "`{}` of `{}` is both kept and dropped",
                        kept.name, thing.thing
                    ),
                ));
            }
        }
    }

    // How a file is read (T-CN-757).
    for thing in &card.read {
        if let Some(file) = &thing.file {
            file_rules(card, thing, file, today, out);
            unseen.extend(file.unseen.iter().map(|h| (thing.thing.clone(), h.clone())));
        }
    }

    // change
    let changes_by_file = matches!(way.kind, WayKind::File);
    if changes_by_file && !card.change.is_empty() {
        out.push(refuse(
            "change",
            "a file cannot change anything in the place",
        ));
    }
    let mut changed = BTreeSet::new();
    for change in &card.change {
        let (back, none) = back_of(change);
        if blank(back) || (none && back.trim().len() < 10) {
            out.push(refuse(
                "change",
                format!(
                    "`{}` has a way back, or says that there is none and why",
                    change.thing
                ),
            ));
        }
        let l = &change.limits;
        if l.step_percent.is_none() && l.per_day.is_none() {
            out.push(refuse("change", format!("`{}` has no limit", change.thing)));
        }
        if l.step_percent.is_some_and(|p| !(1..=100).contains(&p)) || l.per_day == Some(0) {
            out.push(refuse(
                "change",
                format!(
                    "`{}`: a step is 1 to 100 percent and a day has at least one change",
                    change.thing
                ),
            ));
        }
        if !changed.insert(change.thing.as_str()) {
            out.push(refuse("change", format!("`{}` is twice", change.thing)));
        }
    }

    // count
    let count = &card.count;
    if count.unique.is_empty() || count.unique.iter().any(|u| blank(u)) || blank(&count.newer) {
        out.push(refuse(
            "count",
            "`unique` has at least one field and `newer` is a field",
        ));
    }
    if !card.read.is_empty() {
        let fields = count.unique.iter().chain([&count.newer]);
        for field in fields.filter(|f| !kept_names.contains(f.as_str())) {
            out.push(refuse(
                "count",
                format!("`{field}` is not a kept field of any thing that is read"),
            ));
        }
    }

    // money
    match &card.money {
        None if money_kept => out.push(refuse(
            "money",
            "`money` is missing: a place that keeps a figure says its unit and names its deductions",
        )),
        Some(money) => {
            let mut fields = BTreeSet::new();
            for d in &money.deductions {
                if blank(&d.field) || blank(&d.name) || !fields.insert(d.field.as_str()) {
                    out.push(refuse(
                        "money",
                        format!("deduction `{}` has a field and a name, once", d.field),
                    ));
                }
            }
        }
        None => {}
    }

    // usual
    if let Some(factor) = card.usual.middle_price_factor {
        if !(1..=5).contains(&factor) {
            out.push(refuse(
                "usual",
                format!("the factor of the middle price is 1 to 5, not {factor}"),
            ));
        }
    }
    if card.usual.version_field.as_deref().is_some_and(blank) {
        out.push(refuse("usual", "`version_field` is a field name"));
    }

    // speed
    let calls = matches!(way.kind, WayKind::Key | WayKind::Bridge);
    match &card.speed {
        None if calls => out.push(refuse(
            "speed",
            "`speed` is missing: a way that calls says how fast it may",
        )),
        Some(_) if !calls => out.push(refuse("speed", "a place with no calls has no speed")),
        Some(s)
            if s.calls_per_minute == 0
                || s.calls_per_day
                    .is_some_and(|d| d == 0 || d < s.calls_per_minute) =>
        {
            out.push(refuse(
                "speed",
                "a minute and a day allow at least one call, and a day at least a minute",
            ));
        }
        Some(_) => {}
        None => {}
    }

    // cost
    if let Cost::Rupiah {
        per_call: None,
        per_month: None,
    } = card.cost
    {
        out.push(refuse(
            "cost",
            "a price in rupiah has a price for a call or for a month, or the card says that no price was found",
        ));
    }

    // terms
    let terms = &card.terms;
    if let Some(why) = address_problem(&terms.link, true) {
        out.push(refuse("terms", why));
    }
    if blank(&terms.rule) {
        out.push(refuse("terms", "`rule` is one sentence"));
    }
    match parse_day(&terms.read_on) {
        None => out.push(refuse("terms", "`read_on` is a day as YYYY-MM-DD")),
        // One day more than today is the same day in another place.
        Some(day) if day > today + 1 => {
            out.push(refuse("terms", "`read_on` is a day that has not come"));
        }
        Some(day) => {
            let age = today - day;
            if age > TERMS_DAYS {
                notes.push(format!(
                    "the terms were read {age} days ago: reading goes on, no change is made, and the card is due"
                ));
            }
        }
    }
    if let Some(note) = card.terms_note(today) {
        notes.push(note);
    }

    // gone
    if blank(&card.gone) {
        out.push(refuse("gone", "says what stays and what the owner does"));
    }

    // recorded
    recorded(card, folder, out);

    // words
    words(card, out);

    (notes, unseen)
}

/// The sentence of a way back, and whether it is the word that there is none.
fn back_of(change: &Change) -> (&str, bool) {
    match &change.back {
        super::WayBack::Undo(s) => (s, false),
        super::WayBack::None(s) => (s, true),
    }
}

/// `read[].file`: the form of a file, taken from public pages, and what it says about itself.
fn file_rules(card: &Card, thing: &Read, file: &FileRead, today: i64, out: &mut Vec<Refusal>) {
    let name = &thing.thing;
    let mut say = |why: String| out.push(refuse("read", format!("`{name}`: {why}")));
    if card.way.kind != WayKind::File {
        say("`file` is for a place that gives files".into());
    }
    if file.sources.is_empty() {
        say("`file` says nowhere where its form was taken from".into());
    }
    for source in &file.sources {
        if let Some(why) = address_problem(&source.link, true) {
            say(format!("source: {why}"));
        }
        match parse_day(&source.read_on) {
            None => say(format!(
                "source `{}`: `read_on` is a day as YYYY-MM-DD",
                source.link
            )),
            Some(day) if day > today + 1 => {
                say(format!(
                    "source `{}`: `read_on` is a day that has not come",
                    source.link
                ));
            }
            Some(_) => {}
        }
    }
    if file.skip_sheets.iter().any(|s| blank(s)) {
        say("`skip_sheets` names sheets".into());
    }
    let Some(form) = file.form.as_object() else {
        say("`form` is one object".into());
        return;
    };
    for own in ["source", "version", "once"] {
        if form.contains_key(own) {
            say(format!(
                "`form` has no `{own}`: it is the id, the version and `count.by` of the card"
            ));
        }
    }
    let Some(columns) = form.get("columns").and_then(Value::as_object) else {
        say("`form` has `columns`".into());
        return;
    };
    if columns.is_empty() {
        say("`form` has at least one column".into());
    }
    let used: BTreeSet<&str> = columns
        .iter()
        .filter(|(_, v)| v.as_str() != Some("nothing"))
        .map(|(k, _)| k.as_str())
        .collect();
    let kept: BTreeSet<&str> = thing.keep.iter().map(|k| k.name.as_str()).collect();
    for field in kept.difference(&used) {
        say(format!(
            "`{field}` is kept but is not a column of the form that is used"
        ));
    }
    for field in used.difference(&kept) {
        say(format!(
            "the column `{field}` is used by the form and is not in `keep`"
        ));
    }
    for field in &thing.drop {
        if columns.contains_key(field) {
            say(format!("`{field}` is dropped and also a column of the form: a dropped field is cut before anything is read"));
        }
    }
    // An alias is another way to write a heading of the form or of `drop`.
    for (alias, target) in &file.aliases {
        if columns.contains_key(alias) || thing.drop.contains(alias) {
            say(format!(
                "the alias `{alias}` is a heading of the form already"
            ));
        }
        if !columns.contains_key(target) && !thing.drop.contains(target) {
            say(format!("the alias `{alias}` points to `{target}`, which is no heading of the form or of `drop`"));
        }
    }
    let mut once = BTreeSet::new();
    for heading in &file.unseen {
        if !columns.contains_key(heading) && !file.aliases.contains_key(heading) {
            say(format!(
                "`{heading}` is said to be unseen and is no heading of the form"
            ));
        }
        if !once.insert(heading.as_str()) {
            say(format!("`{heading}` is unseen twice"));
        }
    }
}

fn recorded(card: &Card, folder: Option<&Path>, out: &mut Vec<Refusal>) {
    let r = &card.recorded;
    let kinds: [(&str, &Vec<String>); 6] = [
        ("good", &r.good),
        ("empty", &r.empty),
        ("broken", &r.broken),
        ("repeated", &r.repeated),
        ("late", &r.late),
        ("hostile", &r.hostile),
    ];
    let mut seen = BTreeSet::new();
    for (kind, names) in kinds {
        if names.is_empty() {
            out.push(refuse(
                "recorded",
                format!("the kind `{kind}` has no recorded answer"),
            ));
        }
        for name in names {
            let plain = !name.is_empty()
                && !name.contains(['/', '\\'])
                && !name.starts_with('.')
                && !name.contains("..");
            if !plain || !name.starts_with(&format!("{kind}-")) || !seen.insert(name.as_str()) {
                out.push(refuse(
                    "recorded",
                    format!(
                        "`{name}` is a plain file name that starts with `{kind}-` and is used once"
                    ),
                ));
                continue;
            }
            if let Some(folder) = folder {
                if !folder.join(&card.id).join(name).is_file() {
                    out.push(refuse(
                        "recorded",
                        format!("`{name}` is not in the folder `{}`", card.id),
                    ));
                }
            }
        }
    }
}

fn words(card: &Card, out: &mut Vec<Refusal>) {
    let sentences = card.sentences();
    let mut have = BTreeSet::new();
    for w in &card.words {
        if !have.insert(w.en.as_str()) {
            out.push(refuse("words", format!("the sentence {:?} is twice", w.en)));
        }
        if !sentences.contains(&w.en.as_str()) {
            out.push(refuse(
                "words",
                format!("{:?} is no sentence of the card", w.en),
            ));
        }
    }
    for sentence in sentences {
        match card.words.iter().find(|w| w.en == sentence) {
            None => out.push(refuse(
                "words",
                format!("the sentence {sentence:?} has no Indonesian"),
            )),
            Some(w) if blank(&w.id) || w.id == w.en => out.push(refuse(
                "words",
                format!("the sentence {sentence:?} has no Indonesian of its own"),
            )),
            Some(_) => {}
        }
    }
}

impl Card {
    /// A line for a card whose terms are more than 60 days old: it will be due soon.
    fn terms_note(&self, today: i64) -> Option<String> {
        let age = today - parse_day(&self.terms.read_on)?;
        (TERMS_DAYS - 30..=TERMS_DAYS)
            .contains(&age)
            .then(|| format!("the terms are {age} days old: they are read again at {TERMS_DAYS}"))
    }
}

/// Judges a card that was read: the rules of every part. `folder` holds the folders of the recorded
/// answers (`None`: the files are not looked at); `today` is the day number of Reeve's clock.
pub fn judge_card(card: Card, folder: Option<&Path>, today: i64) -> Verdict {
    judge_card_with(card, folder, today, &no_more)
}

/// More rules from a crate that knows more than this one (the `Form` of a file is in
/// `reeve-control`): each one gives the refusals of a card.
pub type More<'a> = &'a dyn Fn(&Card) -> Vec<Refusal>;

fn no_more(_: &Card) -> Vec<Refusal> {
    Vec::new()
}

/// [`judge_card`] with more rules.
pub fn judge_card_with(card: Card, folder: Option<&Path>, today: i64, more: More) -> Verdict {
    let mut refusals = Vec::new();
    let (mut notes, unseen) = rules(&card, folder, today, &mut refusals);
    refusals.extend(more(&card));
    if !unseen.is_empty() {
        notes.push(format!(
            "{} heading(s) have not been seen in a real file: the card reads and shows, and changes nothing",
            unseen.len()
        ));
    }
    let mut verdict = finish(Some(card), refusals, notes, today);
    verdict.unseen = unseen;
    verdict.changing &= verdict.unseen.is_empty();
    verdict
}

fn finish(card: Option<Card>, refusals: Vec<Refusal>, notes: Vec<String>, today: i64) -> Verdict {
    let good = refusals.is_empty();
    let off = card
        .as_ref()
        .is_some_and(|c| c.lane == Lane::DataOfOthers && c.cost == Cost::NoPriceFound);
    let fresh = card
        .as_ref()
        .and_then(|c| parse_day(&c.terms.read_on))
        .is_some_and(|d| today - d <= TERMS_DAYS);
    let mut notes = notes;
    if good && off {
        notes.push("no price was found: this place stays off".into());
    }
    let reading = good && !off;
    Verdict {
        card,
        refusals,
        notes,
        unseen: Vec::new(),
        reading,
        changing: reading && fresh,
    }
}

/// Judges the text of a card file. A file that is not a card, or that lacks a part, is refused by the
/// name of the part.
pub fn judge(text: &str, folder: Option<&Path>, today: i64) -> Verdict {
    judge_with(text, folder, today, &no_more)
}

/// [`judge`] with more rules.
pub fn judge_with(text: &str, folder: Option<&Path>, today: i64, more: More) -> Verdict {
    match parse(text) {
        Ok(card) => judge_card_with(card, folder, today, more),
        Err(refusals) => finish(None, refusals, Vec::new(), today),
    }
}

/// Judges a card file in its folder: the recorded answers lie in a folder of the name of the card
/// beside it, and the file is named after the card.
pub fn judge_file(path: &Path, today: i64) -> Verdict {
    judge_file_with(path, today, &no_more)
}

/// [`judge_file`] with more rules.
pub fn judge_file_with(path: &Path, today: i64, more: More) -> Verdict {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) => {
            let why = refuse("card", format!("the file cannot be read: {e}"));
            return finish(None, vec![why], Vec::new(), today);
        }
    };
    let mut verdict = judge_with(&text, path.parent(), today, more);
    let stem = path.file_stem().and_then(|s| s.to_str());
    if let (Some(card), false) = (
        &verdict.card,
        stem == verdict.card.as_ref().map(|c| c.id.as_str()),
    ) {
        verdict.refusals.push(refuse(
            PARTS[0],
            format!("the file is named {stem:?} and the card `{}`", card.id),
        ));
        verdict.reading = false;
        verdict.changing = false;
    }
    verdict
}
