// theme: the whole look — palette, ramps, scale and every metric. The only
// place raw colours and sizes live; widgets read, never hardcode.
//
// Sections: palette -> ramps -> scale -> box -> bar -> list -> input -> button.
// Naming: colours are spelled out (CANVAS_BACKGROUND, not BG); each length carries
// its unit word (`*_HEIGHT`, `*_PADDING`, `*_GAP`, `*_MARGIN`, `*_INSET`).

use crate::gfx::{ramp, rgb, Color};

// -------------------------------------------------------------------- palette

/// Canvas clear colour, painted behind every widget (top -> bottom Bayer dither).
pub const CANVAS_BACKGROUND: Color = rgb(0xF5, 0xD6, 0xB3);
pub const CANVAS_BACKGROUND_BOTTOM: Color = rgb(0xED, 0xCC, 0xA8);
/// Icons and the active row's text.
pub const FOREGROUND: Color = rgb(0xF5, 0xD6, 0xB3);
/// Control bar strip: same as the canvas, the bar reads as plates on it.
pub const BAR_BACKGROUND: Color = CANVAS_BACKGROUND;
/// Seek progress fill and the now-playing text.
pub const ACCENT: Color = rgb(0xE8, 0x9F, 0x27);
/// Inactive list row text.
pub const LIST_TEXT: Color = rgb(0xB4, 0x80, 0x48);
/// Search placeholder ("Search..."): secondary to the rows.
pub const INPUT_PLACEHOLDER: Color = rgb(0x8F, 0x4B, 0x21);
/// Typed search text: the darkest espresso stop.
pub const INPUT_TEXT: Color = rgb(0x27, 0x11, 0x05);
/// Search focus ring + caret.
pub const INPUT_BORDER_FOCUS: Color = rgb(0x6C, 0x32, 0x0F);
pub const INPUT_CURSOR: Color = INPUT_BORDER_FOCUS;

// ---------------------------------------------------------------------- ramps
//
// The baked box art (`assets/box/*.png`) is greyscale; a sprite's own grey level
// picks the slot, so flat/raised keep their shading and inherit the colours.
// Colours run dark -> light, one per stop. flat.png has no black, so its 0 stop
// is unused there (repeat the darkest colour).

const FLAT_STOPS: [u8; 5] = [0, 40, 110, 180, 255];
const RAISED_STOPS: [u8; 5] = [0, 40, 110, 180, 255];

/// Inactive list row plate: 271105 -> F7D0A7 family.
pub const LIST_RAMP: [Color; 256] = ramp(
    FLAT_STOPS,
    [
        rgb(0xB4, 0x80, 0x48),
        rgb(0xB4, 0x80, 0x48),
        rgb(0xDB, 0xB0, 0x83),
        rgb(0xE8, 0xC1, 0x96),
        rgb(0xF7, 0xD0, 0xA7),
    ],
);

/// Active list row + controls: 6C320F -> C17748 family.
pub const ACTIVE_RAMP: [Color; 256] = ramp(
    RAISED_STOPS,
    [
        rgb(0x6C, 0x32, 0x0F),
        rgb(0x6C, 0x32, 0x0F),
        rgb(0x8F, 0x4B, 0x21),
        rgb(0x9D, 0x56, 0x2A),
        rgb(0xC1, 0x77, 0x48),
    ],
);

/// Now-playing plate + seek trough: 271105 -> 5F3119 family.
pub const PLAYING_RAMP: [Color; 256] = ramp(
    FLAT_STOPS,
    [
        rgb(0x27, 0x11, 0x05),
        rgb(0x27, 0x11, 0x05),
        rgb(0x41, 0x20, 0x0E),
        rgb(0x50, 0x28, 0x13),
        rgb(0x5F, 0x31, 0x19),
    ],
);

// ---------------------------------------------------------------------- scale

/// Buffer upscale factor: everything draws at design px, the presenter
/// nearest-upscales the whole frame by this. One knob, no per-widget scaling.
pub const SCALE: i32 = 4;
/// Font atlas px -> design px (atlas baked at 16). Zoom lives in `SCALE`.
pub const TEXT_SCALE: i32 = 1;
/// Baked art px -> design px. Same story: the presenter zooms.
pub const ART_SCALE: i32 = 1;
/// Background Bayer dither cell size in design px (`1` = `SCALE` physical px).
pub const DITHER_SCALE: i32 = 1;
/// Hairline: focus rings, carets, separators.
pub const BORDER_W: i32 = 1;

// ------------------------------------------------------------------------ box

/// Box plate edge in art px (16 px sprite, 5 px corners).
pub const BOX_PX: i32 = 16;
/// Corner/edge band of the 9-slice that stays fixed.
pub const BOX_CAP: i32 = 5;

// ------------------------------------------------------------------------ bar

