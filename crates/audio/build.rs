// Audio: miniaudio only, one build path for every OS. `backend.c` implements the
// `au_*` surface that `src/lib.rs` declares; `vendor/miniaudio.h` is vendored.

fn main() {
    let target = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();

    let mut b = cc::Build::new();
    b.file("backend.c")
        .include("vendor")
        .warnings(false)
        .opt_level(2)
        .flag_if_supported("-pthread");
    if target == "windows" {
        b.flag("/O2").define("_CRT_SECURE_NO_WARNINGS", None);
    }
    b.compile("flaudio");

    match target.as_str() {
        "windows" => {
            for lib in ["ole32", "avrt", "ksuser", "uuid"] {
                println!("cargo:rustc-link-lib={lib}");
            }
        }
        "macos" | "ios" => {
            for f in ["CoreAudio", "AudioToolbox", "AudioUnit", "CoreFoundation"] {
                println!("cargo:rustc-link-lib=framework={f}");
            }
        }
        _ => {}
    }

    println!("cargo:rerun-if-changed=backend.c");
    println!("cargo:rerun-if-changed=vendor/miniaudio.h");
}
