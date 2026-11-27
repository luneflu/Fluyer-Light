// theme: palette + metrics. The only place raw colours and sizes live.
//
// Naming: colours are spelled out (CANVAS_BACKGROUND, not BG), lengths carry
// their unit word (SEEK_HEIGHT, BAR_PADDING), `*_SCALE` multiplies something baked.

use crate::boxes;
use crate::gfx::{grey, ramp, Color};

/// Canvas clear colour, painted behind every widget.
pub const CANVAS_BACKGROUND: Color = grey(0x18);
/// Track name text and the seek progress fill.
pub const FOREGROUND: Color = grey(0xF0);
/// Control bar strip.
pub const BAR_BACKGROUND: Color = grey(0x1C);
/// Seek trough behind the progress fill.
pub const SEEK_TRACK_BACKGROUND: Color = grey(0x30);

// Palette for the baked box art (`assets/box/*.png` are grayscale ramps).
// One 5-stop ramp recolours both boxes: the sprite's own grey level picks the
// slot, so flat/raised keep their shading but inherit this palette.
/// Grey levels present in the baked boxes (raised uses all five).
pub const BOX_STOPS: [u8; 5] = [0, 40, 110, 180, 255];
/// Colour per stop: shadow, dark, base, light, highlight. Edit these to reskin.
pub const BOX_COLORS: [Color; 5] = [
    0xFF1E_1207,
    0xFF3B_2410,
    0xFF6C_3F1C,
    0xFFA0_652F,
    0xFFE4_9C6F,
];
/// 256-entry grey -> colour lookup, built at compile time from the stops above.
pub const BOX_RAMP: [Color; 256] = ramp(BOX_STOPS, BOX_COLORS);

/// Font atlas px -> device px. Text em = `font_atlas::SIZE * TEXT_SCALE`.
pub const TEXT_SCALE: i32 = 1;
/// Sprite art px -> device px (box plates 16 px).
pub const SPRITE_SCALE: i32 = 3;
/// Icon art px -> device px (8 px icon masks).
pub const ICON_SCALE: i32 = 4;

pub const BAR_PADDING: i32 = 8;
pub const BAR_GAP: i32 = 8;
pub const SEEK_HEIGHT: i32 = 8 * TEXT_SCALE;
/// Transport button box side: one box plate at `SPRITE_SCALE`.
pub const TRANSPORT_SIZE: i32 = boxes::FLAT_W * SPRITE_SCALE;
pub const BAR_HEIGHT: i32 = BAR_PADDING + SEEK_HEIGHT + BAR_GAP + TRANSPORT_SIZE + BAR_PADDING;

pub const LIST_PADDING_X: i32 = 24;
pub const LIST_PADDING_Y: i32 = 0;
pub const LIST_ROW_GAP: i32 = 24;
