// art: the baked box sprites, 9-sliced and recoloured through the theme ramp.
// flat = current playing row, raised = buttons + active row.

use crate::boxes;
use crate::gfx::{Canvas, Color, Rect};
use crate::theme::ART_SCALE;

/// Draw `sprite` into `r` (9-slice, no bevel stretch), recoloured through `table`.
fn draw(c: &mut Canvas, sprite: &[u32], sw: i32, sh: i32, r: Rect, table: &[Color; 256]) {
    if r.w <= 0 || r.h <= 0 {
        return;
    }
    c.blit_9_ramped(sprite, sw, sh, crate::theme::BOX_CAP, (r.x, r.y), r.w, r.h, ART_SCALE, table);
}

/// Flat plate: list rows, now-playing plate, seek trough.
pub fn draw_flat(c: &mut Canvas, r: Rect, table: &[Color; 256]) {
    draw(c, &boxes::FLAT, boxes::FLAT_W, boxes::FLAT_H, r, table);
}

/// Raised plate: buttons and the active list row.
pub fn draw_raised(c: &mut Canvas, r: Rect, table: &[Color; 256]) {
    draw(c, &boxes::RAISED, boxes::RAISED_W, boxes::RAISED_H, r, table);
}

/// Transport icons as `Sprite`s: the binary never names a generated module or
/// hardcodes an icon size.
pub mod icons {
    use crate::icons as baked;
    use crate::widgets::image::Sprite;

    pub const FOLDER: Sprite =
        Sprite { px: &baked::FOLDER, w: baked::FOLDER_W, h: baked::FOLDER_H };
    pub const PREV: Sprite =
        Sprite { px: &baked::PREVIOUS, w: baked::PREVIOUS_W, h: baked::PREVIOUS_H };
    pub const PLAY: Sprite = Sprite { px: &baked::PLAY, w: baked::PLAY_W, h: baked::PLAY_H };
    pub const PAUSE: Sprite = Sprite { px: &baked::PAUSE, w: baked::PAUSE_W, h: baked::PAUSE_H };
    pub const NEXT: Sprite = Sprite { px: &baked::NEXT, w: baked::NEXT_W, h: baked::NEXT_H };
}
