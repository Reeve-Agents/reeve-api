//! `reeve`: one program on one computer (INC-4R).

use reeve_app::examples::Examples;
use reeve_app::screens::Screens;
use reeve_app::start::open_house;
use reeve_app::web::Door;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;

const HELP: &str =
    "reeve [--workspace <folder>] [--practice] [--port <port>] [--screens <folder>] [--lock]
reeve --examples [--port <port>] [--screens <folder>]

  --workspace <folder>  where Reeve keeps everything; without it, the folder Reeve in your home
  --practice            make a new workspace with a clock that can skip ahead, to try things
  --port <port>         use this port on this computer; a free one is taken without it
  --screens <folder>    read the screens from this folder at each call, to build them
  --lock                open with the owner code, and lock after some minutes without a press
  --examples            show the screens with example data; nothing is kept
";

fn main() {
    let mut args = std::env::args().skip(1);
    let (mut port, mut screens, mut examples) = (0, Screens::default(), false);
    let (mut folder, mut practice, mut lock) = (None, false, false);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--examples" => examples = true,
            "--practice" => practice = true,
            "--lock" => lock = true,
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
    let house = match open_house(&folder, practice, screens) {
        Ok(house) if lock => house.with_lock(),
        Ok(house) => house,
        Err(why) => end(&why.en),
    };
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
