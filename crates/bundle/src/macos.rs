use std::fs;
use std::path::Path;
use std::process::Command;

use crate::{fail, APP_NAME, BUNDLE_ID, EXE};

pub fn build(root: &Path) {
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
