//! T-AG-940: business memory facts (BP-4.1.3.1, BP-4.1.3.2; F-AG-06, SEQ-AG-06, BR-012,
//! BR-014, BR-025).
//!
//! One fact is a plain sentence, where it came from, a date and a confirmed or unconfirmed mark.
//! The store starts empty (KEP-17). The owner can list, confirm, edit and delete. A fact from a
//! file or a message is data: it stays unconfirmed until the owner says yes, and it never drives a
//! price, date or money line. [`MemoryFacts::check_reply`] holds a reply that tries.
//!
//! This is the list of things Reeve knows. The reply rules the owner approved are
//! [`crate::reply_routing::BusinessMemory`]. Every change writes its receipt first, and the receipt
//! holds a code and a hash, never the sentence. No sends.

use crate::role::Role;
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{
    append_checked, canonical_json, sha256_hex, short_id, Body, DecisionBody, Ledger, PiiScanner,
    Store,
};
use reeve_verify::validator::{rupiah_in, validate, Facts};
use reeve_verify::{tag_untrusted, Lang};
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub const WORKSPACE: &str = "memory";
/// One plain sentence, not a document.
pub const MAX_SENTENCE_CHARS: usize = 300;

/// Why a receipt could not be written. The change it belongs to did not happen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReceiptError {
    ClockUnavailable,
    Failed,
}

/// Where a state change writes its receipt.
pub struct ReceiptBook<'a, S: Store> {
    pub ledger: &'a mut Ledger<S>,
    pub scanner: &'a PiiScanner,
    pub now: Option<u64>,
}

impl<S: Store> ReceiptBook<'_, S> {
    /// Today in WIB, `YYYY-MM-DD`.
    pub(crate) fn today(&self) -> Result<String, ReceiptError> {
        let now = self.now.ok_or(ReceiptError::ClockUnavailable)?;
        Ok(wib_timestamp(now as i64).chars().take(10).collect())
    }

    /// One receipt: a short code and a hash of what it was about.
    pub(crate) fn write(
        &mut self,
        workspace: &str,
        code: &str,
        about: &Value,
    ) -> Result<(), ReceiptError> {
        self.write_at(workspace, code, about).map(|_| ())
    }

    /// The same, and says where in the record it stands. That place is never used again.
    pub(crate) fn write_at(
        &mut self,
        workspace: &str,
        code: &str,
        about: &Value,
    ) -> Result<i64, ReceiptError> {
        let now = self.now.ok_or(ReceiptError::ClockUnavailable)?;
        let hash = about_hash(code, about)?;
        let body = Body::Decision(DecisionBody {
            at: wib_timestamp(now as i64),
            workspace: workspace.to_string(),
            run_id: format!("{workspace}-{}", short_id(&hash, 16)),
            agent: "reeve".to_string(),
            conversation_id: workspace.to_string(),
            trace_hash: hash,
            action: Some(code.to_string()),
            action_class: None,
            subject: None,
        });
        append_checked(self.ledger, self.scanner, &body)
            .ok()
            .and_then(|entry| entry.seq())
            .ok_or(ReceiptError::Failed)
    }

    /// True when [`Self::write`] already wrote this exact receipt, also before a restart.
    pub(crate) fn written(
        &self,
        workspace: &str,
        code: &str,
        about: &Value,
    ) -> Result<bool, ReceiptError> {
        let hash = about_hash(code, about)?;
        let entries = self
            .ledger
            .store()
            .entries()
            .map_err(|_| ReceiptError::Failed)?;
        Ok(entries.iter().any(|e| {
            let f = e.fields();
            let is = |k: &str, want: &str| f.get(k).and_then(Value::as_str) == Some(want);
            is("kind", "decision") && is("workspace", workspace) && is("trace_hash", &hash)
        }))
    }
}

fn about_hash(code: &str, about: &Value) -> Result<String, ReceiptError> {
    canonical_json(&json!({"code": code, "about": about}))
        .map(|text| sha256_hex(text.as_bytes()))
        .map_err(|_| ReceiptError::Failed)
}

