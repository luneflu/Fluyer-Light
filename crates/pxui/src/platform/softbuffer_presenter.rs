// Windows/Linux presenter: softbuffer. softbuffer blits 1:1 and needs a
// physical-px buffer, so the app renders design px into the buffer's top-left
// and the frame is nearest-upscaled in place by `theme::SCALE` — one buffer, no
// scratch copy. Buffer contents are not persistent, so every present repaints.

use std::num::NonZeroU32;
use std::rc::Rc;

use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::window::Window;

use crate::gfx::{self, Canvas, Rect};
use crate::theme::SCALE;

pub struct Presenter {
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
    size: (i32, i32), // physical px
}

impl Presenter {
    pub fn attach(window: &Rc<Window>, size: PhysicalSize<u32>) -> Option<Self> {
        let surface = softbuffer::Context::new(window.clone())
            .and_then(|ctx| softbuffer::Surface::new(&ctx, window.clone()))
            .ok()?;
        let mut p = Self { surface, size: (0, 0) };
        p.resize(window, size);
        Some(p)
    }

    /// Design px: the window box divided by the buffer scale.
    pub fn size(&self) -> (i32, i32) {
        (self.size.0 / SCALE, self.size.1 / SCALE)
    }

    pub fn resize(&mut self, _window: &Window, size: PhysicalSize<u32>) {
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return;
        };
        if self.surface.resize(w, h).is_ok() {
            self.size = (w.get() as i32, h.get() as i32);
        }
    }

    /// Cursor in design px: physical px divided by the buffer scale.
    pub fn cursor(&self, p: PhysicalPosition<f64>) -> (i32, i32) {
        let s = SCALE as f64;
        ((p.x / s) as i32, (p.y / s) as i32)
    }

    pub fn draw(&mut self, f: impl FnOnce(&mut Canvas)) {
        let (pw, ph) = self.size;
        let (dw, dh) = (pw / SCALE, ph / SCALE);
        if dw <= 0 || dh <= 0 {
            return;
        }
        let Ok(mut buf) = self.surface.buffer_mut() else { return };
        {
            // SAFETY: the buffer holds pw * ph px; rows are pw wide, so a
            // dw-wide design canvas fits inside it.
            let mut c = unsafe { Canvas::with_stride(&mut buf, dw, dh, pw) };
            f(&mut c);
        }
        // The design-px frame lives in the buffer's top-left and the magnify
        // consumes it, so every present must redraw and rescale the whole frame:
        // a partial pass would rescale already-scaled pixels.
        gfx::magnify_inplace(&mut buf, pw, pw, ph, dw, dh, SCALE, Rect::new(0, 0, dw, dh));
        let _ = buf.present();
    }

    /// No partial repaints: the in-place magnify destroys the design-px frame.
    pub fn partial_ok(&self) -> bool {
        false
    }
}
