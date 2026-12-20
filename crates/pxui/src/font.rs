// font: draws baked glyph atlases (src/font_atlas.rs) as integer-scaled pixel rects.
// Default atlas: assets/fonts/m3x6.ttf.
// Lyrics atlas: assets/fonts/m5x7.ttf.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::font_atlas::{
    DEFAULT_BITMAP, DEFAULT_GLYPHS, DEFAULT_SHADED, FIRST, LYRICS_BITMAP, LYRICS_GLYPHS,
};
use crate::gfx::{Canvas, Color, Rect};

/// Design-px width below which phone layout kicks in (smaller plates, stacked
/// control bar, stacked lyric page). Phones sit under this, tablets over it.
pub const NARROW_MAX_W: i32 = 160;

/// Design-px width below which the denser `m3x6` atlas is used instead of
/// `m5x7`: everything smaller than a tablet, so phone-landscape included.
pub const TEXT_MAX_W: i32 = 240;

static NARROW: AtomicBool = AtomicBool::new(true);
static TEXT_SMALL: AtomicBool = AtomicBool::new(true);

pub fn set_narrow(on: bool) {
    NARROW.store(on, Ordering::Relaxed);
}

/// Text density is a separate, wider breakpoint than layout.
pub fn set_text_small(on: bool) {
    TEXT_SMALL.store(on, Ordering::Relaxed);
}

/// True when the last `set_narrow` said this screen is narrow (phone).
pub fn is_narrow() -> bool {
    NARROW.load(Ordering::Relaxed)
}

/// True when glyphs should use the denser `m3x6` atlas (< tablet).
pub fn is_text_small() -> bool {
    TEXT_SMALL.load(Ordering::Relaxed)
}

fn glyph(c: char) -> &'static crate::font_atlas::Glyph {
    let idx = (c as u32).wrapping_sub(FIRST as u32) as usize;
    let set = if is_text_small() { &DEFAULT_GLYPHS[..] } else { &LYRICS_GLYPHS[..] };
    &set[idx.min(set.len() - 1)]
}

fn bitmap() -> &'static [u8] {
    if is_text_small() { &DEFAULT_BITMAP } else { &LYRICS_BITMAP }
}

fn shaded() -> &'static [u32] {
    if NARROW.load(Ordering::Relaxed) { &DEFAULT_SHADED } else { &crate::font_atlas::LYRICS_SHADED }
}

pub fn text_width(text: &str, scale: i32) -> i32 {
    text.chars().map(|c| glyph(c).adv as i32 * scale).sum()
}

pub const LINE_HEIGHT: i32 = crate::font_atlas::DEFAULT_ASCENT + crate::font_atlas::DEFAULT_DESCENT;

pub fn text_height(scale: i32) -> i32 {
    LINE_HEIGHT * scale
}

/// Ink bounds of `text` relative to the draw origin (ascender line).
/// Line metrics lie (descent + side bearings); centring needs real ink.
pub fn ink_bounds(text: &str, scale: i32) -> Rect {
    let mut pen = 0;
    let (mut x0, mut y0) = (i32::MAX, i32::MAX);
    let (mut x1, mut y1) = (i32::MIN, i32::MIN);
    for c in text.chars() {
        let g = glyph(c);
        let (gw, gh) = (g.w as i32 * scale, g.h as i32 * scale);
        if gw > 0 && gh > 0 {
            x0 = x0.min(pen + g.x0 as i32 * scale);
            y0 = y0.min(g.y0 as i32 * scale);
            x1 = x1.max(pen + (g.x0 as i32 * scale + gw));
            y1 = y1.max(g.y0 as i32 * scale + gh);
        }
        pen += g.adv as i32 * scale;
    }
    if x0 == i32::MAX {
        return Rect::default();
    }
    Rect::new(x0, y0, x1 - x0, y1 - y0)
}

/// `y` is the ascender line (top of the line box), not the glyph top.
/// Wood text: pre-baked bevel sprites (mask grown by one pixel, ring coloured by
/// which side of the glyph it sits on). No runtime shading, no atlas maths.
pub fn draw_wood(canvas: &mut Canvas, text: &str, x: i32, y: i32, scale: i32) {
    let mut pen = x;
    for c in text.chars() {
        let g = glyph(c);
        if g.sw > 0 {
            let (sw, sh) = (g.sw as i32, g.sh as i32);
            let sprite = &shaded()[g.soff as usize..(g.soff as usize + (sw * sh) as usize)];
            canvas.blit_masked(
                sprite,
                sw,
                sh,
                (
                    pen + (g.x0 as i32 - g.pad_l as i32) * scale,
                    y + (g.y0 as i32 - g.pad_t as i32) * scale,
                ),
                scale,
            );
        }
        pen += g.adv as i32 * scale;
    }
}

