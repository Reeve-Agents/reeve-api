//! T-DP-945: a customer asks for their data to be deleted (BP-8.3.3; F-DP-10, BR-016,
//! BR-029, KEP-23).
//!
//! Promotions stop when the request arrives. The owner is always asked "Erase this customer's
//! data?" and nothing is erased without that yes, however long the wait. After it, each part that
//! keeps the data erases and then proves it holds nothing. An open order or booking makes it
//! wait. One part failing leaves the request unfinished, and only that part is tried again.
//!
//! **The fact that makes it safe:** where a request stands is read from the ledger, so a restart
//! loses neither the yes nor what is still left, and silence is never a yes.
//!
//! A yes covers the records that were one customer when it was given (KEP-23). A record merged in
//! later is not erased on it: the owner is asked again, by its code, and what was covered goes on
//! as far as it can be told apart.
//!
//! Receipts carry the customer's pseudonym code, a counted reference and action codes. Never a
//! name, phone or email, not even hashed.
//!
//! Wired so far: the customer records, order addresses and notes, the booking form, waiting
//! messages, request cards, and the numbers and addresses messages go to (see
//! [`crate::erasure_holders`]). Other parts that keep customer text are listed in
//! the T-DP-945 slice note. The legal check (T-RD-048) is still open: not for real customers.

use crate::booking_reminder::Consent;
use crate::p2_defs::{Choice, OnSilence, P2Template, Undo};
use crate::promotion_consent::{ConsentBook, ConsentRecord};
use crate::role::Role;
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{
    append_checked, sha256_hex, verify, Body, DecisionBody, Ledger, PiiScanner, Store,
};
use reeve_verify::Lang;
use std::collections::BTreeSet;

const AGENT: &str = "erasure";
const REQUESTED: &str = "erase_requested";
const ASKED_AGAIN: &str = "erase_asked_again";
const APPROVED: &str = "erase_approved";
const KEPT: &str = "erase_kept";
const ADVISER: &str = "erase_adviser";
const PART: &str = "erase_part:";
/// Another code the same customer is filed under. Noted before anything is erased.
const ALSO: &str = "erase_also";
/// A code the yes was given for.
const COVERED: &str = "erase_covered";
/// A code a new question was asked for, because it was merged in after a yes.
const NAMED: &str = "erase_named";
const DONE: &str = "erase_done";
/// With no answer for this long, the owner is asked again. Nothing is erased meanwhile.
pub const ASK_AGAIN_SECS: u64 = 24 * 60 * 60;

/// A part could not erase. The request stays unfinished.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotErased;

/// One part of Reeve that keeps customer data. Every method takes the customer's pseudonym.
pub trait Holder<S: Store> {
    /// A fixed short code for the receipts.
    fn code(&self) -> &'static str;
    /// Other codes this customer is filed under, from records merged with this one.
    fn also(&self, _alias: &str) -> Vec<String> {
        Vec::new()
    }
    /// What this part removes, in the owner's words.
    fn removes(&self, lang: Lang) -> &'static str;
    /// An order or booking that is not finished or cancelled.
    fn open_business(&self, _alias: &str, _now: u64) -> bool {
        false
    }
    /// Removes it. Safe to call again.
    fn erase(
        &mut self,
        alias: &str,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: u64,
    ) -> Result<(), NotErased>;
    /// True while anything of theirs is still here.
    fn holds(&self, alias: &str) -> bool;
}

/// Where a request stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Waiting for the owner. Nothing is erased.
    Asking,
    /// The owner chose to keep the data and tell the customer why.
    Kept,
    /// The owner is asking an adviser. Nothing is erased.
    WithAdviser,
    /// Approved, and waiting for an order or booking to finish. Not done.
    WaitingForOpenBusiness,
    /// Approved, and these parts still hold data. Not done.
    Unfinished(Vec<&'static str>),
    /// Another record was merged in after the yes. It waits for the answer to this new question.
    MergedSince(String),
    Done,
}

