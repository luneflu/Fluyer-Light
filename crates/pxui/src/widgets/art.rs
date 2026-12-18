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

    // Narrow (phone) variants: same shapes redrawn on a 6x6 grid so the dots
    // stay legible inside a 12 px button face.
    pub const FOLDER_SMALL: Sprite =
        Sprite { px: &baked::FOLDER_SMALL, w: baked::FOLDER_SMALL_W, h: baked::FOLDER_SMALL_H };
    pub const PREV_SMALL: Sprite =
        Sprite { px: &baked::PREVIOUS_SMALL, w: baked::PREVIOUS_SMALL_W, h: baked::PREVIOUS_SMALL_H };
    pub const PLAY_SMALL: Sprite =
        Sprite { px: &baked::PLAY_SMALL, w: baked::PLAY_SMALL_W, h: baked::PLAY_SMALL_H };
    pub const PAUSE_SMALL: Sprite =
        Sprite { px: &baked::PAUSE_SMALL, w: baked::PAUSE_SMALL_W, h: baked::PAUSE_SMALL_H };
    pub const NEXT_SMALL: Sprite =
        Sprite { px: &baked::NEXT_SMALL, w: baked::NEXT_SMALL_W, h: baked::NEXT_SMALL_H };

    /// Pick the sprite matching the current text density (wide vs narrow).
    fn pick(wide: Sprite, small: Sprite) -> Sprite {
        if crate::font::is_narrow() { small } else { wide }
    }

    pub fn folder() -> Sprite { pick(FOLDER, FOLDER_SMALL) }
    pub fn prev() -> Sprite { pick(PREV, PREV_SMALL) }
    pub fn play() -> Sprite { pick(PLAY, PLAY_SMALL) }
    pub fn pause() -> Sprite { pick(PAUSE, PAUSE_SMALL) }
    pub fn next() -> Sprite { pick(NEXT, NEXT_SMALL) }
}
