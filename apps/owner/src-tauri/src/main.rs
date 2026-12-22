use reeve_control::app_start::parse_lang;
use reeve_verify::Lang;
use std::path::PathBuf;

fn main() {
    let mut args = std::env::args().skip(1);
    let mut web_port: Option<u16> = None;
    let mut scopes_path: Option<PathBuf> = None;
    let mut lang = Lang::English;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--web" => {
                web_port = Some(args.next().and_then(|s| s.parse().ok()).unwrap_or(4173));
            }
            "--scopes" => {
                scopes_path = args.next().map(PathBuf::from);
            }
            "--lang" => {
                if let Some(v) = args.next() {
                    lang = parse_lang(&v).unwrap_or(Lang::English);
                }
            }
            _ => {}
        }
    }

    if let Some(port) = web_port {
        if let Err(err) = reeve_owner_tauri_lib::run_web(port, scopes_path, lang) {
            eprintln!("failed to run Reeve web server: {err}");
            std::process::exit(1);
        }
    } else {
        reeve_owner_tauri_lib::run(scopes_path);
    }
}
