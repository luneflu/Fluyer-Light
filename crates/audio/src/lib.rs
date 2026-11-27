// fluyer-audio: one flat playback surface over miniaudio. No UI, no app model,
// no winit, no per-OS split: miniaudio picks the backend (CoreAudio, WASAPI,
// ALSA/Pulse, AAudio, OpenSL). Seconds in, seconds out.

use std::ffi::{c_char, c_double, c_float, c_int, CString};

extern "C" {
    fn au_init() -> c_int;
    fn au_play(path: *const c_char) -> c_int;
    fn au_set_next(path: *const c_char);
    fn au_take_advanced() -> c_int;
    fn au_toggle() -> c_int;
    fn au_playing() -> c_int;
    fn au_pos() -> c_double;
    fn au_len() -> c_double;
    fn au_seek(seconds: c_double) -> c_int;
    #[allow(dead_code)]
    fn au_set_volume(v: c_float);
    fn au_quit();
}

pub fn init() -> bool {
    unsafe { au_init() != 0 }
}

pub fn play(path: &str) -> bool {
    let Ok(c) = CString::new(path) else {
        return false;
    };
    unsafe { au_play(c.as_ptr()) != 0 }
}

/// Pre-open `path` for gapless transition at EOF (None clears).
pub fn set_next(path: Option<&str>) {
    match path.and_then(|p| CString::new(p).ok()) {
        Some(c) => unsafe { au_set_next(c.as_ptr()) },
        None => unsafe { au_set_next(std::ptr::null()) },
    }
}

/// True once after the audio callback gaplessly switched to the queued track.
pub fn take_advanced() -> bool {
    unsafe { au_take_advanced() != 0 }
}

pub fn toggle() {
    unsafe { au_toggle() };
}

pub fn seek(seconds: f64) -> bool {
    unsafe { au_seek(seconds) != 0 }
}

pub fn is_playing() -> bool {
    unsafe { au_playing() != 0 }
}

/// (position, length) in seconds.
pub fn progress() -> (f64, f64) {
    unsafe { (au_pos(), au_len()) }
}

pub fn quit() {
    unsafe { au_quit() };
}
