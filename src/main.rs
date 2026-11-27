// main: entrypoint only. The winit loop lives in `shell`, the app in `app`,
// its logic in `core`/`ui`.

// No console window in release (debug keeps stdout for tracing).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod core;
mod input;
mod shell;
mod ui;

use fluyer_pxui::platform;

fn main() {
    platform::reexec_nano_off();
    shell::run();
}
