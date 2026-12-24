//! Ids that Reeve makes itself must never look like private data to the privacy scanner (BR-014).
//! A hash cut to 9 to 19 characters can, by chance, be digits and nothing else, and then it looks
//! like a phone, identity or card number: the receipt is refused each time and Reeve stops. An id
//! from a hash that goes into a receipt is made with `reeve_receipts::short_id`, never with
//! `hash[..16]`. This test reads the code and names every other cut of that length.

use reeve_receipts::{short_id, PiiScanner};
use std::path::Path;

/// Cuts of 9 to 19 characters in a line: `[..16]` and `.take(16)`.
fn long_cuts(line: &str) -> bool {
    let number_after = |at: &str, end: char| -> bool {
        line.match_indices(at).any(|(i, _)| {
            let rest = &line[i + at.len()..];
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            rest[digits.len()..].starts_with(end)
                && digits.parse::<u32>().is_ok_and(|n| (9..=19).contains(&n))
        })
    };
    number_after("[..", ']') || number_after(".take(", ')')
}

/// Cuts that are not an id: a date, a time stamp, something shown and not recorded.
const NOT_AN_ID: &[&str] = &[
    "short_id(",
    "timestamp",
    "stamp[",
    "utc[",
    "shown",
    "fingerprint",
    "digest_prefix",
    "base32",
    "split_at",
    "// ",
    // A letter in front touches the digits, so the scanner sees no number.
    "format!(\"r{}\"",
];

/// `before` is the lines above: a cut often stands on a line of its own, under what it cuts.
fn bad(before: &str, line: &str) -> bool {
    let near = format!("{before}\n{line}");
    long_cuts(line) && !NOT_AN_ID.iter().any(|ok| near.contains(ok))
}

fn walk(dir: &Path, found: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let text = std::fs::read_to_string(&path).unwrap();
            let lines: Vec<&str> = text.lines().collect();
            for (n, line) in lines.iter().enumerate() {
                let before = lines[n.saturating_sub(3)..n].join("\n");
                if bad(&before, line) {
                    found.push(format!("{}:{}: {}", path.display(), n + 1, line.trim()));
                }
            }
        }
    }
}

#[test]
fn no_id_in_the_code_is_a_long_cut_of_a_hash() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = Vec::new();
    for name in [
        "reeve-app",
        "reeve-control",
        "reeve-receipts",
        "reeve-verify",
    ] {
        walk(&crates.join(name).join("src"), &mut found);
    }
    assert!(
        found.is_empty(),
        "use reeve_receipts::short_id(hash, n) for an id from a hash:\n{}",
        found.join("\n")
    );
}

#[test]
fn the_sweep_sees_the_cuts_it_is_for() {
    assert!(bad("", "format!(\"run-{}\", &sha256_hex(x)[..16])"));
    assert!(bad(
        "",
        "let id = hash.chars().take(12).collect::<String>();"
    ));
    assert!(!bad(
        "",
        "format!(\"run-{}\", short_id(&sha256_hex(x), 16))"
    ));
    assert!(!bad("", "let id = &sha[..8];"));
    assert!(!bad(
        "",
        "wib_timestamp(now as i64).chars().take(10).collect()"
    ));
    assert!(!bad("let until = wib_timestamp(secs)", ".take(10)"));
}

/// Whatever the hash is, also nothing but digits or digits that start like a phone number, the id
/// made with `short_id` is never taken for private data, in any of the forms Reeve writes it in.
#[test]
fn a_short_id_is_never_taken_for_private_data() {
    let scanner = PiiScanner::new(Vec::<String>::new());
    let starts = ["", "0", "08", "081", "62", "628", "5", "9", "0000"];
    let mut tried = 0;
    for start in starts {
        for len in 4..=64usize {
            let mut hash = start.to_string();
            while hash.len() < len {
                hash.push('7');
            }
            for n in 1..=32usize {
                let id = short_id(&hash, n);
                for form in [
                    id.clone(),
                    format!("run-{id}"),
                    format!("check-{id}"),
                    format!("owner-code-{id}"),
                    format!("note-{id} stop-{id}"),
                ] {
                    assert!(scanner.scan_str(&form).is_empty(), "{form}");
                    tried += 1;
                }
            }
        }
    }
    assert!(tried > 10_000, "{tried}");
}
