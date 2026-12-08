// library: fs walk + lofty metadata scan + rkyv zero-copy cache (`tracks.rkyv`).
// Unchanged files (same mtime + size) reuse cached labels without touching disk.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::Path;
use std::time::UNIX_EPOCH;

use lofty::config::ParseOptions;
use lofty::file::TaggedFileExt;
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey};
use rkyv::rancor::Error as RkyvError;
use rkyv::util::AlignedVec;
use rkyv::{Archive, Deserialize, Serialize};

use crate::config;

const CACHE_VERSION: u8 = 2;

const AUDIO: &[&str] = &[
    "m4a", "mp3", "flac", "wav", "aiff", "aif", "aifc", "ogg", "oga", "opus", "wma", "aac", "alac",
    "m4b", "caf",
];

#[derive(Archive, Serialize, Deserialize)]
pub struct Track {
    pub path: String,
    pub label: String,
    /// Last-modified timestamp as unix nanoseconds (0 if unavailable).
    pub mtime: u64,
    pub size: u64,
}

#[derive(Archive, Serialize, Deserialize)]
pub struct Cache {
    pub version: u8,
    pub folder: String,
    pub tracks: Vec<Track>,
}

/// Validated zero-copy `rkyv` archive of the library cache.
#[derive(Clone)]
pub struct Library {
    buf: AlignedVec,
}

impl Library {
    pub fn empty(folder: &str) -> Self {
        let cache = Cache { version: CACHE_VERSION, folder: folder.to_string(), tracks: Vec::new() };
        let buf = rkyv::to_bytes::<RkyvError>(&cache).expect("serialize empty cache");
        Self { buf }
    }

    pub fn from_bytes(buf: AlignedVec) -> Option<Self> {
        let archived = rkyv::access::<ArchivedCache, RkyvError>(&buf).ok()?;
        if archived.version != CACHE_VERSION {
            return None;
        }
        Some(Self { buf })
    }

    fn archived(&self) -> &ArchivedCache {
        // SAFETY: `self.buf` was validated in `from_bytes` or produced by `rkyv::to_bytes`.
        unsafe { rkyv::access_unchecked::<ArchivedCache>(&self.buf) }
    }

    pub fn folder(&self) -> &str {
        self.archived().folder.as_str()
    }

    pub fn len(&self) -> usize {
        self.archived().tracks.len()
    }

    pub fn path(&self, i: usize) -> Option<&str> {
        self.archived().tracks.get(i).map(|t| t.path.as_str())
    }

    pub fn label(&self, i: usize) -> Option<&str> {
        self.archived().tracks.get(i).map(|t| t.label.as_str())
    }

    pub fn as_bytes(&self) -> &[u8] {
        self.buf.as_slice()
    }
}

pub fn load_cache() -> Option<Library> {
    let raw = fs::read(config::cache_path()).ok()?;
    let mut buf = AlignedVec::with_capacity(raw.len());
    buf.extend_from_slice(&raw);
    Library::from_bytes(buf)
}

pub fn save_cache(lib: &Library) {
    let path = config::cache_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, lib.as_bytes());
}

/// Walk `root`, reuse cached labels whose `(mtime, size)` match, read metadata
/// with `lofty` for new/modified files, and persist the updated `rkyv` cache.
pub fn scan(root: &str, prev: Option<&Library>) -> Library {
    let mut cached: HashMap<&str, (&str, u64, u64)> = HashMap::new();
    if let Some(lib) = prev {
        for t in lib.archived().tracks.iter() {
            cached.insert(t.path.as_str(), (t.label.as_str(), t.mtime.to_native(), t.size.to_native()));
        }
    }

    let mut paths = Vec::new();
    walk(Path::new(root), &mut paths);
    paths.sort();

    let opts = ParseOptions::new().read_properties(false).read_cover_art(false);
    let mut tracks = Vec::with_capacity(paths.len());
    for path in paths {
        let (mtime, size) = file_stamp(&path);
        let label = match cached.get(path.as_str()) {
            Some(&(lbl, cm, cs)) if cm == mtime && cs == size && mtime != 0 => lbl.to_string(),
            _ => read_label(&path, opts),
        };
        tracks.push(Track { path, label, mtime, size });
    }

    let cache = Cache { version: CACHE_VERSION, folder: root.to_string(), tracks };
    let buf = rkyv::to_bytes::<RkyvError>(&cache).expect("serialize cache");
    let lib = Library { buf };
    save_cache(&lib);
    lib
}

