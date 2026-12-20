//! T-CT-805: a passkey answer is bound to the exact frozen version hash.
//!
//! A real browser test (a Chrome DevTools virtual authenticator) needs a browser, so it is not run
//! from Rust. `SoftwareAuthenticator` below does what a virtual authenticator does: it builds the
//! same WebAuthn bytes (clientDataJSON, authenticatorData) and signs them with a real ECDSA P-256
//! key. The key is derived from a label, so no key is stored. Every value is invented.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use reeve_api::passkey::{
    verify_approval, Assertion, Challenge, Passkey, PasskeyError, RelyingParty, CHALLENGE_TTL_MS,
};
use sha2::{Digest, Sha256};

const T0: u64 = 1_800_000_000_000;
const UP: u8 = 0x01;
const UV: u8 = 0x04;

fn rp() -> RelyingParty {
    RelyingParty {
        id: "reeve.example.test".into(),
        origin: "https://reeve.example.test".into(),
    }
}

fn hash_of(label: &str) -> String {
    Sha256::digest(label.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn nonce(n: u8) -> [u8; 32] {
    [n; 32]
}

struct SoftwareAuthenticator {
    key: SigningKey,
    credential_id: String,
}

impl SoftwareAuthenticator {
    fn new(label: &str) -> Self {
        let seed: [u8; 32] = Sha256::digest(format!("synthetic-authenticator-{label}")).into();
        SoftwareAuthenticator {
            key: SigningKey::from_bytes(&seed.into()).unwrap(),
            credential_id: format!("cred-{label}"),
        }
    }

    fn registered(&self, counter: u32) -> Passkey {
        Passkey {
            credential_id: self.credential_id.clone(),
            public_key: self
                .key
                .verifying_key()
                .to_encoded_point(false)
                .as_bytes()
                .to_vec(),
            counter,
        }
    }

    /// Sign whatever challenge it is handed, like an authenticator does.
    fn assert(&self, challenge_b64: &str, o: Options<'_>) -> Assertion {
        let client = format!(
            r#"{{"type":"{}","challenge":"{challenge_b64}","origin":"{}","crossOrigin":false}}"#,
            o.ceremony, o.origin
        );
        let mut auth = Sha256::digest(o.rp_id.as_bytes()).to_vec();
        auth.push(o.flags);
        auth.extend_from_slice(&o.counter.to_be_bytes());
        let mut msg = auth.clone();
        msg.extend_from_slice(&Sha256::digest(client.as_bytes()));
        let sig: Signature = self.key.sign(&msg);
        Assertion {
            credential_id: self.credential_id.clone(),
            client_data_json: client.into_bytes(),
            authenticator_data: auth,
            signature: sig.to_der().as_bytes().to_vec(),
        }
    }
}

struct Options<'a> {
    ceremony: &'a str,
    origin: &'a str,
    rp_id: &'a str,
    flags: u8,
    counter: u32,
}

fn good(counter: u32) -> Options<'static> {
    Options {
        ceremony: "webauthn.get",
        origin: "https://reeve.example.test",
        rp_id: "reeve.example.test",
        flags: UP | UV,
        counter,
    }
}

/// The owner is asked about `hash`; the phone signs what the page hands it.
fn asked(hash: &str) -> Challenge {
    Challenge::issue(hash, nonce(7), T0).unwrap()
}

#[test]
fn the_exact_version_hash_is_approved() {
    let phone = SoftwareAuthenticator::new("a");
    let v = hash_of("version-3");
    let c = asked(&v);
    let answer = phone.assert(&c.encoded(), good(5));
    let ok = verify_approval(&c, &v, &answer, &phone.registered(4), &rp(), T0 + 1_000).unwrap();
    assert_eq!(ok.version_hash, v);
    assert_eq!(ok.counter, 5);
    assert_eq!(ok.credential_id, "cred-a");
}

#[test]
fn a_one_byte_change_in_the_version_is_refused_at_every_position() {
    let phone = SoftwareAuthenticator::new("a");
    let v = hash_of("version-3");
    let c = asked(&v);
    let answer = phone.assert(&c.encoded(), good(5));
    let key = phone.registered(4);
    let bytes: Vec<u8> = (0..32)
        .map(|i| u8::from_str_radix(&v[i * 2..i * 2 + 2], 16).unwrap())
        .collect();
    for i in 0..32 {
        let mut b = bytes.clone();
        b[i] ^= 0x01;
        let changed: String = b.iter().map(|x| format!("{x:02x}")).collect();
        assert_ne!(changed, v);
        let err = verify_approval(&c, &changed, &answer, &key, &rp(), T0 + 1).unwrap_err();
        assert_eq!(err, PasskeyError::VersionChanged, "byte {i}");
    }
}

#[test]
fn an_answer_signed_for_another_version_cannot_approve_this_one() {
    let phone = SoftwareAuthenticator::new("a");
    let (v1, v2) = (hash_of("version-3"), hash_of("version-4"));
    // The owner approved v1. The same nonce is reused on purpose: only the hash differs.
    let for_v1 = asked(&v1);
    let answer = phone.assert(&for_v1.encoded(), good(5));
    // Someone asks to activate v2 under a question that names v2.
    let for_v2 = asked(&v2);
    let err =
        verify_approval(&for_v2, &v2, &answer, &phone.registered(4), &rp(), T0 + 1).unwrap_err();
    assert_eq!(err, PasskeyError::ChallengeMismatch);
}