/// Bar inset from every edge.
pub const BAR_PADDING: i32 = 4;
/// Between controls and between bar rows.
pub const BAR_GAP: i32 = 4;
pub const SEEK_HEIGHT: i32 = 6;
/// Seek fill inset inside the trough bevel.
pub const SEEK_INSET: i32 = 2;
/// Transport button box side: one plate.
pub const TRANSPORT_SIZE: i32 = BOX_PX;
pub const BAR_HEIGHT: i32 =
    BAR_PADDING + SEEK_HEIGHT + BAR_GAP + TRANSPORT_SIZE + BAR_PADDING;
/// Smaller plate on phones: the same 8 px icon art leaves more bevel margin
/// and the list keeps its rows.
pub const TRANSPORT_SIZE_NARROW: i32 = 14;
/// Height of the now-playing title plate when the bar stacks it (phones).
pub const NAME_HEIGHT: i32 = TRANSPORT_SIZE_NARROW;
/// Stacked bar: seek, title plate row, transport row.
pub const BAR_HEIGHT_STACKED: i32 = BAR_PADDING
    + SEEK_HEIGHT
    + BAR_GAP
    + NAME_HEIGHT
    + BAR_GAP
    + TRANSPORT_SIZE_NARROW
    + BAR_PADDING;

// ----------------------------------------------------------------------- list

/// Row inset from the list edges (left/right).
pub const LIST_PADDING_X: i32 = 4;
/// List inset top/bottom; also the row plate's vertical breathing room.
pub const LIST_PADDING_Y: i32 = 4;
/// Tighter row padding on phones: more tracks per screen.
pub const LIST_PADDING_Y_NARROW: i32 = 2;
/// Between rows.
pub const LIST_ROW_GAP: i32 = 4;

// ---------------------------------------------------------------------- input

/// Slot height (the well is this minus `2 * INPUT_MARGIN`).
pub const INPUT_HEIGHT: i32 = 24;
/// Gap between the field well and its slot edges.
pub const INPUT_MARGIN: i32 = 4;
/// Text inset inside the well.
pub const INPUT_PADDING: i32 = 4;
/// Caret width and its vertical inset inside the well.
pub const INPUT_CURSOR_W: i32 = 1;
pub const INPUT_CURSOR_INSET: i32 = 3;
/// Caret blink phase, seconds. Solid on the first focused frame.
pub const INPUT_BLINK: f32 = 0.35;

// --------------------------------------------------------------------- button

/// Icon inset inside the plate, so the bevel stays visible.
pub const BUTTON_PAD: i32 = 2;

// ---------------------------------------------------------------------- cover

/// Cover art palette (ukiyo-e woodblock pigments anchored to UI theme),
/// Bayer dither strength, tone boost, and lyric-page layout metrics.
pub const COVER_PALETTE: [[u8; 3]; 16] = [
    [0x27, 0x11, 0x05], // sumi espresso (INPUT_TEXT)
    [0x41, 0x20, 0x0E], // dark umber (PLAYING_RAMP)
    [0x6C, 0x32, 0x0F], // roasted sienna (ACTIVE_RAMP)
    [0x8F, 0x4B, 0x21], // burnt ochre
    [0xB4, 0x80, 0x48], // raw sienna (LIST_TEXT)
    [0xE8, 0x9F, 0x27], // gold ochre (ACCENT)
    [0xF5, 0xD6, 0xB3], // washi cream (CANVAS_BACKGROUND)
    [0xFA, 0xEB, 0xD7], // bright washi
    [0x1E, 0x2F, 0x44], // deep aizome indigo
    [0x35, 0x52, 0x73], // prussian blue
    [0x6B, 0x8E, 0xA4], // mist blue
    [0x8E, 0x29, 0x1E], // dark beni crimson
    [0xC6, 0x43, 0x2B], // shu vermilion
    [0x2E, 0x47, 0x32], // pine green
    [0x5D, 0x77, 0x51], // moss green
    [0x7A, 0x72, 0x67], // warm stone grey
];
pub const COVER_DITHER: f32 = 14.0;
pub const COVER_SATURATION: f32 = 1.18;
pub const COVER_CONTRAST: f32 = 1.12;
pub const COVER_INSET: i32 = SEEK_INSET;
pub const COVER_SIZE_NUM: i32 = 3;
pub const COVER_SIZE_DEN: i32 = 4;
pub const LYRIC_PADDING: i32 = BAR_PADDING;
pub const LYRIC_GAP: i32 = BAR_GAP * 2;
/// Clear space between the wrapped lines of one lyric.
pub const LYRIC_WRAP_GAP: i32 = 6;
/// Same, on phones where the glyphs are dense.
pub const LYRIC_WRAP_GAP_TIGHT: i32 = 4;
/// Extra gap after a whole lyric block, so blocks stay distinct.
pub const LYRIC_LINE_GAP_WIDE: i32 = 6;
