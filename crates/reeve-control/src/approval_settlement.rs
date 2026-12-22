//! Single-process settlement of held approvals. All callers must share this instance.
//! Owner answers use this service only. Multiple processes require a transactional store.
use crate::approval_hold::{ApprovalHolds, HoldError, HoldState, SYSTEM_CREDENTIAL};
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{
    append_checked, sha256_hex, verify, Body, Entry, Ledger, LifecycleBody, LifecycleEvent,
    PiiScanner, Store,
};
use reeve_verify::ledger_bridge::{decision_body, decision_of, DecisionRecord, OwnerDecision};
use reeve_verify::{BoundAudit, Gate, MockChat};
use std::sync::Mutex;

#[derive(Debug)]
pub enum SettlementError {
    Hold(HoldError),
    Ledger,
    Lock,
    Receipt,
}
impl From<HoldError> for SettlementError {
    fn from(e: HoldError) -> Self {
        Self::Hold(e)
    }
}

/// The stable key uses length-delimited strings, so different pairs cannot collide by concatenation.
pub(crate) fn key(rulebook: &str, version: &str) -> String {
    sha256_hex(format!("{}:{rulebook}{}:{version}", rulebook.len(), version.len()).as_bytes())
}

fn refusal<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    stamp: &str,
) -> Result<(), SettlementError> {
    let body = Body::Lifecycle(LifecycleBody {
        at: stamp.into(),
        run_id: "approval-review".into(),
        event: LifecycleEvent::ScheduleSkipped,
        operation_id: None,
        reason: Some("approval_not_open".into()),
        receipt_hash: None,
    });
    append_checked(ledger, scanner, &body).map_err(|_| SettlementError::Receipt)?;
    Ok(())
}

/// One mutex guards both the hold cache and its single-writer ledger.
pub struct Settlements<S: Store> {
    inner: Mutex<(ApprovalHolds, Ledger<S>)>,
}
impl<S: Store> Settlements<S> {
    /// Restore any receipt that was appended before a cache write was interrupted.
    pub fn open(mut holds: ApprovalHolds, ledger: Ledger<S>) -> Result<Self, SettlementError> {
        let entries = ledger
            .store()
            .entries()
            .map_err(|_| SettlementError::Ledger)?;
        verify(&entries).map_err(|_| SettlementError::Ledger)?;
        for h in holds.holds() {
            let expected = key(&h.rulebook_id, &h.version_hash);
            if entries
                .iter()
                .filter(|e| {
                    e.fields().get("settlement_key").and_then(|v| v.as_str())
                        == Some(expected.as_str())
                })
                .count()
                > 1
            {
                return Err(SettlementError::Ledger);
            }
        }
        recover(&mut holds, &entries)?;
        Ok(Self {
            inner: Mutex::new((holds, ledger)),
        })
    }

    pub fn hold(&self, rulebook: &str, version: &str, now: u64) -> Result<(), SettlementError> {
        self.inner
            .lock()
            .map_err(|_| SettlementError::Lock)?
            .0
            .hold(rulebook, version, Some(now))?;
        Ok(())
    }

    /// Decline unanswered holds at their deadline, under the same lock as owner answers.
    pub fn expire(
        &self,
        scanner: &PiiScanner,
        now: Option<u64>,
    ) -> Result<Vec<String>, SettlementError> {
        let now = now.ok_or(SettlementError::Hold(HoldError::ClockUnavailable))?;
        let mut guard = self.inner.lock().map_err(|_| SettlementError::Lock)?;
        let (holds, ledger) = &mut *guard;
        expire_due(holds, ledger, scanner, now)
    }

    /// Send the one reminder of each hold in its last hour (T-CT-806), under the same lock as
    /// owner answers. See [`ApprovalHolds::send_due_reminders`].
    pub fn remind_due(
        &self,
        chat: &mut MockChat,
        scanner: &PiiScanner,
        gate: &Gate<'_>,
        now: Option<u64>,
    ) -> Result<Vec<String>, SettlementError> {
        let mut guard = self.inner.lock().map_err(|_| SettlementError::Lock)?;
        let (holds, ledger) = &mut *guard;
        Ok(holds.send_due_reminders(chat, ledger, scanner, gate, now)?)
    }

