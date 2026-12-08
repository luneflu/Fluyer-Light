fn main() {
    let target = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let mut b = cc::Build::new();
    b.file("src/http/http.c").include("src/http").warnings(false).opt_level(2);
    if target == "macos" {
        b.file("src/http/naett.c").flag("-x").flag("objective-c");
        println!("cargo:rustc-link-lib=framework=Foundation");
    } else {
        b.file("src/http/naett.c");
        if target == "windows" {
            println!("cargo:rustc-link-lib=winhttp");
        } else if target == "linux" {
            println!("cargo:rustc-link-lib=curl");
        }
    }
    b.compile("flhttp");
    println!("cargo:rerun-if-changed=src/http/http.c");
    println!("cargo:rerun-if-changed=src/http/naett.c");
    println!("cargo:rerun-if-changed=src/http/naett.h");

    if target == "macos" || target == "android" {
        cc::Build::new()
            .file("src/img/img.c")
            .warnings(false)
            .opt_level(2)
            .compile("flimg");
        if target == "macos" {
            println!("cargo:rustc-link-lib=framework=ImageIO");
            println!("cargo:rustc-link-lib=framework=CoreGraphics");
            println!("cargo:rustc-link-lib=framework=CoreFoundation");
        } else {
            println!("cargo:rustc-link-lib=jnigraphics");
        }
        println!("cargo:rerun-if-changed=src/img/img.c");
    }
}