impl Status {
    pub fn owner_message(&self, lang: Lang) -> &'static str {
        let (en, id) = match self {
            Status::Asking => (
                "Waiting for your answer. Nothing is erased yet.",
                "Menunggu jawaban Anda. Belum ada yang dihapus.",
            ),
            Status::Kept => (
                "You chose to keep it. Please tell the customer why.",
                "Anda memilih menyimpannya. Mohon beri tahu pelanggan alasannya.",
            ),
            Status::WithAdviser => (
                "Waiting for your adviser. Nothing is erased yet.",
                "Menunggu penasihat Anda. Belum ada yang dihapus.",
            ),
            Status::WaitingForOpenBusiness => (
                "Not done yet: erasing waits for their open order or booking.",
                "Belum selesai: penghapusan menunggu pesanan atau jadwal yang masih berjalan.",
            ),
            Status::Unfinished(_) => (
                "Not done yet: some data is still there. Reeve will try again.",
                "Belum selesai: masih ada data yang tersisa. Reeve akan mencoba lagi.",
            ),
            Status::MergedSince(_) => (
                "Not done yet: another record was merged into this customer after your yes. Please answer the new question about it.",
                "Belum selesai: ada data lain yang digabung ke pelanggan ini setelah Anda setuju. Mohon jawab pertanyaan baru tentangnya.",
            ),
            Status::Done => (
                "Erased. Order and payment records stay without the name.",
                "Sudah dihapus. Catatan pesanan dan pembayaran tetap ada tanpa nama.",
            ),
        };
        match lang {
            Lang::English => en,
            Lang::Indonesian => id,
        }
    }
}

/// The owner's answer on the card. "Explain first" changes nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Erase,
    KeepAndExplain,
    AskAdviser,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErasureError {
    Clock,
    Record,
    NotOwner,
    /// No such request, or it is no longer waiting for this answer.
    NotWaiting,
}

impl ErasureError {
    pub fn owner_message(self, lang: Lang) -> &'static str {
        let (en, id) = match self {
            ErasureError::Clock => (
                "The time is unavailable. Nothing was erased.",
                "Waktu tidak tersedia. Tidak ada yang dihapus.",
            ),
            ErasureError::Record => (
                "Reeve could not record this. Please try again.",
                "Reeve tidak bisa mencatatnya. Silakan coba lagi.",
            ),
            ErasureError::NotOwner => (
                "Only the owner can decide this.",
                "Hanya pemilik yang bisa memutuskan ini.",
            ),
            ErasureError::NotWaiting => (
                "That question is no longer open.",
                "Pertanyaan itu sudah ditutup.",
            ),
        };
        match lang {
            Lang::English => en,
            Lang::Indonesian => id,
        }
    }
}

struct Mark {
    reference: String,
    alias: String,
    action: String,
    at: String,
}

fn marks<S: Store>(ledger: &Ledger<S>) -> Result<Vec<Mark>, ErasureError> {
    let entries = ledger.store().entries().map_err(|_| ErasureError::Record)?;
    verify(&entries).map_err(|_| ErasureError::Record)?;
    Ok(entries
        .iter()
        .filter_map(|e| {
            let f = e.fields();
            let text = |k: &str| f.get(k).and_then(|v| v.as_str()).unwrap_or_default();
            (text("agent") == AGENT).then(|| Mark {
                reference: text("run_id").to_string(),
                alias: text("conversation_id").to_string(),
                action: text("action").to_string(),
                at: text("at").to_string(),
            })
        })
        .collect())
}

fn write<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: u64,
    reference: &str,
    alias: &str,
    action: &str,
) -> Result<(), ErasureError> {
    let body = Body::Decision(DecisionBody {
        at: wib_timestamp(now as i64),
        workspace: "erasure".into(),
        run_id: reference.into(),
        agent: AGENT.into(),
        conversation_id: alias.into(),
        trace_hash: sha256_hex(format!("{reference}\n{action}").as_bytes()),
        action: Some(action.into()),
        action_class: None,
        subject: None,
    });
    append_checked(ledger, scanner, &body)
        .map(|_| ())
        .map_err(|_| ErasureError::Record)
}

/// The customer and the last state-changing action of one request.
fn find<S: Store>(ledger: &Ledger<S>, reference: &str) -> Result<(String, String), ErasureError> {
    marks(ledger)?
        .into_iter()
        .filter(|m| {
            m.reference == reference
                && ![ASKED_AGAIN, ALSO, COVERED, NAMED].contains(&m.action.as_str())
                && !m.action.starts_with(PART)
        })
        .map(|m| (m.alias, m.action))
        .next_back()
        .ok_or(ErasureError::NotWaiting)
}

