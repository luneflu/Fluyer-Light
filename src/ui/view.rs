// ui: composition. Declares the flex tree (no rect maths here — pxui::layout
// computes it), owns the retained widgets, and routes pointer hits.
// Never calls the OS or audio.

use std::sync::mpsc::{self, Receiver};

use crate::core::library::{self, CoverArt, LyricLine, TrackDetails};
use crate::core::model::Model;
use fluyer_pxui::font;
use fluyer_pxui::gfx::{Canvas, Rect};
use fluyer_pxui::layout::{self, Track};
use fluyer_pxui::theme::{
    ACCENT, ART_SCALE, BAR_GAP, BAR_HEIGHT, BAR_HEIGHT_STACKED, BAR_PADDING, CANVAS_BACKGROUND,
    CANVAS_BACKGROUND_BOTTOM, COVER_CONTRAST, COVER_DITHER, COVER_INSET, COVER_PALETTE,
    COVER_SATURATION, COVER_SIZE_DEN, COVER_SIZE_NUM, DITHER_SCALE, FOREGROUND, INPUT_BORDER_FOCUS,
    INPUT_HEIGHT, INPUT_MARGIN, INPUT_PLACEHOLDER, LIST_PADDING_X, LIST_PADDING_Y, LIST_ROW_GAP,
    LIST_TEXT, LYRIC_GAP, NAME_HEIGHT, LYRIC_LINE_GAP_WIDE, LYRIC_WRAP_GAP, LYRIC_WRAP_GAP_TIGHT, LYRIC_PADDING, PLAYING_RAMP, SEEK_HEIGHT, TEXT_SCALE,
    TRANSPORT_SIZE,
};
use fluyer_pxui::view::{Ctx, Hit, View};
use fluyer_pxui::widgets::art;
use fluyer_pxui::widgets::button::Button;
use fluyer_pxui::widgets::image::{Image, Sprite};
use fluyer_pxui::widgets::input::Input;
use fluyer_pxui::widgets::list::ListView;
use fluyer_pxui::widgets::seek::SeekBar;
use fluyer_pxui::widgets::text::Text;

/// Hit-token id scheme. The app maps these to `core::model::Action`.
pub const ID_PREV: u64 = 10;
pub const ID_PLAY: u64 = 11;
pub const ID_NEXT: u64 = 12;
pub const ID_SEEK: u64 = 20;
pub const ID_INPUT: u64 = 30;
pub const ID_FOLDER: u64 = 31;
pub const ID_NOW_PLAYING: u64 = 32;
/// A click on list row `i` returns `Hit(ROW_BASE + i)`.
pub const ROW_BASE: u64 = 1_000;

/// Shown in the now-playing plate before anything has played.
pub const NOW_PLAYING_IDLE: &str = "Nothing playing";

/// Screen = top bar (folder + search), list, control bar pinned to the bottom.
const SCREEN: [Track; 3] = [Track::Fixed(INPUT_HEIGHT), Track::Flex(1), Track::Fixed(BAR_HEIGHT)];
const SCREEN_STACKED: [Track; 3] =
    [Track::Fixed(INPUT_HEIGHT), Track::Flex(1), Track::Fixed(BAR_HEIGHT_STACKED)];
/// Lyric page = cover+lyrics stage above the same bottom control bar.
const LYRIC_SCREEN: [Track; 2] = [Track::Flex(1), Track::Fixed(BAR_HEIGHT)];
const LYRIC_SCREEN_STACKED: [Track; 2] = [Track::Flex(1), Track::Fixed(BAR_HEIGHT_STACKED)];
const LYRIC_SPLIT: [Track; 2] = [Track::Flex(2), Track::Flex(3)];
/// Top bar = square folder button on the left, search field takes the rest.
const TOP: [Track; 2] = [Track::Fixed(TRANSPORT_SIZE), Track::Flex(1)];
/// Bar = seek strip above the transport row (name on the left of it).
const BAR: [Track; 2] = [Track::Fixed(SEEK_HEIGHT), Track::Fixed(TRANSPORT_SIZE)];
/// Stacked bar (phones) = seek, full-width title plate, transport row.
const BAR_STACKED: [Track; 3] =
    [Track::Fixed(SEEK_HEIGHT), Track::Fixed(NAME_HEIGHT), Track::Fixed(TRANSPORT_SIZE)];
