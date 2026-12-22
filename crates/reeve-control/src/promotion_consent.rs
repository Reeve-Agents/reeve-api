//! T-CT-940: BP-2.1.2, BP-2.1.2.1, BP-2.1.2.2, F-DP-09, F-CN-15,
//! SEQ-CN-15, BR-011, BR-031. Mock-only library; it never sends a message.
//! Service replies are bound to an open question and its exact approved reply hash.
//! A required service checker must confirm the answer addresses the question and is not a promotion.
//! Production checker and scoped dispatch wiring remain separate integration steps.
pub use crate::booking_reminder::Consent;
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{
    append_checked, canonical_json, sha256_hex, verify, Body, DecisionBody, Ledger, PiiScanner,
    Store,
};
use reeve_verify::Lang;
use serde_json::json;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConsentRecord {
    pub state: Consent,
    pub source: String,
    pub recorded_at: u64,
    pub expires_at: Option<u64>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    Clock,
    InvalidRecord,
    OlderRecord,
    Unknown,
    Withdrawn,
    Expired,
    NoQuestion,
    ChangedReply,
    NotService,
    Receipt,
}
impl Hold {
    fn code(self) -> &'static str {
        match self {
            Self::Clock => "clock_unavailable",
            Self::InvalidRecord => "invalid_record",
            Self::OlderRecord => "older_record",
            Self::Unknown => "consent_unknown",
            Self::Withdrawn => "consent_withdrawn",
            Self::Expired => "consent_expired",
            Self::NoQuestion => "question_missing",
            Self::ChangedReply => "reply_changed",
            Self::NotService => "service_check_failed",
            Self::Receipt => "receipt_failed",
        }
    }
    pub fn owner_message(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Self::Clock, Lang::English) => "The time is unavailable. Please try again.",
            (Self::Clock, Lang::Indonesian) => "Waktu tidak tersedia. Silakan coba lagi.",
            (Self::InvalidRecord, Lang::English) => {
                "The permission details are incomplete. Please check them."
            }
            (Self::InvalidRecord, Lang::Indonesian) => {
                "Rincian izin belum lengkap. Silakan periksa."
            }
            (Self::OlderRecord, Lang::English) => "A newer answer is already recorded.",
            (Self::OlderRecord, Lang::Indonesian) => "Jawaban yang lebih baru sudah tercatat.",
            (Self::Unknown, Lang::English) => "This contact has not agreed to promotions.",
            (Self::Unknown, Lang::Indonesian) => "Kontak ini belum menyetujui promosi.",
            (Self::Withdrawn, Lang::English) => "This contact said no to promotions.",
            (Self::Withdrawn, Lang::Indonesian) => "Kontak ini menolak promosi.",
            (Self::Expired, Lang::English) => "This contact's permission has expired.",
            (Self::Expired, Lang::Indonesian) => "Izin kontak ini sudah kedaluwarsa.",
            (Self::NoQuestion, Lang::English) => "There is no open question from this contact.",
            (Self::NoQuestion, Lang::Indonesian) => "Tidak ada pertanyaan terbuka dari kontak ini.",
            (Self::ChangedReply, Lang::English) => {
                "This reply has changed and needs checking again."
            }
            (Self::ChangedReply, Lang::Indonesian) => {
                "Balasan ini berubah dan perlu diperiksa lagi."
            }
            (Self::NotService, Lang::English) => "This reply needs checking before it can be used.",
            (Self::NotService, Lang::Indonesian) => {
                "Balasan ini perlu diperiksa sebelum digunakan."
            }
            (Self::Receipt, Lang::English) => {
                "The decision could not be recorded. Please try again."
            }
            (Self::Receipt, Lang::Indonesian) => {
                "Keputusan tidak dapat dicatat. Silakan coba lagi."
            }
        }
    }
}
#[derive(Clone)]
struct Question {
    reply_hash: String,
    text: String,
}
/// A service check returns true only for an answer to the question without a promotion.
/// An unavailable check returns None and holds the reply.
pub trait ServiceCheck {
    fn is_service_reply(&self, question: &str, reply: &str) -> Option<bool>;
}
/// A no that could not be stored normally. It holds promotions until a newer yes.
#[derive(Clone, Copy, Default)]
struct PendingNo {
    /// A yes must be newer than this.
    at: u64,
    /// Received while the clock was unavailable, so its real time is still open.
    unclocked: bool,
}
#[derive(Default)]
pub struct ConsentBook {
    records: BTreeMap<String, ConsentRecord>,
    /// Open questions by contact and question id.
    questions: BTreeMap<(String, String), Question>,
    pending_withdrawals: BTreeMap<String, PendingNo>,
}
fn timestamp(now: Option<u64>) -> Option<i64> {
    now.and_then(|n| i64::try_from(n).ok())
        .filter(|n| *n <= i64::MAX - 25_200)
}
fn receipt<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    code: &str,
    digest_input: &serde_json::Value,
) -> Result<(), Hold> {
    let entries = ledger.store().entries().map_err(|_| Hold::Receipt)?;
    verify(&entries).map_err(|_| Hold::Receipt)?;
    let hash = sha256_hex(
        canonical_json(digest_input)
            .map_err(|_| Hold::Receipt)?
            .as_bytes(),
    );
    let body = Body::Decision(DecisionBody {
        at: timestamp(now)
            .map(wib_timestamp)
            .unwrap_or_else(|| "unknown".into()),
        workspace: "consent".into(),
        run_id: hash.clone(),
        agent: "promotion_consent".into(),
        conversation_id: "consent".into(),
        trace_hash: hash,
        action: Some(code.into()),
        action_class: None,
        subject: None,
    });
    append_checked(ledger, scanner, &body).map_err(|_| Hold::Receipt)?;
    Ok(())
}
impl ConsentBook {
    pub fn record<S: Store>(
        &mut self,
        contact: &str,
        record: ConsentRecord,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<(), Hold> {
        // The clock is back: a no received without it came before this moment.
        if let Some(n) = now.filter(|_| timestamp(now).is_some()) {
            for no in self.pending_withdrawals.values_mut() {
                if std::mem::take(&mut no.unclocked) {
                    no.at = no.at.max(n.saturating_sub(1));
                }
            }
        }
        let is_withdrawal = record.state == Consent::Withdrawn && !contact.trim().is_empty();
        let issue = if timestamp(now).is_none() {
            Some(Hold::Clock)
        } else if contact.trim().is_empty()
            || record.source.trim().is_empty()
            || record.recorded_at == 0
            || record.recorded_at > now.unwrap_or(0)
            || record.expires_at.is_some_and(|e| e <= record.recorded_at)
        {
            Some(Hold::InvalidRecord)
        } else if self.records.get(contact).is_some_and(|r| {
            record.recorded_at < r.recorded_at
                || (record.recorded_at == r.recorded_at
                    && !(record.state == Consent::Withdrawn && r.state != Consent::Withdrawn))
        }) || (record.state == Consent::Given
            && self
                .pending_withdrawals
                .get(contact)
                .is_some_and(|no| record.recorded_at <= no.at))
        {
            Some(Hold::OlderRecord)
        } else {
            None
        };
        if is_withdrawal && issue != Some(Hold::OlderRecord) {
            let no = self.pending_withdrawals.entry(contact.into()).or_default();
            match now.filter(|_| timestamp(now).is_some()) {
                None => no.unclocked = true,
                // A missing or future time cannot be right, so the no counts from now.
                Some(n) if record.recorded_at == 0 || record.recorded_at > n => {
                    no.at = no.at.max(n)
                }
                Some(_) => no.at = no.at.max(record.recorded_at),
            }
        }
        let code = issue.map_or("consent_recorded", Hold::code);
        receipt(
            ledger,
            scanner,
            now,
            code,
            &json!([
                contact,
                record.source,
                record.recorded_at.to_string(),
                record.expires_at.map(|n| n.to_string()),
                format!("{:?}", record.state),
                code
            ]),
        )?;
        if let Some(issue) = issue {
            return Err(issue);
        }
        // A yes got here only by being newer; a no replaces a pending one it is as new as.
        let settled = match record.state {
            Consent::Given => true,
            Consent::Withdrawn => self
                .pending_withdrawals
                .get(contact)
                .is_some_and(|no| record.recorded_at >= no.at),
            Consent::Unknown => false,
        };
        self.records.insert(contact.into(), record);
        if settled {
            self.pending_withdrawals.remove(contact);
        }
        Ok(())
    }
    pub fn promotion_allowed<S: Store>(
        &self,
        contact: &str,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<(), Hold> {
        let issue = match (timestamp(now), self.records.get(contact)) {
            (None, _) => Some(Hold::Clock),
            (_, _) if self.pending_withdrawals.contains_key(contact) => Some(Hold::Withdrawn),
            (_, None) => Some(Hold::Unknown),
            (Some(n), Some(r)) if (n as u64) < r.recorded_at => Some(Hold::Clock),
            (_, Some(r)) if r.state == Consent::Unknown => Some(Hold::Unknown),
            (_, Some(r)) if r.state == Consent::Withdrawn => Some(Hold::Withdrawn),
            (Some(n), Some(r)) if r.expires_at.is_some_and(|e| n as u64 >= e) => {
                Some(Hold::Expired)
            }
            _ => None,
        };
        let code = issue.map_or("promotion_allowed", Hold::code);
        receipt(ledger, scanner, now, code, &json!([contact, code]))?;
        issue.map_or(Ok(()), Err)
    }
    /// Record an inbound question and the exact candidate reply. This does not approve or send it.
    #[allow(clippy::too_many_arguments)]
    pub fn open_question<S: Store>(
        &mut self,
        contact: &str,
        question_id: &str,
        question: &str,
        approved_reply: &str,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<(), Hold> {
        let issue = if timestamp(now).is_none() {
            Some(Hold::Clock)
        } else if contact.trim().is_empty()
            || question_id.trim().is_empty()
            || question.trim().is_empty()
            || approved_reply.trim().is_empty()
        {
            Some(Hold::InvalidRecord)
        } else {
            None
        };
        let code = issue.map_or("question_opened", Hold::code);
        let reply_hash = sha256_hex(approved_reply.as_bytes());
        receipt(
            ledger,
            scanner,
            now,
            code,
            &json!([
                contact,
                question_id,
                sha256_hex(question.as_bytes()),
                reply_hash,
                code
            ]),
        )?;
        if let Some(issue) = issue {
            return Err(issue);
        }
        self.questions.insert(
            (contact.into(), question_id.into()),
            Question {
                reply_hash,
                text: question.into(),
            },
        );
        Ok(())
    }
    /// Checks the question, exact reply, and a required service check; scoped dispatch remains required.
    #[allow(clippy::too_many_arguments)]
    pub fn service_reply_allowed<S: Store>(
        &self,
        contact: &str,
        question_id: &str,
        reply: &str,
        checker: &impl ServiceCheck,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<(), Hold> {
        let issue = if timestamp(now).is_none() {
            Some(Hold::Clock)
        } else {
            match self.questions.get(&(contact.into(), question_id.into())) {
                None => Some(Hold::NoQuestion),
                Some(q) if q.reply_hash != sha256_hex(reply.as_bytes()) => Some(Hold::ChangedReply),
                Some(q) if checker.is_service_reply(&q.text, reply) != Some(true) => {
                    Some(Hold::NotService)
                }
                _ => None,
            }
        };
        let code = issue.map_or("service_reply_allowed", Hold::code);
        receipt(
            ledger,
            scanner,
            now,
            code,
            &json!([contact, question_id, sha256_hex(reply.as_bytes()), code]),
        )?;
        issue.map_or(Ok(()), Err)
    }
}
