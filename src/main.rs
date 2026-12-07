// main: desktop entrypoint only. The winit loop lives in `shell`.

// No console window in release (debug keeps stdout for tracing).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    fluyer_light::run();
}
