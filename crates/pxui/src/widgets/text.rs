// text: direct-data text node. Owns its string; glyphs come from the baked
// atlas (measuring is cheap, so nothing is cached). Solid ink or the
// pre-baked bevel wood sprite: replace `Text::wood` to switch styles.

use crate::gfx::{Canvas, Color, Rect};
use crate::view::{Ctx, View};
use crate::{font, theme};

#[derive(Clone)]
pub struct Text {
    pub text: String,
    pub scale: i32,
    /// Solid ink (used when `wood` is false).
    pub fg: Color,
    /// true: pre-baked bevel sprite (already-coloured).
    pub wood: bool,
}

impl Text {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into(), scale: theme::SCALE, fg: theme::FOREGROUND, wood: true }
    }

    /// Idempotent relabel; no allocation when the text is unchanged.
    pub fn set(&mut self, text: &str) {
        if self.text != text {
            self.text = text.to_string();
        }
    }
}

impl View for Text {
    fn render(&mut self, cv: &mut Canvas, _ctx: &Ctx, area: Rect) {
        // Centre by ink, not by line metrics (side bearings lie).
        let ink = font::ink_bounds(&self.text, self.scale);
        let tx = area.x + (area.w - ink.w) / 2 - ink.x;
        let ty = area.y + (area.h - ink.h) / 2 - ink.y;
        if self.wood {
            font::draw_wood(cv, &self.text, tx, ty, self.scale);
        } else {
            font::draw(cv, &self.text, tx, ty, self.scale, self.fg);
        }
    }

    fn measure(&self, _max_w: i32) -> (i32, i32) {
        (font::text_width(&self.text, self.scale), font::LINE_HEIGHT * self.scale)
    }

    fn set_fg(&mut self, fg: Color) {
        self.fg = fg;
    }
}
