// bundle: packaging tool. `cargo build --release` is assumed to have run;
// this only assembles the platform app bundle around the binary.
//
// cargo run -p fluyer-bundle -- macos
// cargo run -p fluyer-bundle -- android [arm64|x86_64|all] [--dev]
//   --dev: debug .so, then install + launch + stream logcat

mod android;
mod macos;

use std::env;
use std::path::{Path, PathBuf};

pub const APP_NAME: &str = "Fluyer Light";
pub const EXE: &str = "fluyer-light";
pub const BUNDLE_ID: &str = "dev.fluyer.light";

fn main() {
    let target = env::args().nth(1).unwrap_or_else(|| "macos".into());
    match target.as_str() {
        "macos" => macos::build(&root()),
        "android" => {
            let rest: Vec<String> = env::args().skip(2).collect();
            let dev = rest.iter().any(|a| a == "--dev");
            let arch = rest.iter().find(|a| !a.starts_with("--")).cloned().unwrap_or_else(|| "arm64".into());
            let root = root();
            android::build(&root, &arch, if dev { "debug" } else { "release" });
            if dev {
                android::run_and_log(&root.join("target/fluyer-light.apk"));
            }
        }
        other => fail(&format!("unknown target {other:?} (expected: macos | android)")),
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("workspace root")
        .to_path_buf()
}

pub fn fail(msg: &str) -> ! {
    eprintln!("bundle: {msg}");
    std::process::exit(1)
}