/// Stacked transport row = the three buttons, centered.
const TRANSPORT_STACKED: [Track; 3] = [
    Track::Fixed(TRANSPORT_SIZE),
    Track::Fixed(TRANSPORT_SIZE),
    Track::Fixed(TRANSPORT_SIZE),
];
/// Transport row = name takes the slack, three square buttons on the right.
const TRANSPORT: [Track; 4] = [
    Track::Flex(1),
    Track::Fixed(TRANSPORT_SIZE),
    Track::Fixed(TRANSPORT_SIZE),
    Track::Fixed(TRANSPORT_SIZE),
];

/// Transport icon tinted with the foreground colour. Baked sprite comes from
/// pxui, so the binary never names a generated module or an icon size.
fn icon(sprite: Sprite) -> Image {
    Image::new(sprite, FOREGROUND, ART_SCALE)
}

/// Every rect the frame needs, computed from the window area alone.
struct Rects {
    folder: Rect,
    input: Rect,
    list: Rect,
    seek: Rect,
    name: Rect,
    buttons: [Rect; 3],
}

fn areas(area: Rect) -> Rects {
    let mut screen = [Rect::default(); 3];
    let screen_tracks: &[Track] =
        if font::is_narrow() { &SCREEN_STACKED } else { &SCREEN };
    layout::column(area, screen_tracks, 0, 0, &mut screen);

    let mut top = [Rect::default(); 2];
    layout::row(screen[0], &TOP, INPUT_MARGIN, INPUT_MARGIN, &mut top);

    if font::is_narrow() {
        // Phone: title plate spans its own row above the buttons, so a long
        // track name is not squeezed into the button row.
        let mut bar = [Rect::default(); 3];
        layout::column(screen[2], &BAR_STACKED, BAR_GAP, BAR_PADDING, &mut bar);
        let mut row = [Rect::default(); 3];
        layout::row(bar[2], &TRANSPORT_STACKED, BAR_GAP, 0, &mut row);
        let shift = (bar[2].w - row[2].w - 2 * BAR_GAP) / 2;
        for r in &mut row {
            r.x += shift;
        }
        return Rects {
            folder: top[0],
            input: top[1],
            list: screen[1],
            seek: bar[0],
            name: bar[1],
            buttons: row,
        };
    }

    let mut bar = [Rect::default(); 2];
    layout::column(screen[2], &BAR, BAR_GAP, BAR_PADDING, &mut bar);

    // Transport row: the bar's own padding already insets it, so pad 0 here
    // keeps the buttons full-height (padding would shrink their cross axis).
    let mut row = [Rect::default(); 4];
    layout::row(bar[1], &TRANSPORT, BAR_GAP, 0, &mut row);
    Rects {
        folder: top[0],
        input: top[1],
        list: screen[1],
        seek: bar[0],
        name: row[0],
        buttons: [row[1], row[2], row[3]],
    }
}

/// The retained tree (a `Ui` is a Screen). Built once at startup.
pub struct Ui {
    pub folder: Button,
    pub input: Input,
    pub list: ListView,
    pub track: Text,
    pub prev: Button,
    pub play: Button,
    pub next: Button,
    pub seek: SeekBar,
    pub lyrics_open: bool,
    pub lyrics_scroll: i32,
    details: Option<(String, TrackDetails)>,
    lyrics_rx: Option<(String, Receiver<Option<Vec<LyricLine>>>)>,
    cover_rx: Option<(String, Receiver<Option<CoverArt>>)>,
}

impl Ui {
    pub fn is_fetching(&self) -> bool {
        self.lyrics_rx.is_some() || self.cover_rx.is_some()
    }

