// fluyer-audio: one flat playback surface over miniaudio. No UI, no app model,
// no winit, no per-OS split: miniaudio picks the backend (CoreAudio, WASAPI,
// ALSA/Pulse, AAudio, OpenSL). Seconds in, seconds out.

#[cfg(target_os = "android")]
mod usb;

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

#[cfg(target_os = "android")]
pub fn set_usb_dac(fd: i32, vid: u16, pid: u16, name: &str) {
    usb::set_usb_dac(fd, vid, pid, name);
}

/// Steps the DAC's hardware volume; false when no DAC control is live.
#[cfg(target_os = "android")]
pub fn set_usb_volume(step: i32) -> bool {
    usb::adjust_volume(step)
}

pub fn play(path: &str) -> bool {
    #[cfg(target_os = "android")]
    if usb::has_dac() && usb::play(path) {
        return true;
    }
    let Ok(c) = CString::new(path) else {
        return false;
    };
    unsafe { au_play(c.as_ptr()) != 0 }
}

/// Pre-open `path` for gapless transition at EOF (None clears).
pub fn set_next(path: Option<&str>) {
    #[cfg(target_os = "android")]
    if usb::is_active() {
        usb::set_next(path);
        return;
    }
    match path.and_then(|p| CString::new(p).ok()) {
        Some(c) => unsafe { au_set_next(c.as_ptr()) },
        None => unsafe { au_set_next(std::ptr::null()) },
    }
}

/// True once after the audio callback gaplessly switched to the queued track.
pub fn take_advanced() -> bool {
    #[cfg(target_os = "android")]
    if usb::is_active() {
        return usb::take_advanced();
    }
    unsafe { au_take_advanced() != 0 }
}

pub fn toggle() {
    #[cfg(target_os = "android")]
    if usb::is_active() {
        usb::toggle();
        return;
    }
    unsafe { au_toggle() };
}

pub fn seek(seconds: f64) -> bool {
    #[cfg(target_os = "android")]
    if usb::is_active() {
        return usb::seek(seconds);
    }
    unsafe { au_seek(seconds) != 0 }
}

pub fn is_playing() -> bool {
    #[cfg(target_os = "android")]
    if usb::is_active() {
        return usb::is_playing();
    }
    unsafe { au_playing() != 0 }
}

/// (position, length) in seconds.
pub fn progress() -> (f64, f64) {
    #[cfg(target_os = "android")]
    if usb::is_active() {
        return usb::progress();
    }
    unsafe { (au_pos(), au_len()) }
}

pub fn quit() {
    #[cfg(target_os = "android")]
    usb::quit();
    unsafe { au_quit() };
}
