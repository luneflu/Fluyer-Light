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
        "android" => android(),
        other => fail(&format!("unknown target {other:?} (expected: macos | android)")),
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

fn android() {
    let root = root();
    let so = root.join("target/aarch64-linux-android/release/libfluyer_light.so");
    if !so.is_file() {
        fail(&format!(
            "missing {}: run `cargo build --release --target aarch64-linux-android --lib` first",
            so.display()
        ));
    }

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
    let lib_dir = stage.join("lib/arm64-v8a");
    let java_dir = stage.join("java/dev/fluyer/light");
    let classes_dir = stage.join("classes");
    fs::create_dir_all(&lib_dir).expect("lib/arm64-v8a");
    fs::create_dir_all(&java_dir).expect("java dir");
    fs::create_dir_all(&classes_dir).expect("classes dir");
    fs::copy(&so, lib_dir.join("libfluyer_light.so")).expect("copy .so");

    let java_src = java_dir.join("FluyerActivity.java");
    fs::write(
        &java_src,
        r#"package dev.fluyer.light;

import android.app.NativeActivity;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.PackageManager;
import android.hardware.usb.UsbConstants;
import android.hardware.usb.UsbDevice;
import android.hardware.usb.UsbDeviceConnection;
import android.hardware.usb.UsbManager;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.provider.DocumentsContract;

public class FluyerActivity extends NativeActivity {
    private static final int REQ_FOLDER = 1001;
    private static final String ACTION_USB_PERM = "dev.fluyer.light.USB_PERMISSION";

    static {
        System.loadLibrary("fluyer_light");
    }

    private native void nativeOnFolderPicked(String path);
    private native void nativeOnUsbDac(int fd, int vid, int pid, String name);

    private UsbDeviceConnection usbConn;
    private int usbDevId = -1;

    private final BroadcastReceiver usbReceiver = new BroadcastReceiver() {
        @Override
        public void onReceive(Context ctx, Intent intent) {
            String act = intent.getAction();
            UsbDevice dev = intent.getParcelableExtra(UsbManager.EXTRA_DEVICE);
            if (ACTION_USB_PERM.equals(act) && dev != null) {
                if (intent.getBooleanExtra(UsbManager.EXTRA_PERMISSION_GRANTED, false)) {
                    openUsbAudio(dev);
                }
            } else if (UsbManager.ACTION_USB_DEVICE_ATTACHED.equals(act) && dev != null) {
                if (isAudioDac(dev)) requestOrOpenUsb(dev);
            } else if (UsbManager.ACTION_USB_DEVICE_DETACHED.equals(act) && dev != null) {
                if (dev.getDeviceId() == usbDevId) closeUsbAudio();
            }
        }
    };

    private static boolean isAudioDac(UsbDevice dev) {
        for (int i = 0; i < dev.getInterfaceCount(); i++) {
            if (dev.getInterface(i).getInterfaceClass() == UsbConstants.USB_CLASS_AUDIO) return true;
        }
        return false;
    }

    private void requestOrOpenUsb(UsbDevice dev) {
        UsbManager mgr = (UsbManager) getSystemService(Context.USB_SERVICE);
        if (mgr == null) return;
        if (mgr.hasPermission(dev)) {
            openUsbAudio(dev);
        } else {
            int flags = Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : 0;
            PendingIntent pi = PendingIntent.getBroadcast(this, 0, new Intent(ACTION_USB_PERM), flags);
            mgr.requestPermission(dev, pi);
        }
    }

    private void openUsbAudio(UsbDevice dev) {
        UsbManager mgr = (UsbManager) getSystemService(Context.USB_SERVICE);
        if (mgr == null) return;
        closeUsbAudio();
        UsbDeviceConnection conn = mgr.openDevice(dev);
        if (conn == null) return;
        usbConn = conn;
        usbDevId = dev.getDeviceId();
        String name = dev.getProductName() != null ? dev.getProductName() : "USB DAC";
        nativeOnUsbDac(conn.getFileDescriptor(), dev.getVendorId(), dev.getProductId(), name);
    }

    private void closeUsbAudio() {
        if (usbConn != null) {
            nativeOnUsbDac(-1, 0, 0, null);
            usbConn.close();
            usbConn = null;
            usbDevId = -1;
        }
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        String perm = Build.VERSION.SDK_INT >= 33
            ? "android.permission.READ_MEDIA_AUDIO"
            : "android.permission.READ_EXTERNAL_STORAGE";
        if (Build.VERSION.SDK_INT >= 23 && checkSelfPermission(perm) != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(new String[]{perm}, 1);
        }
        IntentFilter f = new IntentFilter(ACTION_USB_PERM);
        f.addAction(UsbManager.ACTION_USB_DEVICE_ATTACHED);
        f.addAction(UsbManager.ACTION_USB_DEVICE_DETACHED);
        if (Build.VERSION.SDK_INT >= 33) {
            registerReceiver(usbReceiver, f, Context.RECEIVER_NOT_EXPORTED);
        } else {
            registerReceiver(usbReceiver, f);
        }
        UsbManager mgr = (UsbManager) getSystemService(Context.USB_SERVICE);
        if (mgr != null) {
            for (UsbDevice d : mgr.getDeviceList().values()) {
                if (isAudioDac(d)) { requestOrOpenUsb(d); break; }
            }
        }
    }

    @Override
    protected void onDestroy() {
        try { unregisterReceiver(usbReceiver); } catch (Exception ignored) {}
        closeUsbAudio();
        super.onDestroy();
    }

    public void pickFolder() {
        Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
        i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
        startActivityForResult(i, REQ_FOLDER);
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode != REQ_FOLDER) return;
        if (resultCode != RESULT_OK || data == null || data.getData() == null) {
            nativeOnFolderPicked(null);
            return;
        }
        Uri uri = data.getData();
        try {
            getContentResolver().takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION);
        } catch (Exception ignored) {}
        String docId = DocumentsContract.getTreeDocumentId(uri);
        String path = null;
        if (docId != null) {
            int colon = docId.indexOf(':');
            if (colon >= 0) {
                String vol = docId.substring(0, colon);
                String sub = docId.substring(colon + 1);
                String root = "primary".equals(vol) ? "/storage/emulated/0" : ("/storage/" + vol);
                path = sub.isEmpty() ? root : (root + "/" + sub);
            }
        }
        nativeOnFolderPicked(path);
    }
}
"#,
    )
    .expect("FluyerActivity.java");

    run_cmd(
        Command::new("javac")
            .args(["--release", "8", "-cp"])
            .arg(&android_jar)
            .args(["-d"])
            .arg(&classes_dir)
            .arg(&java_src),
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
    fs::write(
        &manifest,
        format!(
            r#"<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android"
    package="{BUNDLE_ID}"
    android:versionCode="1"
    android:versionName="{version}">
    <uses-sdk android:minSdkVersion="26" android:targetSdkVersion="35" />
    <uses-feature android:name="android.hardware.usb.host" android:required="false" />
    <uses-permission android:name="android.permission.INTERNET" />
    <uses-permission android:name="android.permission.READ_MEDIA_AUDIO" />
    <uses-permission android:name="android.permission.READ_EXTERNAL_STORAGE" android:maxSdkVersion="32" />
    <application
        android:label="{APP_NAME}"
        android:hasCode="true">
        <activity
            android:name="dev.fluyer.light.FluyerActivity"
            android:exported="true"
            android:configChanges="orientation|keyboardHidden|screenSize">
            <meta-data android:name="android.app.lib_name" android:value="fluyer_light" />
            <intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
            </intent-filter>
        </activity>
    </application>
</manifest>
"#,
            version = env!("CARGO_PKG_VERSION"),
        ),
    )
    .expect("AndroidManifest.xml");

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

    // Add lib/ and classes.dex into the APK zip.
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
        Command::new(&zipalign)
            .args(["-f", "4"])
            .arg(&unaligned)
            .arg(&aligned),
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

fn fail(msg: &str) -> ! {
    eprintln!("bundle: {msg}");
    std::process::exit(1)
}
