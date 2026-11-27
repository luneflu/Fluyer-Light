// list: a retained vertical list. The children are the row views (one per
// track); the list positions, clips and scrolls them and answers hits with a
// row id, so row hit-testing needs no marker widgets. Row plates + hit zones
// live here: flat = playing row, raised = active row.

use crate::gfx::{Canvas, Rect};
use crate::theme::{ACCENT, ACTIVE_RAMP, FOREGROUND, LIST_RAMP, LIST_TEXT};
use crate::view::{Ctx, Hit, View};
use crate::widgets::art;

pub struct ListView {
    pub children: Vec<Box<dyn View>>,
    /// A click on visible row `i` returns `Hit(id_base + i)`.
    pub id_base: u64,
    pub pad_x: i32,
    pub pad_y: i32,
    pub gap: i32,
    pub scroll: i32, // scroll offset in px
    pub selected: Option<usize>,
    /// Row of the track the player is on: reads raised, like the active row.
    pub playing: Option<usize>,
}

impl ListView {
    pub fn new(id_base: u64, pad_x: i32, pad_y: i32, gap: i32) -> Self {
        Self {
            children: Vec::new(),
            id_base,
            pad_x,
            pad_y,
            gap,
            scroll: 0,
            selected: None,
            playing: None,
        }
    }

    pub fn set_children(&mut self, children: Vec<Box<dyn View>>) {
        self.children = children;
    }

    /// Row height, from the first row's measured height + vertical padding.
    pub fn row_h(&self) -> i32 {
        let (_, h) = self
            .children
            .first()
            .map(|c| c.measure(i32::MAX))
            .unwrap_or((0, 0));
        h + 2 * self.pad_y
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
}

impl View for ListView {
    fn render(&mut self, cv: &mut Canvas, ctx: &Ctx, area: Rect) {
        // Rows scrolled past the top must not paint into the search field.
        let prev = cv.clip();
        cv.set_clip(area);
        let stride = self.stride();
        let first = (self.scroll / stride).max(0) as usize;
        for i in first..self.children.len() {
            let r = self.row(i, self.scroll, area);
            if r.y >= area.y + area.h {
                break;
            }
            // Every row sits on a flat plate; active reads raised, the playing
            // row takes its own darker plate. Text follows the same states.
            art::draw_flat(cv, r, &LIST_RAMP);
            let fg = if self.selected == Some(i) {
                art::draw_raised(cv, r, &ACTIVE_RAMP);
                FOREGROUND
            } else if self.playing == Some(i) {
                art::draw_flat(cv, r, &crate::theme::PLAYING_RAMP);
                ACCENT
            } else {
                LIST_TEXT
            };
            if let Some(child) = self.children.get_mut(i) {
                child.set_fg(fg);
                child.set_max_width(r.w);
                child.render(cv, ctx, r);
            }
        }
        cv.set_clip(prev);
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
        if i >= self.children.len() || dy % stride >= self.row_h() {
            return None;
        }
        Some(Hit(self.id_base + i as u64))
    }

    fn measure(&self, _max_w: i32) -> (i32, i32) {
        (0, self.children.len() as i32 * self.stride())
    }
}
