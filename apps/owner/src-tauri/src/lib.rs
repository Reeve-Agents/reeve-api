//! Reeve as an app (T-PL-961, T-UX-906, `D-07` Option B): the real program of `reeve-app` runs inside
//! it, and the window shows the program's own screens.
//!
//! The window only ever shows two things: the small start page built into the app, and the screens
//! the program serves on this computer. Only the start page can call the app.

#[cfg(desktop)]
mod bar;
mod desk;

use desk::{Kind, Running};
use reeve_app::api::Tongue;
use reeve_app::plan::Both;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tauri::webview::PageLoadEvent;
use tauri::{
    AppHandle, Manager, RunEvent, State, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

#[derive(Default)]
struct App {
    running: Mutex<Option<Running>>,
    /// Why the remembered folder could not be opened.
    trouble: Mutex<Option<Stuck>>,
    /// The port the window may show.
    port: Arc<Mutex<Option<u16>>>,
}

fn enter<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The words for the start page, and what "Try again" means.
#[derive(Clone, serde::Serialize)]
struct Stuck {
    kind: Kind,
    /// Pressed on the first window in an earlier run, so the start page speaks it again.
    language: Option<Tongue>,
    #[serde(flatten)]
    words: Both,
}

struct Places {
    home: PathBuf,
    settings: PathBuf,
}

impl Places {
    fn of(app: &impl Manager<tauri::Wry>) -> tauri::Result<Places> {
        let settings = app.path().app_config_dir()?;
        // A phone app has no home folder of its own to show: both folders sit beside the settings.
        #[cfg(mobile)]
        let home = app.path().app_data_dir()?;
        #[cfg(desktop)]
        let home = app.path().home_dir()?;
        Ok(Places { home, settings })
    }
}

/// Starts the program and gives the address for the window.
fn begin(
    app: &App,
    places: &Places,
    kind: Kind,
    language: Option<Tongue>,
    pressed_now: bool,
) -> Result<Url, Both> {
    let mut running = enter(&app.running);
    if running.is_none() {
        let started = desk::start(&places.home, kind)?;
        *enter(&app.port) = Some(started.port);
        *running = Some(started);
    }
    let address = running.as_ref().map(|r| r.address.as_str());
    address
        .and_then(|a| Url::parse(&desk::address_in(a, language, pressed_now)).ok())
        .ok_or_else(|| Both::new("Reeve could not start.", "Reeve tidak bisa mulai."))
}

/// For the start page: the words to show when the last folder could not be opened.
#[tauri::command]
fn trouble(app: State<'_, App>) -> Option<Stuck> {
    enter(&app.trouble).clone()
}

#[tauri::command]
fn choose(
    window: WebviewWindow,
    app: State<'_, App>,
    kind: Kind,
    language: Option<Tongue>,
) -> Result<(), Both> {
    let lost = |_| Both::new("Reeve could not start.", "Reeve tidak bisa mulai.");
    let places = Places::of(&window).map_err(lost)?;
    let earlier = desk::remembered(&places.settings).and_then(|c| c.language);
    let kept = language.or(earlier);
    let address = begin(&app, &places, kind, kept, language.is_some())?;
    // Not remembering only means the question comes again.
    let choice = desk::Choice {
        kind,
        language: kept,
    };
    let _ = desk::remember(&places.settings, choice);
    window.navigate(address).map_err(lost)
}

/// The start page of the app, or the screens of the program that runs in it.
fn may_show(url: &Url, port: Option<u16>) -> bool {
    match (url.scheme(), url.host_str()) {
        ("tauri", _) | ("http" | "https", Some("tauri.localhost")) => true,
        ("http", Some("127.0.0.1")) => port.is_some() && url.port() == port,
        _ => false,
    }
}

/// The link of one press on "Open WhatsApp" (T-UX-980). The window never goes there itself: the
/// computer's own browser is asked to.
#[cfg(desktop)]
fn for_whatsapp(url: &Url) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some("wa.me")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
}

/// Asks the computer to open an address. It is one argument: no shell reads it.
#[cfg(desktop)]
fn open_outside(url: &Url) {
    #[cfg(target_os = "macos")]
    let (program, before) = ("/usr/bin/open", None::<&str>);
    #[cfg(target_os = "windows")]
    let (program, before) = ("rundll32", Some("url.dll,FileProtocolHandler"));
    #[cfg(all(unix, not(target_os = "macos")))]
    let (program, before) = ("xdg-open", None::<&str>);
    let url = url.to_string();
    std::thread::spawn(move || {
        std::process::Command::new(program)
            .args(before)
            .arg(url)
            .status()
    });
}