/// Every code this customer is filed under: the one asked about, those noted for this request,
/// and those the parts know of.
fn codes<S: Store>(
    ledger: &Ledger<S>,
    reference: &str,
    alias: &str,
    parts: &[&mut dyn Holder<S>],
) -> Result<BTreeSet<String>, ErasureError> {
    let mut all = BTreeSet::from([alias.to_string()]);
    all.extend(
        marks(ledger)?
            .into_iter()
            .filter(|m| m.reference == reference && m.action == ALSO)
            .map(|m| m.alias),
    );
    loop {
        let more: Vec<String> = parts
            .iter()
            .flat_map(|p| all.iter().flat_map(|a| p.also(a)))
            .filter(|a| !all.contains(a))
            .collect();
        if more.is_empty() {
            return Ok(all);
        }
        all.extend(more);
    }
}

/// Writes down the codes not noted yet, so they are still known once the records that linked them
/// are gone, also after a restart.
fn note_codes<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: u64,
    reference: &str,
    alias: &str,
    codes: &BTreeSet<String>,
) -> Result<(), ErasureError> {
    let noted: BTreeSet<String> = marks(ledger)?
        .into_iter()
        .filter(|m| m.reference == reference && m.action == ALSO)
        .map(|m| m.alias)
        .collect();
    for code in codes.iter().filter(|c| *c != alias && !noted.contains(*c)) {
        write(ledger, scanner, now, reference, code, ALSO)?;
    }
    Ok(())
}

/// A request arrives. Promotions to this customer stop now, before the owner answers. A second
/// request while one is open returns the open one. After a no, or once one is done, a request is
/// a new question.
pub fn request<S: Store>(
    alias: &str,
    parts: &[&mut dyn Holder<S>],
    consent: &mut ConsentBook,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
) -> Result<String, ErasureError> {
    let now = now.ok_or(ErasureError::Clock)?;
    for code in codes(ledger, "", alias, parts)? {
        let no = ConsentRecord {
            state: Consent::Withdrawn,
            source: "erasure request".into(),
            recorded_at: now,
            expires_at: None,
        };
        // A failed or older record still leaves the customer blocked, which is what is wanted.
        let _ = consent.record(&code, no, Some(now), ledger, scanner);
    }
    let all = marks(ledger)?;
    let open = |m: &&Mark| {
        m.action == REQUESTED
            && !all
                .iter()
                .any(|d| d.reference == m.reference && (d.action == DONE || d.action == KEPT))
    };
    for m in all.iter().filter(open) {
        if codes(ledger, &m.reference, &m.alias, parts)?.contains(alias) {
            return Ok(m.reference.clone());
        }
    }
    let reference = next_reference(&all);
    write(ledger, scanner, now, &reference, alias, REQUESTED)?;
    Ok(reference)
}

fn next_reference(all: &[Mark]) -> String {
    let count = all.iter().filter(|m| m.action == REQUESTED).count();
    format!("erase-{}", count + 1)
}

/// The codes noted under one request with this action.
fn noted(all: &[Mark], reference: &str, action: &str) -> BTreeSet<String> {
    all.iter()
        .filter(|m| m.reference == reference && m.action == action)
        .map(|m| m.alias.clone())
        .collect()
}

/// The question about records merged in after a yes. An open one takes the new codes; codes that
/// were asked about are not asked about again, whatever the answer was.
fn ask_about<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: u64,
    after: &str,
    alias: &str,
    added: &BTreeSet<String>,
) -> Result<String, ErasureError> {
    let all = marks(ledger)?;
    let asked: Vec<&str> = all
        .iter()
        .filter(|m| m.action == REQUESTED && m.alias == alias && m.reference != after)
        .map(|m| m.reference.as_str())
        .filter(|r| !noted(&all, r, NAMED).is_empty())
        .collect();
    let named: BTreeSet<String> = asked.iter().flat_map(|r| noted(&all, r, NAMED)).collect();
    let new: Vec<&String> = added.difference(&named).collect();
    let open = asked
        .iter()
        .rev()
        .find(|r| find(ledger, r).is_ok_and(|(_, state)| state == REQUESTED || state == ADVISER));
    let reference = match (open, asked.last()) {
        (Some(open), _) => (*open).to_string(),
        (None, Some(last)) if new.is_empty() => (*last).to_string(),
        _ => {
            let reference = next_reference(&all);
            write(ledger, scanner, now, &reference, alias, REQUESTED)?;
            for code in added {
                write(ledger, scanner, now, &reference, code, NAMED)?;
            }
            return Ok(reference);
        }
    };
    for code in new {
        write(ledger, scanner, now, &reference, code, NAMED)?;
    }
    Ok(reference)
}