    /// Owner answers once. An old or already settled version writes a refusal, never an approval.
    pub fn answer(
        &self,
        scanner: &PiiScanner,
        version: &str,
        credential: &str,
        now: u64,
        decision: OwnerDecision,
    ) -> Result<(), SettlementError> {
        let mut guard = self.inner.lock().map_err(|_| SettlementError::Lock)?;
        let (holds, ledger) = &mut *guard;
        let stamp = wib_timestamp(now as i64);
        expire_due(holds, ledger, scanner, now)?;
        let rulebook = match holds.open_hold(version, now) {
            Ok(h) => h.rulebook_id.clone(),
            Err(e) => {
                refusal(ledger, scanner, &stamp)?;
                return Err(SettlementError::Hold(e));
            }
        };
        let entries = ledger
            .store()
            .entries()
            .map_err(|_| SettlementError::Ledger)?;
        verify(&entries).map_err(|_| SettlementError::Ledger)?;
        let settlement_key = key(&rulebook, version);
        if entries.iter().any(|e| {
            e.fields().get("settlement_key").and_then(|v| v.as_str()) == Some(&settlement_key)
        }) {
            refusal(ledger, scanner, &stamp)?;
            return Err(SettlementError::Ledger);
        }
        let mut body = decision_body(&DecisionRecord {
            at: &stamp,
            rulebook_id: &rulebook,
            version_hash: version,
            credential_id: credential,
            decision,
        })
        .map_err(|_| SettlementError::Receipt)?;
        if let Body::Approval {
            settlement_key: slot,
            ..
        } = &mut body
        {
            *slot = Some(settlement_key);
        }
        append_checked(ledger, scanner, &body).map_err(|_| SettlementError::Receipt)?;
        // From here the answer is on record and a restart applies it, so never say it waits.
        holds
            .apply_settlement(version, decision)
            .map_err(|_| HoldError::AnswerSaved)?;
        Ok(())
    }

    pub fn check_may_run(
        &self,
        stored_version: &str,
        version: &str,
        expected_suite_version: &str,
        now: Option<u64>,
    ) -> Result<BoundAudit, HoldError> {
        let guard = self
            .inner
            .lock()
            .map_err(|_| HoldError::Storage("lock poisoned".into()))?;
        guard.0.check_may_run(
            &guard.1,
            stored_version,
            version,
            expected_suite_version,
            now,
        )
    }

    pub fn may_run(
        &self,
        stored_version: &str,
        version: &str,
        expected_suite_version: &str,
        now: Option<u64>,
    ) -> bool {
        self.check_may_run(stored_version, version, expected_suite_version, now)
            .is_ok()
    }
    pub fn into_parts(self) -> Result<(ApprovalHolds, Ledger<S>), SettlementError> {
        self.inner.into_inner().map_err(|_| SettlementError::Lock)
    }
}

/// Bring an open hold in line with its receipt, when the receipt was written but the list could not
/// be saved. Without this, one such hold would stop every other answer until the next restart.
fn recover(holds: &mut ApprovalHolds, entries: &[Entry]) -> Result<(), SettlementError> {
    let open = holds
        .holds()
        .iter()
        .filter(|h| h.state == HoldState::Open)
        .cloned()
        .collect::<Vec<_>>();
    for h in open {
        let expected = key(&h.rulebook_id, &h.version_hash);
        let mut found = entries.iter().filter(|e| {
            e.fields().get("settlement_key").and_then(|v| v.as_str()) == Some(&expected)
        });
        if let Some(e) = found.next() {
            if found.next().is_some()
                || e.fields().get("rulebook_id").and_then(|v| v.as_str()) != Some(&h.rulebook_id)
            {
                return Err(SettlementError::Ledger);
            }
            let (version, decision) = decision_of(e).ok_or(SettlementError::Ledger)?;
            if version != h.version_hash {
                return Err(SettlementError::Ledger);
            }
            if decision == OwnerDecision::Declined
                && e.fields().get("credential_id").and_then(|v| v.as_str())
                    == Some(SYSTEM_CREDENTIAL)
            {
                holds.apply_expiry(version)?;
            } else {
                holds.apply_settlement(version, decision)?;
            }
        }
    }
    Ok(())
}

fn expire_due<S: Store>(
    holds: &mut ApprovalHolds,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: u64,
) -> Result<Vec<String>, SettlementError> {
    let entries = ledger
        .store()
        .entries()
        .map_err(|_| SettlementError::Ledger)?;
    verify(&entries).map_err(|_| SettlementError::Ledger)?;
    recover(holds, &entries)?;
    let due: Vec<_> = holds
        .holds()
        .iter()
        .filter(|h| h.state == HoldState::Open && now >= h.deadline)
        .cloned()
        .collect();
    let mut expired = Vec::new();
    for h in due {
        let settlement_key = key(&h.rulebook_id, &h.version_hash);
        let matches: Vec<_> = entries
            .iter()
            .filter(|e| {
                e.fields().get("settlement_key").and_then(|v| v.as_str()) == Some(&settlement_key)
            })
            .collect();
        if !matches.is_empty() {
            // A settlement that is already written down is recovered above, never overwritten.
            return Err(SettlementError::Ledger);
        }
        let stamp = wib_timestamp(now as i64);
        let mut body = decision_body(&DecisionRecord {
            at: &stamp,
            rulebook_id: &h.rulebook_id,
            version_hash: &h.version_hash,
            credential_id: SYSTEM_CREDENTIAL,
            decision: OwnerDecision::Declined,
        })
        .map_err(|_| SettlementError::Receipt)?;
        if let Body::Approval {
            settlement_key: slot,
            ..
        } = &mut body
        {
            *slot = Some(settlement_key);
        } else {
            return Err(SettlementError::Receipt);
        }
        append_checked(ledger, scanner, &body).map_err(|_| SettlementError::Receipt)?;
        holds.apply_expiry(&h.version_hash)?;
        expired.push(h.version_hash);
    }
    Ok(expired)
}
