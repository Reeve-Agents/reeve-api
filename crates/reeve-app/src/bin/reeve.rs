//! `reeve`: one program on one computer (INC-4R).

use reeve_app::examples::Examples;
use reeve_app::screens::Screens;
use reeve_app::web::Door;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;

const HELP: &str = "reeve --examples [--port <port>] [--screens <folder>]

  --examples          show the screens with example data; nothing is kept
  --port <port>       use this port on this computer; a free one is taken without it
  --screens <folder>  read the screens from this folder at each call, to build them
";

fn main() {
    let mut args = std::env::args().skip(1);
    let (mut port, mut screens, mut examples) = (0, Screens::default(), false);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--examples" => examples = true,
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
    if !examples {
        stop("only --examples works in this version");
    }
    let door = match Door::open(port) {
        Ok(door) => door,
        Err(e) => stop(&format!(
            "Reeve could not open its door on this computer: {e}"
        )),
    };
    println!("REEVE_READY {}", door.address());
    let _ = std::io::stdout().flush();
    door.serve(Arc::new(Examples { screens }));
}

fn stop(why: &str) -> ! {
    eprintln!("{why}\n\n{HELP}");
    std::process::exit(2);
}