    pub fn poll_details(&mut self) -> bool {
        let mut changed = false;
        if let Some((path, rx)) = &self.lyrics_rx {
            match rx.try_recv() {
                Ok(fetched) => {
                    let target = path.clone();
                    self.lyrics_rx = None;
                    if let Some(lines) = fetched {
                        if let Some((cur, d)) = self.details.as_mut() {
                            if *cur == target {
                                d.lyrics = lines;
                                d.needs_fetch = false;
                            }
                        }
                    }
                    changed = true;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.lyrics_rx = None;
                    changed = true;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some((path, rx)) = &self.cover_rx {
            match rx.try_recv() {
                Ok(fetched) => {
                    let target = path.clone();
                    self.cover_rx = None;
                    if let Some(cov) = fetched {
                        if let Some((cur, d)) = self.details.as_mut() {
                            if *cur == target {
                                d.cover = Some(cov);
                                d.needs_cover_fetch = false;
                            }
                        }
                    }
                    changed = true;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.cover_rx = None;
                    changed = true;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        changed
    }

    fn button(&self, s: usize) -> &Button {
        match s {
            0 => &self.prev,
            1 => &self.play,
            _ => &self.next,
        }
    }
}

/// The retained tree (a `Ui` is a Screen).
pub fn build() -> Ui {
    let list = ListView::new(ROW_BASE, LIST_PADDING_X, LIST_PADDING_Y, LIST_ROW_GAP);

    let mut track = Text::new("");
    track.wood = false;
    track.scale = 1;
    track.fg = ACCENT;

    Ui {
        folder: Button::new(ID_FOLDER, Some(icon(art::icons::folder()))),
        input: Input::new(ID_INPUT, "Search..."),
        list,
        track,
        prev: Button::new(ID_PREV, Some(icon(art::icons::prev()))),
        play: Button::new(ID_PLAY, Some(icon(art::icons::play()))),
        next: Button::new(ID_NEXT, Some(icon(art::icons::next()))),
        seek: SeekBar { rect: Rect::default(), pos: 0.0, len: 0.0, id: ID_SEEK },
        lyrics_open: false,
        lyrics_scroll: 0,
        details: None,
        lyrics_rx: None,
        cover_rx: None,
    }
}

/// List viewport height and row stride (px): the only list metrics the model
/// needs for pixel scrolling.
pub fn list_metrics(ui: &Ui, area: Rect) -> (i32, i32) {
    (areas(area).list.h, ui.list.stride())
}

/// Topmost node claiming a design-space point. App maps the `Hit` id to an action.
pub fn hit(ui: &Ui, area: Rect, x: i32, y: i32) -> Option<Hit> {
    let r = areas(area);
    let p = (x, y);
    for s in 0..3 {
        if let Some(h) = ui.button(s).hit(p, r.buttons[s]) {
            return Some(h);
        }
    }
    if r.seek.contains(x, y) {
        return Some(Hit(ID_SEEK));
    }
    if r.name.contains(x, y) {
        return Some(Hit(ID_NOW_PLAYING));
    }
    if ui.lyrics_open {
        return None;
    }
    ui.folder
        .hit(p, r.folder)
        .or_else(|| ui.input.hit(p, r.input))
        .or_else(|| ui.list.hit(p, r.list))
}

/// Seek fraction under `x`, from the same rects the render pass uses.
pub fn seek_frac(area: Rect, x: i32) -> f64 {
    let r = areas(area).seek;
    if r.w <= 0 {
        return 0.0;
    }
    ((x - r.x) as f64 / r.w as f64).clamp(0.0, 1.0)
}

/// Project model into the tree and draw everything.
/// Keep the icon art in step with the responsive pick (`set_narrow` runs on
/// every resize, and the sprites are chosen at build time in `Ui::new`).
fn sync_icons(ui: &mut Ui) {
    let sprites = [
        art::icons::folder(),
        art::icons::prev(),
        art::icons::play(),
        art::icons::next(),
    ];
    for (img, sprite) in [
        ui.folder.icon.as_mut(),
        ui.prev.icon.as_mut(),
        ui.play.icon.as_mut(),
        ui.next.icon.as_mut(),
    ]
    .into_iter()
    .zip(sprites)
    {
        if let Some(img) = img {
            img.sprite = sprite;
        }
    }
}

pub fn render(ui: &mut Ui, model: &Model, area: Rect, c: &mut Canvas, ctx: &Ctx) {
    let r = areas(area);
    sync_icons(ui);
    c.clear_dither(CANVAS_BACKGROUND, CANVAS_BACKGROUND_BOTTOM, DITHER_SCALE);

    if ui.lyrics_open {
        let mut stage = [Rect::default(); 2];
        let lyric_tracks: &[Track] =
            if font::is_narrow() { &LYRIC_SCREEN_STACKED } else { &LYRIC_SCREEN };
        layout::column(area, lyric_tracks, 0, 0, &mut stage);
        render_lyrics_page(ui, model, stage[0], c);
    } else {
        ui.folder.render(c, ctx, r.folder);
        ui.input.render(c, ctx, r.input);

        if model.loading {
            draw_center_status(c, r.list, "Loading...");
        } else if model.view.is_empty() {
            let msg = if model.query().is_empty() { "No tracks" } else { "No matching tracks" };
            draw_center_status(c, r.list, msg);
        } else {
            ui.list.count = model.view.len();
            ui.list.scroll = model.offset;
            ui.list.selected = model.selected;
            ui.list.playing = model.playing_view();
            ui.list.render_with(c, r.list, |i| {
                model.track_index(i).and_then(|t| model.library.label(t)).unwrap_or("")
            });
        }
    }

    // Now playing on a flat plate, always present: idle shows a placeholder so
    // the bar layout never shifts.
    art::draw_flat(c, r.name, &PLAYING_RAMP);
    ui.track.fg = ACCENT;
    let inner = Rect::new(
        r.name.x + BAR_GAP,
        r.name.y,
        (r.name.w - 2 * BAR_GAP).max(0),
        r.name.h,
    );
    let label = model.current_label().unwrap_or(NOW_PLAYING_IDLE);
    ui.track.set(&font::fit_text(label, inner.w, TEXT_SCALE));
    ui.track.render(c, ctx, inner);

    ui.prev.render(c, ctx, r.buttons[0]);
    if let Some(img) = &mut ui.play.icon {
        img.sprite = if model.player.playing { art::icons::pause() } else { art::icons::play() };
    }
    ui.play.render(c, ctx, r.buttons[1]);
    ui.next.render(c, ctx, r.buttons[2]);

    ui.seek.rect = r.seek;
    (ui.seek.pos, ui.seek.len) = model.player.progress();
    ui.seek.render(c, ctx, r.seek);

    c.mark_all();
}

/// Export a 1:1 unscaled PNG of the current design-px buffer.
pub fn export_png(ui: &mut Ui, model: &Model, w: i32, h: i32, area: Rect) -> Option<Vec<u8>> {
    if w <= 0 || h <= 0 {
        return None;
    }
    let mut buf = vec![0u32; (w * h) as usize];
    let mut c = Canvas::new(&mut buf, w, h);
    render(ui, model, area, &mut c, &Ctx::default());
    encode_png(&buf, w as u32, h as u32)
}

/// Export a Pixel Studio `.psp` (v2) with every UI component on its own layer.
pub fn export_psp(
    ui: &mut Ui,
    model: &Model,
    w: i32,
    h: i32,
    area: Rect,
    name: &str,
) -> Option<Vec<u8>> {
    if w <= 0 || h <= 0 {
        return None;
    }
    let r = areas(area);
    let ctx = Ctx::default();
    let mut layers: Vec<(&str, Vec<u32>)> = Vec::new();

    macro_rules! push_layer {
        ($label:expr, |$c:ident| $body:expr) => {{
            let mut buf = vec![0u32; (w * h) as usize];
            let mut $c = Canvas::new(&mut buf, w, h);
            $body;
            layers.push(($label, buf));
        }};
    }

    push_layer!("Background", |c| {
        c.clear_dither(CANVAS_BACKGROUND, CANVAS_BACKGROUND_BOTTOM, DITHER_SCALE);
    });

    if ui.lyrics_open {
        let mut stage = [Rect::default(); 2];
        layout::column(area, &LYRIC_SCREEN, 0, 0, &mut stage);
        let mut panes = [Rect::default(); 2];
        layout::row(stage[0], &LYRIC_SPLIT, LYRIC_GAP, LYRIC_PADDING, &mut panes);
        push_layer!("Cover Art", |c| render_cover_pane(ui, model, panes[0], &mut c));
        push_layer!("Lyrics", |c| render_lyrics_pane(ui, model, panes[1], &mut c));
    } else {
        push_layer!("Folder Button", |c| ui.folder.render(&mut c, &ctx, r.folder));
        push_layer!("Search Input", |c| ui.input.render(&mut c, &ctx, r.input));
        push_layer!("List", |c| {
            if model.loading {
                draw_center_status(&mut c, r.list, "Loading...");
            } else if model.view.is_empty() {
                let msg = if model.query().is_empty() { "No tracks" } else { "No matching tracks" };
                draw_center_status(&mut c, r.list, msg);
            } else {
                ui.list.count = model.view.len();
                ui.list.scroll = model.offset;
                ui.list.selected = model.selected;
                ui.list.playing = model.playing_view();
                ui.list.render_with(&mut c, r.list, |i| {
                    model.track_index(i).and_then(|t| model.library.label(t)).unwrap_or("")
                });
            }
        });
    }

    push_layer!("Now Playing", |c| {
        art::draw_flat(&mut c, r.name, &PLAYING_RAMP);
        ui.track.fg = ACCENT;
        let inner = Rect::new(
            r.name.x + BAR_GAP,
            r.name.y,
            (r.name.w - 2 * BAR_GAP).max(0),
            r.name.h,
        );
        let label = model.current_label().unwrap_or(NOW_PLAYING_IDLE);
        ui.track.set(&font::fit_text(label, inner.w, TEXT_SCALE));
        ui.track.render(&mut c, &ctx, inner);
    });
    push_layer!("Button Prev", |c| ui.prev.render(&mut c, &ctx, r.buttons[0]));
    push_layer!("Button Play", |c| {
        if let Some(img) = &mut ui.play.icon {
            img.sprite = if model.player.playing { art::icons::pause() } else { art::icons::play() };
        }
        ui.play.render(&mut c, &ctx, r.buttons[1]);
    });
    push_layer!("Button Next", |c| ui.next.render(&mut c, &ctx, r.buttons[2]));
    push_layer!("Seek Bar", |c| {
        ui.seek.rect = r.seek;
        (ui.seek.pos, ui.seek.len) = model.player.progress();
        ui.seek.render(&mut c, &ctx, r.seek);
    });

    build_psp(name, w, h, &layers)
}

fn encode_png(px: &[u32], w: u32, h: u32) -> Option<Vec<u8>> {
    let mut rgba = Vec::with_capacity(px.len() * 4);
    for &p in px {
        rgba.push(((p >> 16) & 0xFF) as u8);
        rgba.push(((p >> 8) & 0xFF) as u8);
        rgba.push((p & 0xFF) as u8);
        rgba.push(((p >> 24) & 0xFF) as u8);
    }
    #[cfg(any(target_os = "macos", target_os = "android"))]
    {
        extern "C" {
            fn fl_img_encode_png(rgba: *const u8, w: i32, h: i32, out_len: *mut i32) -> *mut u8;
            fn fl_img_free(p: *mut u8);
        }
        let mut len = 0i32;
        let ptr = unsafe { fl_img_encode_png(rgba.as_ptr(), w as i32, h as i32, &mut len) };
        if ptr.is_null() || len <= 0 {
            return None;
        }
        let out = unsafe { std::slice::from_raw_parts(ptr, len as usize).to_vec() };
        unsafe { fl_img_free(ptr) };
        Some(out)
    }
    #[cfg(not(any(target_os = "macos", target_os = "android")))]
    {
        use image::codecs::png::PngEncoder;
        use image::{ColorType, ImageEncoder};
        let mut out = Vec::new();
        PngEncoder::new(&mut out).write_image(&rgba, w, h, ColorType::Rgba8.into()).ok()?;
        Some(out)
    }
}

fn b64_encode(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = *chunk.get(1).unwrap_or(&0) as usize;
        let b2 = *chunk.get(2).unwrap_or(&0) as usize;
        s.push(T[b0 >> 2] as char);
        s.push(T[((b0 & 3) << 4) | (b1 >> 4)] as char);
        s.push(if chunk.len() > 1 { T[((b1 & 15) << 2) | (b2 >> 6)] as char } else { '=' });
        s.push(if chunk.len() > 2 { T[b2 & 63] as char } else { '=' });
    }
    s
}

fn json_esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn build_psp(name: &str, w: i32, h: i32, layers: &[(&str, Vec<u32>)]) -> Option<Vec<u8>> {
    use std::fmt::Write as _;
    let mut layers_json = String::new();
    for (idx, (lname, px)) in layers.iter().enumerate() {
        let png = encode_png(px, w as u32, h as u32)?;
        let b64 = b64_encode(&png);
        let history = format!("{{\"Actions\":[],\"Index\":0,\"_source\":\"{b64}\"}}");
        if idx > 0 {
            layers_json.push(',');
        }
        let _ = write!(
            layers_json,
            "{{\"Id\":\"flp{:029x}\",\"Name\":\"{}\",\"Opacity\":1.0,\"Hidden\":false,\"Linked\":false,\"LinkedFrameIndex\":-1,\"CelAbsent\":false,\"Outline\":0,\"Lock\":0,\"Sx\":0,\"Sy\":0,\"Scripts\":[],\"Version\":1,\"_historyJson\":\"{}\"}}",
            idx + 1,
            json_esc(lname),
            json_esc(&history)
        );
    }

    let doc = format!(
        "{{\"Version\":2,\"Id\":\"flp00000000000000000000000000001\",\"Name\":\"{}\",\"Source\":\"\",\"Width\":{},\"Height\":{},\"Type\":0,\"Clips\":[{{\"Id\":\"flp00000000000000000000000000002\",\"Name\":\"Clip 1\",\"Frames\":[{{\"Id\":\"flp00000000000000000000000000003\",\"Delay\":0.3,\"Layers\":[{}],\"LayerGroups\":[],\"ActiveLayerIndex\":0}}],\"LayerTypes\":[],\"FrameGroups\":[],\"ActiveFrameIndex\":0}}],\"Background\":true,\"BackgroundColor\":{{\"r\":0.0,\"g\":0.0,\"b\":0.0,\"a\":0.0}},\"TileMode\":false,\"TileFade\":50,\"ActiveClipIndex\":0}}",
        json_esc(name),
        w,
        h,
        layers_json
    );
    Some(doc.into_bytes())
}

/// Seek strip only: a playing tick costs one strip, not a full frame.
pub fn render_progress(ui: &mut Ui, model: &Model, area: Rect, c: &mut Canvas) {
    let r = areas(area);
    ui.seek.rect = r.seek;
    (ui.seek.pos, ui.seek.len) = model.player.progress();
    let ctx = Ctx::default();
    ui.seek.render(c, &ctx, r.seek);
}

fn render_lyrics_page(ui: &mut Ui, model: &Model, area: Rect, c: &mut Canvas) {
    let mut panes = [Rect::default(); 2];
    if font::is_narrow() {
        // Phone: square art spanning the full width on top, lyrics below it
        // (the transport bar stays pinned under this whole page). The fixed
        // track is the square's own content width so the plate does not leave
        // slack above it or a wide gap before the lyrics.
        let content_w = (area.w - 2 * LYRIC_PADDING).max(0);
        let side = content_w.min((area.h - 2 * LYRIC_PADDING).max(0));
        layout::column(area, &[Track::Fixed(side), Track::Flex(1)], BAR_GAP, LYRIC_PADDING, &mut panes);
        render_cover_pane(ui, model, panes[0], c);
        render_lyrics_pane(ui, model, panes[1], c);
        return;
    }
    layout::row(area, &LYRIC_SPLIT, LYRIC_GAP, LYRIC_PADDING, &mut panes);
    render_cover_pane(ui, model, panes[0], c);
    render_lyrics_pane(ui, model, panes[1], c);
}

fn sync_details(ui: &mut Ui, model: &Model) {
    let cur_path = model.player.current.and_then(|i| model.library.path(i));
    if let Some(p) = cur_path {
        if ui.details.as_ref().map(|(k, _)| k.as_str()) != Some(p) {
            let d = library::load_details(p);
            ui.lyrics_rx = None;
            ui.cover_rx = None;
            if d.needs_fetch {
                if let (Some(artist), Some(title)) = (d.artist.clone(), d.title.clone()) {
                    let album = d.album.clone();
                    let dur = model.player.progress().1;
                    let path_owned = p.to_string();
                    let (tx, rx) = mpsc::channel();
                    ui.lyrics_rx = Some((path_owned.clone(), rx));
                    std::thread::spawn(move || {
                        let res = library::fetch_lrclib(
                            &path_owned,
                            &artist,
                            &title,
                            album.as_deref(),
                            dur,
                        );
                        let _ = tx.send(res);
                    });
                }
            }
            if d.needs_cover_fetch {
                if let Some(artist) = d.artist.clone() {
                    let album = d.album.clone();
                    let title = d.title.clone();
                    let path_owned = p.to_string();
                    let (tx, rx) = mpsc::channel();
                    ui.cover_rx = Some((path_owned.clone(), rx));
                    std::thread::spawn(move || {
                        let res = library::fetch_cover(
                            &path_owned,
                            &artist,
                            album.as_deref(),
                            title.as_deref(),
                        );
                        let _ = tx.send(res);
                    });
                }
            }
            ui.details = Some((p.to_string(), d));
            ui.lyrics_scroll = 0;
        }
    } else {
        ui.details = None;
        ui.lyrics_rx = None;
        ui.cover_rx = None;
    }
}

fn render_cover_pane(ui: &mut Ui, model: &Model, left: Rect, c: &mut Canvas) {
    sync_details(ui, model);
    // Cover art framed like the Now Playing plate: a fraction of the pane on
    // desktop, the full square (already sized to the width) on phones.
    let side = if font::is_narrow() {
        left.w.min(left.h).max(0)
    } else {
        (left.w.min(left.h) * COVER_SIZE_NUM / COVER_SIZE_DEN).max(0)
    };
    // Phones top-align the plate (the pane is already the square); the wide
    // split centers it in the taller left column.
    let sq = if font::is_narrow() {
        Rect::new(left.x + (left.w - side) / 2, left.y, side, side)
    } else {
        Rect::new(left.x + (left.w - side) / 2, left.y + (left.h - side) / 2, side, side)
    };
    art::draw_flat(c, sq, &PLAYING_RAMP);
    if let Some(cover) = ui.details.as_mut().and_then(|(_, d)| d.cover.as_mut()) {
        let pad = COVER_INSET;
        let inner = Rect::new(sq.x + pad, sq.y + pad, (sq.w - 2 * pad).max(0), (sq.h - 2 * pad).max(0));
        let px = cover.pixels(
            inner.w,
            inner.h,
            &COVER_PALETTE,
            COVER_DITHER,
            COVER_SATURATION,
            COVER_CONTRAST,
        );
        c.blit_scaled(px, inner.w, inner.h, inner);
    } else {
        let msg = if ui.cover_rx.is_some() { "Loading..." } else { "No cover" };
        draw_center_status(c, sq, msg);
    }
}

fn render_lyrics_pane(ui: &mut Ui, model: &Model, right: Rect, c: &mut Canvas) {
    sync_details(ui, model);
    let Some((_, details)) = ui.details.as_ref() else {
        draw_center_status(c, right, "No lyrics");
        return;
    };
    if details.lyrics.is_empty() {
        let msg = if ui.lyrics_rx.is_some() { "Loading..." } else { "No lyrics" };
        draw_center_status(c, right, msg);
        return;
    }

    // Phones keep the tight default; desktop drops the descender slack and
    // spends it on leading, so lines read wider apart at the same glyph size.
    // `wrap_h` is the stride inside one lyric; `line_h` the stride between
    // separate lyrics (an extra paragraph gap on top of the wrap stride).
    let narrow = font::is_narrow();
    let cap = font::lyrics::ink_bounds("H", TEXT_SCALE);
    let wrap_h = cap.h + if narrow { LYRIC_WRAP_GAP_TIGHT } else { LYRIC_WRAP_GAP };
    let line_h = wrap_h + LYRIC_LINE_GAP_WIDE;
    let timed = details.lyrics.iter().any(|l| l.time.is_some());
    let pos = model.player.progress().0;
    let active_idx = if timed {
        details.lyrics.iter().rposition(|l| l.time.is_some_and(|t| t <= pos))
    } else {
        None
    };

    // Build wrapped visual lines as `(text, is_active, y_offset)`, where the
    // offset grows by the wrap stride inside a lyric and by the full stride
    // between lyrics.
    let mut visual: Vec<(String, bool, i32)> = Vec::new();
    let mut active_span: Option<(i32, i32)> = None;
    let mut total_h = 0;
    for (idx, line) in details.lyrics.iter().enumerate() {
        if idx > 0 {
            total_h += line_h;
        }
        let is_active = active_idx == Some(idx);
        let text = if line.text.is_empty() { "..." } else { line.text.as_str() };
        let start = total_h;
        for (n, w) in wrap_text(text, right.w.max(1)).into_iter().enumerate() {
            if n > 0 {
                total_h += wrap_h;
            }
            visual.push((w, is_active, total_h));
        }
        if is_active {
            active_span = Some((start, total_h - start + wrap_h));
        }
    }
    total_h += wrap_h;

    let max_scroll = (total_h - right.h).max(0);
    let (y_base, scroll) = if timed {
        let (start, block_h) = active_span.unwrap_or((0, wrap_h));
        // Phones pin the active block to the top; wide screens center it.
        let center = if narrow { 0 } else { (right.h - block_h).max(0) / 2 };
        (right.y, start - center)
    } else if max_scroll == 0 {
        let y = if narrow { right.y } else { right.y + (right.h - total_h) / 2 };
        (y, 0)
    } else {
        ui.lyrics_scroll = ui.lyrics_scroll.clamp(0, max_scroll);
        (right.y, ui.lyrics_scroll)
    };

    let prev = c.clip();
    c.set_clip(right);
    for (text, active, off) in visual.iter() {
        let y_box = y_base + *off - scroll;
        if y_box + wrap_h <= right.y {
            continue;
        }
        if y_box >= right.y + right.h {
            break;
        }
        let ty = y_box + (wrap_h - cap.h) / 2 - cap.y;
        let fg = if *active { INPUT_BORDER_FOCUS } else { LIST_TEXT };
        font::lyrics::draw(c, text, right.x, ty, TEXT_SCALE, fg);
    }
    c.set_clip(prev);
}

fn wrap_text(s: &str, max_w: i32) -> Vec<String> {
    if s.is_empty() {
        return vec![String::new()];
    }
    let mut out = Vec::new();
    let mut cur = String::new();
    for word in s.split_whitespace() {
        let cand = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if !cur.is_empty() && font::lyrics::text_width(&cand, TEXT_SCALE) > max_w {
            out.push(cur);
            cur = word.to_string();
        } else {
            cur = cand;
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn draw_center_status(c: &mut Canvas, area: Rect, msg: &str) {
    let fitted = font::fit_text(msg, (area.w - 2 * LIST_PADDING_X).max(0), TEXT_SCALE);
    let ink = font::ink_bounds(&fitted, TEXT_SCALE);
    let cap = font::ink_bounds("H", TEXT_SCALE);
    let x = area.x + (area.w - ink.w) / 2 - ink.x;
    let y = area.y + (area.h - cap.h) / 2 - cap.y;
    font::draw(c, &fitted, x, y, TEXT_SCALE, INPUT_PLACEHOLDER);
}

