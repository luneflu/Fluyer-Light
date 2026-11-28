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
    ACCENT, ART_SCALE, BAR_GAP, BAR_HEIGHT, BAR_PADDING, CANVAS_BACKGROUND,
    CANVAS_BACKGROUND_BOTTOM, COVER_CONTRAST, COVER_DITHER, COVER_INSET, COVER_PALETTE,
    COVER_SATURATION, COVER_SIZE_DEN, COVER_SIZE_NUM, DITHER_SCALE, FOREGROUND, INPUT_BORDER_FOCUS,
    INPUT_HEIGHT, INPUT_MARGIN, INPUT_PLACEHOLDER, LIST_PADDING_X, LIST_PADDING_Y, LIST_ROW_GAP,
    LIST_TEXT, LYRIC_GAP, LYRIC_LINE_GAP, LYRIC_PADDING, PLAYING_RAMP, SEEK_HEIGHT, TEXT_SCALE,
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
/// Lyric page = cover+lyrics stage above the same bottom control bar.
const LYRIC_SCREEN: [Track; 2] = [Track::Flex(1), Track::Fixed(BAR_HEIGHT)];
const LYRIC_SPLIT: [Track; 2] = [Track::Flex(2), Track::Flex(3)];
/// Top bar = square folder button on the left, search field takes the rest.
const TOP: [Track; 2] = [Track::Fixed(TRANSPORT_SIZE), Track::Flex(1)];
/// Bar = seek strip above the transport row.
const BAR: [Track; 2] = [Track::Fixed(SEEK_HEIGHT), Track::Fixed(TRANSPORT_SIZE)];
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
    bar: Rect,
    seek: Rect,
    name: Rect,
    buttons: [Rect; 3],
}

fn areas(area: Rect) -> Rects {
    let mut screen = [Rect::default(); 3];
    layout::column(area, &SCREEN, 0, 0, &mut screen);

    let mut top = [Rect::default(); 2];
    layout::row(screen[0], &TOP, INPUT_MARGIN, INPUT_MARGIN, &mut top);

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
        bar: screen[2],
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
        folder: Button::new(ID_FOLDER, Some(icon(art::icons::FOLDER))),
        input: Input::new(ID_INPUT, "Search..."),
        list,
        track,
        prev: Button::new(ID_PREV, Some(icon(art::icons::PREV))),
        play: Button::new(ID_PLAY, Some(icon(art::icons::PLAY))),
        next: Button::new(ID_NEXT, Some(icon(art::icons::NEXT))),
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
pub fn render(ui: &mut Ui, model: &Model, area: Rect, c: &mut Canvas, ctx: &Ctx) {
    let r = areas(area);
    c.clear_dither(CANVAS_BACKGROUND, CANVAS_BACKGROUND_BOTTOM, DITHER_SCALE);

    if ui.lyrics_open {
        let mut stage = [Rect::default(); 2];
        layout::column(area, &LYRIC_SCREEN, 0, 0, &mut stage);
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
        img.sprite = if model.player.playing { art::icons::PAUSE } else { art::icons::PLAY };
    }
    ui.play.render(c, ctx, r.buttons[1]);
    ui.next.render(c, ctx, r.buttons[2]);

    ui.seek.rect = r.seek;
    (ui.seek.pos, ui.seek.len) = model.player.progress();
    ui.seek.render(c, ctx, r.seek);

    c.mark_all();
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

    let mut panes = [Rect::default(); 2];
    layout::row(area, &LYRIC_SPLIT, LYRIC_GAP, LYRIC_PADDING, &mut panes);
    let (left, right) = (panes[0], panes[1]);

    // Left pane: smaller pixelated cover art framed like the Now Playing plate.
    let side = (left.w.min(left.h) * COVER_SIZE_NUM / COVER_SIZE_DEN).max(0);
    let sq = Rect::new(left.x + (left.w - side) / 2, left.y + (left.h - side) / 2, side, side);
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

    // Right pane: synced (LRC) or plain lyrics, wrapped to pane width.
    let Some((_, details)) = ui.details.as_ref() else {
        draw_center_status(c, right, "No lyrics");
        return;
    };
    if details.lyrics.is_empty() {
        let msg = if ui.lyrics_rx.is_some() { "Loading..." } else { "No lyrics" };
        draw_center_status(c, right, msg);
        return;
    }

    let line_h = font::LINE_HEIGHT * TEXT_SCALE + LYRIC_LINE_GAP;
    let timed = details.lyrics.iter().any(|l| l.time.is_some());
    let pos = model.player.progress().0;
    let active_idx = if timed {
        details.lyrics.iter().rposition(|l| l.time.is_some_and(|t| t <= pos))
    } else {
        None
    };

    // Build wrapped visual lines: `(text, is_active)`.
    let mut visual: Vec<(String, bool)> = Vec::new();
    let mut active_span: Option<(usize, usize)> = None;
    for (idx, line) in details.lyrics.iter().enumerate() {
        let is_active = active_idx == Some(idx);
        let text = if line.text.is_empty() { "..." } else { line.text.as_str() };
        let wrapped = wrap_text(text, right.w.max(1));
        let start = visual.len();
        for w in wrapped {
            visual.push((w, is_active));
        }
        if is_active {
            active_span = Some((start, visual.len() - start));
        }
    }

    let total_h = visual.len() as i32 * line_h;
    let max_scroll = (total_h - right.h).max(0);
    let (y_base, scroll) = if timed {
        let (start, count) = active_span.unwrap_or((0, 1));
        let block_h = (count.max(1) as i32) * line_h;
        (right.y, start as i32 * line_h - (right.h - block_h) / 2)
    } else if max_scroll == 0 {
        (right.y + (right.h - total_h) / 2, 0)
    } else {
        ui.lyrics_scroll = ui.lyrics_scroll.clamp(0, max_scroll);
        (right.y, ui.lyrics_scroll)
    };

    let prev = c.clip();
    c.set_clip(right);
    let cap = font::ink_bounds("H", TEXT_SCALE);
    for (i, (text, active)) in visual.iter().enumerate() {
        let y_box = y_base + i as i32 * line_h - scroll;
        if y_box + line_h <= right.y {
            continue;
        }
        if y_box >= right.y + right.h {
            break;
        }
        let ty = y_box + (line_h - cap.h) / 2 - cap.y;
        let fg = if *active { INPUT_BORDER_FOCUS } else { LIST_TEXT };
        font::draw(c, text, right.x, ty, TEXT_SCALE, fg);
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
        if !cur.is_empty() && font::text_width(&cand, TEXT_SCALE) > max_w {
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

