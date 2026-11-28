// gfx: a fixed 32-bit colour canvas over the platform surface. No allocator, no traits.
// Colours are packed 0xAARRGGBB and stored BGRA, so the bytes match every backend
// (Windows DIB32 and IOSurface 'BGRA') without a conversion pass.

/// Packed colour. 0 is fully transparent and is skipped by `fill`/blits.
pub type Color = u32;

pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
    0xFF00_0000 | ((r as u32) << 16) | ((g as u32) << 8) | b as u32
}

/// Opaque grey, for the chrome that stays monochrome.
pub const fn grey(v: u8) -> Color {
    rgb(v, v, v)
}

/// Linear mix of two colours; `t` is 0..=65535.
const fn mix(a: Color, b: Color, t: u32) -> Color {
    let t = t as i64;
    let mut out = 0u32;
    let mut sh = 0u32;
    while sh < 32 {
        let x = ((a >> sh) & 0xFF) as i64;
        let y = ((b >> sh) & 0xFF) as i64;
        out |= (((x + (y - x) * t / 65535) as u32) & 0xFF) << sh;
        sh += 8;
    }
    out
}

/// Build a 256-entry grey -> colour lookup from ascending stops.
/// Grayscale art is recoloured through this: one bake, any palette.
pub const fn ramp(stops: [u8; 5], colors: [Color; 5]) -> [Color; 256] {
    let mut table = [0u32; 256];
    let mut v = 0usize;
    while v < 256 {
        let mut i = 0usize;
        while i + 1 < 4 && v as u8 > stops[i + 1] {
            i += 1;
        }
        let (lo, hi) = (stops[i] as u32, stops[i + 1] as u32);
        let frac = if hi > lo { (v as u32 - lo) * 65535 / (hi - lo) } else { 65535 };
        table[v] = mix(colors[i], colors[i + 1], frac);
        v += 1;
    }
    table
}

/// Grey level of a pixel, 0..=255 (assumes r == g == b, as baked art is).
pub fn grey_level(px: Color) -> usize {
    ((((px >> 16) & 0xFF) + ((px >> 8) & 0xFF) + (px & 0xFF)) / 3) as usize
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }

    pub fn union(self, o: Rect) -> Rect {
        if self.w <= 0 || self.h <= 0 {
            return o;
        }
        if o.w <= 0 || o.h <= 0 {
            return self;
        }
        let x0 = self.x.min(o.x);
        let y0 = self.y.min(o.y);
        let x1 = (self.x + self.w).max(o.x + o.w);
        let y1 = (self.y + self.h).max(o.y + o.h);
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }
}

/// A view over the window's pixels: draw straight into softbuffer's buffer,
/// so there is no extra full-screen copy or second allocation.
pub struct Canvas<'a> {
    w: i32,
    h: i32,
    stride: i32,       // pixels per row in the backing store (>= w)
    px: &'a mut [u32], // stride * h, row-major
    dirty: Rect,
    /// Drawing is clipped to this rect (window bounds by default).
    clip: Rect,
}

impl<'a> Canvas<'a> {
    /// `px` must hold at least `w * h` pixels; the window buffer always does.
    pub fn new(px: &'a mut [u32], w: i32, h: i32) -> Self {
        Self { w, h, stride: w, px, dirty: Rect::default(), clip: Rect::new(0, 0, w, h) }
    }

    /// Backing store with row padding (IOSurface, whose rows are cap-width).
    /// SAFETY: `px` must cover `stride * h` pixels for the canvas lifetime.
    pub unsafe fn with_stride(px: &'a mut [u32], w: i32, h: i32, stride: i32) -> Self {
        Self { w, h, stride: stride.max(w), px, dirty: Rect::default(), clip: Rect::new(0, 0, w, h) }
    }

    pub fn w(&self) -> i32 {
        self.w
    }

    pub fn h(&self) -> i32 {
        self.h
    }

    #[allow(dead_code)] // for partial redraws; app.draw currently marks all
    pub fn mark(&mut self, r: Rect) {
        self.dirty = self.dirty.union(self.clip_rect(r));
    }

    pub fn mark_all(&mut self) {
        self.dirty = self.dirty.union(Rect::new(0, 0, self.w, self.h));
    }

    pub fn take_dirty(&mut self) -> Rect {
        std::mem::take(&mut self.dirty)
    }

