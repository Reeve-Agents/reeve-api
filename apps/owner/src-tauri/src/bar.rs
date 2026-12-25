//! Reeve stays when its window is closed (T-PL-968, KEP-36): an icon in the menu bar, and a question
//! in words before Reeve ends.
//!
//! - Closing the window ends the web page, not the program. The next window meets the lock.
//! - The icon says a number and never a name or an amount ([`reeve_app::outside`]).
//! - Quit asks only when something would stand still. Shutting the computer down asks nothing: the
//!   system ends Reeve without this menu.
//! - The question is a small window of its own and never a dialog that holds the program: a computer
//!   that shuts down does not wait for it.

use crate::{desk, enter, open_window, App, Places};
use reeve_app::api::{Mode, Tongue};
use reeve_app::outside::Outside;
use reeve_app::plan::Both;
use std::time::{Duration, Instant};
use tauri::menu::{IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Wry};

/// "2 things wait for you." Pressing it opens Reeve as well: a line that cannot be pressed is grey,
/// and this is the one that has to be read.
const WORDS: &str = "words";
const OPEN: &str = "open";
const PAUSE: &str = "pause";
const QUIT: &str = "quit";
/// The small windows: the question before Reeve ends, and what the first closed window means.
const ASK: &str = "ask-quit";
const GOES_ON: &str = "goes-on";
/// Beside the first choice, once the owner has read what closing the window means.
const READ: &str = "goes-on-read";

fn say(t: Tongue, en: &'static str, id: &'static str) -> &'static str {
    match t {
        Tongue::En => en,
        Tongue::Id => id,
    }
}

/// The language of the menus: of the program, else the one pressed first, else of the computer.
fn language(app: &AppHandle) -> Tongue {
    let of_program = outside(app).and_then(|o| o.language);
    let pressed = || desk::remembered(&Places::of(app).ok()?.settings)?.language;
    of_program.or_else(pressed).unwrap_or_else(|| {
        let indonesian = std::env::var("LANG").is_ok_and(|l| l.starts_with("id"));
        if indonesian {
            Tongue::Id
        } else {
            Tongue::En
        }
    })
}

fn house(app: &AppHandle) -> Option<std::sync::Arc<reeve_app::rooms::House>> {
    let state = app.state::<App>();
    let running = enter(&state.running);
    running.as_ref().map(|r| r.house.clone())
}

fn outside(app: &AppHandle) -> Option<Outside> {
    house(app).map(|h| h.outside())
}

/// Before the first start is done there is nothing that could go on without a window.
pub fn goes_on(app: &AppHandle) -> bool {
    outside(app).is_some_and(|o| o.mode != Mode::Setup)
}

/// What the icon and its menu show.
#[derive(Clone, PartialEq)]
struct Shown {
    language: Tongue,
    words: String,
    /// Beside the icon. Empty: nothing waits.
    number: String,
    pause: &'static str,
    can_pause: bool,
}

fn shown(outside: Option<Outside>, t: Tongue) -> Shown {
    let mode = outside.as_ref().map_or(Mode::Setup, |o| o.mode);
    let count = outside.as_ref().map_or(0, |o| o.count);
    let words = outside.map_or(Both::new("Reeve", "Reeve"), |o| o.words);
    Shown {
        language: t,
        words: match t {
            Tongue::En => words.en,
            Tongue::Id => words.id,
        },
        number: match count {
            0 => String::new(),
            n => n.to_string(),
        },
        pause: match mode {
            Mode::Paused => say(t, "Open Reeve to go on", "Buka Reeve untuk melanjutkan"),
            _ => say(t, "Pause everything", "Jeda semuanya"),
        },
        can_pause: mode == Mode::Running,
    }
}

struct Icon {
    tray: TrayIcon,
    words: MenuItem<Wry>,
    open: MenuItem<Wry>,
    pause: MenuItem<Wry>,
    quit: MenuItem<Wry>,
}

impl Icon {
    fn show(&self, app: &AppHandle, now: &Shown) -> tauri::Result<()> {
        let t = now.language;
        self.words.set_text(&now.words)?;
        self.open.set_text(say(t, "Open Reeve", "Buka Reeve"))?;
        self.pause.set_text(now.pause)?;
        self.pause.set_enabled(now.can_pause)?;
        self.quit.set_text(quit_words(t))?;
        self.tray.set_tooltip(Some(&now.words))?;
        self.tray.set_title(Some(&now.number))?;
        // The menu of the Mac at the top, which has Cmd-Q.
        #[cfg(target_os = "macos")]
        app.set_menu(menu_of_the_mac(app, t)?)?;
        #[cfg(not(target_os = "macos"))]
        let _ = app;
        Ok(())
    }
}