fn file_stamp(path: &str) -> (u64, u64) {
    let Ok(meta) = fs::metadata(path) else { return (0, 0) };
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos().min(u64::MAX as u128) as u64)
        .unwrap_or(0);
    (mtime, meta.len())
}

fn read_label(path: &str, opts: ParseOptions) -> String {
    let Ok(file) = File::open(path) else {
        return stem(path).to_string();
    };
    let mut br = BufReader::new(file);
    let Ok(probe) = Probe::new(&mut br).guess_file_type() else {
        return stem(path).to_string();
    };
    let Ok(tf) = probe.options(opts).read() else {
        return stem(path).to_string();
    };
    let Some(tag) = tf.primary_tag().or_else(|| tf.first_tag()) else {
        return stem(path).to_string();
    };

    let artist = tag.artist();
    let artist = artist.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let title = tag.title();
    let title = title.as_deref().map(str::trim).filter(|s| !s.is_empty());

    match (artist, title) {
        (Some(a), Some(t)) => format!("{a} - {t}"),
        (None, Some(t)) => t.to_string(),
        _ => stem(path).to_string(),
    }
}

fn walk(dir: &Path, out: &mut Vec<String>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        let path = entry.path();
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_dir() {
            walk(&path, out);
        } else if ft.is_file() {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase());
            if ext.as_deref().is_some_and(|e| AUDIO.contains(&e)) {
                out.push(path.to_string_lossy().into_owned());
            }
        }
    }
}

pub fn stem(path: &str) -> &str {
    Path::new(path).file_stem().and_then(|s| s.to_str()).unwrap_or(path)
}

pub struct CoverArt {
    /// Pre-filtered <= 128 px RGB source (`w * h * 3`) for fast resize.
    src_w: u32,
    src_h: u32,
    src_rgb: Vec<u8>,
    cached_size: (i32, i32),
    /// Packed `0xFF_RR_GG_BB` pixels at `cached_size` (1:1 design px, zero mixels).
    cached_px: Vec<u32>,
}

impl CoverArt {
    /// Return quantized + Bayer-dithered pixels at exact `(w, h)` design px.
    pub fn pixels(
        &mut self,
        w: i32,
        h: i32,
        palette: &[[u8; 3]],
        dither: f32,
        saturation: f32,
        contrast: f32,
    ) -> &[u32] {
        let (w, h) = (w.max(1), h.max(1));
        if self.cached_size != (w, h) {
            self.cached_px = stylize_cover(
                self.src_w,
                self.src_h,
                &self.src_rgb,
                w as u32,
                h as u32,
                palette,
                dither,
                saturation,
                contrast,
            );
            self.cached_size = (w, h);
        }
        &self.cached_px
    }
}

pub struct LyricLine {
    pub time: Option<f64>,
    pub text: String,
}

pub struct TrackDetails {
    pub cover: Option<CoverArt>,
    pub lyrics: Vec<LyricLine>,
    pub artist: Option<String>,
    pub title: Option<String>,
    pub album: Option<String>,
    pub needs_fetch: bool,
    pub needs_cover_fetch: bool,
}

/// On-demand cover art + lyrics for the currently playing track (never called
/// during library scan). Checks sidecar `.lrc`, cached lrclib `.lrc`, then
/// embedded `Lyrics`. Sets `needs_fetch` / `needs_cover_fetch` when missing locally.
pub fn load_details(path: &str) -> TrackDetails {
    let mut cover = None;
    let mut embedded_lyrics: Option<String> = None;
    let mut artist: Option<String> = None;
    let mut title: Option<String> = None;
    let mut album: Option<String> = None;

    if let Ok(file) = File::open(path) {
        let mut br = BufReader::new(file);
        if let Ok(probe) = Probe::new(&mut br).guess_file_type() {
            if let Ok(tf) = probe.options(ParseOptions::new().read_properties(false)).read() {
                if let Some(tag) = tf.primary_tag().or_else(|| tf.first_tag()) {
                    if let Some(pic) = tag.pictures().first() {
                        cover = decode_cover(pic.data());
                    }
                    embedded_lyrics = tag.get_string(&ItemKey::Lyrics).map(str::to_owned);
                    artist = tag.artist().as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
                    title = tag.title().as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
                    album = tag.album().as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
                }
            }
        }
    }

    let cover_cache = config::cover_cache_path(path);
    let cover_cached = cover_cache.exists();
    if cover.is_none() && cover_cached {
        if let Ok(bytes) = fs::read(&cover_cache) {
            cover = decode_cover(&bytes);
        }
    }

    let raw_lyrics = fs::read_to_string(Path::new(path).with_extension("lrc"))
        .ok()
        .or_else(|| fs::read_to_string(config::lyrics_cache_path(path)).ok())
        .or(embedded_lyrics);
    let lyrics = raw_lyrics.as_deref().map(parse_lyrics).unwrap_or_default();
    let has_timed = lyrics.iter().any(|l| l.time.is_some());
    let needs_fetch = !has_timed && artist.is_some() && title.is_some();
    let needs_cover_fetch =
        cover.is_none() && !cover_cached && artist.is_some() && (album.is_some() || title.is_some());

    TrackDetails { cover, lyrics, artist, title, album, needs_fetch, needs_cover_fetch }
}

