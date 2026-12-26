//! `check_cards check <folder>` and `check_cards accept <folder>`: the check of the cards of a folder
//! and the receipts in `accepted.json` (T-CN-755, T-CN-757). The rules of a card are in
//! `reeve_connectors::cards`; those of the form of a file need `reeve-control` and come in as
//! `check_form`. This program only gives them the day and prints what they say. Exit code 1 when
//! anything failed.

use reeve_connectors::cards::accepted::{accept_folder_with, check_with};
use reeve_control::book::shop_file::check_form;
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
        "check" => check_with(&folder, today, &check_form),
        "accept" => accept_folder_with(&folder, today, &check_form),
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