fn open_window(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let state = app.state::<App>();
    let places = Places::of(app)?;
    let mut first = WebviewUrl::App("index.html".into());
    if let Some(desk::Choice { kind, language }) = desk::remembered(&places.settings) {
        match begin(&state, &places, kind, language, false) {
            Ok(address) => first = WebviewUrl::External(address),
            Err(words) => {
                *enter(&state.trouble) = Some(Stuck {
                    kind,
                    language,
                    words,
                })
            }
        }
    }
    let port = state.port.clone();
    let window = WebviewWindowBuilder::new(app, "main", first)
        // Nothing of the screens is kept on the disk by the window, the key least of all.
        .incognito(true)
        // A file dropped on the window goes to the screens (T-UX-755), not to the window itself.
        .disable_drag_drop_handler()
        .on_navigation(move |url| {
            #[cfg(desktop)]
            if for_whatsapp(url) {
                open_outside(url);
            }
            may_show(url, *enter(&port))
        })
        .on_page_load(|_, page| {
            // For measuring the start time: the moment only, never the address.
            if page.event() == PageLoadEvent::Finished && std::env::var_os("REEVE_TIMING").is_some()
            {
                if let Ok(now) = std::time::UNIX_EPOCH.elapsed() {
                    eprintln!("REEVE_TIMING page {}", now.as_millis());
                }
            }
        });
    // A phone has one full-screen window: title and size are desktop settings.
    #[cfg(desktop)]
    let window = window.title("Reeve").inner_size(480.0, 760.0);
    window.build()
}

#[cfg(all(unix, desktop))]
fn one_app_only(app: &tauri::App) -> tauri::Result<()> {
    match desk::only::take(&app.path().app_config_dir()?) {
        Ok(desk::only::Seat::First(lock, listener)) => {
            let app = app.handle().clone();
            desk::only::wait(lock, listener, move || {
                let asked = app.clone();
                let _ = app.run_on_main_thread(move || bar::open_reeve(&asked));
            });
        }
        // Nothing is open yet in this one.
        Ok(desk::only::Seat::Taken) => std::process::exit(0),
        // The folder lock still keeps two programs out of one folder.
        Err(why) => eprintln!("Reeve could not check for another window: {why}"),
    }
    Ok(())
}

/// Start the app on a computer or a phone.
pub fn run() {
    let app = tauri::Builder::default()
        .manage(App::default())
        .invoke_handler(tauri::generate_handler![
            trouble,
            choose,
            #[cfg(desktop)]
            bar::note,
            #[cfg(desktop)]
            bar::note_answer
        ])
        .setup(|app| {
            #[cfg(all(unix, desktop))]
            one_app_only(app)?;
            open_window(app.handle())?;
            #[cfg(desktop)]
            bar::start(app.handle())?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building the Reeve app");
    app.run(|app, event| match event {
        // The end, also when the computer shuts down: wait for the step in hand to be on the disk.
        RunEvent::Exit => {
            if let Some(running) = enter(&app.state::<App>().running).as_ref() {
                running.house.rest();
            }
        }
        // Without a code it is only that no window is left (T-PL-968).
        #[cfg(desktop)]
        RunEvent::ExitRequested {
            code: None, api, ..
        } if bar::goes_on(app) => api.prevent_exit(),
        #[cfg(desktop)]
        RunEvent::WindowEvent {
            label,
            event: tauri::WindowEvent::Destroyed,
            ..
        } if label == "main" => bar::window_closed(app),
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => bar::open_reeve(app),
        _ => {}
    });
}

/// The phone entry point.
#[cfg(mobile)]
#[tauri::mobile_entry_point]
fn mobile() {
    run();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_link_of_whatsapp_is_handed_to_the_computer_and_the_window_does_not_go_there() {
        let url = |url: &str| Url::parse(url).unwrap();
        let link = url("https://wa.me/6281200000011?text=Halo%20Sari");
        assert!(for_whatsapp(&link));
        assert!(!may_show(&link, Some(5001)));
        for other in [
            "http://wa.me/6281200000011",
            "https://wa.me.example.com/6281200000011",
            "https://example.com/?to=https://wa.me/1",
            "https://wa.me:8443/6281200000011",
            "https://user@wa.me/6281200000011",
            "file:///Applications",
        ] {
            assert!(!for_whatsapp(&url(other)), "{other}");
        }
    }

    #[test]
    fn the_window_shows_only_the_app_and_its_own_program() {
        let may = |url: &str, port| may_show(&Url::parse(url).unwrap(), port);
        assert!(may("tauri://localhost/index.html", None));
        assert!(may("http://127.0.0.1:5001/#key=x", Some(5001)));
        assert!(!may("http://127.0.0.1:5002/", Some(5001)));
        assert!(!may("http://127.0.0.1:5001/", None));
        assert!(!may("http://localhost:5001/", Some(5001)));
        assert!(!may("https://example.com/", Some(5001)));
    }
}
