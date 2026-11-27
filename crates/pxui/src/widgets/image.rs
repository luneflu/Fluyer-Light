// image: a baked sprite drawn in one flat colour. Owns nothing but a slice
// reference, so any number of Images share the same baked art.

use crate::gfx::{Canvas, Color, Rect};
use crate::view::{Ctx, View};

/// A baked mask sprite: `[u32; w*h]`, 0 = transparent, any other value = drawn.
#[derive(Clone, Copy)]
pub struct Sprite {
    pub px: &'static [u32],
    pub w: i32,
    pub h: i32,
}

#[derive(Clone, Copy)]
pub struct Image {
    pub sprite: Sprite,
    /// Colour every non-transparent pixel is drawn in.
    pub fg: Color,
    /// Integer scale: one art px = `scale` device px.
    pub scale: i32,
}

impl Image {
    pub fn new(sprite: Sprite, fg: Color, scale: i32) -> Self {
        Self { sprite, fg, scale }
    }
}

impl View for Image {
    fn render(&mut self, cv: &mut Canvas, _ctx: &Ctx, area: Rect) {
        let (w, h) = (self.sprite.w * self.scale, self.sprite.h * self.scale);
        cv.blit_masked_tint(
            self.sprite.px,
            self.sprite.w,
            self.sprite.h,
            (area.x + (area.w - w) / 2, area.y + (area.h - h) / 2),
            self.scale,
            self.fg,
        );
    }

    fn measure(&self, _max_w: i32) -> (i32, i32) {
        (self.sprite.w * self.scale, self.sprite.h * self.scale)
    }
}
