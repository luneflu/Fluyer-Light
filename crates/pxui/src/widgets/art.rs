// art: the baked box sprites, 9-sliced and recoloured through the theme ramp.
// flat = current playing row, raised = buttons + active row.

use crate::boxes;
use crate::gfx::{Canvas, Rect};
use crate::theme::{BOX_RAMP, SPRITE_SCALE};

/// Corner/edge band kept fixed; the middle repeats.
pub const BOX_CAP: i32 = 5;

/// Draw `sprite` into `r` (9-slice, no bevel stretch), recoloured by the palette.
fn draw(c: &mut Canvas, sprite: &[u32], sw: i32, sh: i32, r: Rect) {
    if r.w <= 0 || r.h <= 0 {
        return;
    }
    c.blit_9_ramped(
        sprite,
        sw,
        sh,
        BOX_CAP,
        (r.x, r.y),
        r.w,
        r.h,
        SPRITE_SCALE,
        &BOX_RAMP,
    );
}

/// Flat plate: the current playing row.
pub fn draw_flat(c: &mut Canvas, r: Rect) {
    draw(c, &boxes::FLAT, boxes::FLAT_W, boxes::FLAT_H, r);
}

/// Raised plate: buttons and the active list row.
pub fn draw_raised(c: &mut Canvas, r: Rect) {
    draw(c, &boxes::RAISED, boxes::RAISED_W, boxes::RAISED_H, r);
}