    /// Current clip rect.
    pub fn clip(&self) -> Rect {
        self.clip
    }

    /// Restrict drawing (and marks) to `r` until changed. Containers use it so
    /// scrolled children never paint outside their box.
    pub fn set_clip(&mut self, r: Rect) {
        // Absolute, not intersected with the current clip: callers save the old
        // rect and restore it, so intersecting would ratchet the clip smaller.
        let x0 = r.x.max(0);
        let y0 = r.y.max(0);
        let x1 = (r.x + r.w).min(self.w);
        let y1 = (r.y + r.h).min(self.h);
        self.clip = Rect::new(x0, y0, (x1 - x0).max(0), (y1 - y0).max(0));
    }

    /// `r` intersected with the window and the active clip rect.
    fn clip_rect(&self, r: Rect) -> Rect {
        let x0 = r.x.max(self.clip.x).max(0);
        let y0 = r.y.max(self.clip.y).max(0);
        let x1 = (r.x + r.w).min(self.clip.x + self.clip.w).min(self.w);
        let y1 = (r.y + r.h).min(self.clip.y + self.clip.h).min(self.h);
        Rect::new(x0, y0, (x1 - x0).max(0), (y1 - y0).max(0))
    }

    fn row(&mut self, y: i32) -> &mut [u32] {
        let (w, s) = (self.w as usize, self.stride as usize);
        let start = y as usize * s;
        &mut self.px[start..start + w]
    }

    /// Solid fill. One `fill` per row; fully transparent colour is a no-op.
    pub fn fill(&mut self, r: Rect, color: Color) {
        if color == 0 {
            return;
        }
        let r = self.clip_rect(r);
        if r.w == 0 || r.h == 0 {
            return;
        }
        for y in r.y..r.y + r.h {
            self.row(y)[r.x as usize..(r.x + r.w) as usize].fill(color);
        }
    }

    pub fn clear(&mut self, color: Color) {
        self.fill(Rect::new(0, 0, self.w, self.h), color);
    }

    /// 4x4 Bayer-dithered vertical gradient between `top` and `bot`,
    /// with `scale` design px per dither cell.
    pub fn clear_dither(&mut self, top: Color, bot: Color, scale: i32) {
        if self.w <= 0 || self.h <= 0 {
            return;
        }
        const BAYER: [[u8; 4]; 4] = [
            [0, 8, 2, 10],
            [12, 4, 14, 6],
            [3, 11, 1, 9],
            [15, 7, 13, 5],
        ];
        let s = scale.max(1);
        let su = s as usize;
        let rows = (self.h / s).max(1);
        let w = self.w as usize;
        for y in 0..self.h {
            let gy = y / s;
            let t = (gy * 16) / rows;
            let b_row = &BAYER[(gy as usize) & 3];
            let row = self.row(y);
            for (x, px) in row[..w].iter_mut().enumerate() {
                *px = if t > b_row[(x / su) & 3] as i32 { bot } else { top };
            }
        }
    }

    /// Sprite blit with integer nearest upscale; 0 means transparent.
    pub fn blit_masked(&mut self, src: &[u32], sw: i32, sh: i32, at: (i32, i32), scale: i32) {
        let scale = scale.max(1);
        for sy in 0..sh {
            for sx in 0..sw {
                let px = src[(sy * sw + sx) as usize];
                if px == 0 {
                    continue;
                }
                self.fill(Rect::new(at.0 + sx * scale, at.1 + sy * scale, scale, scale), px);
            }
        }
    }

    /// Nearest-neighbor blit of an opaque `sw x sh` ARGB buffer into `dst`.
    pub fn blit_scaled(&mut self, src: &[u32], sw: i32, sh: i32, dst: Rect) {
        if sw <= 0 || sh <= 0 || dst.w <= 0 || dst.h <= 0 {
            return;
        }
        let clipped = self.clip_rect(dst);
        if clipped.w == 0 || clipped.h == 0 {
            return;
        }
        for y in clipped.y..clipped.y + clipped.h {
            let sy = (((y - dst.y) as i64 * sh as i64) / dst.h as i64).clamp(0, sh as i64 - 1) as usize;
            let src_row = &src[sy * sw as usize..(sy + 1) * sw as usize];
            let dst_row = self.row(y);
            for x in clipped.x..clipped.x + clipped.w {
                let sx = (((x - dst.x) as i64 * sw as i64) / dst.w as i64).clamp(0, sw as i64 - 1) as usize;
                dst_row[x as usize] = src_row[sx];
            }
        }
    }