/// Fetch smallest cover art (`artworkUrl100`, 100x100 JPEG) via iTunes Search API
/// and cache locally.
pub fn fetch_cover(
    path: &str,
    artist: &str,
    album: Option<&str>,
    title: Option<&str>,
) -> Option<CoverArt> {
    let cache = config::cover_cache_path(path);
    if let Some(parent) = cache.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let bytes = fetch_itunes_cover(artist, album, title);
    let cover = bytes.as_deref().and_then(decode_cover);
    // Write empty marker on miss so tracks absent from iTunes aren't re-queried.
    let _ = fs::write(cache, bytes.as_deref().unwrap_or(&[]));
    cover
}

fn fetch_itunes_cover(artist: &str, album: Option<&str>, title: Option<&str>) -> Option<Vec<u8>> {
    let query = match album.or(title) {
        Some(q) => format!("{artist} {q}"),
        None => artist.to_string(),
    };
    let params = [
        ("term", query),
        ("entity", "album".to_string()),
        ("limit", "1".to_string()),
    ];
    let body = http_get("https://itunes.apple.com/search", &params)?;
    let url = json_string_field(&body, "artworkUrl100")?;
    http_get_bytes(&url)
}

/// Fetch synced LRC lyrics from `lrclib.net` via `ureq`, caching the raw `.lrc`
/// locally so each track is fetched once.
pub fn fetch_lrclib(
    path: &str,
    artist: &str,
    title: &str,
    album: Option<&str>,
    duration_secs: f64,
) -> Option<Vec<LyricLine>> {
    let mut args = vec![
        ("artist_name", artist.to_string()),
        ("track_name", title.to_string()),
    ];
    if let Some(alb) = album {
        args.push(("album_name", alb.to_string()));
    }
    if duration_secs >= 1.0 {
        args.push(("duration", (duration_secs.round() as u64).to_string()));
    }

    let lrc = http_get("https://lrclib.net/api/get", &args)
        .and_then(|body| json_string_field(&body, "syncedLyrics"))
        .or_else(|| {
            let search = [("artist_name", artist.to_string()), ("track_name", title.to_string())];
            http_get("https://lrclib.net/api/search", &search)
                .and_then(|body| json_string_field(&body, "syncedLyrics"))
        })?;

    let parsed = parse_lyrics(&lrc);
    if !parsed.iter().any(|l| l.time.is_some()) {
        return None;
    }

    let cache = config::lyrics_cache_path(path);
    if let Some(parent) = cache.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(cache, &lrc);
    Some(parsed)
}

fn http_get_bytes(url: &str) -> Option<Vec<u8>> {
    extern "C" {
        fn fl_http_get(url: *const std::ffi::c_char, out_len: *mut std::ffi::c_int) -> *mut u8;
        fn fl_http_free(p: *mut u8);
    }
    let c_url = std::ffi::CString::new(url).ok()?;
    let mut len: std::ffi::c_int = 0;
    let ptr = unsafe { fl_http_get(c_url.as_ptr(), &mut len) };
    if ptr.is_null() || len <= 0 {
        return None;
    }
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len as usize).to_vec() };
    unsafe { fl_http_free(ptr) };
    Some(bytes)
}

