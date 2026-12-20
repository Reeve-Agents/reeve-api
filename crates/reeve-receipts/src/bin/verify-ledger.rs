//! `verify-ledger <file.jsonl>`: check a receipt ledger file.
//! Exit 0 if the chain is intact, 1 if it is broken (names the first bad seq), 2 if the file cannot be read.

use reeve_receipts::{read_entries, verify};
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: verify-ledger <file.jsonl>");
        return ExitCode::from(2);
    };
    let entries = match read_entries(Path::new(&path)) {
        Ok(entries) => entries,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    match verify(&entries) {
        Ok(()) => {
            println!("ok: {} entries", entries.len());
            ExitCode::SUCCESS
        }
        Err(b) => {
            eprintln!("{b}");
            ExitCode::from(1)
        }
    }
}
