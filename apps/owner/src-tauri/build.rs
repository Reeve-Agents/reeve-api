use std::path::PathBuf;
use std::{env, fs};

/// Release-only additions to the generated Android project, which is not kept in git.
const ANDROID_RELEASE: [&str; 2] = ["AndroidManifest.xml", "res/xml/network_security_config.xml"];

fn main() {
    println!("cargo:rerun-if-env-changed=TAURI_ANDROID_PROJECT_PATH");
    if let Some(project) = env::var_os("TAURI_ANDROID_PROJECT_PATH") {
        let into = PathBuf::from(project).join("app/src/release");
        for name in ANDROID_RELEASE {
            let from = PathBuf::from("android/release").join(name);
            let to = into.join(name);
            // Also again when the generated project was made anew.
            println!("cargo:rerun-if-changed={}", from.display());
            println!("cargo:rerun-if-changed={}", to.display());
            fs::create_dir_all(to.parent().expect("a file has a folder"))
                .and_then(|()| fs::copy(&from, &to))
                .unwrap_or_else(|why| panic!("cannot add {name} to the Android project: {why}"));
        }
    }
    tauri_build::build();
}
