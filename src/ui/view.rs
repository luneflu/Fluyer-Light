// ui: composition. Declares the flex tree (no rect maths here — pxui::layout
// computes it), owns the retained widgets, and routes pointer hits.
// Never calls the OS or audio.

use crate::core::library;
use crate::core::model::Model;
use fluyer_pxui::gfx::{Canvas, Rect};
use fluyer_pxui::layout::{self, Track};
use fluyer_pxui::theme::{
    ACCENT, BAR_BACKGROUND, BAR_GAP, BAR_HEIGHT, BAR_PADDING, CANVAS_BACKGROUND, FOREGROUND,
    ICON_SCALE, LIST_PADDING_X, LIST_PADDING_Y, LIST_ROW_GAP, PLAYING_RAMP, SEEK_HEIGHT,
    TEXT_SCALE, TRANSPORT_SIZE,
};
use fluyer_pxui::view::{Ctx, Hit, View};
use fluyer_pxui::widgets::art;
use fluyer_pxui::widgets::button::Button;
use fluyer_pxui::widgets::image::{Image, Sprite};
use fluyer_pxui::widgets::list::ListView;
use fluyer_pxui::widgets::seek::SeekBar;
use fluyer_pxui::widgets::text::Text;

/// Hit-token id scheme. The app maps these to `core::model::Action`.
pub const ID_PREV: u64 = 10;
pub const ID_PLAY: u64 = 11;
pub const ID_NEXT: u64 = 12;
pub const ID_SEEK: u64 = 20;
/// A click on list row `i` returns `Hit(ROW_BASE + i)`.
pub const ROW_BASE: u64 = 1_000;

/// Screen = list on top, control bar pinned to the bottom.
const SCREEN: [Track; 2] = [Track::Flex(1), Track::Fixed(BAR_HEIGHT)];
/// Bar = seek strip above the transport row.
const BAR: [Track; 2] = [Track::Fixed(SEEK_HEIGHT), Track::Fixed(TRANSPORT_SIZE)];
/// Transport row = name takes the slack, three square buttons on the right.
const TRANSPORT: [Track; 4] = [
    Track::Flex(1),
    Track::Fixed(TRANSPORT_SIZE),
    Track::Fixed(TRANSPORT_SIZE),
    Track::Fixed(TRANSPORT_SIZE),
];

/// Baked icon mask -> tinted Image.
fn icon(px: &'static [u32], w: i32, h: i32) -> Image {
    Image::new(Sprite { px, w, h }, FOREGROUND, ICON_SCALE)
}

/// Every rect the frame needs, computed from the window area alone.
struct Rects {
    list: Rect,
    bar: Rect,
    seek: Rect,
    name: Rect,
    buttons: [Rect; 3],
}

fn areas(area: Rect) -> Rects {
    let mut screen = [Rect::default(); 2];
    layout::column(area, &SCREEN, 0, 0, &mut screen);

    let mut bar = [Rect::default(); 2];
    layout::column(screen[1], &BAR, BAR_GAP, BAR_PADDING, &mut bar);

    // Transport row: the bar's own padding already insets it, so pad 0 here
    // keeps the buttons full-height (padding would shrink their cross axis).
    let mut row = [Rect::default(); 4];
    layout::row(bar[1], &TRANSPORT, BAR_GAP, 0, &mut row);
    Rects {
        list: screen[0],
        bar: screen[1],
        seek: bar[0],
        name: row[0],
        buttons: [row[1], row[2], row[3]],
    }
}

/// The retained tree (a `Ui` is a Screen). Built once per library.
pub struct Ui {
    pub list: ListView,
    pub track: Text,
    pub prev: Button,
    pub play: Button,
    pub next: Button,
    pub seek: SeekBar,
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

/// One `Box<dyn View>` row per track, so the list can position/clip them.
pub fn build(labels: &[&str]) -> Ui {
    let mut list = ListView::new(ROW_BASE, LIST_PADDING_X, LIST_PADDING_Y, LIST_ROW_GAP);
    let children: Vec<Box<dyn View>> = labels
        .iter()
        .map(|l| {
            let mut t = Text::new(*l);
            t.wood = false; // plates carry the colour; ink is a flat tint
            Box::new(t) as Box<dyn View>
        })
        .collect();
    list.set_children(children);

    let mut track = Text::new("");
    track.wood = false;
    track.scale = TEXT_SCALE;
    track.fg = ACCENT;

    Ui {
        list,
        track,
        prev: Button::new(ID_PREV, Some(icon(&fluyer_pxui::icons::PREVIOUS, 8, 8))),
        play: Button::new(ID_PLAY, Some(icon(&fluyer_pxui::icons::PLAY, 8, 8))),
        next: Button::new(ID_NEXT, Some(icon(&fluyer_pxui::icons::NEXT, 8, 8))),
        seek: SeekBar { rect: Rect::default(), pos: 0.0, len: 0.0, id: ID_SEEK },
    }
}

/// Rows that fit a window area: the list's height is derived, never passed in.
pub fn visible_rows(ui: &Ui, area: Rect) -> usize {
    ui.list.visible(areas(area).list.h)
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
    ui.list.hit(p, r.list)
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

    ui.list.scroll = model.scroll;
    ui.list.selected = model.selected;
    ui.list.playing = model.player.current;
    ui.list.render(c, ctx, r.list);

    c.fill(r.bar, BAR_BACKGROUND);

    // Track name on a flat plate, inset so the text clears the bevel caps.
    if let Some(path) = model.current_path() {
        art::draw_flat(c, r.name, &PLAYING_RAMP);
        ui.track.fg = ACCENT;
        let inner = Rect::new(
            r.name.x + BAR_GAP,
            r.name.y,
            (r.name.w - 2 * BAR_GAP).max(0),
            r.name.h,
        );
        ui.track.set(&fit(library::label(path), inner.w, TEXT_SCALE));
        ui.track.render(c, ctx, inner);
    }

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

/// Longest prefix that fits `room` design px, ellipsised with "..".
fn fit(text: &str, room: i32, text_scale: i32) -> String {
    if fluyer_pxui::font::text_width(text, text_scale) <= room {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let mut probe = out.clone();
        probe.push(ch);
        probe.push_str("..");
        if fluyer_pxui::font::text_width(&probe, text_scale) > room {
            break;
        }
        out.push(ch);
    }
    out.push_str("..");
    out
}
