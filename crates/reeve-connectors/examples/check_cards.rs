//! `check_cards check <folder>` and `check_cards accept <folder>`: the check of the cards of a folder
//! and the receipts in `accepted.json` (T-CN-755). All rules are in `reeve_connectors::cards`; this
//! program only gives it the day and prints what it says. Exit code 1 when anything failed.

use reeve_connectors::cards::accepted::{accept_folder, check};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(what), Some(folder)) = (args.first(), args.get(1)) else {
        eprintln!("usage: check_cards check|accept <folder of the cards>");
        std::process::exit(2);
    };
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let today = i64::try_from(secs / 86_400).unwrap_or(0);
    let folder = PathBuf::from(folder);
    let report = match what.as_str() {
        "check" => check(&folder, today),
        "accept" => accept_folder(&folder, today),
        other => {
            eprintln!("unknown word {other:?}: check or accept");
            std::process::exit(2);
        }
    };
    for line in &report.lines {
        println!("{line}");
    }
    std::process::exit(i32::from(!report.ok));
}
