// app: glue. Input → ui::hit → core::Action; core::Changed → present. Holds the
// retained View tree plus the model and the layout. Transient UI state (which
// button is held) lives on the buttons in the tree, not here.

use crate::core::library;
use crate::core::model::{Action, Changed, Model};
use crate::input::{Event, Key};
use crate::ui::layout::Layout;
use crate::ui::view::{self, Ui};
use fluyer_pxui::gfx::Canvas;
use fluyer_pxui::view::{Ctx, Hit};

pub enum Outcome {
    Idle,
    Redraw,
    Quit,
}

/// Library root. Windows has no fixed user path, so derive it from the profile.
#[cfg(target_os = "macos")]
fn music_dir() -> String {
    "/Users/alvindimas05/Music/The Meaning of Life".to_string()
}

#[cfg(not(target_os = "macos"))]
fn music_dir() -> String {
    "E:\\Music".to_string()
}

pub struct App {
    model: Model,
    layout: Layout,
    ui: Ui,
    wheel_accum: f64, // fractional rows not yet scrolled
}

impl App {
    pub fn new(w: i32, h: i32) -> Self {
        let music = music_dir();
        let tracks = library::scan(&music);
        println!("{} audio files in {music}", tracks.len());
        let model = Model::new(tracks);
        let layout = Layout::new(w, h, 0);
        let labels: Vec<&str> =
            model.tracks.iter().map(|p| library::label(p)).collect();
        let ui = view::build(&labels);
        let mut app = Self { model, layout, ui, wheel_accum: 0.0 };
        if !app.model.player.init() {
            println!("audio: engine init failed");
        }
        app.layout(w, h, 0);
        app
    }

    pub fn resize(&mut self, w: i32, h: i32) {
        self.layout(w, h, self.layout.inset);
    }

    /// Height of the transparent titlebar strip a shell may keep above us.
    #[allow(dead_code)]
    pub fn set_inset(&mut self, px: i32) {
        self.layout(self.layout.w, self.layout.h, px);
    }

    fn layout(&mut self, w: i32, h: i32, inset: i32) {
        self.layout = Layout::new(w, h, inset);
        self.model
            .set_visible(self.ui.list.visible(self.layout.list_view_h));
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
            view::ID_SEEK => Action::Seek(self.layout.seek.frac_at(x)),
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
                // Wheel notches are coarse; a trackpad sends pixels. Accumulate
                // so one notch is a fraction of a row instead of a whole one.
                const WHEEL_LINES_PER_ROW: f64 = 3.0;
                let step = if pixels {
                    rows / self.ui.list.stride().max(1) as f64
                } else {
                    rows / WHEEL_LINES_PER_ROW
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
            Event::MouseDown { x, y } => match view::hit(&self.ui, &self.layout, x, y) {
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
            Changed::Progress | Changed::Full => Outcome::Redraw,
            Changed::Quit => Outcome::Quit,
        }
    }

    pub fn draw(&mut self, c: &mut Canvas) {
        let ctx = Ctx::default();
        view::render(&mut self.ui, &self.model, &self.layout, c, &ctx);
    }

    #[allow(dead_code)] // available for partial-present backends
    pub fn draw_progress(&mut self, c: &mut Canvas) {
        view::render_progress(&mut self.ui, &self.model, &self.layout, c);
    }
}
