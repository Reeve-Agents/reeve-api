//! CLI and local web server entry point for the Reeve Owner daily view (`T-UX-906`, `T-CT-903`).
//!
//! Calls `reeve_control::app_start::start_from_file` (which runs `workflow_scope::book_at_start`)
//! before serving the non-PWA web UI or printing the synthetic day JSON contract.

use reeve_control::app_start::{
    parse_lang, parse_mode, serve_local_http, start_and_build_synthetic_day, SyntheticDayMode,
};
use reeve_verify::Lang;
use std::path::PathBuf;

const OWNER_HTML: &str = include_str!("../../../../apps/owner/frontend/index.html");

fn main() {
    let mut args = std::env::args().skip(1);
    let mut scopes_path: Option<PathBuf> = None;
    let mut lang = Lang::English;
    let mut mode = SyntheticDayMode::BusyDay;
    let mut day_json = false;
    let mut serve_port: Option<u16> = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--scopes" => {
                scopes_path = args.next().map(PathBuf::from);
            }
            "--lang" => {
                if let Some(v) = args.next() {
                    lang = parse_lang(&v).unwrap_or(Lang::English);
                }
            }
            "--mode" => {
                if let Some(v) = args.next() {
                    mode = parse_mode(&v);
                }
            }
            "--day-json" => {
                day_json = true;
            }
            "--serve" => {
                serve_port = args.next().and_then(|v| v.parse().ok());
            }
            _ => {}
        }
    }

    if day_json || serve_port.is_none() {
        let payload = start_and_build_synthetic_day(scopes_path.as_deref(), lang, mode);
        println!(
            "{}",
            serde_json::to_string_pretty(&payload).expect("payload serialises")
        );
        return;
    }

    let port = serve_port.unwrap_or(4173);
    if let Err(err) = serve_local_http(port, scopes_path.as_deref(), lang, OWNER_HTML) {
        eprintln!("failed to serve owner daily view: {err}");
        std::process::exit(1);
    }
}
