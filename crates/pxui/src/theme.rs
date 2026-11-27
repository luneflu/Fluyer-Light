// theme: palette + metrics. The only place raw colours and sizes live.
//
// Naming: colours are spelled out (CANVAS_BACKGROUND, not BG), lengths carry
// their unit word (SEEK_HEIGHT, BAR_PADDING). SCALE is the presenter upscale.

use crate::gfx::{ramp, rgb, Color};

/// Canvas clear colour, painted behind every widget.
pub const CANVAS_BACKGROUND: Color = rgb(0xF5, 0xD6, 0xB3);
/// Icons and the active row's text.
pub const FOREGROUND: Color = rgb(0xF5, 0xD6, 0xB3);
/// Control bar strip: same as the canvas, the bar reads as plates on it.
pub const BAR_BACKGROUND: Color = CANVAS_BACKGROUND;
/// Seek progress fill and the now-playing text.
pub const ACCENT: Color = rgb(0xE8, 0x9F, 0x27);
/// Inactive list row text.
pub const LIST_TEXT: Color = rgb(0xB4, 0x80, 0x48);

// Search input (`widgets/input.rs`). Well is `LIST_RAMP` in both states; only
// ink and the focus ring change.
/// Muted mid-brown placeholder ("Search...").
pub const INPUT_PLACEHOLDER: Color = rgb(0x8F, 0x4B, 0x21);
/// Typed text: the darkest espresso stop.
pub const INPUT_TEXT: Color = rgb(0x27, 0x11, 0x05);
/// Focus ring + block cursor.
pub const INPUT_BORDER_FOCUS: Color = rgb(0x6C, 0x32, 0x0F);
pub const INPUT_CURSOR: Color = INPUT_BORDER_FOCUS;
pub const INPUT_HEIGHT: i32 = 24;
/// Gap between the field well and its slot edges.
pub const INPUT_MARGIN: i32 = 4;
pub const INPUT_PADDING: i32 = 4;

// Palettes for the baked box art (`assets/box/*.png` are greyscale ramps).
// A sprite's own grey level picks the slot, so flat/raised keep their shading
// and inherit the colour scheme. Colours run dark -> light, one per stop.
// flat.png has no black, so the 0 stop is unused there (repeat the darkest).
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

/// Buffer upscale factor: everything draws at design px, the presenter
/// nearest-upscales the whole frame by this. One knob, no per-widget scaling.
pub const SCALE: i32 = 4;

pub const BAR_PADDING: i32 = 4;
pub const BAR_GAP: i32 = 4;
pub const SEEK_HEIGHT: i32 = 6;
/// Transport button box side: one box plate, 1 art px = 1 design px.
pub const BOX_PX: i32 = 16;
pub const TRANSPORT_SIZE: i32 = BOX_PX;
pub const BAR_HEIGHT: i32 = BAR_PADDING + SEEK_HEIGHT + BAR_GAP + TRANSPORT_SIZE + BAR_PADDING;

pub const LIST_PADDING_X: i32 = 4;
pub const LIST_PADDING_Y: i32 = 4;
pub const LIST_ROW_GAP: i32 = 4;
