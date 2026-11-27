// art: the baked box sprites, 9-sliced and recoloured through the theme ramp.
// flat = current playing row, raised = buttons + active row.

use crate::boxes;
use crate::gfx::{Canvas, Color, Rect};
// Art px == design px: the presenter upscales the whole frame.
const ART_SCALE: i32 = 1;

/// Corner/edge band kept fixed; the middle repeats.
pub const BOX_CAP: i32 = 5;

/// Draw `sprite` into `r` (9-slice, no bevel stretch), recoloured through `table`.
fn draw(c: &mut Canvas, sprite: &[u32], sw: i32, sh: i32, r: Rect, table: &[Color; 256]) {
    if r.w <= 0 || r.h <= 0 {
        return;
    }
    c.blit_9_ramped(sprite, sw, sh, BOX_CAP, (r.x, r.y), r.w, r.h, ART_SCALE, table);
}

/// Flat plate: list rows, now-playing plate, seek trough.
pub fn draw_flat(c: &mut Canvas, r: Rect, table: &[Color; 256]) {
    draw(c, &boxes::FLAT, boxes::FLAT_W, boxes::FLAT_H, r, table);
}

/// Raised plate: buttons and the active list row.
pub fn draw_raised(c: &mut Canvas, r: Rect, table: &[Color; 256]) {
    draw(c, &boxes::RAISED, boxes::RAISED_W, boxes::RAISED_H, r, table);
}
