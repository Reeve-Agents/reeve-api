//! T-PL-964: the file of a copy. It opens with the recovery code and with nothing else; a cut file, a
//! changed byte and a wrong code each fail in their own words and give nothing; nothing of what is
//! inside can be read in it; and a copy that was made today still opens with every later version
//! (`fixtures/backup-v1.age`). All names, numbers and codes are invented.

use age::x25519::Identity;
use reeve_app::backup_file::{
    clean_code, identity_of, new_code, open, open_with, public_of, seal, Manifest, OpenError,
    FORMAT, PRODUCTION_COST,
};

/// Fast for the tests. The production cost is tried once, below.
const COST: u8 = 8;
const CODE: &str = "0123-4567-89AB-CDEF-GHJK-MNPQ";

fn manifest() -> Manifest {
    Manifest {
        format: 0,
        program: "test".into(),
        lineage: "lineage-1".into(),
        epoch: 0,
        generation: 7,
        taken_at: 1_800_842_400,
        receipts: 3,
        last_receipt: Some("c0ffee".into()),
        files: Vec::new(),
    }
}

/// What a real copy holds: names, numbers, the business, the owner code (hashed), receipts.
fn files() -> Vec<(String, Vec<u8>)> {
    let state = br#"{"business_name":"Kost Contoh","people":[{"name":"Sari Contoh","phone":"+62 812-0000-0001"},{"name":"Budi Contoh"}],"owner_code":{"hash":"482915","credential_id":"owner-code-abcdef"}}"#;
    let receipts =
        b"{\"event\":\"approved\",\"who\":\"K01\"}\n{\"event\":\"sent\",\"to\":\"K02\"}\n";
    vec![
        ("state.json".into(), state.to_vec()),
        ("receipts.jsonl".into(), receipts.to_vec()),
    ]
}

fn sealed() -> (Vec<u8>, Identity) {
    let public = public_of(CODE, COST).unwrap();
    let bytes = seal(manifest(), files(), &public).unwrap();
    (bytes, identity_of(CODE, COST).unwrap())
}

#[test]
fn a_copy_opens_with_its_code_and_gives_back_every_file() {
    let (bytes, _) = sealed();
    let got = open(&bytes, CODE, COST).unwrap();
    assert_eq!(got.files, files());
    assert_eq!(got.manifest.format, FORMAT);
    assert_eq!(got.manifest.generation, 7);
    assert_eq!(got.manifest.files.len(), 2);
    // The code as people write it.
    for typed in [
        "0123-4567-89ab-cdef-ghjk-mnpq",
        "01234567 89ABCDEF GHJKMNPQ",
        "o123-4567-89AB-CDEF-GHJK-MNPQ",
        "0l23-4567-89AB-CDEF-GHJK-MNPQ",
    ] {
        assert_eq!(open(&bytes, typed, COST).unwrap().files, files(), "{typed}");
    }
    // Two copies of the same files are two different files: the lock is fresh each time.
    assert_ne!(sealed().0, bytes);
}

#[test]
fn a_wrong_code_is_told_from_damage_and_gives_nothing() {
    let (bytes, _) = sealed();
    for typed in [
        "0123-4567-89AB-CDEF-GHJK-MNPR",
        "1123-4567-89AB-CDEF-GHJK-MNPQ",
        "ZZZZ-ZZZZ-ZZZZ-ZZZZ-ZZZZ-ZZZZ",
        "0123-4567-89AB-CDEF-GHJK",
        "",
        "not a code at all",
        "0123-4567-89AB-CDEF-GHJK-MNPU",
    ] {
        assert_eq!(
            open(&bytes, typed, COST).unwrap_err(),
            OpenError::WrongCode,
            "{typed}"
        );
    }
    // The same code with another cost is another key.
    assert_eq!(
        open(&bytes, CODE, COST + 1).unwrap_err(),
        OpenError::WrongCode
    );
}

#[test]
fn a_cut_file_never_opens_at_any_length() {
    let (bytes, id) = sealed();
    for len in 0..bytes.len() {
        let got = open_with(&bytes[..len], &id);
        assert!(got.is_err(), "{len} of {}", bytes.len());
        assert_eq!(got.unwrap_err(), OpenError::Damaged, "{len}");
    }
}