/// Where a fact came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FactSource {
    /// The owner said it.
    Owner,
    /// Read from a file.
    File,
    /// Read from a customer or outside message.
    Message,
}

impl FactSource {
    pub fn code(self) -> &'static str {
        match self {
            FactSource::Owner => "owner",
            FactSource::File => "file",
            FactSource::Message => "message",
        }
    }

    pub fn label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (FactSource::Owner, Lang::English) => "You told Reeve",
            (FactSource::Owner, Lang::Indonesian) => "Anda yang memberi tahu",
            (FactSource::File, Lang::English) => "From a file",
            (FactSource::File, Lang::Indonesian) => "Dari file",
            (FactSource::Message, Lang::English) => "From a message",
            (FactSource::Message, Lang::Indonesian) => "Dari pesan",
        }
    }
}

/// One thing Reeve knows about the business.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryFact {
    pub id: String,
    pub sentence: String,
    pub source: FactSource,
    /// `YYYY-MM-DD`, the day it was added or last edited.
    pub date: String,
    pub confirmed: bool,
}

/// Why a change to the facts did not happen. Nothing was changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FactRefusal {
    NotAllowed,
    /// Empty, too long, or more than one line.
    BadSentence,
    PersonalData,
    NotFound,
    NoReceipt(ReceiptError),
}

impl From<ReceiptError> for FactRefusal {
    fn from(e: ReceiptError) -> Self {
        FactRefusal::NoReceipt(e)
    }
}

impl FactRefusal {
    pub fn owner_message(self, lang: Lang) -> &'static str {
        let en = matches!(lang, Lang::English);
        let (a, b) = match self {
            FactRefusal::NotAllowed => (
                "Only the owner or a manager can change what Reeve knows.",
                "Hanya pemilik atau manajer yang bisa mengubah catatan Reeve.",
            ),
            FactRefusal::BadSentence => (
                "Write one short sentence on one line.",
                "Tulis satu kalimat pendek dalam satu baris.",
            ),
            FactRefusal::PersonalData => (
                "That has a personal detail. Write it without the name or number.",
                "Ada data pribadi. Tulis tanpa nama atau nomor.",
            ),
            FactRefusal::NotFound => (
                "That note is no longer there.",
                "Catatan itu sudah tidak ada.",
            ),
            FactRefusal::NoReceipt(_) => (
                "Reeve could not record this, so nothing was changed.",
                "Reeve tidak bisa mencatatnya, jadi tidak ada yang diubah.",
            ),
        };
        if en {
            a
        } else {
            b
        }
    }
}

/// Why a reply was held instead of going on.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum HeldWhy {
    /// A price, date or money line leans on a fact the owner has not confirmed.
    UnconfirmedFact,
    /// A fact used states a price that is not in the price record.
    DisagreesWithRecord,
    /// A fact used is gone (deleted or never existed).
    UnknownFact,
    /// A BR-012 rule, by id.
    Rule(&'static str),
}

impl HeldWhy {
    pub fn owner_message(&self, lang: Lang) -> String {
        let en = matches!(lang, Lang::English);
        let (a, b) = match self {
            HeldWhy::UnconfirmedFact => (
                "It uses something you have not confirmed yet.",
                "Balasan memakai info yang belum Anda konfirmasi.",
            ),
            HeldWhy::DisagreesWithRecord => (
                "A saved note has a price that differs from your price list.",
                "Ada catatan dengan harga yang berbeda dari daftar harga Anda.",
            ),
            HeldWhy::UnknownFact => (
                "It uses a note that was deleted.",
                "Balasan memakai catatan yang sudah dihapus.",
            ),
            HeldWhy::Rule(_) => (
                "It did not pass the draft check.",
                "Draf tidak lolos pemeriksaan.",
            ),
        };
        if en { a } else { b }.to_string()
    }
}

const DATE_WORDS: &[&str] = &[
    "today",
    "tonight",
    "tomorrow",
    "yesterday",
    "weekend",
    "besok",
    "lusa",
    "kemarin",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
    "senin",
    "selasa",
    "rabu",
    "kamis",
    "jumat",
    "sabtu",
    "minggu",
    "ahad",
    "january",
    "february",
    "march",
    "april",
    "may",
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
    "mei",
    "juni",
    "juli",
    "agustus",
    "oktober",
    "desember",
    "jan",
    "feb",
    "mar",
    "apr",
    "jun",
    "jul",
    "aug",
    "agu",
    "agt",
    "sep",
    "sept",
    "oct",
    "okt",
    "nov",
    "dec",
    "des",
];

