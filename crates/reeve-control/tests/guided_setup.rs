//! T-UX-921: bilingual guided setup view data and Auditor checks (BP-10.1, F-UX-09, SEQ-UX-09).
//!
//! Verifies synthetic account, language (EN/ID), timezone, synthetic passkey, terms agreement,
//! save/resume draft, D-07 Option B non-PWA metadata, P2 card invariants, accessibility checks,
//! and the Auditor rule that an incomplete setup never activates anything.

use reeve_control::accessible_view::check as check_accessible;
use reeve_control::guided_setup::{
    accessible_screen, build_view, save_and_resume_card, verify_view, ActivationState,
    BackupDeviceChoice, ContactChannel, GuidedSetupView, MissingRequirement, SetupDraft,
    SetupError, SetupStep, SyntheticAccount, TimezoneChoice, CONTRACT_VERSION, INSTALLABLE_PWA,
    SYNTHETIC_OTP_CODE,
};
use reeve_control::role::Role;
use reeve_receipts::{verify as verify_ledger, Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::Lang;

const OWNER: &str = "owner-demo-1";
const NOW: u64 = 1_800_000_000;
const LANGS: [Lang; 2] = [Lang::English, Lang::Indonesian];

fn scanner() -> PiiScanner {
    PiiScanner::new(["Budi Contoh"])
}

fn account() -> SyntheticAccount {
    SyntheticAccount::new(
        "Demo Owner",
        "Kopi Pagi Practice",
        ContactChannel::WhatsApp,
        "practice-wa-1",
    )
    .unwrap()
}

fn build_both(draft: &SetupDraft) -> (GuidedSetupView, GuidedSetupView) {
    let mut en_draft = draft.clone();
    en_draft.lang = Lang::English;
    let mut id_draft = draft.clone();
    id_draft.lang = Lang::Indonesian;
    (build_view(&en_draft), build_view(&id_draft))
}

#[test]
fn empty_and_partial_setup_never_activates_and_passes_bilingual_audits() {
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let mut draft = SetupDraft::new(OWNER).unwrap();
    let mut activation = ActivationState::default();

    // Gate 0: totally empty draft.
    let err = draft
        .complete_setup(Role::Owner, &mut activation)
        .unwrap_err();
    assert!(matches!(err, SetupError::Incomplete(_)));
    assert!(!activation.account_ready);
    assert_eq!(activation.active_workflows, 0);

    // Gate 1: language + timezone only -> still incomplete.
    draft.choose_language_and_timezone(Lang::Indonesian, TimezoneChoice::Wib);
    assert_eq!(draft.current_step(), SetupStep::Account);
    assert!(draft.complete_setup(Role::Owner, &mut activation).is_err());
    assert!(!activation.account_ready);
    assert_eq!(activation.active_workflows, 0);

    let (en, id) = build_both(&draft);
    assert!(verify_view(&en).is_empty());
    assert!(verify_view(&id).is_empty());
    assert!(check_accessible(&[accessible_screen(&en, &id)]).is_empty());

    // Gate 2: synthetic account added, contact code not confirmed -> still incomplete.
    draft.set_synthetic_account(account());
    assert_eq!(draft.current_step(), SetupStep::ContactConfirm);
    assert!(draft.complete_setup(Role::Owner, &mut activation).is_err());
    assert!(!activation.account_ready);
    assert_eq!(activation.active_workflows, 0);

    // Wrong OTP fails closed.
    assert_eq!(
        draft.confirm_contact_code("999999", Some(NOW)).unwrap_err(),
        SetupError::WrongVerificationCode
    );
    assert!(draft.complete_setup(Role::Owner, &mut activation).is_err());

    // Gate 3: contact confirmed, passkey missing -> still incomplete.
    draft
        .confirm_contact_code(SYNTHETIC_OTP_CODE, Some(NOW))
        .unwrap();
    assert_eq!(draft.current_step(), SetupStep::Passkey);
    assert!(draft.complete_setup(Role::Owner, &mut activation).is_err());
    assert!(!activation.account_ready);

    // Gate 4: synthetic passkey added (backup deferred), terms missing -> still incomplete.
    draft
        .register_synthetic_passkey("practice-passkey-1")
        .unwrap();
    draft
        .set_backup_device_choice(BackupDeviceChoice::Later)
        .unwrap();
    assert_eq!(draft.current_step(), SetupStep::Terms);
    let err = draft
        .complete_setup(Role::Owner, &mut activation)
        .unwrap_err();
    assert_eq!(err, SetupError::Incomplete(vec![MissingRequirement::Terms]));
    assert!(!activation.account_ready);
    assert_eq!(activation.active_workflows, 0);

    // Non-owner cannot accept terms or complete setup.
    assert_eq!(
        draft
            .accept_terms(&mut ledger, &scanner(), Some(NOW), Role::Staff)
            .unwrap_err(),
        SetupError::WrongRole
    );
    assert_eq!(
        draft
            .accept_terms(&mut ledger, &scanner(), None, Role::Owner)
            .unwrap_err(),
        SetupError::ClockUnavailable
    );

    // Gate 5: owner accepts terms with clock -> setup completes, yet workflows_activated stays 0.
    draft
        .accept_terms(&mut ledger, &scanner(), Some(NOW), Role::Owner)
        .unwrap();
    assert_eq!(draft.current_step(), SetupStep::Ready);
    assert!(draft.can_complete());
    assert!(verify_ledger(&ledger.store().entries().unwrap()).is_ok());

    let done = draft.complete_setup(Role::Owner, &mut activation).unwrap();
    assert!(done.account_ready);
    assert!(done.is_synthetic);
    assert_eq!(done.workflows_activated, 0);
    assert_eq!(activation.active_workflows, 0);

    for lang in LANGS {
        draft.lang = lang;
        let view = build_view(&draft);
        assert_eq!(view.contract_version, CONTRACT_VERSION);
        assert_eq!(view.render.installable_pwa, INSTALLABLE_PWA);
        assert_eq!(view.render.stack, "d07_option_b");
        assert!(view.can_complete);
        assert_eq!(view.workflows_activated, 0);
        assert!(verify_view(&view).is_empty());

        let json = serde_json::to_value(&view).unwrap();
        assert_eq!(json["render"]["installable_pwa"], false);
        assert_eq!(json["workflows_activated"], 0);
        let round: GuidedSetupView = serde_json::from_value(json).unwrap();
        assert_eq!(round, view);
    }

    let (en, id) = build_both(&draft);
    assert!(check_accessible(&[accessible_screen(&en, &id)]).is_empty());
}

#[test]
fn saved_or_discarded_draft_resumes_safely_and_never_activates() {
    let mut draft = SetupDraft::new(OWNER).unwrap();
    draft.choose_language_and_timezone(Lang::English, TimezoneChoice::Wita);
    draft.set_synthetic_account(account());
    draft.save_for_later();

    let saved = draft.save_draft_json();
    let restored = SetupDraft::restore_draft_json(OWNER, &saved).unwrap();
    assert_eq!(restored, draft);
    assert!(!restored.can_complete());
    assert_eq!(restored.workflows_activated, 0);

    let mut activation = ActivationState::default();
    assert!(restored
        .clone()
        .complete_setup(Role::Owner, &mut activation)
        .is_err());
    assert!(!activation.account_ready);
    assert_eq!(activation.active_workflows, 0);

    // Cross-owner or tampered draft fails closed.
    assert_eq!(
        SetupDraft::restore_draft_json("other-owner", &saved).unwrap_err(),
        SetupError::OtherOwner
    );
    assert_eq!(
        SetupDraft::restore_draft_json(OWNER, "{not-json").unwrap_err(),
        SetupError::CorruptDraft
    );
    let tampered = saved.replace("\"workflows_activated\":0", "\"workflows_activated\":1");
    assert_eq!(
        SetupDraft::restore_draft_json(OWNER, &tampered).unwrap_err(),
        SetupError::CorruptDraft
    );

    // Discarded draft cannot complete even if earlier fields were filled.
    draft.discard();
    assert_eq!(
        draft
            .complete_setup(Role::Owner, &mut activation)
            .unwrap_err(),
        SetupError::Incomplete(vec![MissingRequirement::Discarded])
    );
}

#[test]
fn every_setup_step_and_save_card_passes_p2_and_rejects_secrets() {
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let mut draft = SetupDraft::new(OWNER).unwrap();

    let check_both = |d: &SetupDraft| {
        let (en, id) = build_both(d);
        assert!(
            verify_view(&en).is_empty(),
            "EN failed at {:?}",
            d.current_step()
        );
        assert!(
            verify_view(&id).is_empty(),
            "ID failed at {:?}",
            d.current_step()
        );
        assert!(check_accessible(&[accessible_screen(&en, &id)]).is_empty());
    };

    for lang in LANGS {
        let card = save_and_resume_card(lang);
        assert!(card.verify(lang).is_empty());
    }

    check_both(&draft); // Language
    draft.choose_language_and_timezone(Lang::English, TimezoneChoice::Wib);
    check_both(&draft); // Account
    draft.set_synthetic_account(account());
    check_both(&draft); // ContactConfirm
    draft
        .confirm_contact_code(SYNTHETIC_OTP_CODE, Some(NOW))
        .unwrap();
    check_both(&draft); // Passkey
    draft
        .register_synthetic_passkey("practice-passkey-1")
        .unwrap();
    draft
        .set_backup_device_choice(BackupDeviceChoice::AddedSynthetic {
            backup_id: "practice-backup-1".into(),
        })
        .unwrap();
    check_both(&draft); // Terms
    draft
        .accept_terms(&mut ledger, &scanner(), Some(NOW), Role::Owner)
        .unwrap();
    check_both(&draft); // Ready

    assert_eq!(
        SyntheticAccount::new("Owner", "Biz", ContactChannel::Email, "sk_live_secret123")
            .unwrap_err(),
        SetupError::UnsafeInput
    );
    assert_eq!(
        draft
            .register_synthetic_passkey("ghp_1234567890abcdef")
            .unwrap_err(),
        SetupError::InvalidField("credential_id")
    );
    assert_eq!(
        draft
            .set_backup_device_choice(BackupDeviceChoice::AddedSynthetic {
                backup_id: "whsec_secret_1234".into(),
            })
            .unwrap_err(),
        SetupError::InvalidField("backup_id")
    );
}