fn quit_words(t: Tongue) -> &'static str {
    say(t, "Quit Reeve", "Keluar dari Reeve")
}

/// The usual menu, with one difference: Quit comes here first and does not end the program at once.
#[cfg(target_os = "macos")]
fn menu_of_the_mac(app: &AppHandle, t: Tongue) -> tauri::Result<Menu<Wry>> {
    use PredefinedMenuItem as Usual;
    let line = Usual::separator(app)?;
    let quit = MenuItem::with_id(app, QUIT, quit_words(t), true, Some("CmdOrCtrl+Q"))?;
    let part =
        |name: &str, items: &[&dyn IsMenuItem<Wry>]| Submenu::with_items(app, name, true, items);
    let hide = Usual::hide(app, Some(say(t, "Hide Reeve", "Sembunyikan Reeve")))?;
    let others = Usual::hide_others(app, Some(say(t, "Hide Others", "Sembunyikan Lainnya")))?;
    let undo = Usual::undo(app, Some(say(t, "Undo", "Urungkan")))?;
    let redo = Usual::redo(app, Some(say(t, "Redo", "Ulangi")))?;
    let cut = Usual::cut(app, Some(say(t, "Cut", "Potong")))?;
    let copy = Usual::copy(app, Some(say(t, "Copy", "Salin")))?;
    let paste = Usual::paste(app, Some(say(t, "Paste", "Tempel")))?;
    let all = Usual::select_all(app, Some(say(t, "Select All", "Pilih Semua")))?;
    let small = Usual::minimize(app, Some(say(t, "Minimize", "Kecilkan")))?;
    let close = Usual::close_window(app, Some(say(t, "Close Window", "Tutup Jendela")))?;
    Menu::with_items(
        app,
        &[
            &part("Reeve", &[&hide, &others, &line, &quit])?,
            &part(
                say(t, "Edit", "Edit"),
                &[&undo, &redo, &line, &cut, &copy, &paste, &all],
            )?,
            &part(say(t, "Window", "Jendela"), &[&small, &close])?,
        ],
    )
}

/// Puts the icon there and keeps it true, as long as the program runs.
pub fn start(app: &AppHandle) -> tauri::Result<()> {
    let item = |id: &str, on: bool| MenuItem::with_id(app, id, "Reeve", on, None::<&str>);
    let (words, open, pause) = (item(WORDS, true)?, item(OPEN, true)?, item(PAUSE, false)?);
    let quit = item(QUIT, true)?;
    let line = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&words, &open, &line, &pause, &quit])?;
    let tray = TrayIconBuilder::with_id("reeve")
        .icon_templated(tauri::include_image!("icons/bar.png"))
        .menu(&menu)
        .show_menu_on_left_click(true)
        .build(app)?;
    // For both menus: the one of the icon and the one of the Mac.
    app.on_menu_event(|app, event| match event.id().as_ref() {
        WORDS | OPEN => open_reeve(app),
        PAUSE => pause_all(app),
        QUIT => ask_to_quit(app),
        _ => {}
    });
    let icon = Icon {
        tray,
        words,
        open,
        pause,
        quit,
    };
    let mut last = shown(outside(app), language(app));
    icon.show(app, &last)?;
    let app = app.clone();
    std::thread::spawn(move || loop {
        let before = Instant::now();
        std::thread::sleep(Duration::from_secs(1));
        // For measuring whether the system lets Reeve work without a window.
        if before.elapsed() > Duration::from_secs(3) && std::env::var_os("REEVE_TIMING").is_some() {
            eprintln!("REEVE_TIMING slept {} ms", before.elapsed().as_millis());
        }
        let now = shown(outside(&app), language(&app));
        if now != last && icon.show(&app, &now).is_ok() {
            last = now;
        }
    });
    Ok(())
}

/// The window comes to the front, or is made again when it was closed. That one meets the lock.
pub fn open_reeve(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
    match open_window(app) {
        Ok(window) => {
            let _ = window.set_focus();
        }
        Err(why) => eprintln!("Reeve could not open its window: {why}"),
    }
}

fn pause_all(app: &AppHandle) {
    if let Some(Err(why)) = house(app).map(|h| h.pause_all()) {
        eprintln!("Reeve could not pause: {}", why.en);
    }
}

