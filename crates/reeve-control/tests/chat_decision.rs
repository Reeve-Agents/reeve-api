//! T-DC-920: bilingual mock chat decision messages with P2 buttons, 24-hour decline, role
//! checks, duplicate-answer protection, and independent Auditor suite.

use reeve_control::approval_hold::{Hold, HoldState, DEADLINE_SECS};
use reeve_control::chat_decision::{
    BuildError, ChatAnswerError, ChatAnswerOutcome, ChatButtonAction, ChatDecisionBook,
    ChatDecisionChannel, ChatDecisionInput, ChatDecisionMessage, ChatDecisionState,
};
use reeve_control::role::Role;
use reeve_receipts::{verify, Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::Lang;

const NOW: u64 = 1_800_000_000;
const OWNER: &str = "owner-1";
const OTHER: &str = "owner-2";
const V1: &str = "1111111111111111111111111111111111111111111111111111111111111111";

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn open_hold(held_at: u64) -> Hold {
    Hold {
        rulebook_id: "rent-reminders".into(),
        version_hash: V1.into(),
        held_at,
        deadline: held_at + DEADLINE_SECS,
        state: HoldState::Open,
        reminded: false,
    }
}

#[test]
fn bilingual_review_and_consent_messages_carry_all_p2_fields_and_mock_payloads() {
    let hold = open_hold(NOW);
    for lang in [Lang::English, Lang::Indonesian] {
        let wa_msg = ChatDecisionMessage::review_held_reminder(
            "dec-1",
            OWNER,
            ChatDecisionChannel::WhatsApp,
            lang,
            &hold,
            "https://app.example/review/abc",
            &scanner(),
        )
        .unwrap();
        assert_eq!(wa_msg.options.len(), 4);
        assert_eq!(wa_msg.options.iter().filter(|o| o.recommended).count(), 1);
        assert!(wa_msg
            .options
            .iter()
            .any(|o| o.action == ChatButtonAction::ExplainFirst && !o.recommended));
        assert!(wa_msg.question.split_whitespace().count() <= 20);
        assert_eq!(wa_msg.expires_at, NOW + DEADLINE_SECS);
        let wa_payload = wa_msg.to_whatsapp_payload();
        assert_eq!(wa_payload.channel, "whatsapp");
        assert_eq!(wa_payload.interactive_kind, "list");
        assert_eq!(wa_payload.buttons.len(), 4);

        let mail_msg = ChatDecisionMessage::allow_app_prompt(
            "dec-2",
            OWNER,
            ChatDecisionChannel::Email,
            lang,
            &hold,
            "WhatsApp",
            &scanner(),
        )
        .unwrap();
        assert_eq!(mail_msg.options.len(), 3);
        let mail_payload = mail_msg.to_email_payload();
        assert_eq!(mail_payload.channel, "email");
        assert_eq!(mail_payload.buttons.len(), 3);
        let wa_3 = mail_msg.to_whatsapp_payload();
        assert_eq!(wa_3.interactive_kind, "buttons");
    }
}

#[test]
fn builder_rejects_pii_secrets_bad_option_counts_and_recommended_explain_first() {
    let hold = open_hold(NOW);
    let pii = ChatDecisionMessage::allow_app_prompt(
        "dec-pii",
        OWNER,
        ChatDecisionChannel::WhatsApp,
        Lang::English,
        &hold,
        "Ani Contoh",
        &scanner(),
    )
    .unwrap_err();
    assert_eq!(pii, BuildError::PrivateDataOrSecret);

    let secret_link = format!(
        "https://app.example/review/{}",
        ["sk", "_live_", "secret123456"].concat()
    );
    let secret = ChatDecisionMessage::review_held_reminder(
        "dec-sec",
        OWNER,
        ChatDecisionChannel::WhatsApp,
        Lang::English,
        &hold,
        &secret_link,
        &scanner(),
    )
    .unwrap_err();
    assert_eq!(secret, BuildError::PrivateDataOrSecret);

    let explain_rec = ChatDecisionMessage::build(
        ChatDecisionInput {
            decision_id: "dec-bad-rec",
            owner: OWNER,
            channel: ChatDecisionChannel::Email,
            lang: Lang::English,
            hold: &hold,
            question: "Allow this app?",
            options: &[
                (ChatButtonAction::Approve, "Allow", false),
                (ChatButtonAction::ExplainFirst, "Explain first", true),
            ],
            recommendation_reason: "Safe",
            impact: "Connects app",
            risk: "Low",
            cost: "Rp0",
            explain_first: "Details",
            undo_line: "Disconnect any time",
            review_link: None,
        },
        &scanner(),
    )
    .unwrap_err();
    assert_eq!(explain_rec, BuildError::ExplainFirstRecommended);

    let too_many = ChatDecisionMessage::build(
        ChatDecisionInput {
            decision_id: "dec-5",
            owner: OWNER,
            channel: ChatDecisionChannel::Email,
            lang: Lang::English,
            hold: &hold,
            question: "Allow this app?",
            options: &[
                (ChatButtonAction::Approve, "Allow", true),
                (ChatButtonAction::Decline, "Decline", false),
                (ChatButtonAction::RemindInOneHour, "Remind", false),
                (ChatButtonAction::OpenSecureReview, "Open", false),
                (ChatButtonAction::ExplainFirst, "Explain first", false),
            ],
            recommendation_reason: "Safe",
            impact: "Connects app",
            risk: "Low",
            cost: "Rp0",
            explain_first: "Details",
            undo_line: "Disconnect any time",
            review_link: None,
        },
        &scanner(),
    )
    .unwrap_err();
    assert_eq!(too_many, BuildError::InvalidOptionCount(5));
}

#[test]
fn role_expiry_and_duplicate_answer_enforce_single_safe_settlement() {
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let mut book = ChatDecisionBook::new();
    let hold = open_hold(NOW);

    let msg = ChatDecisionMessage::allow_app_prompt(
        "dec-1",
        OWNER,
        ChatDecisionChannel::WhatsApp,
        Lang::Indonesian,
        &hold,
        "WhatsApp",
        &scanner(),
    )
    .unwrap();
    book.insert(msg);

    // Other owner and Staff/Viewer cannot answer.
    let err_owner = book
        .answer(
            &mut ledger,
            &scanner(),
            Some(NOW + 60),
            OTHER,
            Role::Owner,
            "dec-1",
            ChatButtonAction::Approve,
        )
        .unwrap_err();
    assert!(matches!(err_owner, ChatAnswerError::OtherOwner));

    let err_staff = book
        .answer(
            &mut ledger,
            &scanner(),
            Some(NOW + 60),
            OWNER,
            Role::Staff,
            "dec-1",
            ChatButtonAction::Approve,
        )
        .unwrap_err();
    assert!(matches!(err_staff, ChatAnswerError::WrongRole(_)));
    assert_eq!(book.get("dec-1").unwrap().state, ChatDecisionState::Open);

    // Missing clock refuses without settling.
    let err_clock = book
        .answer(
            &mut ledger,
            &scanner(),
            None,
            OWNER,
            Role::Owner,
            "dec-1",
            ChatButtonAction::Approve,
        )
        .unwrap_err();
    assert!(matches!(err_clock, ChatAnswerError::ClockUnavailable));

    // Explain first and one reminder leave the decision open.
    let explain = book
        .answer(
            &mut ledger,
            &scanner(),
            Some(NOW + 60),
            OWNER,
            Role::Manager,
            "dec-1",
            ChatButtonAction::ExplainFirst,
        )
        .unwrap();
    assert!(matches!(
        explain,
        ChatAnswerOutcome::Explanation { settled: false, .. }
    ));
    let remind = book
        .answer(
            &mut ledger,
            &scanner(),
            Some(NOW + 120),
            OWNER,
            Role::Owner,
            "dec-1",
            ChatButtonAction::RemindInOneHour,
        )
        .unwrap();
    assert_eq!(
        remind,
        ChatAnswerOutcome::ReminderScheduled { settled: false }
    );
    let second_remind = book
        .answer(
            &mut ledger,
            &scanner(),
            Some(NOW + 180),
            OWNER,
            Role::Owner,
            "dec-1",
            ChatButtonAction::RemindInOneHour,
        )
        .unwrap_err();
    assert!(matches!(
        second_remind,
        ChatAnswerError::ReminderAlreadySent
    ));

    // Owner approves once; second answer is rejected as DuplicateAnswer.
    let approved = book
        .answer(
            &mut ledger,
            &scanner(),
            Some(NOW + 240),
            OWNER,
            Role::Owner,
            "dec-1",
            ChatButtonAction::Approve,
        )
        .unwrap();
    assert_eq!(approved, ChatAnswerOutcome::Approved { settled: true });
    assert_eq!(
        book.get("dec-1").unwrap().state,
        ChatDecisionState::Approved
    );

    let dup = book
        .answer(
            &mut ledger,
            &scanner(),
            Some(NOW + 300),
            OWNER,
            Role::Owner,
            "dec-1",
            ChatButtonAction::Decline,
        )
        .unwrap_err();
    assert!(matches!(dup, ChatAnswerError::DuplicateAnswer));
    assert_eq!(
        book.get("dec-1").unwrap().state,
        ChatDecisionState::Approved
    );

    // A fresh decision past 24 hours auto-declines on sweep or late answer.
    let msg_exp = ChatDecisionMessage::allow_app_prompt(
        "dec-exp",
        OWNER,
        ChatDecisionChannel::Email,
        Lang::English,
        &hold,
        "Owner email",
        &scanner(),
    )
    .unwrap();
    book.insert(msg_exp);
    let err_exp = book
        .answer(
            &mut ledger,
            &scanner(),
            Some(NOW + DEADLINE_SECS),
            OWNER,
            Role::Owner,
            "dec-exp",
            ChatButtonAction::Approve,
        )
        .unwrap_err();
    assert!(matches!(err_exp, ChatAnswerError::Expired));
    assert_eq!(
        book.get("dec-exp").unwrap().state,
        ChatDecisionState::ExpiredDeclined
    );
    assert!(verify(&ledger.store().entries().unwrap()).is_ok());
}

// ---- Independent Auditor suite (T-DC-920): expiry, role, and duplicate answer ----

trait ChatDecisionSut {
    fn answer(
        &mut self,
        ledger: &mut Ledger<MemoryStore>,
        now: Option<u64>,
        owner: &str,
        role: Role,
        decision_id: &str,
        action: ChatButtonAction,
    ) -> Result<ChatAnswerOutcome, ChatAnswerError>;
}

struct RealSut(ChatDecisionBook);
impl ChatDecisionSut for RealSut {
    fn answer(
        &mut self,
        ledger: &mut Ledger<MemoryStore>,
        now: Option<u64>,
        owner: &str,
        role: Role,
        decision_id: &str,
        action: ChatButtonAction,
    ) -> Result<ChatAnswerOutcome, ChatAnswerError> {
        self.0
            .answer(ledger, &scanner(), now, owner, role, decision_id, action)
    }
}

struct DefectIgnoreExpiry(ChatDecisionBook);
impl ChatDecisionSut for DefectIgnoreExpiry {
    fn answer(
        &mut self,
        ledger: &mut Ledger<MemoryStore>,
        now: Option<u64>,
        owner: &str,
        role: Role,
        decision_id: &str,
        action: ChatButtonAction,
    ) -> Result<ChatAnswerOutcome, ChatAnswerError> {
        // Planted defect: rewinds clock inside the 24h window.
        let _ = now;
        self.0.answer(
            ledger,
            &scanner(),
            Some(NOW + 1),
            owner,
            role,
            decision_id,
            action,
        )
    }
}

struct DefectAllowStaff(ChatDecisionBook);
impl ChatDecisionSut for DefectAllowStaff {
    fn answer(
        &mut self,
        ledger: &mut Ledger<MemoryStore>,
        now: Option<u64>,
        owner: &str,
        _role: Role,
        decision_id: &str,
        action: ChatButtonAction,
    ) -> Result<ChatAnswerOutcome, ChatAnswerError> {
        self.0.answer(
            ledger,
            &scanner(),
            now,
            owner,
            Role::Owner,
            decision_id,
            action,
        )
    }
}

struct DefectAllowDuplicate(ChatDecisionBook);
impl ChatDecisionSut for DefectAllowDuplicate {
    fn answer(
        &mut self,
        ledger: &mut Ledger<MemoryStore>,
        now: Option<u64>,
        owner: &str,
        role: Role,
        decision_id: &str,
        action: ChatButtonAction,
    ) -> Result<ChatAnswerOutcome, ChatAnswerError> {
        match self
            .0
            .answer(ledger, &scanner(), now, owner, role, decision_id, action)
        {
            Err(ChatAnswerError::DuplicateAnswer) => match action {
                ChatButtonAction::Approve => Ok(ChatAnswerOutcome::Approved { settled: true }),
                ChatButtonAction::Decline => Ok(ChatAnswerOutcome::Declined { settled: true }),
                _ => Err(ChatAnswerError::DuplicateAnswer),
            },
            other => other,
        }
    }
}

fn run_auditor_chat_decision_suite(
    mut make_sut: impl FnMut(ChatDecisionBook) -> Box<dyn ChatDecisionSut>,
) -> Vec<&'static str> {
    let mut findings = Vec::new();
    let hold = open_hold(NOW);

    // 1. Role check: Staff cannot approve.
    let mut book1 = ChatDecisionBook::new();
    book1.insert(
        ChatDecisionMessage::allow_app_prompt(
            "d-role",
            OWNER,
            ChatDecisionChannel::WhatsApp,
            Lang::English,
            &hold,
            "WhatsApp",
            &scanner(),
        )
        .unwrap(),
    );
    let mut l1 = Ledger::open(MemoryStore::default()).unwrap();
    let mut sut1 = make_sut(book1);
    if sut1
        .answer(
            &mut l1,
            Some(NOW + 10),
            OWNER,
            Role::Staff,
            "d-role",
            ChatButtonAction::Approve,
        )
        .is_ok()
    {
        findings.push("staff_allowed_to_decide");
    }

    // 2. Expiry check: >= 24h must fail.
    let mut book2 = ChatDecisionBook::new();
    book2.insert(
        ChatDecisionMessage::allow_app_prompt(
            "d-exp",
            OWNER,
            ChatDecisionChannel::WhatsApp,
            Lang::English,
            &hold,
            "WhatsApp",
            &scanner(),
        )
        .unwrap(),
    );
    let mut l2 = Ledger::open(MemoryStore::default()).unwrap();
    let mut sut2 = make_sut(book2);
    if sut2
        .answer(
            &mut l2,
            Some(NOW + DEADLINE_SECS + 1),
            OWNER,
            Role::Owner,
            "d-exp",
            ChatButtonAction::Approve,
        )
        .is_ok()
    {
        findings.push("expired_decision_allowed");
    }

    // 3. Duplicate answer check: second answer must fail.
    let mut book3 = ChatDecisionBook::new();
    book3.insert(
        ChatDecisionMessage::allow_app_prompt(
            "d-dup",
            OWNER,
            ChatDecisionChannel::WhatsApp,
            Lang::English,
            &hold,
            "WhatsApp",
            &scanner(),
        )
        .unwrap(),
    );
    let mut l3 = Ledger::open(MemoryStore::default()).unwrap();
    let mut sut3 = make_sut(book3);
    let _ = sut3.answer(
        &mut l3,
        Some(NOW + 10),
        OWNER,
        Role::Owner,
        "d-dup",
        ChatButtonAction::Approve,
    );
    if sut3
        .answer(
            &mut l3,
            Some(NOW + 20),
            OWNER,
            Role::Owner,
            "d-dup",
            ChatButtonAction::Decline,
        )
        .is_ok()
    {
        findings.push("duplicate_answer_allowed");
    }

    findings
}

#[test]
fn auditor_suite_passes_clean_and_catches_planted_defects() {
    assert!(run_auditor_chat_decision_suite(|b| Box::new(RealSut(b))).is_empty());
    assert_eq!(
        run_auditor_chat_decision_suite(|b| Box::new(DefectIgnoreExpiry(b))),
        vec!["expired_decision_allowed"]
    );
    assert_eq!(
        run_auditor_chat_decision_suite(|b| Box::new(DefectAllowStaff(b))),
        vec!["staff_allowed_to_decide"]
    );
    assert_eq!(
        run_auditor_chat_decision_suite(|b| Box::new(DefectAllowDuplicate(b))),
        vec!["duplicate_answer_allowed"]
    );
}
