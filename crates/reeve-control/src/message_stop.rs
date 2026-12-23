//! Take back one queued message that has not left, for a change or a cancel (BR-003).

use crate::limits::Level;
use crate::order_confirm::MessageFate;
use crate::outbox::{staged_in_ledger, IdempotencyKey, ItemStatus, Outbox};
use crate::send_record::{send_trail, SendState};
use reeve_receipts::{Ledger, PiiScanner, Store};

/// Stops the message under `key` and any copy the owner asked to send again.
pub(crate) fn stop_queued<S: Store>(
    outbox: &mut Outbox,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    key: &IdempotencyKey,
) -> MessageFate {
    let mut sends = vec![key.clone()];
    let mut again = Vec::new();
    for item in outbox.items() {
        if item.resend_of.as_ref().is_some_and(|k| sends.contains(k)) {
            sends.push(item.key.clone());
            if item.status == ItemStatus::Staged {
                again.push(item.key.clone());
            }
        }
    }
    for resend in &again {
        if outbox
            .undo(ledger, scanner, now, resend, Level::Do)
            .is_err()
        {
            return MessageFate::MayBeOut;
        }
    }
    match outbox.get(key).map(|i| i.status) {
        Some(ItemStatus::Undone) => MessageFate::NoneWaiting,
        Some(ItemStatus::Staged) => match outbox.undo(ledger, scanner, now, key, Level::Do) {
            Ok(_) => MessageFate::Stopped,
            Err(_) => MessageFate::MayBeOut,
        },
        Some(_) => MessageFate::MayBeOut,
        // Not in this outbox: never queued, undone before a restart, or possibly gone out.
        None => match staged_in_ledger(ledger, key) {
            Ok(false) => MessageFate::NoneWaiting,
            Ok(true) if send_trail(ledger, key).is_some_and(|t| t.state == SendState::Undone) => {
                MessageFate::NoneWaiting
            }
            _ => MessageFate::MayBeOut,
        },
    }
}
