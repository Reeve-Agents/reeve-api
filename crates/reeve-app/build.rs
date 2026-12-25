//! Lists every file in `tests/` for `tests/all.rs`, so one test program runs them all and none is forgotten.
use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=tests");
    let root = env::var("CARGO_MANIFEST_DIR").expect("cargo sets the crate folder");
    let out = env::var("OUT_DIR").expect("cargo sets the output folder");
    let mut files: Vec<_> = fs::read_dir(Path::new(&root).join("tests"))
        .map(|dir| dir.filter_map(|entry| Some(entry.ok()?.path())).collect())
        .unwrap_or_default();
    files.sort();
    let mut list = String::new();
    for file in files {
        let name = file
            .file_stem()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if file.extension().and_then(|e| e.to_str()) != Some("rs") || name == "all" {
            continue;
        }
        list.push_str(&format!("#[path = {file:?}]\nmod {name};\n"));
    }
    fs::write(Path::new(&out).join("all_tests.rs"), list).expect("the list can be written");
}
