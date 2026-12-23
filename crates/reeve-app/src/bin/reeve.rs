//! `reeve`: one program on one computer (INC-4R).

use reeve_app::core::{Core, Options};
use reeve_app::examples::Examples;
use reeve_app::owner_code::ROUNDS;
use reeve_app::proposer::Rules;
use reeve_app::rooms::House;
use reeve_app::screens::Screens;
use reeve_app::web::Door;
use reeve_app::workspace::OpenError;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

const HELP: &str = "reeve [--workspace <folder>] [--practice] [--port <port>] [--screens <folder>]
reeve --examples [--port <port>] [--screens <folder>]

  --workspace <folder>  where Reeve keeps everything; without it, the folder Reeve in your home
  --practice            make a new workspace with a clock that can skip ahead, to try things
  --port <port>         use this port on this computer; a free one is taken without it
  --screens <folder>    read the screens from this folder at each call, to build them
  --examples            show the screens with example data; nothing is kept
";

fn main() {
    let mut args = std::env::args().skip(1);
    let (mut port, mut screens, mut examples) = (0, Screens::default(), false);
    let (mut folder, mut practice) = (None, false);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--examples" => examples = true,
            "--practice" => practice = true,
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
        door.serve(Arc::new(Examples { screens }));
        return;
    }
    let folder = folder
        .or_else(|| std::env::home_dir().map(|home| home.join("Reeve")))
        .unwrap_or_else(|| stop("tell me where to keep things with --workspace"));
    let options = Options {
        practice,
        clock: Box::new(|| {
            let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
            Some(now.as_secs())
        }),
        proposer: Box::new(Rules),
        rounds: ROUNDS,
    };
    let core = match Core::open(&folder, options) {
        Ok(core) => core,
        Err(OpenError::AlreadyOpen) => end("Reeve is already open with this folder."),
        Err(OpenError::Folder(why)) => end(&format!("Reeve cannot use this folder: {why}")),
    };
    if practice && !core.has_practice_clock() {
        end("This folder was made without a practice clock. Use another folder to practise.");
    }
    let house = House::new(core, screens);
    let door = open_door(port);
    house.start_clock();
    door.serve(Arc::new(house));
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
