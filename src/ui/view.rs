// ui: composition. Declares the flex tree (no rect maths here — pxui::layout
// computes it), owns the retained widgets, and routes pointer hits.
// Never calls the OS or audio.

use crate::core::library;
use crate::core::model::Model;
use fluyer_pxui::font;
use fluyer_pxui::gfx::{ramp, rgb, Canvas, Color, Rect};
use fluyer_pxui::layout::{self, Track};
use fluyer_pxui::theme::{
    ACCENT, ART_SCALE, BAR_BACKGROUND, BAR_GAP, BAR_HEIGHT, BAR_PADDING, CANVAS_BACKGROUND,
    FLAT_STOPS, FOREGROUND, INPUT_HEIGHT, INPUT_MARGIN, INPUT_PLACEHOLDER, LIST_PADDING_X,
    LIST_PADDING_Y, LIST_ROW_GAP, PLAYING_RAMP, SEEK_HEIGHT, TEXT_SCALE, TRANSPORT_SIZE,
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
/// A click on list row `i` returns `Hit(ROW_BASE + i)`.
pub const ROW_BASE: u64 = 1_000;

/// Shown in the now-playing plate before anything has played.
pub const NOW_PLAYING_IDLE: &str = "Nothing playing";

/// Screen = top bar (folder + search), list, control bar pinned to the bottom.
const SCREEN: [Track; 3] = [Track::Fixed(INPUT_HEIGHT), Track::Flex(1), Track::Fixed(BAR_HEIGHT)];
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
    /// Cached `(path, (ramp, fg))` for the playing track's cover art palette.
    art_palette: Option<(String, Option<([Color; 256], Color)>)>,
}

impl Ui {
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
        art_palette: None,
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
    c.clear(CANVAS_BACKGROUND);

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

    c.fill(r.bar, BAR_BACKGROUND);

    // Now playing on a flat plate, always present: idle shows a placeholder so
    // the bar layout never shifts. When playing, derive plate + text palette
    // from cover art (cached per track path).
    let cur_path = model.player.current.and_then(|i| model.library.path(i));
    if let Some(p) = cur_path {
        if ui.art_palette.as_ref().map(|(k, _)| k.as_str()) != Some(p) {
            let pal = library::cover_colors(p).map(|(bg, fg)| (cover_ramp(bg), rgb(fg[0], fg[1], fg[2])));
            ui.art_palette = Some((p.to_string(), pal));
        }
    } else {
        ui.art_palette = None;
    }
    let (plate_ramp, text_fg) = ui
        .art_palette
        .as_ref()
        .and_then(|(_, pal)| pal.as_ref())
        .map(|(r, fg)| (r, *fg))
        .unwrap_or((&PLAYING_RAMP, ACCENT));

    art::draw_flat(c, r.name, plate_ramp);
    ui.track.fg = text_fg;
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

fn cover_ramp(bg: [u8; 3]) -> [Color; 256] {
    let scale = |f: f32| {
        rgb(
            (bg[0] as f32 * f).clamp(0.0, 255.0) as u8,
            (bg[1] as f32 * f).clamp(0.0, 255.0) as u8,
            (bg[2] as f32 * f).clamp(0.0, 255.0) as u8,
        )
    };
    let hi = rgb(
        (bg[0] as f32 + (255.0 - bg[0] as f32) * 0.2).min(255.0) as u8,
        (bg[1] as f32 + (255.0 - bg[1] as f32) * 0.2).min(255.0) as u8,
        (bg[2] as f32 + (255.0 - bg[2] as f32) * 0.2).min(255.0) as u8,
    );
    ramp(FLAT_STOPS, [scale(0.5), scale(0.5), scale(0.8), rgb(bg[0], bg[1], bg[2]), hi])
}

fn draw_center_status(c: &mut Canvas, area: Rect, msg: &str) {
    let fitted = font::fit_text(msg, (area.w - 2 * LIST_PADDING_X).max(0), TEXT_SCALE);
    let ink = font::ink_bounds(&fitted, TEXT_SCALE);
    let cap = font::ink_bounds("H", TEXT_SCALE);
    let x = area.x + (area.w - ink.w) / 2 - ink.x;
    let y = area.y + (area.h - cap.h) / 2 - cap.y;
    font::draw(c, &fitted, x, y, TEXT_SCALE, INPUT_PLACEHOLDER);
}