#[test]
fn a_changed_byte_never_opens_at_any_place() {
    let (bytes, id) = sealed();
    let mut caught = 0;
    for at in 0..bytes.len() {
        for flip in [0x01u8, 0x80] {
            let mut odd = bytes.clone();
            odd[at] ^= flip;
            let got = open_with(&odd, &id);
            // A change in the header can also make the code not fit: that is "wrong code", and
            // still nothing is given.
            assert!(got.is_err(), "byte {at}");
            caught += 1;
        }
    }
    assert!(caught >= 2 * bytes.len());
    // Something added at the end is refused too.
    let mut longer = bytes.clone();
    longer.extend_from_slice(b"more");
    assert!(open_with(&longer, &id).is_err());
}

#[test]
fn nothing_inside_can_be_read_in_the_file() {
    let (bytes, _) = sealed();
    let text = String::from_utf8_lossy(&bytes).to_lowercase();
    for word in [
        "contoh",
        "sari",
        "budi",
        "kost",
        "482915",
        "owner-code",
        "owner_code",
        // Long forms of the number: a short digit string can show up in random bytes by chance.
        "81200000001",
        "812-0000-0001",
        "0001",
        "receipts",
        "state.json",
        "approved",
        "business",
        "lineage",
        "phone",
        "k01",
        "k02",
        "0123-4567",
        "mnpq",
    ] {
        assert!(!text.contains(word), "{word}");
    }
    // The whole file is not text.
    assert!(bytes.starts_with(b"age-encryption.org/v1\n"));
    // Nor is the public key anywhere in it.
    let public = public_of(CODE, COST).unwrap();
    assert!(!text.contains(&public));
}

#[test]
fn a_newer_format_is_told_and_not_read() {
    let id = identity_of(CODE, COST).unwrap();
    let public = id.to_public();
    // The container of a program that does not exist yet.
    let mut m = manifest();
    m.format = FORMAT + 1;
    let head = serde_json::to_vec(&m).unwrap();
    let mut plain = b"RVBK".to_vec();
    plain.extend_from_slice(&(head.len() as u32).to_be_bytes());
    plain.extend_from_slice(&head);
    let bytes = age::encrypt(&public, &plain).unwrap();
    assert_eq!(open_with(&bytes, &id).unwrap_err(), OpenError::TooNew);
    // And something that is no container at all.
    let bytes = age::encrypt(&public, b"just words").unwrap();
    assert_eq!(open_with(&bytes, &id).unwrap_err(), OpenError::Damaged);
    assert_eq!(open_with(b"", &id).unwrap_err(), OpenError::Damaged);
}

#[test]
fn recovery_codes_are_made_of_the_alphabet_and_are_all_different() {
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..200 {
        let code = new_code().unwrap();
        assert_eq!(code.len(), 29, "{code}");
        assert_eq!(code.matches('-').count(), 5);
        assert!(code
            .chars()
            .all(|c| c == '-' || "0123456789ABCDEFGHJKMNPQRSTVWXYZ".contains(c)));
        assert_eq!(clean_code(&code).unwrap().len(), 24);
        assert!(seen.insert(code));
    }
    assert!(clean_code("0123-4567-89AB-CDEF-GHJK-MNPQ").is_some());
    assert!(clean_code("0123-4567-89AB-CDEF-GHJK-MNP").is_none());
    assert!(clean_code("0123-4567-89AB-CDEF-GHJK-MNPU").is_none());
    assert!(clean_code("0123-4567-89AB-CDEF-GHJK-MNPé").is_none());
}

/// The same code gives the same key, and another code another one.
#[test]
fn the_key_comes_from_the_code_alone() {
    let a = public_of(CODE, COST).unwrap();
    assert_eq!(a, public_of("0123456789abcdefghjkmnpq", COST).unwrap());
    assert_ne!(a, public_of("0123-4567-89AB-CDEF-GHJK-MNPR", COST).unwrap());
    assert!(a.starts_with("age1"));
    assert!(public_of("short", COST).is_none());
}

/// A copy that was made once must open with every later version of this program, and of `age`. The
/// code is written here on purpose: it locks nothing but this file.
#[test]
fn a_copy_made_with_version_one_still_opens() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/backup-v1.age");
    if std::env::var("REEVE_WRITE_FIXTURE").is_ok() {
        let public = public_of(CODE, PRODUCTION_COST).unwrap();
        let mut m = manifest();
        m.generation = 1;
        let bytes = seal(m, files(), &public).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    let bytes = std::fs::read(path).unwrap();
    let got = open(&bytes, CODE, PRODUCTION_COST).unwrap();
    assert_eq!(got.files, files());
    assert_eq!(got.manifest.format, 1);
    assert_eq!(got.manifest.lineage, "lineage-1");
    assert_eq!(got.manifest.generation, 1);
}
