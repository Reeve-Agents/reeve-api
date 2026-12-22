//! Reeve Owner Tauri 2 shell (`T-UX-906`, `D-07` Option B, `KEP-19`).
//!
//! Calls `reeve_control::app_start::start_from_file` (which invokes `workflow_scope::book_at_start`)
//! at startup and serves the bilingual `WebView<DailyView>` payload to the native web UI.

use reeve_control::app_start::{
    build_synthetic_daily_payload, parse_lang, serve_local_http, start_from_file, AppStart,
    DailyShellPayload, SyntheticDayMode,
};
use reeve_verify::Lang;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{State, WebviewUrl, WebviewWindowBuilder};

const INDEX_HTML: &str = include_str!("../../frontend/index.html");

struct ShellState {
    start: Mutex<AppStart>,
}

#[tauri::command]
fn get_daily_view(
    state: State<'_, ShellState>,
    lang: Option<String>,
) -> Result<DailyShellPayload, String> {
    let parsed_lang = lang
        .as_deref()
        .and_then(parse_lang)
        .unwrap_or(Lang::English);
    let guard = state
        .start
        .lock()
        .map_err(|_| "owner shell state unavailable".to_string())?;
    Ok(build_synthetic_daily_payload(
        &guard,
        parsed_lang,
        SyntheticDayMode::BusyDay,
    ))
}

/// Serve the non-PWA owner daily view over `127.0.0.1` for browser mode.
pub fn run_web(port: u16, scopes_path: Option<PathBuf>, lang: Lang) -> std::io::Result<()> {
    serve_local_http(port, scopes_path.as_deref(), lang, INDEX_HTML)
}

/// Start the Tauri 2 desktop or mobile shell with `book_at_start` scope restoration.
pub fn run(scopes_path: Option<PathBuf>) {
    let app_start = start_from_file(scopes_path.as_deref());
    tauri::Builder::default()
        .manage(ShellState {
            start: Mutex::new(app_start),
        })
        .invoke_handler(tauri::generate_handler![get_daily_view])
        .setup(|app| {
            let window =
                WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()));
            // A phone has one full-screen window: title and size are desktop settings.
            #[cfg(desktop)]
            let window = window.title("Reeve").inner_size(480.0, 760.0);
            window.build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Reeve Tauri application");
}

/// The phone entry point. There is no command line, so no saved scopes file is read.
#[cfg(mobile)]
#[tauri::mobile_entry_point]
fn mobile() {
    run(None);
}
