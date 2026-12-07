// Windows/Linux presenter: softbuffer. softbuffer blits 1:1, so the app is
// rendered into a design-px scratch buffer and nearest-upscaled by `theme::SCALE`
// on present. Buffer contents are not persistent, so every present repaints.

use std::num::NonZeroU32;
use std::rc::Rc;

use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::window::Window;

use crate::gfx::{self, Canvas};
use crate::theme::SCALE;

pub struct Presenter {
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
    size: (i32, i32), // physical px
    scale: i32,       // physical px per design px (`SCALE * window.scale_factor()`)
    scratch: Vec<u32>,
}

impl Presenter {
    /// Single scratch buffer persists across frames for partial dirty-rect updates.
    pub const PERSISTENT: bool = true;

    pub fn attach(window: &Rc<Window>, size: PhysicalSize<u32>) -> Option<Self> {
        let surface = softbuffer::Context::new(window.clone())
            .and_then(|ctx| softbuffer::Surface::new(&ctx, window.clone()))
            .ok()?;
        let mut p = Self { surface, size: (0, 0), scale: SCALE, scratch: Vec::new() };
        p.resize(window, size);
        Some(p)
    }

    /// Design px: the window box divided by the buffer scale.
    pub fn size(&self) -> (i32, i32) {
        (self.size.0 / self.scale, self.size.1 / self.scale)
    }

    pub fn resize(&mut self, window: &Window, size: PhysicalSize<u32>) {
        self.scale = (SCALE as f64 * window.scale_factor()).round().max(1.0) as i32;
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return;
        };
        if self.surface.resize(w, h).is_ok() {
            self.size = (w.get() as i32, h.get() as i32);
            let (dw, dh) = self.size();
            self.scratch.resize((dw * dh) as usize, 0);
        }
    }

    /// Cursor in design px: physical px divided by the buffer scale.
    pub fn cursor(&self, p: PhysicalPosition<f64>) -> (i32, i32) {
        (self.px_to_design(p.x) as i32, self.px_to_design(p.y) as i32)
    }

    /// Physical px to design px (fractional, for sub-pixel scroll accumulation).
    pub fn px_to_design(&self, v: f64) -> f64 {
        v / self.scale as f64
    }

    pub fn draw(&mut self, f: impl FnOnce(&mut Canvas)) {
        let (pw, ph) = self.size;
        if pw <= 0 || ph <= 0 {
            return;
        }
        let (dw, dh) = self.size();
        let dirty = {
            let mut c = Canvas::new(&mut self.scratch, dw, dh);
            f(&mut c);
            c.take_dirty()
        };
        let _ = dirty;
        let Ok(mut buf) = self.surface.buffer_mut() else { return };
        // Android's ANativeWindow buffer is not persistent across presents, so
        // copy full `scratch` (progress ticks still only render the seek strip).
        #[cfg(target_os = "android")]
        gfx::magnify_rect(&mut buf, pw, ph, &self.scratch, dw, dh, self.scale, gfx::Rect::new(0, 0, dw, dh));
        #[cfg(not(target_os = "android"))]
        gfx::magnify_rect(&mut buf, pw, ph, &self.scratch, dw, dh, self.scale, dirty);
        let _ = buf.present();
    }
}
