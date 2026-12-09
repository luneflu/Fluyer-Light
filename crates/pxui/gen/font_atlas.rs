// Bake assets/fonts/m3x6.ttf (default) and assets/fonts/m5x7.ttf (lyrics)
// into src/font_atlas.rs as 1bpp glyph atlases.
// Rust-only: ttf-parser outlines + exact point-in-polygon test at pixel centres.
// Pixel fonts survive this untouched; anything antialiased is refused.
//
// Called by build.rs (when missing) and by examples/gen_font.rs.
//
// cargo run -p fluyer-pxui --release --example gen_font -- <size>

use std::fmt::Write as _;
use std::fs;

use ttf_parser::{Face, GlyphId, OutlineBuilder};

const TTF_DEFAULT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/fonts/m3x6.ttf");
const TTF_LYRICS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/fonts/m5x7.ttf");
const OUT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/font_atlas.rs");
// Wood palette lifted from assets/buttons/controls.png.
const INK: u32 = 0xFF50_2205; // plain glyph ink, no bevel

const FIRST: u8 = 32;
const LAST: u8 = 127;

struct Path {
    polys: Vec<Vec<(f32, f32)>>,
    cur: Vec<(f32, f32)>,
    start: (f32, f32),
    last: (f32, f32),
    scale: f32,     // font units -> px
    ascent_px: f32, // font y is up, image y is down
}

impl Path {
    fn new(scale: f32, ascent_px: f32) -> Self {
        Self {
            polys: Vec::new(),
            cur: Vec::new(),
            start: (0.0, 0.0),
            last: (0.0, 0.0),
            scale,
            ascent_px,
        }
    }

    /// Transform into image space here, so outlines and pixel tests share one space.
    fn xf(&self, p: (f32, f32)) -> (f32, f32) {
        (p.0 * self.scale, self.ascent_px - p.1 * self.scale)
    }

    fn push(&mut self, p: (f32, f32)) {
        let q = self.xf(p);
        self.cur.push(q);
        self.last = q;
    }

    fn flatten_quad(&mut self, c: (f32, f32), end: (f32, f32)) {
        let p0 = self.last;
        for i in 1..=8 {
            let t = i as f32 / 8.0;
            let u = 1.0 - t;
            self.push((
                u * u * p0.0 + 2.0 * u * t * c.0 + t * t * end.0,
                u * u * p0.1 + 2.0 * u * t * c.1 + t * t * end.1,
            ));
        }
    }

    fn flatten_cubic(&mut self, c1: (f32, f32), c2: (f32, f32), end: (f32, f32)) {
        let p0 = self.last;
        for i in 1..=12 {
            let t = i as f32 / 12.0;
            let u = 1.0 - t;
            self.push((
                u * u * u * p0.0 + 3.0 * u * u * t * c1.0 + 3.0 * u * t * t * c2.0 + t * t * t * end.0,
                u * u * u * p0.1 + 3.0 * u * u * t * c1.1 + 3.0 * u * t * t * c2.1 + t * t * t * end.1,
            ));
        }
    }
}

impl OutlineBuilder for Path {
    fn move_to(&mut self, x: f32, y: f32) {
        let q = self.xf((x, y));
        self.cur.clear();
        self.cur.push(q);
        self.start = q;
        self.last = q;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.push((x, y));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.flatten_quad((x1, y1), (x, y));
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.flatten_cubic((x1, y1), (x2, y2), (x, y));
    }

    fn close(&mut self) {
        if self.cur.len() > 2 {
            self.polys.push(std::mem::take(&mut self.cur));
        }
        self.cur.clear();
        self.last = self.start;
    }
}

/// Even-odd crossing test.
fn inside(polys: &[Vec<(f32, f32)>], x: f32, y: f32) -> bool {
    let mut cross = false;
    for poly in polys {
        let n = poly.len();
        for i in 0..n {
            let (x0, y0) = poly[i];
            let (x1, y1) = poly[(i + 1) % n];
            if (y0 > y) != (y1 > y) {
                let t = (y - y0) / (y1 - y0);
                if x < x0 + t * (x1 - x0) {
                    cross = !cross;
                }
            }
        }
    }
    cross
}

struct BakedAtlas {
    ascent: i32,
    descent: i32,
    bitmap: Vec<u8>,
    glyphs: Vec<(i32, i32, i32, i32, i32, usize)>,
    shaded: Vec<u32>,
    sprites: Vec<(i32, i32, usize, i32, i32)>,
}