fn url_encode(s: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => {
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
    out
}

fn http_get(url: &str, params: &[(&str, String)]) -> Option<String> {
    let mut full = String::from(url);
    for (i, (k, v)) in params.iter().enumerate() {
        full.push(if i == 0 { '?' } else { '&' });
        full.push_str(&url_encode(k));
        full.push('=');
        full.push_str(&url_encode(v));
    }
    let bytes = http_get_bytes(&full)?;
    String::from_utf8(bytes).ok()
}

/// Extract the first non-null JSON string value for `"key"` without pulling `serde_json`.
fn json_string_field(json: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\"");
    let mut rest = json;
    while let Some(pos) = rest.find(&pat) {
        rest = &rest[pos + pat.len()..];
        let after_colon = rest.trim_start().strip_prefix(':')?.trim_start();
        let Some(mut s) = after_colon.strip_prefix('"') else {
            continue; // null or non-string; keep searching (e.g. search array)
        };
        let mut out = String::new();
        while let Some(ch) = s.chars().next() {
            s = &s[ch.len_utf8()..];
            match ch {
                '"' => return (!out.trim().is_empty()).then_some(out),
                '\\' => {
                    let esc = s.chars().next()?;
                    s = &s[esc.len_utf8()..];
                    match esc {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => {
                            let hex = s.get(..4)?;
                            s = &s[4..];
                            if let Ok(code) = u32::from_str_radix(hex, 16) {
                                if let Some(c) = char::from_u32(code) {
                                    out.push(c);
                                }
                            }
                        }
                        _ => out.push(esc),
                    }
                }
                _ => out.push(ch),
            }
        }
        return None;
    }
    None
}

#[cfg(any(target_os = "macos", target_os = "android"))]
fn decode_cover(data: &[u8]) -> Option<CoverArt> {
    extern "C" {
        fn fl_img_decode(data: *const u8, len: i32, w: *mut i32, h: *mut i32) -> *mut u8;
        fn fl_img_free(p: *mut u8);
    }
    let (mut w, mut h) = (0i32, 0i32);
    let ptr = unsafe { fl_img_decode(data.as_ptr(), data.len() as i32, &mut w, &mut h) };
    if ptr.is_null() || w <= 0 || h <= 0 {
        return None;
    }
    let rgba = unsafe { std::slice::from_raw_parts(ptr, (w * h * 4) as usize) };
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for px in rgba.chunks_exact(4) {
        rgb.extend_from_slice(&px[..3]);
    }
    unsafe { fl_img_free(ptr) };
    let (sw, sh) = (w as u32, h as u32);
    let (src_w, src_h, src_rgb) = if sw.max(sh) > 128 {
        (128, 128, resize_rgb(sw, sh, &rgb, 128, 128))
    } else {
        (sw, sh, rgb)
    };
    Some(CoverArt { src_w, src_h, src_rgb, cached_size: (0, 0), cached_px: Vec::new() })
}

#[cfg(not(any(target_os = "macos", target_os = "android")))]
fn decode_cover(data: &[u8]) -> Option<CoverArt> {
    let img = image::load_from_memory(data).ok()?.to_rgb8();
    let (sw, sh) = (img.width(), img.height());
    if sw == 0 || sh == 0 {
        return None;
    }
    let (src_w, src_h, src_rgb) = if sw.max(sh) > 128 {
        let r = image::imageops::resize(&img, 128, 128, image::imageops::FilterType::Triangle);
        (128, 128, r.into_raw())
    } else {
        (sw, sh, img.into_raw())
    };
    Some(CoverArt { src_w, src_h, src_rgb, cached_size: (0, 0), cached_px: Vec::new() })
}

