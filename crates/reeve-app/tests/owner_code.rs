//! T-PL-952: who can say yes.

use reeve_app::owner_code::{ChoiceError, CodeError, OwnerCode, CLOSED_SECS, TRIES};

const NOW: u64 = 1_800_000_000;
const CODE: &str = "482915";

fn random() -> [u8; 32] {
    std::array::from_fn(|i| i as u8)
}

fn chosen() -> OwnerCode {
    OwnerCode::choose(CODE, random(), 2).unwrap()
}

fn saved_and_read(code: &OwnerCode) -> OwnerCode {
    serde_json::from_str(&serde_json::to_string(code).unwrap()).unwrap()
}

#[test]
fn the_right_code_opens_and_says_which_code_it_was() {
    let mut code = chosen();
    let there = code.check(CODE, NOW).unwrap();
    assert_eq!(there.credential_id(), "owner-code-101112131415");
}

#[test]
fn a_code_must_be_six_digits_and_not_easy() {
    let choose = |c: &str| OwnerCode::choose(c, random(), 2).map(|_| ());
    for c in ["", "48291", "48291a", "48 2915", "٤٨٢٩١٥", &"48".repeat(17)] {
        assert_eq!(choose(c), Err(ChoiceError::Digits), "{c}");
    }
    for c in ["000000", "123456", "987654", "55555555"] {
        assert_eq!(choose(c), Err(ChoiceError::TooEasy), "{c}");
    }
    assert_eq!(choose("112233"), Ok(()));
}

#[test]
fn five_wrong_codes_close_it_for_five_minutes_also_after_a_restart() {
    let mut code = chosen();
    for left in (1..TRIES).rev() {
        assert_eq!(code.check("111222", NOW), Err(CodeError::Wrong { left }));
        code = saved_and_read(&code);
    }
    let until = NOW + CLOSED_SECS;
    let closed = Err(CodeError::Closed { until });
    assert_eq!(code.check("111222", NOW), closed);
    code = saved_and_read(&code);
    // The right code does not open it either, and trying does not make it longer.
    assert_eq!(code.check(CODE, until - 1), closed);
    assert!(code.check(CODE, until).is_ok());
}

#[test]
fn after_the_wait_there_are_five_tries_again_and_a_right_one_clears_them() {
    let mut code = chosen();
    for _ in 0..TRIES {
        let _ = code.check("", NOW);
    }
    let later = NOW + CLOSED_SECS;
    assert_eq!(code.check("1", later), Err(CodeError::Wrong { left: 4 }));
    assert!(code.check(CODE, later).is_ok());
    assert_eq!(code.check("1", later), Err(CodeError::Wrong { left: 4 }));
}

#[test]
fn a_clock_set_back_does_not_close_it_for_longer() {
    let mut code = chosen();
    for _ in 0..TRIES {
        let _ = code.check("1", NOW);
    }
    let earlier = NOW - 1_000_000;
    let until = earlier + CLOSED_SECS;
    assert_eq!(code.check(CODE, earlier), Err(CodeError::Closed { until }));
    assert!(code.check(CODE, until).is_ok());
}

/// The numbers come from `hashlib.pbkdf2_hmac("sha256", …)` of Python, not from this code.
#[test]
fn the_saved_text_has_no_code_in_it_and_the_hash_is_the_known_one() {
    let code = OwnerCode::choose(CODE, random(), 1_000).unwrap();
    let saved = serde_json::to_value(&code).unwrap();
    assert_eq!(
        saved["hash"],
        "232c3e256f568b509238a9296388247b9af263460a1caae5cfe9ec978ec05661"
    );
    assert!(!saved.to_string().contains(CODE));
    let other = OwnerCode::choose(CODE, [7; 32], 1_000).unwrap();
    assert_ne!(serde_json::to_value(&other).unwrap()["hash"], saved["hash"]);
}