fn bake_face(ttf_path: &str, size: f32) -> BakedAtlas {
    let data = fs::read(ttf_path).unwrap_or_else(|e| panic!("read ttf {ttf_path}: {e}"));
    let face = Face::parse(&data, 0).expect("parse ttf");
    let scale = size / face.units_per_em() as f32;

    let ascent = (face.ascender() as f32 * scale).round() as i32;
    let descent = (-face.descender() as f32 * scale).round() as i32;

    let mut bitmap: Vec<u8> = Vec::new();
    let mut glyphs: Vec<(i32, i32, i32, i32, i32, usize)> = Vec::new();
    let mut shaded: Vec<u32> = Vec::new();
    let mut sprites: Vec<(i32, i32, usize, i32, i32)> = Vec::new();
    let mut partial = 0;

    for code in FIRST..LAST {
        let ch = code as char;
        let gid = face.glyph_index(ch).unwrap_or(GlyphId(0));
        let adv = (face.glyph_hor_advance(gid).unwrap_or(0) as f32 * scale).round() as i32;

        let mut path = Path::new(scale, ascent as f32);
        if face.outline_glyph(gid, &mut path).is_none() {
            glyphs.push((adv, 0, 0, 0, 0, bitmap.len()));
            sprites.push((0, 0, shaded.len(), 0, 0));
            continue;
        }

        let mut min_x = f32::MAX;
        let mut min_y = f32::MAX;
        let mut max_x = f32::MIN;
        let mut max_y = f32::MIN;
        for poly in &path.polys {
            for &(x, y) in poly {
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }
        if !min_x.is_finite() {
            glyphs.push((adv, 0, 0, 0, 0, bitmap.len()));
            sprites.push((0, 0, shaded.len(), 0, 0));
            continue;
        }

        let x0 = min_x.floor() as i32;
        let y0 = min_y.floor() as i32;
        let w = (max_x.ceil() as i32 - x0).max(0);
        let h = (max_y.ceil() as i32 - y0).max(0);

        let off = bitmap.len();
        for row in 0..h {
            for col in 0..w {
                let px = (x0 + col) as f32 + 0.5;
                let py = (y0 + row) as f32 + 0.5;
                if inside(&path.polys, px, py) {
                    bitmap.push(1);
                } else {
                    bitmap.push(0);
                }
            }
        }
        for row in 0..h {
            for col in 0..w {
                let px = (x0 + col) as f32 + 0.5;
                let py = (y0 + row) as f32 + 0.5;
                let bit = bitmap[off + (row * w + col) as usize];
                if bit == 0 && inside(&path.polys, px, py) {
                    partial += 1;
                }
            }
        }
        glyphs.push((adv, x0, y0, w, h, off));

        let (sw, sh) = (w, h);
        sprites.push((sw, sh, shaded.len(), 0, 0));
        for i in 0..(sw * sh) as usize {
            shaded.push(if bitmap[off + i] != 0 { INK } else { 0 });
        }
    }

    if partial > 0 {
        eprintln!("warning: {partial} partial pixels at size {size} in {ttf_path}");
    }

    BakedAtlas {
        ascent,
        descent,
        bitmap,
        glyphs,
        shaded,
        sprites,
    }
}

fn emit_atlas(s: &mut String, prefix: &str, atlas: &BakedAtlas, size: f32) {
    let _ = writeln!(s, "#[allow(dead_code)]\npub const {prefix}_SIZE: i32 = {size};");
    let _ = writeln!(s, "pub const {prefix}_ASCENT: i32 = {};", atlas.ascent);
    let _ = writeln!(s, "pub const {prefix}_DESCENT: i32 = {};", atlas.descent);
    let _ = writeln!(s, "\npub const {prefix}_GLYPHS: [Glyph; {}] = [", atlas.glyphs.len());
    for (i, (adv, x0, y0, w, h, off)) in atlas.glyphs.iter().enumerate() {
        let (sw, sh, soff, pad_l, pad_t) = atlas.sprites[i];
        let _ = writeln!(
            s,
            "    Glyph {{ adv: {adv}, x0: {x0}, y0: {y0}, w: {w}, h: {h}, off: {off}, \
             sw: {sw}, sh: {sh}, soff: {soff}, pad_l: {pad_l}, pad_t: {pad_t} }},"
        );
    }
    s.push_str("];\n\n");
    let _ = writeln!(s, "pub const {prefix}_BITMAP: [u8; {}] = [", atlas.bitmap.len());
    for chunk in atlas.bitmap.chunks(32) {
        s.push_str("    ");
        for (i, b) in chunk.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            let _ = write!(s, "{b}");
        }
        s.push_str(",\n");
    }
    s.push_str("];\n\n");
    let _ = writeln!(s, "pub const {prefix}_SHADED: [u32; {}] = [", atlas.shaded.len());
    for chunk in atlas.shaded.chunks(12) {
        s.push_str("    ");
        for (i, px) in chunk.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            let _ = write!(s, "0x{px:08X}");
        }
        s.push_str(",\n");
    }
    s.push_str("];\n");
}

pub fn run(size: f32) {
    let default_atlas = bake_face(TTF_DEFAULT, size);
    let lyrics_atlas = bake_face(TTF_LYRICS, size);

    let mut s = String::new();
    s.push_str("// Generated by crates/pxui/gen/font_atlas.rs from assets/fonts/m3x6.ttf & m5x7.ttf — do not edit.\n");
    let _ = writeln!(s, "pub const FIRST: u8 = {FIRST};\n");
    s.push_str("#[derive(Clone, Copy)]\npub struct Glyph {\n");
    s.push_str("    pub adv: i8,   // pen advance\n    pub x0: i8,    // left bearing from pen\n");
    s.push_str("    pub y0: i8,    // top from ascender line\n    pub w: u8,\n    pub h: u8,\n");
    s.push_str("    pub off: u32,  // index into BITMAP\n");
    s.push_str("    pub sw: u8,    // beveled sprite size (w+2, h+2), includes the ring\n");
    s.push_str("    pub sh: u8,\n    pub soff: u32, // index into SHADED\n");
    s.push_str("    pub pad_l: i8, // sprite starts this far left of x0\n    pub pad_t: i8,\n}\n\n");

    // Default font atlas (m3x6)
    emit_atlas(&mut s, "DEFAULT", &default_atlas, size);
    s.push('\n');

    // Lyrics font atlas (m5x7)
    emit_atlas(&mut s, "LYRICS", &lyrics_atlas, size);

    fs::write(OUT, s).expect("write atlas");
    println!(
        "default(m3x6) size={size} ascent={} descent={} | lyrics(m5x7) size={size} ascent={} descent={} -> {OUT}",
        default_atlas.ascent, default_atlas.descent, lyrics_atlas.ascent, lyrics_atlas.descent
    );
}