/// The unit after a number as the Validator reads it: `200rb`, `200 thousand`, `1,5 juta`.
fn unit(word: &str) -> Option<&'static str> {
    match word {
        "k" | "rb" | "ribu" | "thousand" => Some("rb"),
        "jt" | "juta" | "million" => Some("jt"),
        _ => None,
    }
}

/// The prices, numbers and day words in a text, in a comparable form. An amount reads the same
/// however it is written: `Rp200.000`, `200.000`, `200rb` and `200 ribu` are one value.
fn values(text: &str) -> BTreeSet<String> {
    let mut amounts = rupiah_in(text);
    let mut out = BTreeSet::new();
    let text = text.to_lowercase();
    let mut words = text
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
        .peekable();
    while let Some(word) = words.next() {
        let bare = word.strip_prefix("rp").unwrap_or(word);
        let end = bare
            .find(|c: char| !c.is_ascii_digit() && c != '.' && c != ',')
            .unwrap_or(bare.len());
        let (number, rest) = bare.split_at(end);
        if !number.is_empty() {
            let mut short = unit(rest);
            if rest.is_empty() {
                short = words.peek().and_then(|next| unit(next));
                if short.is_some() {
                    words.next();
                }
            }
            if let Some(short) = short {
                amounts.extend(rupiah_in(&format!("rp{number}{short}")));
                continue;
            }
        }
        let w: String = word.chars().filter(|c| c.is_alphanumeric()).collect();
        if w.chars().any(|c| c.is_ascii_digit()) || DATE_WORDS.contains(&w.as_str()) {
            out.insert(w);
        }
    }
    for n in amounts {
        out.extend([format!("rp{n:.0}"), format!("{n:.0}")]);
    }
    out
}

/// What Reeve knows. Starts empty.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MemoryFacts {
    facts: Vec<MemoryFact>,
    /// Ids are never used twice, so a deleted fact cannot come back under an old id.
    issued: u64,
}

fn check_sentence(sentence: &str, scanner: &PiiScanner) -> Result<String, FactRefusal> {
    let s = sentence.trim();
    if s.is_empty() || s.chars().count() > MAX_SENTENCE_CHARS || s.chars().any(char::is_control) {
        return Err(FactRefusal::BadSentence);
    }
    if !scanner.scan_str(s).is_empty() {
        return Err(FactRefusal::PersonalData);
    }
    Ok(s.to_string())
}

impl MemoryFacts {
    pub fn new() -> Self {
        Self::default()
    }

    /// The owner's plain list, oldest first.
    pub fn list(&self) -> &[MemoryFact] {
        &self.facts
    }

    fn position(&self, id: &str) -> Result<usize, FactRefusal> {
        self.facts
            .iter()
            .position(|f| f.id == id)
            .ok_or(FactRefusal::NotFound)
    }

    /// Adds a fact. Only an owner or manager saying it directly makes it confirmed; anything read
    /// from a file or a message waits for [`Self::confirm`].
    pub fn add<S: Store>(
        &mut self,
        book: &mut ReceiptBook<'_, S>,
        by: Role,
        sentence: &str,
        source: FactSource,
    ) -> Result<String, FactRefusal> {
        if source == FactSource::Owner && !by.may_decide() {
            return Err(FactRefusal::NotAllowed);
        }
        let sentence = check_sentence(sentence, book.scanner)?;
        let id = format!("fact-{}", self.issued + 1);
        let date = book.today()?;
        book.write(
            WORKSPACE,
            "fact_added",
            &json!({"id": id, "text": sentence, "source": source.code()}),
        )?;
        self.issued += 1;
        self.facts.push(MemoryFact {
            id: id.clone(),
            sentence,
            source,
            date,
            confirmed: source == FactSource::Owner,
        });
        Ok(id)
    }