/// Requests with no answer for a day, also those left with an adviser, noted as asked again.
/// Nothing is erased.
pub fn due_again<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
) -> Result<Vec<String>, ErasureError> {
    let now = now.ok_or(ErasureError::Clock)?;
    let all = marks(ledger)?;
    let cutoff = wib_timestamp(now.saturating_sub(ASK_AGAIN_SECS) as i64);
    let mut due = Vec::new();
    for m in all.iter().filter(|m| m.action == REQUESTED) {
        let history = all.iter().filter(|o| o.reference == m.reference);
        let waiting = history.clone().all(|o| {
            [REQUESTED, ASKED_AGAIN, ALSO, COVERED, NAMED, ADVISER].contains(&o.action.as_str())
        });
        // Receipt times all have the WIB shape, so they compare as text.
        if waiting && history.map(|o| &o.at).max().is_some_and(|at| *at <= cutoff) {
            write(ledger, scanner, now, &m.reference, &m.alias, ASKED_AGAIN)?;
            due.push(m.reference.clone());
        }
    }
    Ok(due)
}

/// "Erase this customer's data?" with what goes and what stays.
pub fn card<S: Store>(
    ledger: &Ledger<S>,
    reference: &str,
    parts: &[&mut dyn Holder<S>],
    now: u64,
    lang: Lang,
) -> Result<P2Template, ErasureError> {
    let (alias, _) = find(ledger, reference)?;
    let en = matches!(lang, Lang::English);
    let pick = |a: &str, b: &str| if en { a.to_string() } else { b.to_string() };
    let goes = parts
        .iter()
        .map(|p| p.removes(lang))
        .collect::<Vec<_>>()
        .join(", ");
    let mut impact = if en {
        format!("For {alias}, this removes: {goes}. Records of orders, payments and bookkeeping stay, because tax and bookkeeping law may require keeping them for up to 10 years (still to be checked). The name, phone and email are removed from them.")
    } else {
        format!("Untuk {alias}, yang dihapus: {goes}. Catatan pesanan, pembayaran dan pembukuan tetap disimpan, karena hukum pajak dan pembukuan bisa mewajibkannya sampai 10 tahun (masih perlu dicek). Nama, telepon dan email dihapus dari catatan itu.")
    };
    let codes = codes(ledger, reference, &alias, parts)?;
    let list = |codes: &BTreeSet<String>| codes.iter().cloned().collect::<Vec<_>>().join(", ");
    let added = noted(&marks(ledger)?, reference, NAMED);
    let mut others = codes.clone();
    others.remove(&alias);
    if !added.is_empty() {
        let added = list(&added);
        impact.push_str(&if en {
            format!(" Merged into {alias} after your yes: {added}. Erasing now removes them too.")
        } else {
            format!(" Digabung ke {alias} setelah Anda setuju: {added}. Menghapus sekarang juga menghapus mereka.")
        });
    } else if !others.is_empty() {
        let others = list(&others);
        impact.push_str(&if en {
            format!(" This also covers {others}, filed as the same customer.")
        } else {
            format!(" Ini juga mencakup {others}, yang tercatat sebagai pelanggan yang sama.")
        });
    }
    if parts
        .iter()
        .any(|p| codes.iter().any(|c| p.open_business(c, now)))
    {
        impact.push_str(if en {
            " They have an open order or booking: erasing waits until it is finished or cancelled."
        } else {
            " Masih ada pesanan atau jadwal berjalan: penghapusan menunggu sampai selesai atau dibatalkan."
        });
    }
    let labels = if en {
        [
            "Erase what is allowed",
            "Keep and explain",
            "Ask an adviser",
            "Explain first",
        ]
    } else {
        [
            "Hapus yang boleh",
            "Simpan dan jelaskan",
            "Tanya penasihat",
            "Jelaskan dulu",
        ]
    };
    Ok(P2Template {
        name: "erase_customer".into(),
        question: pick("Erase this customer's data?", "Hapus data pelanggan ini?"),
        choices: labels
            .iter()
            .enumerate()
            .map(|(i, label)| Choice {
                label: (*label).into(),
                recommended: i == 0,
            })
            .collect(),
        reason: pick(
            "The customer asked, and the law expects what is not needed to be removed.",
            "Pelanggan memintanya, dan hukum mengharapkan data yang tidak perlu dihapus.",
        ),
        impact,
        risk: pick(
            "Once erased it cannot be brought back.",
            "Setelah dihapus, data tidak bisa dikembalikan.",
        ),
        cost: pick("Rp0.", "Rp0."),
        explain_first: pick(
            "Reeve removes contact details and messages. It keeps records of sales without the name. It never does this without your yes.",
            "Reeve menghapus data kontak dan pesan. Catatan penjualan disimpan tanpa nama. Ini tidak pernah dilakukan tanpa persetujuan Anda.",
        ),
        on_silence: OnSilence::Wait,
        silence_after: pick(
            "Nothing is erased, and Reeve asks again after 24 hours",
            "Tidak ada yang dihapus, dan Reeve bertanya lagi setelah 24 jam",
        ),
        undo: Undo::No,
    })
}

