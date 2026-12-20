//! Single-process settlement of held approvals. All callers must share this instance.
//! The legacy ApprovalHolds answer methods do not use this mutex or reconcile receipts.
//! They must not be mixed with this service. Multiple processes require a transactional store.
use crate::approval_hold::{ApprovalHolds, HoldError, HoldState};
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{
    append_checked, sha256_hex, verify, Body, Ledger, LifecycleBody, LifecycleEvent, PiiScanner,
    Store,
};
use reeve_verify::ledger_bridge::{decision_body, decision_of, DecisionRecord, OwnerDecision};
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
fn key(rulebook: &str, version: &str) -> String {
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
                    || e.fields().get("rulebook_id").and_then(|v| v.as_str())
                        != Some(&h.rulebook_id)
                {
                    return Err(SettlementError::Ledger);
                }
                let (version, decision) = decision_of(e).ok_or(SettlementError::Ledger)?;
                if version != h.version_hash {
                    return Err(SettlementError::Ledger);
                }
                holds.apply_settlement(version, decision)?;
            }
        }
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
        holds.apply_settlement(version, decision)?;
        Ok(())
    }

    pub fn may_run(&self, version: &str, now: u64) -> bool {
        self.inner
            .lock()
            .ok()
            .is_some_and(|g| g.0.may_run(&g.1, version, Some(now)))
    }
    pub fn into_parts(self) -> Result<(ApprovalHolds, Ledger<S>), SettlementError> {
        self.inner.into_inner().map_err(|_| SettlementError::Lock)
    }
}