    /// The owner says an unconfirmed fact is right.
    pub fn confirm<S: Store>(
        &mut self,
        book: &mut ReceiptBook<'_, S>,
        by: Role,
        id: &str,
    ) -> Result<(), FactRefusal> {
        if !by.may_decide() {
            return Err(FactRefusal::NotAllowed);
        }
        let at = self.position(id)?;
        book.write(WORKSPACE, "fact_confirmed", &json!({"id": id}))?;
        self.facts[at].confirmed = true;
        Ok(())
    }

    /// The owner rewrites a fact. It is then the owner's own, confirmed word.
    pub fn edit<S: Store>(
        &mut self,
        book: &mut ReceiptBook<'_, S>,
        by: Role,
        id: &str,
        sentence: &str,
    ) -> Result<(), FactRefusal> {
        if !by.may_decide() {
            return Err(FactRefusal::NotAllowed);
        }
        let at = self.position(id)?;
        let sentence = check_sentence(sentence, book.scanner)?;
        let date = book.today()?;
        book.write(
            WORKSPACE,
            "fact_edited",
            &json!({"id": id, "text": sentence}),
        )?;
        let fact = &mut self.facts[at];
        fact.sentence = sentence;
        fact.source = FactSource::Owner;
        fact.date = date;
        fact.confirmed = true;
        Ok(())
    }

    /// Forget. The fact is gone from the list, from prompts and from reply checks.
    pub fn delete<S: Store>(
        &mut self,
        book: &mut ReceiptBook<'_, S>,
        by: Role,
        id: &str,
    ) -> Result<(), FactRefusal> {
        if !by.may_decide() {
            return Err(FactRefusal::NotAllowed);
        }
        let at = self.position(id)?;
        book.write(WORKSPACE, "fact_deleted", &json!({"id": id}))?;
        self.facts.remove(at);
        Ok(())
    }

    /// The only lines a prompt may carry: confirmed facts, quoted as data.
    pub fn prompt_lines(&self) -> Vec<String> {
        self.facts
            .iter()
            .filter(|f| f.confirmed)
            .map(|f| tag_untrusted(&f.sentence).quoted().to_string())
            .collect()
    }

    /// Checks a drafted reply or quote. `used` are the facts it was built from and `record` is the
    /// owner's price record. `Err` lists every reason to hold it.
    pub fn check_reply(
        &self,
        draft: &str,
        used: &[&str],
        record: &Facts,
    ) -> Result<(), Vec<HeldWhy>> {
        let mut why: BTreeSet<HeldWhy> = validate(draft, record, None)
            .into_iter()
            .map(|h| HeldWhy::Rule(h.rule))
            .collect();
        let draft_values = values(draft);
        let priced: Vec<i64> = record
            .prices
            .iter()
            .chain(&record.original_prices)
            .copied()
            .collect();
        for id in used {
            let Some(fact) = self.facts.iter().find(|f| f.id == *id) else {
                why.insert(HeldWhy::UnknownFact);
                continue;
            };
            if !fact.confirmed && !(draft_values.is_empty() && values(&fact.sentence).is_empty()) {
                why.insert(HeldWhy::UnconfirmedFact);
            }
            if rupiah_in(&fact.sentence)
                .iter()
                .any(|n| !priced.contains(&(*n as i64)))
            {
                why.insert(HeldWhy::DisagreesWithRecord);
            }
        }
        // A value that only an unconfirmed fact states is held even when the draft does not say
        // it used that fact.
        let mut backed: BTreeSet<String> = priced
            .iter()
            .flat_map(|p| [format!("rp{p}"), p.to_string()])
            .collect();
        let mut unbacked = BTreeSet::new();
        for fact in &self.facts {
            if fact.confirmed {
                backed.extend(values(&fact.sentence));
            } else {
                unbacked.extend(values(&fact.sentence));
            }
        }
        if draft_values
            .iter()
            .any(|v| unbacked.contains(v) && !backed.contains(v))
        {
            why.insert(HeldWhy::UnconfirmedFact);
        }
        if why.is_empty() {
            Ok(())
        } else {
            Err(why.into_iter().collect())
        }
    }
}
