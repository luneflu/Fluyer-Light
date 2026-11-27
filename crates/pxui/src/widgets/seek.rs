// seek: a track bar plus its progress fill. Retained node: app sets `pos`/`len`
// and the click `id`, the node draws; geometry lives here so `frac_at` routes.

use crate::gfx::{Canvas, Rect};
use crate::theme::{ACCENT, PLAYING_RAMP};
use crate::view::{Ctx, Hit, View};
use crate::widgets::art;

#[derive(Clone, Copy)]
pub struct SeekBar {
    pub rect: Rect,
    pub pos: f64,
    pub len: f64,
    pub id: u64,
}

/// Progress fill is inset vertically only. Horizontally it runs from the track
/// start, so the bar length matches `progress_px` exactly (an x inset made it
/// read 2 px short).
const BOX_INSET: i32 = 1;

impl SeekBar {
    pub fn progress_px(&self) -> i32 {
        if self.len <= 0.0 || self.rect.w <= 0 {
            return 0;
        }
        ((self.pos / self.len).clamp(0.0, 1.0) * self.rect.w as f64) as i32
    }

    /// Fraction of the track under a click.
    pub fn frac_at(&self, x: i32) -> f64 {
        if self.rect.w <= 0 {
            return 0.0;
        }
        ((x - self.rect.x) as f64 / self.rect.w as f64).clamp(0.0, 1.0)
    }
}

impl View for SeekBar {
    fn render(&mut self, cv: &mut Canvas, _ctx: &Ctx, _area: Rect) {
        if self.rect.w <= 0 {
            return;
        }
        art::draw_flat(cv, self.rect, &PLAYING_RAMP);
        let wpx = self.progress_px();
        if wpx > 0 {
            let r = self.rect;
            cv.fill(
                Rect::new(r.x, r.y + BOX_INSET, wpx, r.h - 2 * BOX_INSET),
                ACCENT,
            );
        }
        cv.mark(self.rect);
    }

    fn hit(&self, at: (i32, i32), _area: Rect) -> Option<Hit> {
        let r = self.rect;
        (r.w > 0 && r.h > 0 && at.0 >= r.x && at.1 >= r.y && at.0 < r.x + r.w && at.1 < r.y + r.h)
            .then_some(Hit(self.id))
    }
}
