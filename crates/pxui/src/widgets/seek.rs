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

/// Progress fill sits inside the plate's bevel. Both `progress_px` and `frac_at`
/// work on this inner track, so the drawn fill and the click position agree.
const BOX_INSET: i32 = 1;

impl SeekBar {
    /// Track inside the bevel: the only rect progress maths may use.
    pub fn inner(&self) -> Rect {
        let i = BOX_INSET.min(self.rect.w / 2).min(self.rect.h / 2).max(0);
        Rect::new(
            self.rect.x + i,
            self.rect.y + i,
            (self.rect.w - 2 * i).max(0),
            (self.rect.h - 2 * i).max(0),
        )
    }

    pub fn progress_px(&self) -> i32 {
        let inner = self.inner();
        if self.len <= 0.0 || inner.w <= 0 {
            return 0;
        }
        ((self.pos / self.len).clamp(0.0, 1.0) * inner.w as f64) as i32
    }

    /// Fraction of the track under a click, measured on the inner track.
    pub fn frac_at(&self, x: i32) -> f64 {
        let inner = self.inner();
        if inner.w <= 0 {
            return 0.0;
        }
        ((x - inner.x) as f64 / inner.w as f64).clamp(0.0, 1.0)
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
            let inner = self.inner();
            cv.fill(Rect::new(inner.x, inner.y, wpx, inner.h), ACCENT);
        }
        cv.mark(self.rect);
    }

    fn hit(&self, at: (i32, i32), _area: Rect) -> Option<Hit> {
        let r = self.rect;
        (r.w > 0 && r.h > 0 && at.0 >= r.x && at.1 >= r.y && at.0 < r.x + r.w && at.1 < r.y + r.h)
            .then_some(Hit(self.id))
    }
}
