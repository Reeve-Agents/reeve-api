//! `reeve`: one program on one computer (INC-4R).

use reeve_app::chat::Channel;
use reeve_app::core::Clock;
use reeve_app::examples::Examples;
use reeve_app::screens::Screens;
use reeve_app::start::{computer_clock, open_house_in};
use reeve_app::web::Door;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;

const HELP: &str =
    "reeve [--workspace <folder>] [--practice] [--by-hand] [--port <port>] [--screens <folder>]
reeve --examples [--port <port>] [--screens <folder>]
reeve restore --from <copy file> --into <empty folder>

  --workspace <folder>  where Reeve keeps everything; without it, the folder Reeve in your home
  --practice            make a new workspace with a clock that can skip ahead, to try things
  --by-hand             messages to customers wait for you to send them yourself in WhatsApp
  --port <port>         use this port on this computer; a free one is taken without it
  --screens <folder>    read the screens from this folder at each call, to build them
  --examples            show the screens with example data; nothing is kept
  restore               put a copy back into an empty folder; the recovery code is asked on the
                        next line, never on the command line. Nothing leaves before the owner has
                        seen what the old Reeve may have sent since the copy.
";

fn main() {
    let mut args = std::env::args().skip(1);
    if std::env::args().nth(1).as_deref() == Some("restore") {
        return restore(args.skip(1));
    }
    let (mut port, mut screens, mut examples) = (0, Screens::default(), false);
    let (mut folder, mut practice, mut by_hand) = (None, false, false);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--examples" => examples = true,
            "--practice" => practice = true,
            "--by-hand" => by_hand = true,
            "--workspace" => match args.next() {
                Some(path) if !path.is_empty() => folder = Some(PathBuf::from(path)),
                _ => stop("--workspace needs a folder"),
            },
            "--port" => match args.next().and_then(|p| p.parse().ok()) {
                Some(p) => port = p,
                None => stop("--port needs a number"),
            },
            "--screens" => match args.next().map(PathBuf::from) {
                Some(folder) if folder.is_dir() => screens.from = Some(folder),
                _ => stop("--screens needs a folder"),
            },
            "--help" | "-h" => {
                print!("{HELP}");
                return;
            }
            other => stop(&format!("unknown option {other}")),
        }
    }
    if examples {
        let door = open_door(port);
        door.serve(Arc::new(Examples::new(screens)));
        return;
    }
    let folder = folder
        .or_else(|| std::env::home_dir().map(|home| home.join("Reeve")))
        .unwrap_or_else(|| stop("tell me where to keep things with --workspace"));
    let house = match open_house_in(
        &folder,
        practice,
        screens,
        clock(),
        if by_hand {
            Channel::by_hand()
        } else {
            Channel::practice()
        },
    ) {
        Ok(house) => house,
        Err(why) => end(&why.en),
    };
    let door = open_door(port);
    house.start_clock();
    door.serve(Arc::new(house));
}

/// `reeve restore --from <file> --into <folder>`: the code is read from the next line.
fn restore(mut args: impl Iterator<Item = String>) {
    let (mut from, mut into) = (None, None);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--from" => from = args.next().map(PathBuf::from),
            "--into" => into = args.next().map(PathBuf::from),
            other => stop(&format!("unknown option {other}")),
        }
    }
    let (Some(from), Some(into)) = (from, into) else {
        stop("restore needs --from <copy file> and --into <empty folder>");
    };
    eprintln!("Recovery code of this copy:");
    let mut code = String::new();
    if std::io::stdin().read_line(&mut code).is_err() {
        end("The recovery code could not be read.");
    }
    match reeve_app::start::restore_copy(&from, code.trim(), &into, clock()) {
        Ok(manifest) => println!(
            "Put back from the copy of generation {}. Start Reeve with --workspace {}. Nothing leaves until you have seen what the old Reeve may have sent since the copy.",
            manifest.generation,
            into.display()
        ),
        Err(why) => end(why.words()[0]),
    }
}

#[cfg(not(debug_assertions))]
fn clock() -> Clock {
    Box::new(computer_clock)
}

/// Only in a program built for development: the browser walks cannot wait a quarter of an hour, so
/// they write into a file how many seconds the clock of the computer is ahead.
#[cfg(debug_assertions)]
fn clock() -> Clock {
    let Some(ahead) = std::env::var_os("REEVE_WALK_CLOCK") else {
        return Box::new(computer_clock);
    };
    Box::new(move || {
        let ahead = std::fs::read_to_string(&ahead).unwrap_or_default();
        Some(computer_clock()? + ahead.trim().parse::<u64>().unwrap_or(0))
    })
}

fn open_door(port: u16) -> Door {
    let door = Door::open(port).unwrap_or_else(|why| {
        end(&format!(
            "Reeve could not open its door on this computer: {why}"
        ))
    });
    println!("REEVE_READY {}", door.address());
    let _ = std::io::stdout().flush();
    door
}

fn end(why: &str) -> ! {
    eprintln!("{why}");
    std::process::exit(1);
}

fn stop(why: &str) -> ! {
    eprintln!("{why}\n\n{HELP}");
    std::process::exit(2);
}
