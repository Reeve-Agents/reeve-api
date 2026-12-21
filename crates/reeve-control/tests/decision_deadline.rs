use reeve_control::approval_hold::{ApprovalHolds, HoldState, DEADLINE_SECS};
use reeve_control::approval_settlement::Settlements;
use reeve_control::decision_deadline::deadline_view;
use reeve_receipts::{Ledger, MemoryStore, PiiScanner};
use reeve_verify::{Lang, OwnerDecision};

const T: u64 = 1_797_814_800;
const VERSION: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

#[test]
fn plain_deadline_and_default_in_both_languages() {
    let mut holds = ApprovalHolds::in_memory();
    let hold = holds.hold("invoices", VERSION, Some(T)).unwrap();
    let en = deadline_view(&hold, Some(T), Lang::English).unwrap();
    assert_eq!(en.default, "Decline");
    assert_eq!(en.deadline, "22 Dec 2026, 08:00 WIB");
    assert_eq!(
        en.message,
        "If you do not answer by 22 Dec 2026, 08:00 WIB, this will be declined."
    );
    let id = deadline_view(&hold, Some(T), Lang::Indonesian).unwrap();
    assert_eq!(id.default, "Tolak");
    assert_eq!(
        id.message,
        "Jika Anda tidak menjawab sampai 22 Des 2026, 08:00 WIB, ini akan ditolak."
    );
}

#[test]
fn boundaries_agree_with_settlement_and_never_offer_late_action() {
    for delta in [DEADLINE_SECS - 1, DEADLINE_SECS, DEADLINE_SECS + 1] {
        let service = Settlements::open(
            ApprovalHolds::in_memory(),
            Ledger::open(MemoryStore::default()).unwrap(),
        )
        .unwrap();
        service.hold("invoices", VERSION, T).unwrap();
        let (holds, ledger) = service.into_parts().unwrap();
        let hold = holds.get(VERSION).unwrap().clone();
        let view = deadline_view(&hold, Some(T + delta), Lang::English).unwrap();
        assert_eq!(view.can_answer, delta < DEADLINE_SECS);
        let service = Settlements::open(holds, ledger).unwrap();
        let result = service.answer(
            &PiiScanner::default(),
            VERSION,
            "test-passkey",
            T + delta,
            OwnerDecision::Approved,
        );
        assert_eq!(result.is_ok(), view.can_answer);
        assert_eq!(service.may_run(VERSION, T + delta), view.can_answer);
        if !view.can_answer {
            let (holds, _) = service.into_parts().unwrap();
            let parked = holds.get(VERSION).unwrap();
            assert_eq!(parked.state, HoldState::Parked);
            assert!(
                !deadline_view(parked, Some(T + delta), Lang::Indonesian)
                    .unwrap()
                    .can_answer
            );
        }
    }
}

#[test]
fn missing_clock_invalid_deadline_and_seconds_fail_closed_or_show_exact_time() {
    let mut holds = ApprovalHolds::in_memory();
    let mut hold = holds.hold("invoices", VERSION, Some(T + 1)).unwrap();
    assert!(
        !deadline_view(&hold, None, Lang::English)
            .unwrap()
            .can_answer
    );
    assert!(
        !deadline_view(&hold, Some(T), Lang::English)
            .unwrap()
            .can_answer
    );
    assert_eq!(
        deadline_view(&hold, Some(T + 1), Lang::English)
            .unwrap()
            .deadline,
        "22 Dec 2026, 08:00:01 WIB"
    );
    hold.deadline -= 1;
    assert!(deadline_view(&hold, Some(T + 1), Lang::English).is_none());
}
