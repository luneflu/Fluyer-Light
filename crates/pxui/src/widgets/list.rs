// list: virtualized vertical list. Renders only the visible rows via a label
// callback (zero retained row widgets, O(visible) per frame even for 100k+
// tracks). Row plates + hit zones live here: flat = playing row, raised =
// active row.

use crate::font;
use crate::gfx::{Canvas, Rect};
use crate::theme::{
    ACCENT, ACTIVE_RAMP, FOREGROUND, LIST_PADDING_Y_NARROW, LIST_RAMP, LIST_TEXT, PLAYING_RAMP,
    TEXT_SCALE,
};
use crate::view::{Ctx, Hit, View};
use crate::widgets::art;

pub struct ListView {
    /// Total virtual row count.
    pub count: usize,
    /// A click on visible row `i` returns `Hit(id_base + i)`.
    pub id_base: u64,
    pub pad_x: i32,
    pub pad_y: i32,
    pub gap: i32,
    /// Phones use `LIST_PADDING_Y_NARROW` for a shorter row.
    pub narrow: bool,
    pub scroll: i32, // scroll offset in px
    pub selected: Option<usize>,
    /// Row of the track the player is on: reads raised, like the active row.
    pub playing: Option<usize>,
}

impl ListView {
    pub fn new(id_base: u64, pad_x: i32, pad_y: i32, gap: i32) -> Self {
        Self {
            count: 0,
            id_base,
            pad_x,
            pad_y,
            gap,
            narrow: false,
            scroll: 0,
            selected: None,
            playing: None,
        }
    }

    /// Fixed row height: one text line + vertical padding.
    pub fn row_h(&self) -> i32 {
        let pad = if self.narrow { LIST_PADDING_Y_NARROW } else { self.pad_y };
        font::LINE_HEIGHT * TEXT_SCALE + 2 * pad
    }

    pub fn stride(&self) -> i32 {
        self.row_h() + self.gap
    }

    /// Rows that fit a viewport of `h` design px, minus the top inset.
    pub fn visible(&self, h: i32) -> usize {
        ((h - self.pad_y) / self.stride().max(1)).max(0) as usize
    }

    fn inner_x(&self, area: Rect) -> i32 {
        area.x + self.pad_x
    }

    fn row_width(&self, area: Rect) -> i32 {
        (area.w - 2 * self.pad_x).max(0)
    }

    fn row(&self, i: usize, scroll: i32, area: Rect) -> Rect {
        Rect::new(
            self.inner_x(area),
            area.y + self.pad_y + i as i32 * self.stride() - scroll,
            self.row_width(area),
            self.row_h(),
        )
    }

    /// Paint only the rows intersecting `area`, pulling each label on demand.
    pub fn render_with<'a>(
        &self,
        cv: &mut Canvas,
        area: Rect,
        mut label: impl FnMut(usize) -> &'a str,
    ) {
        // Rows scrolled past the top must not paint into the search field.
        let prev = cv.clip();
        cv.set_clip(area);
        let stride = self.stride().max(1);
        let first = (self.scroll / stride).max(0) as usize;
        for i in first..self.count {
            let r = self.row(i, self.scroll, area);
            if r.y >= area.y + area.h {
                break;
            }
            art::draw_flat(cv, r, &LIST_RAMP);
            let fg = if self.selected == Some(i) {
                art::draw_raised(cv, r, &ACTIVE_RAMP);
                FOREGROUND
            } else if self.playing == Some(i) {
                art::draw_flat(cv, r, &PLAYING_RAMP);
                ACCENT
            } else {
                LIST_TEXT
            };
            let text_w = (r.w - 2 * self.pad_x).max(0);
            let shown = font::fit_text(label(i), text_w, TEXT_SCALE);
            let ink = font::ink_bounds(&shown, TEXT_SCALE);
            let cap = font::ink_bounds("H", TEXT_SCALE);
            let tx = r.x + (r.w - ink.w) / 2 - ink.x;
            let ty = r.y + (r.h - cap.h) / 2 - cap.y;
            font::draw(cv, &shown, tx, ty, TEXT_SCALE, fg);
        }
        cv.set_clip(prev);
    }
}

impl View for ListView {
    fn render(&mut self, cv: &mut Canvas, _ctx: &Ctx, area: Rect) {
        self.render_with(cv, area, |_| "");
    }

    fn hit(&self, at: (i32, i32), area: Rect) -> Option<Hit> {
        if !area.contains(at.0, at.1)
            || at.0 < self.inner_x(area)
            || at.0 >= self.inner_x(area) + self.row_width(area)
        {
            return None;
        }
        let dy = at.1 - area.y - self.pad_y + self.scroll;
        if dy < 0 {
            return None;
        }
        let stride = self.stride();
        let i = (dy / stride) as usize;
        if i >= self.count || dy % stride >= self.row_h() {
            return None;
        }
        Some(Hit(self.id_base + i as u64))
    }

    fn measure(&self, _max_w: i32) -> (i32, i32) {
        (0, self.count as i32 * self.stride())
    }
}
