// lib: shared entrypoint for desktop `main.rs` and Android `android_main`.

mod app;
mod config;
mod core;
mod input;
mod shell;
mod ui;

pub fn run() {
    fluyer_pxui::platform::reexec_nano_off();
    shell::run();
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "Rust" fn android_main(app: winit::platform::android::activity::AndroidApp) {
    shell::run_android(app);
}
