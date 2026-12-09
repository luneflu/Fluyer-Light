use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::fail;

const FLUYER_ACTIVITY: &str = include_str!("../../../android/FluyerActivity.java");
const FLUYER_MEDIA_SERVICE: &str = include_str!("../../../android/FluyerMediaService.java");
const ANDROID_MANIFEST: &str = include_str!("../../../android/AndroidManifest.xml");

pub fn build(root: &Path, arch: &str, profile: &str) {
    let abis: &[(&str, &str)] = match arch {
        "arm64" | "aarch64" => &[("aarch64-linux-android", "arm64-v8a")],
        "x86_64" => &[("x86_64-linux-android", "x86_64")],
        "all" => &[
            ("aarch64-linux-android", "arm64-v8a"),
            ("x86_64-linux-android", "x86_64"),
        ],
        other => fail(&format!("unknown android arch {other:?} (expected: arm64 | x86_64 | all)")),
    };

    let sdk = env::var("ANDROID_HOME")
        .or_else(|_| env::var("ANDROID_SDK_ROOT"))
        .unwrap_or_else(|_| fail("ANDROID_HOME not set"));
    let sdk = PathBuf::from(sdk);

    let bt = newest_subdir(&sdk.join("build-tools"))
        .unwrap_or_else(|| fail("no build-tools in ANDROID_HOME"));
    let plat = newest_subdir(&sdk.join("platforms"))
        .unwrap_or_else(|| fail("no platforms in ANDROID_HOME"));
    let android_jar = plat.join("android.jar");
    let aapt2 = bt.join("aapt2");
    let d8 = bt.join("d8");
    let zipalign = bt.join("zipalign");
    let apksigner = bt.join("apksigner");

    let stage = root.join("target/android-apk");
    let _ = fs::remove_dir_all(&stage);

    for &(triple, abi) in abis {
        let mut cargo = Command::new(env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
        cargo.args(["build", "--target", triple, "--lib"]);
        if profile == "release" {
            cargo.arg("--release");
        }
        run_cmd(&mut cargo, &format!("cargo build {triple}"));

        let so = root.join(format!("target/{triple}/{profile}/libfluyer_light.so"));
        if !so.is_file() {
            fail(&format!("missing {}", so.display()));
        }
        let lib_dir = stage.join("lib").join(abi);
        fs::create_dir_all(&lib_dir).expect("lib/<abi>");
        fs::copy(&so, lib_dir.join("libfluyer_light.so")).expect("copy .so");
    }

    let java_dir = stage.join("java/dev/fluyer/light");
    let classes_dir = stage.join("classes");
    fs::create_dir_all(&java_dir).expect("java dir");
    fs::create_dir_all(&classes_dir).expect("classes dir");

    let java_src = java_dir.join("FluyerActivity.java");
    fs::write(&java_src, FLUYER_ACTIVITY).expect("FluyerActivity.java");
    let service_src = java_dir.join("FluyerMediaService.java");
    fs::write(&service_src, FLUYER_MEDIA_SERVICE).expect("FluyerMediaService.java");

    run_cmd(
        Command::new("javac")
            .args(["--release", "8", "-cp"])
            .arg(&android_jar)
            .args(["-d"])
            .arg(&classes_dir)
            .arg(&java_src)
            .arg(&service_src),
        "javac",
    );

    let mut class_files: Vec<PathBuf> = Vec::new();
    for entry in fs::read_dir(classes_dir.join("dev/fluyer/light")).expect("classes").flatten() {
        if entry.path().extension().is_some_and(|e| e == "class") {
            class_files.push(entry.path());
        }
    }
    run_cmd(
        Command::new(&d8)
            .arg("--lib")
            .arg(&android_jar)
            .arg("--output")
            .arg(&stage)
            .args(&class_files),
        "d8",
    );

    let manifest = stage.join("AndroidManifest.xml");
    fs::write(&manifest, ANDROID_MANIFEST).expect("AndroidManifest.xml");

    let unaligned = stage.join("unaligned.apk");
    run_cmd(
        Command::new(&aapt2)
            .args(["link", "-o"])
            .arg(&unaligned)
            .arg("--manifest")
            .arg(&manifest)
            .arg("-I")
            .arg(&android_jar),
        "aapt2 link",
    );

    run_cmd(
        Command::new("zip")
            .current_dir(&stage)
            .args(["-q", "-r"])
            .arg(&unaligned)
            .args(["lib", "classes.dex"]),
        "zip lib/ + classes.dex",
    );

    let aligned = stage.join("aligned.apk");
    run_cmd(
        Command::new(&zipalign).args(["-f", "4"]).arg(&unaligned).arg(&aligned),
        "zipalign",
    );

    let home = env::var("HOME").unwrap_or_else(|_| ".".into());
    let ks = PathBuf::from(home).join(".android/debug.keystore");
    if !ks.is_file() {
        if let Some(p) = ks.parent() {
            let _ = fs::create_dir_all(p);
        }
        run_cmd(
            Command::new("keytool").args([
                "-genkeypair",
                "-v",
                "-keystore",
                &ks.to_string_lossy(),
                "-storepass",
                "android",
                "-alias",
                "androiddebugkey",
                "-keypass",
                "android",
                "-keyalg",
                "RSA",
                "-keysize",
                "2048",
                "-validity",
                "10000",
                "-dname",
                "CN=Android Debug,O=Android,C=US",
            ]),
            "keytool",
        );
    }

    let apk = root.join("target/fluyer-light.apk");
    run_cmd(
        Command::new(&apksigner).args([
            "sign",
            "--ks",
            &ks.to_string_lossy(),
            "--ks-pass",
            "pass:android",
            "--out",
            &apk.to_string_lossy(),
            &aligned.to_string_lossy(),
        ]),
        "apksigner",
    );

    println!("bundle: {}", apk.display());
    println!("install: adb install -r \"{}\"", apk.display());
}

/// Install, launch, then stream logcat for the app pid (dev loop).
pub fn run_and_log(apk: &Path) {
    run_cmd(Command::new("adb").arg("install").arg("-r").arg(apk), "adb install");
    let _ = Command::new("adb")
        .args(["shell", "am", "force-stop", "dev.fluyer.light"])
        .status();
    run_cmd(
        Command::new("adb").args([
            "shell",
            "am",
            "start",
            "-n",
            "dev.fluyer.light/dev.fluyer.light.FluyerActivity",
        ]),
        "adb am start",
    );
    std::thread::sleep(std::time::Duration::from_millis(600));

    let pid = Command::new("adb")
        .args(["shell", "pidof", "-s", "dev.fluyer.light"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    if pid.is_empty() {
        fail("app not running: adb shell pidof dev.fluyer.light empty");
    }

    println!("logcat: pid {pid} (ctrl-c to stop)");
    let mut log = Command::new("adb")
        .args(["logcat", "--pid", &pid])
        .spawn()
        .unwrap_or_else(|e| fail(&format!("adb logcat: {e}")));
    let _ = log.wait();
}

fn newest_subdir(dir: &Path) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    dirs.pop()
}

fn run_cmd(cmd: &mut Command, label: &str) {
    let ok = cmd.status().map(|s| s.success()).unwrap_or(false);
    if !ok {
        fail(&format!("{label} failed"));
    }
}
