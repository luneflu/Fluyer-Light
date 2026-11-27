// app: glue. Input → ui::hit → core::Action; core::Changed → present. Holds the
// retained View tree plus the model and the layout. Transient UI state (which
// button is held) lives on the buttons in the tree, not here.

use crate::core::library;
use crate::core::model::{Action, Changed, Model};
use crate::input::{Event, Key};

use crate::ui::view::{self, Ui};
use fluyer_pxui::gfx::{Canvas, Rect};
use fluyer_pxui::view::{Ctx, Hit};

pub enum Outcome {
    Idle,
    Redraw,
    /// Only the seek strip changed: repaint a piece, not the frame.
    Progress,
    Quit,
}

pub struct App {
    model: Model,
    ui: Ui,
    /// Window box; the flex containers derive every rect from it.
    w: i32,
    h: i32,
    inset: i32,
    wheel_accum: f64, // sub-pixel scroll not yet applied
}

impl App {
    pub fn new(w: i32, h: i32) -> Self {
        let music = crate::config::music_dir();
        let tracks = library::scan(&music.to_string_lossy());
        println!("{} audio files in {}", tracks.len(), music.display());
        let model = Model::new(tracks);
        let labels: Vec<&str> =
            model.tracks.iter().map(|p| library::label(p)).collect();
        let ui = view::build(&labels);
        let mut app = Self { model, ui, w, h, inset: 0, wheel_accum: 0.0 };
        if !app.model.player.init() {
            println!("audio: engine init failed");
        }
        app.remap();
        app
    }

    pub fn resize(&mut self, w: i32, h: i32) {
        self.w = w;
        self.h = h;
        self.remap();
    }

    /// Height of the transparent titlebar strip a shell may keep above us.
    #[allow(dead_code)]
    pub fn set_inset(&mut self, px: i32) {
        self.inset = px;
        self.remap();
    }

    /// Window box, minus the inset shell strip.
    fn area(&self) -> Rect {
        Rect::new(0, self.inset, self.w, (self.h - self.inset).max(0))
    }

    fn remap(&mut self) {
        let (h, stride) = view::list_metrics(&self.ui, self.area());
        self.model
            .set_scroll_limit(self.model.len() as i32 * stride - h);
        self.reveal_cursor();
    }

    /// Keep the cursor row fully on screen. Row/pixel geometry lives here, not
    /// in `Model`.
    fn reveal_cursor(&mut self) {
        let Some(i) = self.model.selected else { return };
        let (h, stride) = view::list_metrics(&self.ui, self.area());
        let top = i as i32 * stride;
        let off = self.model.offset;
        if top < off {
            self.model.set_offset(top);
        } else if top + stride > off + h {
            self.model.set_offset(top + stride - h);
        }
    }

    /// Map a hit-token id to a core action, flipping the pressed button.
    fn dispatch(&mut self, id: u64, x: i32) -> Action {
        match id {
            view::ID_PREV => {
                self.ui.prev.down = true;
                Action::Step(-1)
            }
            view::ID_PLAY => {
                self.ui.play.down = true;
                Action::Toggle
            }
            view::ID_NEXT => {
                self.ui.next.down = true;
                Action::Step(1)
            }
            view::ID_SEEK => Action::Seek(view::seek_frac(self.area(), x)),
            n if n >= view::ROW_BASE && n < view::ROW_BASE + self.model.len() as u64 => {
                Action::Select((n - view::ROW_BASE) as usize)
            }
            _ => Action::Toggle, // unreachable: hit ids are enumerated above
        }
    }

    pub fn handle(&mut self, ev: Event) -> Outcome {
        let action = match ev {
            Event::Key { key, mods } => match key {
                Key::Escape => Action::Quit,
                Key::Q if mods.cmd => Action::Quit,
                Key::Up => Action::Move(-1),
                Key::Down => Action::Move(1),
                Key::Enter => Action::Play,
                Key::Space => Action::Toggle,
                _ => return Outcome::Idle,
            },
            Event::Wheel { rows, pixels } => {
                // Pixel scroll: a trackpad sends px directly, a wheel notch is a
                // third of a row. Accumulate so sub-pixel deltas are not lost.
                const WHEEL_LINES_PER_ROW: f64 = 3.0;
                let step = if pixels {
                    rows
                } else {
                    rows * self.ui.list.stride().max(1) as f64 / WHEEL_LINES_PER_ROW
                };
                self.wheel_accum += step;
                let whole = self.wheel_accum.trunc();
                if whole == 0.0 {
                    return Outcome::Idle;
                }
                self.wheel_accum -= whole;
                Action::Scroll(whole as i32)
            }
            Event::Tick => Action::Tick,
            Event::MouseDown { x, y } => match view::hit(&self.ui, self.area(), x, y) {
                Some(Hit(id)) => self.dispatch(id, x),
                None => return Outcome::Idle,
            },
            Event::MouseUp => {
                let any_down =
                    self.ui.prev.down || self.ui.play.down || self.ui.next.down;
                self.ui.prev.down = false;
                self.ui.play.down = false;
                self.ui.next.down = false;
                return if any_down { Outcome::Redraw } else { Outcome::Idle };
            }
        };
        match self.model.update(action) {
            Changed::Nothing => Outcome::Idle,
            Changed::Progress => Outcome::Progress,
            Changed::Full => {
                if matches!(action, Action::Move(_)) {
                    self.reveal_cursor();
                }
                Outcome::Redraw
            }
            Changed::Quit => Outcome::Quit,
        }
    }

    pub fn draw(&mut self, c: &mut Canvas) {
        let ctx = Ctx::default();
        let area = self.area();
        view::render(&mut self.ui, &self.model, area, c, &ctx);
    }

    #[allow(dead_code)] // available for partial-present backends
    pub fn draw_progress(&mut self, c: &mut Canvas) {
        let area = self.area();
        view::render_progress(&mut self.ui, &self.model, area, c);
    }

    /// Release OS resources (audio device/decoder) on the way out.
    pub fn quit(&mut self) {
        self.model.player.quit();
    }
}
