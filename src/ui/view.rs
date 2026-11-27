// ui: composition. Builds + owns the retained View tree from the library,
// projects model state into it each frame, and routes pointer hits to the app.
// Never calls the OS or audio.

use crate::core::library;
use crate::core::model::Model;
use crate::ui::layout::Layout;
use fluyer_pxui::gfx::{Canvas, Rect};
use fluyer_pxui::theme::{
    BAR_BACKGROUND, BAR_GAP, BAR_HEIGHT, BAR_PADDING, CANVAS_BACKGROUND, FOREGROUND,
    ICON_SCALE, LIST_PADDING_X, LIST_PADDING_Y, LIST_ROW_GAP, TEXT_SCALE,
};
use fluyer_pxui::view::{Ctx, Hit, View};
use fluyer_pxui::widgets::art;
use fluyer_pxui::widgets::button::Button;
use fluyer_pxui::widgets::image::{Image, Sprite};
use fluyer_pxui::widgets::list::ListView;
use fluyer_pxui::widgets::seek::SeekBar;
use fluyer_pxui::widgets::text::Text;

/// Baked icon mask -> tinted Image.
fn icon(px: &'static [u32], w: i32, h: i32) -> Image {
    Image::new(Sprite { px, w, h }, FOREGROUND, ICON_SCALE)
}

/// Hit-token id scheme. The app maps these to `core::model::Action`.
pub const ID_PREV: u64 = 10;
pub const ID_PLAY: u64 = 11;
pub const ID_NEXT: u64 = 12;
pub const ID_SEEK: u64 = 20;
/// A click on list row `i` returns `Hit(ROW_BASE + i)`.
pub const ROW_BASE: u64 = 1_000;

/// The retained tree. Owned by the app; rebuilt only when the library changes
/// (which it never does mid-session), so the transport buttons keep their
/// transient `down` state across frames.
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
        .map(|l| Box::new(Text::new(*l)) as Box<dyn View>)
        .collect();
    list.set_children(children);

    let mut track = Text::new("");
    track.wood = false;
    track.scale = TEXT_SCALE;

    Ui {
        list,
        track,
        prev: Button::new(
            ID_PREV,
            Some(icon(&fluyer_pxui::icons::PREVIOUS, 8, 8)),
        ),
        play: Button::new(ID_PLAY, Some(icon(&fluyer_pxui::icons::PLAY, 8, 8))),
        next: Button::new(ID_NEXT, Some(icon(&fluyer_pxui::icons::NEXT, 8, 8))),
        seek: SeekBar { rect: Rect::default(), pos: 0.0, len: 0.0, id: ID_SEEK },
    }
}

/// Topmost node claiming a design-space point. App maps the `Hit` id to an action.
pub fn hit(ui: &Ui, l: &Layout, x: i32, y: i32) -> Option<Hit> {
    let p = (x, y);
    for s in 0..3 {
        if let Some(h) = ui.button(s).hit(p, l.slot(s as i32)) {
            return Some(h);
        }
    }
    if l.seek.rect.contains(x, y) {
        return Some(Hit(ID_SEEK));
    }
    ui.list.hit(p, Rect::new(0, l.list_y, l.w, l.list_view_h))
}

/// Project model into the tree and draw everything.
pub fn render(ui: &mut Ui, model: &Model, l: &Layout, c: &mut Canvas, ctx: &Ctx) {
    c.clear(CANVAS_BACKGROUND);

    ui.list.scroll = model.scroll;
    ui.list.selected = model.selected;
    ui.list.playing = model.player.current;
    ui.list.render(c, ctx, Rect::new(0, l.list_y, l.w, l.list_view_h));

    c.fill(Rect::new(0, l.h - BAR_HEIGHT, l.w, BAR_HEIGHT), BAR_BACKGROUND);

    // Track name on a flat plate, inset so the text clears the bevel caps.
    if let Some(path) = model.current_path() {
        let plate = Rect::new(BAR_PADDING, l.row_y, l.name_room(), l.icon);
        art::draw_flat(c, plate);
        let inner = Rect::new(
            plate.x + BAR_GAP,
            plate.y,
            (plate.w - 2 * BAR_GAP).max(0),
            plate.h,
        );
        ui.track.set(&fit(library::label(path), inner.w, TEXT_SCALE));
        ui.track.render(c, ctx, inner);
    }

    ui.prev.render(c, ctx, l.slot(0));
    ui.play.render(c, ctx, l.slot(1));
    ui.next.render(c, ctx, l.slot(2));

    ui.seek.rect = l.seek.rect;
    (ui.seek.pos, ui.seek.len) = model.player.progress();
    ui.seek.render(c, ctx, l.seek.rect);

    c.mark_all();
}

/// Seek strip only: a playing tick costs one strip, not a full frame.
pub fn render_progress(ui: &mut Ui, model: &Model, l: &Layout, c: &mut Canvas) {
    ui.seek.rect = l.seek.rect;
    (ui.seek.pos, ui.seek.len) = model.player.progress();
    let ctx = Ctx::default();
    ui.seek.render(c, &ctx, l.seek.rect);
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