/// The owner's answer. Only the owner may give it. A yes is final, and covers the records that
/// `parts` know as this customer at this moment.
pub fn answer<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    reference: &str,
    answer: Answer,
    role: Role,
    parts: &[&mut dyn Holder<S>],
) -> Result<(), ErasureError> {
    if role != Role::Owner {
        return Err(ErasureError::NotOwner);
    }
    let now = now.ok_or(ErasureError::Clock)?;
    let (alias, state) = find(ledger, reference)?;
    let action = match answer {
        Answer::Erase => APPROVED,
        Answer::KeepAndExplain => KEPT,
        Answer::AskAdviser => ADVISER,
    };
    match state.as_str() {
        REQUESTED | ADVISER => {}
        done if done == action => return Ok(()),
        _ => return Err(ErasureError::NotWaiting),
    }
    if action == APPROVED {
        // First, so that an approved request always says what it was approved for.
        for code in codes(ledger, reference, &alias, parts)? {
            write(ledger, scanner, now, reference, &code, COVERED)?;
        }
    }
    write(ledger, scanner, now, reference, &alias, action)
}

/// Erases what an approved request still has to. Call it again after a restart, a finished order
/// or a failed part; before the yes it changes nothing. Once done it erases no more: data that
/// came later needs a new request and a new yes (KEP-23).
pub fn run<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    reference: &str,
    parts: &mut [&mut dyn Holder<S>],
) -> Result<Status, ErasureError> {
    let now = now.ok_or(ErasureError::Clock)?;
    let (alias, state) = find(ledger, reference)?;
    match state.as_str() {
        REQUESTED => return Ok(Status::Asking),
        KEPT => return Ok(Status::Kept),
        ADVISER => return Ok(Status::WithAdviser),
        APPROVED => {}
        DONE => return Ok(Status::Done),
        _ => return Err(ErasureError::Record),
    }
    let linked = codes(ledger, reference, &alias, parts)?;
    let mut covered = noted(&marks(ledger)?, reference, COVERED);
    covered.insert(alias.clone());
    let (codes, added): (BTreeSet<String>, BTreeSet<String>) =
        linked.into_iter().partition(|c| covered.contains(c));
    if parts
        .iter()
        .any(|p| codes.iter().any(|c| p.open_business(c, now)))
    {
        return Ok(Status::WaitingForOpenBusiness);
    }
    // Noted before anything is erased: the records that link them are about to go. Not earlier,
    // so a merge the owner takes back while the request waits is not erased with it.
    note_codes(ledger, scanner, now, reference, &alias, &codes)?;
    let mut left = Vec::new();
    let marked: Vec<String> = marks(ledger)?
        .into_iter()
        .filter(|m| m.reference == reference)
        .map(|m| m.action)
        .collect();
    for part in parts.iter_mut() {
        let done = format!("{PART}{}", part.code());
        // Until the request is done, a part is looked at again if it holds something, whatever
        // was noted before.
        if marked.contains(&done) && !codes.iter().any(|c| part.holds(c)) {
            continue;
        }
        let mut erased = true;
        let mut waits = false;
        for code in &codes {
            // A part that keeps this code together with one added later cannot erase the one
            // without the other: it waits for the answer about that one.
            if part.also(code).iter().any(|a| added.contains(a)) {
                waits = true;
            } else {
                erased &= part.erase(code, ledger, scanner, now).is_ok();
            }
        }
        if waits {
            continue;
        }
        erased &= !codes.iter().any(|c| part.holds(c));
        if !erased || write(ledger, scanner, now, reference, &alias, &done).is_err() {
            left.push(part.code());
        }
    }
    if !added.is_empty() {
        let next = ask_about(ledger, scanner, now, reference, &alias, &added)?;
        return Ok(Status::MergedSince(next));
    }
    if !left.is_empty() {
        return Ok(Status::Unfinished(left));
    }
    write(ledger, scanner, now, reference, &alias, DONE)?;
    Ok(Status::Done)
}