/// The window is closed and its page is gone. Reeve goes on, without an icon in the Dock.
pub fn window_closed(app: &AppHandle) {
    let Some(house) = house(app) else { return };
    house.lock_now();
    if !goes_on(app) {
        return;
    }
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    let read = Places::of(app).map(|p| p.settings.join(READ));
    if read.is_ok_and(|file| !file.exists()) {
        small_window(app, GOES_ON);
    }
}

fn ask_to_quit(app: &AppHandle) {
    match house(app).and_then(|h| h.stands_still()) {
        Some(_) => small_window(app, ASK),
        None => app.exit(0),
    }
}

fn small_window(app: &AppHandle, label: &str) {
    if let Some(window) = app.get_webview_window(label) {
        let _ = window.set_focus();
        return;
    }
    // The question has two buttons and up to three sentences.
    let height = if label == ASK { 400.0 } else { 300.0 };
    let window = WebviewWindowBuilder::new(app, label, WebviewUrl::App("note.html".into()))
        .title("Reeve")
        .inner_size(440.0, height)
        .center()
        .minimizable(false)
        .maximizable(false)
        .incognito(true)
        .on_navigation(|url| crate::may_show(url, None))
        .build();
    match window {
        Ok(window) => {
            let _ = window.set_focus();
        }
        Err(why) => eprintln!("Reeve could not open a small window: {why}"),
    }
}

/// The words of a small window, in one language.
#[derive(serde::Serialize)]
pub struct Note {
    language: Tongue,
    title: &'static str,
    text: String,
    /// The first one is the one that changes nothing.
    stay: &'static str,
    quit: Option<&'static str>,
}

fn goes_on_words(t: Tongue) -> &'static str {
    say(
        t,
        "What you approved goes on without this window. To open Reeve, to pause everything or to quit, press its icon at the top right of your screen.",
        "Yang sudah Anda setujui tetap jalan tanpa jendela ini. Untuk membuka Reeve, menjeda semuanya, atau keluar, tekan ikonnya di kanan atas layar.",
    )
}

/// For a small window: what it says.
#[tauri::command]
pub fn note(window: WebviewWindow) -> Option<Note> {
    let app = window.app_handle();
    let t = language(app);
    match window.label() {
        GOES_ON => Some(Note {
            language: t,
            title: say(t, "Reeve keeps working", "Reeve tetap bekerja"),
            text: goes_on_words(t).into(),
            stay: "OK",
            quit: None,
        }),
        ASK => {
            // Everything may have been paused or stopped since the question was asked.
            let stops = house(app).and_then(|h| h.stands_still());
            Some(Note {
                language: t,
                title: say(t, "Quit Reeve?", "Keluar dari Reeve?"),
                text: match (stops, t) {
                    (None, _) => say(t, "Nothing stands still.", "Tidak ada yang berhenti.").into(),
                    (Some(words), Tongue::En) => words.en,
                    (Some(words), Tongue::Id) => words.id,
                },
                stay: say(t, "Keep it running", "Biarkan berjalan"),
                quit: Some(quit_words(t)),
            })
        }
        _ => None,
    }
}

/// For a small window: a button was pressed.
#[tauri::command]
pub fn note_answer(window: WebviewWindow, quit: bool, _app: State<'_, App>) {
    let app = window.app_handle();
    match window.label() {
        ASK if quit => return app.exit(0),
        // Not remembering only means that it is said again.
        GOES_ON => {
            if let Ok(places) = Places::of(app) {
                let _ = std::fs::write(places.settings.join(READ), b"");
            }
        }
        ASK => {}
        _ => return,
    }
    let _ = window.close();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(mode: Mode, count: usize) -> Option<Outside> {
        Some(Outside {
            count,
            words: Both::new("2 things wait for you.", "2 hal menunggu Anda."),
            mode,
            language: None,
        })
    }

    #[test]
    fn the_icon_shows_a_number_and_pauses_only_what_runs() {
        let two = shown(seen(Mode::Running, 2), Tongue::Id);
        assert_eq!(
            (two.words.as_str(), two.number.as_str()),
            ("2 hal menunggu Anda.", "2")
        );
        assert_eq!((two.pause, two.can_pause), ("Jeda semuanya", true));
        let paused = shown(seen(Mode::Paused, 0), Tongue::En);
        assert_eq!(
            (paused.pause, paused.can_pause),
            ("Open Reeve to go on", false)
        );
        assert_eq!(paused.number, "");
        for nothing in [None, seen(Mode::Setup, 0), seen(Mode::Stopped, 0)] {
            assert!(!shown(nothing, Tongue::En).can_pause);
        }
    }
}