#[test]
fn an_expired_challenge_is_refused_but_the_last_moment_still_works() {
    let phone = SoftwareAuthenticator::new("a");
    let v = hash_of("version-3");
    let c = asked(&v);
    let answer = phone.assert(&c.encoded(), good(5));
    let key = phone.registered(4);
    assert_eq!(c.expires_at_ms(), T0 + CHALLENGE_TTL_MS);
    verify_approval(&c, &v, &answer, &key, &rp(), T0 + CHALLENGE_TTL_MS).unwrap();
    let err = verify_approval(&c, &v, &answer, &key, &rp(), T0 + CHALLENGE_TTL_MS + 1).unwrap_err();
    assert_eq!(err, PasskeyError::Expired);
    assert!(err.owner_message().contains("Ask again"));
}

#[test]
fn a_different_nonce_gives_a_different_challenge() {
    let v = hash_of("version-3");
    let a = Challenge::issue(&v, nonce(1), T0).unwrap();
    let b = Challenge::issue(&v, nonce(2), T0).unwrap();
    assert_ne!(a.bytes(), b.bytes());
    assert_eq!(
        a.bytes(),
        Challenge::issue(&v, nonce(1), T0 + 5).unwrap().bytes()
    );
}

#[test]
fn a_version_hash_that_is_not_sha256_hex_is_refused() {
    for bad in [
        "",
        "abc",
        &"G".repeat(64),
        &"A".repeat(64),
        &"a".repeat(63),
        &"a".repeat(65),
    ] {
        assert_eq!(
            Challenge::issue(bad, nonce(1), T0).unwrap_err(),
            PasskeyError::BadVersionHash,
            "{bad}"
        );
    }
}

fn refused(mutate: impl FnOnce(&mut Assertion), opts: Options<'_>, stored: u32) -> PasskeyError {
    let phone = SoftwareAuthenticator::new("a");
    let v = hash_of("version-3");
    let c = asked(&v);
    let mut answer = phone.assert(&c.encoded(), opts);
    mutate(&mut answer);
    verify_approval(&c, &v, &answer, &phone.registered(stored), &rp(), T0 + 1).unwrap_err()
}

#[test]
fn the_wrong_site_the_wrong_ceremony_and_missing_checks_are_refused() {
    let nothing = |_: &mut Assertion| {};
    let o = good(5);
    assert_eq!(
        refused(
            nothing,
            Options {
                origin: "https://evil.example.test",
                ..o
            },
            4
        ),
        PasskeyError::WrongOrigin
    );
    let o = good(5);
    assert_eq!(
        refused(
            nothing,
            Options {
                rp_id: "other.example.test",
                ..o
            },
            4
        ),
        PasskeyError::WrongRelyingParty
    );
    let o = good(5);
    assert_eq!(
        refused(
            nothing,
            Options {
                ceremony: "webauthn.create",
                ..o
            },
            4
        ),
        PasskeyError::WrongCeremony
    );
    let o = good(5);
    assert_eq!(
        refused(nothing, Options { flags: UV, ..o }, 4),
        PasskeyError::UserNotPresent
    );
    let o = good(5);
    assert_eq!(
        refused(nothing, Options { flags: UP, ..o }, 4),
        PasskeyError::UserNotVerified
    );
}

#[test]
fn a_copied_answer_with_an_old_counter_is_refused() {
    let nothing = |_: &mut Assertion| {};
    assert_eq!(refused(nothing, good(4), 4), PasskeyError::CounterReplay);
    assert_eq!(refused(nothing, good(3), 4), PasskeyError::CounterReplay);
    // An authenticator that never counts reports 0 every time. That is allowed.
    let phone = SoftwareAuthenticator::new("a");
    let v = hash_of("version-3");
    let c = asked(&v);
    let answer = phone.assert(&c.encoded(), good(0));
    verify_approval(&c, &v, &answer, &phone.registered(0), &rp(), T0 + 1).unwrap();
}

#[test]
fn a_changed_answer_or_another_key_fails_the_signature() {
    // The authenticator-data counter is changed after signing.
    let err = refused(|a| a.authenticator_data[36] ^= 0x10, good(5), 4);
    assert_eq!(err, PasskeyError::BadSignature);
    // The signature itself is changed.
    let err = refused(
        |a| {
            let n = a.signature.len() - 1;
            a.signature[n] ^= 0x01;
        },
        good(5),
        4,
    );
    assert!(matches!(
        err,
        PasskeyError::BadSignature | PasskeyError::Malformed(_)
    ));
    // A different phone signs with its own key: the registered key does not match.
    let other = SoftwareAuthenticator::new("b");
    let v = hash_of("version-3");
    let c = asked(&v);
    let mut answer = other.assert(&c.encoded(), good(5));
    answer.credential_id = "cred-a".into();
    let err = verify_approval(
        &c,
        &v,
        &answer,
        &SoftwareAuthenticator::new("a").registered(4),
        &rp(),
        T0 + 1,
    )
    .unwrap_err();
    assert_eq!(err, PasskeyError::BadSignature);
}

#[test]
fn another_credential_and_cut_short_data_are_refused() {
    let err = refused(|a| a.credential_id = "cred-zz".into(), good(5), 4);
    assert_eq!(err, PasskeyError::UnknownCredential);
    let err = refused(|a| a.authenticator_data.truncate(36), good(5), 4);
    assert_eq!(err, PasskeyError::Malformed("authenticatorData"));
    let err = refused(|a| a.client_data_json = b"not json".to_vec(), good(5), 4);
    assert_eq!(err, PasskeyError::Malformed("clientDataJSON"));
    let err = refused(|a| a.signature = vec![1, 2, 3], good(5), 4);
    assert_eq!(err, PasskeyError::Malformed("signature"));
}

#[test]
fn the_encoded_challenge_is_what_the_browser_gets() {
    let c = asked(&hash_of("version-3"));
    assert_eq!(URL_SAFE_NO_PAD.decode(c.encoded()).unwrap(), c.bytes());
    assert_eq!(c.encoded().len(), 43);
}
