// text: direct-data text node. Owns its string; glyphs come from the baked
// atlas. Solid ink or the pre-baked bevel wood sprite: replace `Text::wood` to
// switch styles. With a max width it ellipsises ("..") into a cached copy, so
// only a relabel or a resize re-measures.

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
    /// 0 = no limit.
    max_w: i32,
    /// What actually gets drawn (`text`, ellipsised when `max_w` bites).
    shown: String,
}

impl Text {
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        Self {
            shown: text.clone(),
            text,
            scale: crate::theme::TEXT_SCALE,
            fg: theme::FOREGROUND,
            wood: true,
            max_w: 0,
        }
    }

    /// Idempotent relabel; no allocation when the text is unchanged.
    pub fn set(&mut self, text: &str) {
        if self.text != text {
            self.text = text.to_string();
            self.fit();
        }
    }

    fn fit(&mut self) {
        self.shown = if self.max_w > 0 {
            font::fit_text(&self.text, self.max_w, self.scale)
        } else {
            self.text.clone()
        };
    }
}

impl View for Text {
    fn render(&mut self, cv: &mut Canvas, _ctx: &Ctx, area: Rect) {
        // Centre horizontally by string ink, vertically by cap height so
        // descenders (g/j/p/q/y) never shift the baseline.
        let ink = font::ink_bounds(&self.shown, self.scale);
        let cap = font::ink_bounds("H", self.scale);
        let tx = area.x + (area.w - ink.w) / 2 - ink.x;
        let ty = area.y + (area.h - cap.h) / 2 - cap.y;
        if self.wood {
            font::draw_wood(cv, &self.shown, tx, ty, self.scale);
        } else {
            font::draw(cv, &self.shown, tx, ty, self.scale, self.fg);
        }
    }

    fn measure(&self, _max_w: i32) -> (i32, i32) {
        (font::text_width(&self.text, self.scale), font::LINE_HEIGHT * self.scale)
    }

    fn set_fg(&mut self, fg: Color) {
        self.fg = fg;
    }

    fn set_max_width(&mut self, w: i32) {
        if w != self.max_w {
            self.max_w = w;
            self.fit();
        }
    }
}
