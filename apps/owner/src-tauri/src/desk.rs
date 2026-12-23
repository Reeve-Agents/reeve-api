//! What the app does before there is a window (T-PL-958): which folder, the program on it, and only
//! one app at a time. Nothing here needs a screen.

use reeve_app::plan::Both;
use reeve_app::rooms::House;
use reeve_app::screens::Screens;
use reeve_app::start::open_house;
use reeve_app::web::Door;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The one question of the first start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Practice,
    Business,
}

/// Each kind keeps its own folder, so a practice run never mixes with the business.
pub fn folder(home: &Path, kind: Kind) -> PathBuf {
    home.join(match kind {
        Kind::Practice => "Reeve-practice",
        Kind::Business => "Reeve",
    })
}

const CHOICE: &str = "first-start.json";

/// The answer given before. A missing or unreadable file means: ask again.
pub fn remembered(settings: &Path) -> Option<Kind> {
    serde_json::from_slice(&fs::read(settings.join(CHOICE)).ok()?).ok()
}

pub fn remember(settings: &Path, kind: Kind) -> io::Result<()> {
    fs::create_dir_all(settings)?;
    fs::write(settings.join(CHOICE), serde_json::to_vec(&kind)?)
}

/// The program at work inside this app.
pub struct Running {
    pub house: Arc<House>,
    pub port: u16,
    /// Holds the key. It goes to the window and nowhere else.
    pub address: String,
}

/// Opens the folder and the door, on a free port of this computer only.
pub fn start(home: &Path, kind: Kind) -> Result<Running, Both> {
    let house = Arc::new(open_house(
        &folder(home, kind),
        kind == Kind::Practice,
        Screens::default(),
    )?);
    let door = Door::open(0).map_err(|why| {
        Both::new(
            &format!("Reeve could not open its door on this computer: {why}"),
            &format!("Reeve tidak bisa membuka pintunya di komputer ini: {why}"),
        )
    })?;
    let (port, address) = (door.port(), door.address());
    house.start_clock();
    let rooms = house.clone();
    std::thread::spawn(move || door.serve(rooms));
    Ok(Running {
        house,
        port,
        address,
    })
}

/// One app at a time: the second one asks the first to show its window, and ends.
#[cfg(all(unix, desktop))]
pub mod only {
    use std::fs::{self, File, OpenOptions};
    use std::io;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::Path;
    use std::time::Duration;

    pub enum Seat {
        /// This is the only app. Keep the lock until the end.
        First(File, UnixListener),
        /// Another app has the seat and was asked to come to the front.
        Taken,
    }

    pub fn take(settings: &Path) -> io::Result<Seat> {
        fs::create_dir_all(settings)?;
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(settings.join("app.lock"))?;
        let socket = settings.join("app.sock");
        match lock.try_lock() {
            Ok(()) => {
                // Left over from an app that was killed. Holding the lock, nobody listens on it.
                let _ = fs::remove_file(&socket);
                Ok(Seat::First(lock, UnixListener::bind(socket)?))
            }
            Err(fs::TryLockError::WouldBlock) => {
                // The first one may be between its lock and its socket.
                for _ in 0..20 {
                    if UnixStream::connect(&socket).is_ok() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                Ok(Seat::Taken)
            }
            Err(fs::TryLockError::Error(e)) => Err(e),
        }
    }

    /// Calls `show` each time another app knocks.
    pub fn wait(lock: File, listener: UnixListener, show: impl Fn() + Send + 'static) {
        std::thread::spawn(move || {
            let _lock = lock;
            for _ in listener.incoming().flatten() {
                show();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            // Short on purpose: the address of a socket holds about 100 letters.
            let path = PathBuf::from(format!("/tmp/rv958-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Folder(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_answer_is_kept_and_nonsense_asks_again() {
        let f = Folder::new("choice");
        let settings = f.0.join("settings");
        assert_eq!(remembered(&settings), None);
        for kind in [Kind::Practice, Kind::Business] {
            remember(&settings, kind).unwrap();
            assert_eq!(remembered(&settings), Some(kind));
        }
        fs::write(settings.join(CHOICE), b"\"both\"").unwrap();
        assert_eq!(remembered(&settings), None);
    }

    #[test]
    fn each_kind_has_its_own_folder_and_only_one_may_work_in_it() {
        let f = Folder::new("kinds");
        let practice = start(&f.0, Kind::Practice).unwrap();
        let business = start(&f.0, Kind::Business).unwrap();
        for running in [&practice, &business] {
            assert!(running
                .address
                .starts_with(&format!("http://127.0.0.1:{}/#key=", running.port)));
        }
        assert!(f.0.join("Reeve-practice/reeve.lock").exists());
        assert!(f.0.join("Reeve/reeve.lock").exists());
        let again = start(&f.0, Kind::Practice).map(drop).unwrap_err();
        assert_eq!(again.en, "Reeve is already open with this folder.");
    }

    #[test]
    fn a_folder_that_cannot_be_made_says_so_in_both_languages() {
        let f = Folder::new("nofolder");
        fs::write(f.0.join("Reeve"), "a file where the folder should be").unwrap();
        let why = start(&f.0, Kind::Business).map(drop).unwrap_err();
        assert!(
            why.en.starts_with("Reeve cannot use this folder: "),
            "{}",
            why.en
        );
        assert!(
            why.id.starts_with("Reeve tidak bisa memakai folder ini: "),
            "{}",
            why.id
        );
    }

    #[cfg(all(unix, desktop))]
    #[test]
    fn a_second_app_knocks_and_the_first_shows_itself() {
        use std::sync::mpsc;
        use std::time::Duration;

        let f = Folder::new("seat");
        let only::Seat::First(lock, listener) = only::take(&f.0).unwrap() else {
            panic!("the first app has the seat");
        };
        let (shown, knocks) = mpsc::channel();
        only::wait(lock, listener, move || shown.send(()).unwrap());
        for _ in 0..3 {
            assert!(matches!(only::take(&f.0).unwrap(), only::Seat::Taken));
            knocks.recv_timeout(Duration::from_secs(5)).unwrap();
        }
    }
}
