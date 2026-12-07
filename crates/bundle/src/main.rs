// bundle: packaging tool. `cargo build --release` is assumed to have run;
// this only assembles the platform app bundle around the binary.
//
// cargo run -p fluyer-bundle -- macos
//
// macOS: `target/Fluyer Light.app`, ad-hoc signed (`codesign -s -`) so it runs
// on any Mac without a Developer ID. Ad-hoc signing is required on Apple
// Silicon (unpatched binaries refuse to execute) and is accepted on Intel.
// Not notarised: the other machine needs one right-click -> Open, or
// `xattr -dr com.apple.quarantine "/Applications/Fluyer Light.app"`.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const APP_NAME: &str = "Fluyer Light";
const EXE: &str = "fluyer-light";
const BUNDLE_ID: &str = "dev.fluyer.light";

fn main() {
    let target = env::args().nth(1).unwrap_or_else(|| "macos".into());
    match target.as_str() {
        "macos" => macos(),
        other => fail(&format!("unknown target {other:?} (expected: macos)")),
    }
}

fn root() -> PathBuf {
    // CARGO_MANIFEST_DIR = <workspace>/crates/bundle
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("workspace root")
        .to_path_buf()
}

fn macos() {
    let root = root();
    let bin = root.join("target/release").join(EXE);
    if !bin.is_file() {
        fail(&format!("missing {}: run `cargo build --release` first", bin.display()));
    }

    let app = root.join("target").join(format!("{APP_NAME}.app"));
    let _ = fs::remove_dir_all(&app);

    let macos_dir = app.join("Contents/MacOS");
    let res_dir = app.join("Contents/Resources");
    fs::create_dir_all(&macos_dir).expect("Contents/MacOS");
    fs::create_dir_all(&res_dir).expect("Contents/Resources");

    fs::copy(&bin, macos_dir.join(EXE))
        .unwrap_or_else(|e| fail(&format!("copy binary: {e}")));

    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>{APP_NAME}</string>
    <key>CFBundleDisplayName</key><string>{APP_NAME}</string>
    <key>CFBundleExecutable</key><string>{EXE}</string>
    <key>CFBundleIdentifier</key><string>{BUNDLE_ID}</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>{version}</string>
    <key>CFBundleVersion</key><string>{version}</string>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSSupportsAutomaticGraphicsSwitching</key><true/>
</dict>
</plist>
"#,
        version = env!("CARGO_PKG_VERSION"),
    );
    fs::write(app.join("Contents/Info.plist"), plist).expect("Info.plist");

    // Ad-hoc sign: no identity, no notarisation, runs on any Mac.
    let ok = Command::new("codesign")
        .args(["--force", "--sign", "-", "--timestamp=none"])
        .arg(&app)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        fail("codesign failed");
    }

    println!("bundle: {}", app.display());
    println!("install: cp -R \"{}\" /Applications/", app.display());
}

fn fail(msg: &str) -> ! {
    eprintln!("bundle: {msg}");
    std::process::exit(1)
}