fn resize_rgb(sw: u32, sh: u32, src: &[u8], dw: u32, dh: u32) -> Vec<u8> {
    let mut out = vec![0u8; (dw * dh * 3) as usize];
    for y in 0..dh {
        let fy = (y as f32 + 0.5) * (sh as f32 / dh as f32) - 0.5;
        let y0 = (fy.floor() as i32).clamp(0, sh as i32 - 1) as u32;
        let y1 = (y0 + 1).min(sh - 1);
        let wy = (fy - y0 as f32).clamp(0.0, 1.0);
        for x in 0..dw {
            let fx = (x as f32 + 0.5) * (sw as f32 / dw as f32) - 0.5;
            let x0 = (fx.floor() as i32).clamp(0, sw as i32 - 1) as u32;
            let x1 = (x0 + 1).min(sw - 1);
            let wx = (fx - x0 as f32).clamp(0.0, 1.0);
            let i00 = ((y0 * sw + x0) * 3) as usize;
            let i10 = ((y0 * sw + x1) * 3) as usize;
            let i01 = ((y1 * sw + x0) * 3) as usize;
            let i11 = ((y1 * sw + x1) * 3) as usize;
            let dst = ((y * dw + x) * 3) as usize;
            for c in 0..3 {
                let top = src[i00 + c] as f32 * (1.0 - wx) + src[i10 + c] as f32 * wx;
                let bot = src[i01 + c] as f32 * (1.0 - wx) + src[i11 + c] as f32 * wx;
                out[dst + c] = (top * (1.0 - wy) + bot * wy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

/// Bilinear downsample -> contrast/saturation boost -> 4x4 Bayer dither
/// snapped to fixed pigment `palette` (weighted perceptual RGB distance).
fn stylize_cover(
    sw: u32,
    sh: u32,
    src: &[u8],
    w: u32,
    h: u32,
    palette: &[[u8; 3]],
    dither: f32,
    saturation: f32,
    contrast: f32,
) -> Vec<u32> {
    let raw = resize_rgb(sw, sh, src, w, h);
    let n = (w * h) as usize;

    const BAYER: [[f32; 4]; 4] = [
        [-0.46875, 0.03125, -0.34375, 0.15625],
        [0.28125, -0.21875, 0.40625, -0.09375],
        [-0.28125, 0.21875, -0.40625, 0.09375],
        [0.46875, -0.03125, 0.34375, -0.15625],
    ];

    let mut out = Vec::with_capacity(n);
    let wu = w as usize;
    for y in 0..h as usize {
        for x in 0..wu {
            let i = (y * wu + x) * 3;
            let (r, g, b) = (raw[i] as f32, raw[i + 1] as f32, raw[i + 2] as f32);
            let luma = 0.299 * r + 0.587 * g + 0.114 * b;
            let d = BAYER[y & 3][x & 3] * dither;
            let tone = |v: f32| {
                let s = luma + (v - luma) * saturation;
                ((s - 128.0) * contrast + 128.0 + d).clamp(0.0, 255.0) as i32
            };
            let (tr, tg, tb) = (tone(r), tone(g), tone(b));
            let best = palette
                .iter()
                .min_by_key(|c| {
                    let dr = tr - c[0] as i32;
                    let dg = tg - c[1] as i32;
                    let db = tb - c[2] as i32;
                    2 * dr * dr + 4 * dg * dg + 3 * db * db
                })
                .copied()
                .unwrap_or([tr as u8, tg as u8, tb as u8]);
            out.push(
                0xFF00_0000
                    | ((best[0] as u32) << 16)
                    | ((best[1] as u32) << 8)
                    | best[2] as u32,
            );
        }
    }
    out
}

fn parse_lyrics(raw: &str) -> Vec<LyricLine> {
    let mut timed: Vec<LyricLine> = Vec::new();
    let mut plain: Vec<LyricLine> = Vec::new();

    for line in raw.lines() {
        let line = line.trim_start_matches('\u{feff}').trim();
        let mut rest = line;
        let mut stamps = Vec::new();
        while let Some(after_open) = rest.strip_prefix('[') {
            let Some(close) = after_open.find(']') else { break };
            let tag = &after_open[..close];
            if let Some(secs) = parse_lrc_time(tag) {
                stamps.push(secs);
                rest = &after_open[close + 1..];
            } else {
                // Metadata tag like [ar:...], [ti:...]: skip line.
                rest = "";
                break;
            }
        }
        let text = rest.trim();
        if !stamps.is_empty() {
            for t in stamps {
                timed.push(LyricLine { time: Some(t), text: text.to_string() });
            }
        } else if !text.is_empty() {
            plain.push(LyricLine { time: None, text: text.to_string() });
        }
    }

    if !timed.is_empty() {
        timed.sort_by(|a, b| a.time.unwrap_or(0.0).total_cmp(&b.time.unwrap_or(0.0)));
        timed
    } else {
        plain
    }
}

fn parse_lrc_time(s: &str) -> Option<f64> {
    let (m, sec) = s.trim().split_once(':')?;
    let mins: f64 = m.trim().parse().ok()?;
    let secs: f64 = sec.trim().replace(',', ".").parse().ok()?;
    Some(mins * 60.0 + secs)
}