    /// Mask blit in one flat colour: non-transparent source px -> `fg`.
    pub fn blit_masked_tint(
        &mut self,
        src: &[u32],
        sw: i32,
        sh: i32,
        at: (i32, i32),
        scale: i32,
        fg: Color,
    ) {
        let scale = scale.max(1);
        for sy in 0..sh {
            for sx in 0..sw {
                if src[(sy * sw + sx) as usize] == 0 {
                    continue;
                }
                self.fill(Rect::new(at.0 + sx * scale, at.1 + sy * scale, scale, scale), fg);
            }
        }
    }

    /// 9-slice of a grayscale sprite, recoloured through `table` (see `ramp`).
    #[allow(clippy::too_many_arguments)]
    pub fn blit_9_ramped(
        &mut self,
        src: &[u32],
        sw: i32,
        sh: i32,
        cap: i32,
        at: (i32, i32),
        w: i32,
        h: i32,
        scale: i32,
        table: &[Color; 256],
    ) {
        self.blit_9_map(src, sw, sh, cap, at, w, h, scale, |p| table[grey_level(p)]);
    }

    /// 9-slice with a per-pixel colour map.
    #[allow(clippy::too_many_arguments)]
    fn blit_9_map<F: Fn(Color) -> Color>(
        &mut self,
        src: &[u32],
        sw: i32,
        sh: i32,
        cap: i32,
        at: (i32, i32),
        w: i32,
        h: i32,
        scale: i32,
        map: F,
    ) {
        let s = scale.max(1);
        let cx = (cap * s).min(w / 2);
        let cy = (cap * s).min(h / 2);
        let mw = (sw - 2 * cap).max(1);
        let mh = (sh - 2 * cap).max(1);
        for ys in 0..h {
            let sy = if ys < cy {
                ys / s
            } else if ys >= h - cy {
                sh - 1 - (h - 1 - ys) / s
            } else {
                cap + ((ys - cy) / s) % mh
            };
            for xs in 0..w {
                let sx = if xs < cx {
                    xs / s
                } else if xs >= w - cx {
                    sw - 1 - (w - 1 - xs) / s
                } else {
                    cap + ((xs - cx) / s) % mw
                };
                let px = src[(sy.clamp(0, sh - 1) * sw + sx.clamp(0, sw - 1)) as usize];
                if px == 0 {
                    continue;
                }
                let (dx, dy) = (at.0 + xs, at.1 + ys);
                let c = self.clip;
                if dx < c.x || dx >= c.x + c.w || dy < c.y || dy >= c.y + c.h {
                    continue;
                }
                self.row(dy)[dx as usize] = map(px);
            }
        }
    }
}

/// Magnify only `dirty` (design px) into the presented buffer. Lets a seek tick
/// repaint one strip instead of the whole frame. Zero allocation.
pub fn magnify_rect(
    dst: &mut [u32],
    dw: i32,
    dh: i32,
    src: &[u32],
    sw: i32,
    sh: i32,
    scale: i32,
    dirty: Rect,
) {
    let s = scale.max(1);
    if sw <= 0 || sh <= 0 || dirty.w <= 0 || dirty.h <= 0 {
        return;
    }
    let x0 = dirty.x.max(0);
    let y0 = dirty.y.max(0);
    let x1 = (dirty.x + dirty.w).min(sw).min(dw / s);
    let y1 = (dirty.y + dirty.h).min(sh).min(dh / s);
    for sy in y0..y1 {
        let src_row = &src[(sy * sw) as usize..(sy * sw + sw) as usize];
        for dy in 0..s {
            let y = sy * s + dy;
            if y >= dh {
                break;
            }
            let dst_row = &mut dst[(y * dw) as usize..(y * dw + dw) as usize];
            let mut x = x0;
            while x < x1 {
                let px = src_row[x as usize];
                let mut dx = 0;
                while dx < s {
                    let xi = x * s + dx;
                    if xi >= dw {
                        break;
                    }
                    dst_row[xi as usize] = px;
                    dx += 1;
                }
                x += 1;
            }
        }
    }
}
