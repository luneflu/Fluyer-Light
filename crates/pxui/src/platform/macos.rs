// macOS presenter: one BGRA IOSurface at design resolution as the view's layer
// contents (present.m). The compositor nearest-upscales, so the buffer is
// w*h*4 instead of the backing store's w*h*16.

use std::ffi::{c_int, c_void};
use std::rc::Rc;

use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;

use crate::gfx::Canvas;

extern "C" {
    fn flp_attach(nsview: *mut c_void, w: c_int, h: c_int) -> c_int;
    fn flp_resize(w: c_int, h: c_int) -> c_int;
    fn flp_buffer() -> *mut c_void;
    fn flp_stride() -> c_int;
    fn flp_flush();
}

pub struct Presenter {
    size: (i32, i32),
    /// Window points per backing-store px, for mapping cursor positions.
    scale: f64,
    /// Persistent design-px frame so partial draws (seek tick) keep the rest.
    scratch: Vec<u32>,
}

fn ns_view(window: &Window) -> Option<*mut c_void> {
    let h = window.window_handle().ok()?;
    match h.as_raw() {
        RawWindowHandle::AppKit(a) => Some(a.ns_view.as_ptr()),
        _ => None,
    }
}

/// macOS canvases are in window points, so physical pixels come back to points,
/// then down to design px: the compositor upscales the frame by `SCALE`.
fn design(window: &Window, size: PhysicalSize<u32>) -> (i32, i32) {
    let s = window.scale_factor();
    let scale = crate::theme::SCALE as f64;
    (
        (size.width as f64 / s / scale).round().max(1.0) as i32,
        (size.height as f64 / s / scale).round().max(1.0) as i32,
    )
}

impl Presenter {
    /// Scratch buffer persists across frames so `draw_progress` paints only the seek strip.
    pub const PERSISTENT: bool = true;

    pub fn attach(window: &Rc<Window>, size: PhysicalSize<u32>) -> Option<Self> {
        let view = ns_view(window)?;
        let (w, h) = design(window, size);
        if unsafe { flp_attach(view, w as c_int, h as c_int) } == 0 {
            return None;
        }
        Some(Self {
            size: (w, h),
            scale: window.scale_factor(),
            scratch: vec![0; (w * h) as usize],
        })
    }

    pub fn size(&self) -> (i32, i32) {
        self.size
    }

    pub fn resize(&mut self, window: &Window, size: PhysicalSize<u32>) {
        self.scale = window.scale_factor();
        let (w, h) = design(window, size);
        if (w, h) == self.size {
            return;
        }
        if unsafe { flp_resize(w as c_int, h as c_int) } != 0 {
            self.size = (w, h);
            self.scratch.resize((w * h) as usize, 0);
        }
    }

    /// Cursor in design px: backing-store px -> points -> design px.
    pub fn cursor(&self, p: PhysicalPosition<f64>) -> (i32, i32) {
        (self.px_to_design(p.x) as i32, self.px_to_design(p.y) as i32)
    }

    /// Physical px to design px (fractional, for sub-pixel scroll accumulation).
    pub fn px_to_design(&self, v: f64) -> f64 {
        let s = if self.scale > 0.0 { self.scale } else { 1.0 } * crate::theme::SCALE as f64;
        v / s
    }

    /// Render into the persistent design-px scratch buffer, then copy to the
    /// locked IOSurface back buffer and flip.
    pub fn draw(&mut self, f: impl FnOnce(&mut Canvas)) {
        let (w, h) = self.size;
        if w <= 0 || h <= 0 {
            return;
        }
        {
            let mut c = Canvas::new(&mut self.scratch, w, h);
            f(&mut c);
        }
        // SAFETY: the presenter owns a surface of at least stride * h px while alive.
        unsafe {
            let stride = flp_stride() as usize;
            let base = flp_buffer() as *mut u32;
            if base.is_null() || stride == 0 {
                return;
            }
            let wu = w as usize;
            let hu = h as usize;
            let px = std::slice::from_raw_parts_mut(base, stride * hu);
            if stride == wu {
                px[..wu * hu].copy_from_slice(&self.scratch[..wu * hu]);
            } else {
                for y in 0..hu {
                    px[y * stride..y * stride + wu]
                        .copy_from_slice(&self.scratch[y * wu..(y + 1) * wu]);
                }
            }
            flp_flush();
        }
    }
}

/// Drop the malloc nano zone before anything allocates (~1.5 MB).
pub fn reexec_nano_off() {
    use std::ffi::{c_char, CString};
    extern "C" {
        fn getenv(name: *const c_char) -> *mut c_char;
        fn setenv(name: *const c_char, value: *const c_char, over: i32) -> i32;
        fn _NSGetExecutablePath(buf: *mut c_char, size: *mut u32) -> i32;
        fn execv(path: *const c_char, argv: *const *const c_char) -> i32;
    }
    let key = CString::new("MallocNanoZone").unwrap();
    unsafe {
        if !getenv(key.as_ptr()).is_null() {
            return;
        }
        setenv(key.as_ptr(), c"0".as_ptr(), 1);
        let mut buf = vec![0 as c_char; 4096];
        let mut len = buf.len() as u32;
        _NSGetExecutablePath(buf.as_mut_ptr(), &mut len);
        let args: Vec<CString> = std::env::args_os()
            .map(|a| CString::new(a.to_string_lossy().as_bytes()).unwrap_or_default())
            .collect();
        let mut argv: Vec<*const c_char> = args.iter().map(|a| a.as_ptr()).collect();
        argv.push(std::ptr::null());
        execv(buf.as_ptr(), argv.as_ptr());
    }
}