pub fn draw(canvas: &mut Canvas, text: &str, x: i32, y: i32, scale: i32, color: Color) {
    let mut pen = x;
    for c in text.chars() {
        let g = glyph(c);
        let (gw, gh) = (g.w as i32, g.h as i32);
        for row in 0..gh {
            for col in 0..gw {
                let bit = bitmap()[(g.off as usize) + (row * gw + col) as usize];
                if bit == 0 {
                    continue;
                }
                canvas.fill(
                    Rect::new(
                        pen + (g.x0 as i32 + col) * scale,
                        y + (g.y0 as i32 + row) * scale,
                        scale,
                        scale,
                    ),
                    color,
                );
            }
        }
        pen += g.adv as i32 * scale;
    }
}

/// Longest prefix of `text` that fits `room`, ellipsised with "..".
pub fn fit_text(text: &str, room: i32, scale: i32) -> String {
    if text_width(text, scale) <= room {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let mut probe = out.clone();
        probe.push(ch);
        probe.push_str("..");
        if text_width(&probe, scale) > room {
            break;
        }
        out.push(ch);
    }
    out.push_str("..");
    out
}

/// Dedicated font module for lyrics: `m5x7` normally, `m3x6` below tablet
/// width (smaller glyphs, same line box).
pub mod lyrics {
    use super::*;

    pub const LINE_HEIGHT: i32 =
        crate::font_atlas::LYRICS_ASCENT + crate::font_atlas::LYRICS_DESCENT;

    fn glyph(c: char) -> &'static crate::font_atlas::Glyph {
        let idx = (c as u32).wrapping_sub(FIRST as u32) as usize;
        let set = if is_text_small() { &DEFAULT_GLYPHS[..] } else { &LYRICS_GLYPHS[..] };
        &set[idx.min(set.len() - 1)]
    }

    fn bitmap() -> &'static [u8] {
        if is_text_small() { &DEFAULT_BITMAP } else { &LYRICS_BITMAP }
    }

    pub fn text_width(text: &str, scale: i32) -> i32 {
        text.chars().map(|c| glyph(c).adv as i32 * scale).sum()
    }

    pub fn text_height(scale: i32) -> i32 {
        LINE_HEIGHT * scale
    }

    pub fn ink_bounds(text: &str, scale: i32) -> Rect {
        let mut pen = 0;
        let (mut x0, mut y0) = (i32::MAX, i32::MAX);
        let (mut x1, mut y1) = (i32::MIN, i32::MIN);
        for c in text.chars() {
            let g = glyph(c);
            let (gw, gh) = (g.w as i32 * scale, g.h as i32 * scale);
            if gw > 0 && gh > 0 {
                x0 = x0.min(pen + g.x0 as i32 * scale);
                y0 = y0.min(g.y0 as i32 * scale);
                x1 = x1.max(pen + (g.x0 as i32 * scale + gw));
                y1 = y1.max(g.y0 as i32 * scale + gh);
            }
            pen += g.adv as i32 * scale;
        }
        if x0 == i32::MAX {
            return Rect::default();
        }
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }

    pub fn draw(canvas: &mut Canvas, text: &str, x: i32, y: i32, scale: i32, color: Color) {
        let mut pen = x;
        for c in text.chars() {
            let g = glyph(c);
            let (gw, gh) = (g.w as i32, g.h as i32);
            for row in 0..gh {
                for col in 0..gw {
                    let bit = bitmap()[(g.off as usize) + (row * gw + col) as usize];
                    if bit == 0 {
                        continue;
                    }
                    canvas.fill(
                        Rect::new(
                            pen + (g.x0 as i32 + col) * scale,
                            y + (g.y0 as i32 + row) * scale,
                            scale,
                            scale,
                        ),
                        color,
                    );
                }
            }
            pen += g.adv as i32 * scale;
        }
    }
}
