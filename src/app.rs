// app: glue. Input → ui::hit → core::Action; core::Changed → present. Holds the
// retained View tree plus the model and the layout. Transient UI state (which
// button is held) lives on the buttons in the tree, not here.

use std::sync::mpsc::{self, Receiver};

use crate::core::library::{self, Library};
use crate::core::model::{Action, Changed, Model};
use crate::input::{Event, Key, Mods};

use crate::ui::view::{self, Ui};
use fluyer_pxui::gfx::{Canvas, Rect};
use fluyer_pxui::view::{Ctx, Hit, View};

pub enum Outcome {
    Idle,
    Redraw,
    /// Only the seek strip changed: repaint a piece, not the frame.
    Progress,
    PickFolder,
    Quit,
}

pub struct App {
    model: Model,
    ui: Ui,
    /// Window box; the flex containers derive every rect from it.
    w: i32,
    h: i32,
    inset: i32,
    bottom_inset: i32,
    wheel_accum: f64, // sub-pixel scroll not yet applied
    scan_rx: Option<Receiver<Library>>,
}

impl App {
    pub fn new(w: i32, h: i32) -> Self {
        let (lib, loading, folder, prev) = match library::load_cache() {
            Some(cached) => {
                let folder = cached.folder().to_string();
                let prev = cached.clone();
                (cached, false, folder, Some(prev))
            }
            None => {
                let folder = crate::config::music_dir().to_string_lossy().into_owned();
                (Library::empty(&folder), true, folder, None)
            }
        };
        let model = Model::new(lib, loading);
        let ui = view::build();
        let mut app = Self { model, ui, w, h, inset: 0, bottom_inset: 0, wheel_accum: 0.0, scan_rx: None };
        if !app.model.player.init() {
            println!("audio: engine init failed");
        }
        app.remap();
        app.spawn_scan(folder, prev);
        app
    }

    fn spawn_scan(&mut self, folder: String, prev: Option<Library>) {
        let (tx, rx) = mpsc::channel();
        self.scan_rx = Some(rx);
        std::thread::spawn(move || {
            let lib = library::scan(&folder, prev.as_ref());
            let _ = tx.send(lib);
        });
    }

    pub fn is_scanning(&self) -> bool {
        self.scan_rx.is_some() || self.ui.is_fetching()
    }

    pub fn folder(&self) -> &str {
        self.model.library.folder()
    }

    pub fn set_folder(&mut self, folder: String) {
        self.ui.folder.down = false;
        self.model.begin_loading();
        self.remap();
        self.spawn_scan(folder, None);
    }

    pub fn clear_folder_press(&mut self) {
        self.ui.folder.down = false;
    }

    /// Poll background scan and lrclib/cover fetch completion. Returns true when UI needs redraw.
    pub fn poll_scan(&mut self) -> bool {
        let details_done = self.ui.poll_details();
        let Some(rx) = &self.scan_rx else { return details_done };
        match rx.try_recv() {
            Ok(lib) => {
                println!("{} audio files in {}", lib.len(), lib.folder());
                self.scan_rx = None;
                self.model.set_library(lib);
                self.remap();
                true
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.scan_rx = None;
                if self.model.loading {
                    self.model.loading = false;
                    return true;
                }
                details_done
            }
            Err(mpsc::TryRecvError::Empty) => details_done,
        }
    }

    pub fn resize(&mut self, w: i32, h: i32) {
        self.w = w;
        self.h = h;
        // Layout and glyph density use separate breakpoints: phone layout is
        // narrower than a tablet, but everything under tablet width wants the
        // denser atlas (so landscape phones included).
        fluyer_pxui::font::set_narrow(w < fluyer_pxui::font::NARROW_MAX_W);
        fluyer_pxui::font::set_text_small(w < fluyer_pxui::font::TEXT_MAX_W);
        self.remap();
    }

    /// Height of top/bottom system bar strips a shell may keep around us.
    #[allow(dead_code)]
    pub fn set_inset(&mut self, px: i32) {
        self.inset = px;
        self.remap();
    }

    #[allow(dead_code)]
    pub fn set_bottom_inset(&mut self, px: i32) {
        self.bottom_inset = px;
        self.remap();
    }

    pub fn inset(&self) -> i32 {
        self.inset
    }

    pub fn is_input_focused(&self) -> bool {
        self.ui.input.is_focused()
    }

    /// (title, artist) of the playing track for the Android notification.
    pub fn now_playing_meta(&self) -> Option<(String, String)> {
        let label = self.model.current_label()?;
        Some(match label.split_once(" - ") {
            Some((a, t)) => (t.to_string(), a.to_string()),
            None => (label.to_string(), String::new()),
        })
    }

    pub fn playing(&self) -> bool {
        self.model.player.playing
    }

    /// Pause playback without touching the selection (notification "stop").
    pub fn pause(&mut self) {
        if self.model.player.playing {
            self.model.update(Action::Toggle);
        }
    }

    pub fn lyrics_open(&self) -> bool {
        self.ui.lyrics_open
    }

    /// Back action (e.g. Android back key / Esc): unfocus input or close lyrics.
    /// Returns true if consumed, false if already at top-level UI.
    pub fn back(&mut self) -> bool {
        if self.ui.input.is_focused() {
            self.ui.input.set_focused(false);
            return true;
        }
        if self.ui.lyrics_open {
            self.ui.lyrics_open = false;
            return true;
        }
        false
    }

    /// Window box, minus top/bottom inset shell strips.
    fn area(&self) -> Rect {
        Rect::new(0, self.inset, self.w, (self.h - self.inset - self.bottom_inset).max(0))
    }

    fn remap(&mut self) {
        self.ui.list.count = self.model.len();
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

    /// Text keys go to the search field when it holds focus. Returns true when
    /// the event was consumed.
    fn search_key(&mut self, key: Key, mods: Mods) -> bool {
        if !self.ui.input.focused {
            return false;
        }
        match key {
            Key::Char(c) => self.ui.input.push(c),
            Key::Backspace => self.ui.input.backspace(),
            Key::Escape => {
                self.ui.input.clear();
                self.ui.input.set_focused(false);
            }
            Key::Enter => {
                self.ui.input.set_focused(false);
                self.apply_query();
                self.after(Action::Play);
                return true;
            }
            Key::Q if mods.cmd => return false,
            Key::S if mods.cmd || mods.ctrl => return false,
            _ => return true, // swallow Up/Down/Space while typing
        }
        self.apply_query();
        true
    }

    /// Push the field text into the filter and remap scroll if it changed.
    fn apply_query(&mut self) {
        if self.model.set_query(&self.ui.input.text) {
            self.remap();
        }
    }

    fn after(&mut self, action: Action) -> Outcome {
        match self.model.update(action) {
            Changed::Nothing => Outcome::Idle,
            Changed::Progress => {
                if self.ui.lyrics_open {
                    Outcome::Redraw
                } else {
                    Outcome::Progress
                }
            }
            Changed::Full => {
                if matches!(action, Action::Move(_)) {
                    self.reveal_cursor();
                }
                Outcome::Redraw
            }
            Changed::Quit => Outcome::Quit,
        }
    }

    pub fn handle(&mut self, ev: Event) -> Outcome {
        let action = match ev {
            Event::Key { key, mods } => {
                if self.search_key(key, mods) {
                    return Outcome::Redraw;
                }
                match key {
                    Key::Escape if self.ui.lyrics_open => {
                        self.ui.lyrics_open = false;
                        return Outcome::Redraw;
                    }
                    Key::Q if mods.cmd => Action::Quit,
                    Key::S if mods.cmd || mods.ctrl => {
                        self.save_snapshot(mods.shift);
                        return Outcome::Idle;
                    }
                    Key::Up if self.ui.lyrics_open => {
                        self.ui.lyrics_scroll = (self.ui.lyrics_scroll - 12).max(0);
                        return Outcome::Redraw;
                    }
                    Key::Down if self.ui.lyrics_open => {
                        self.ui.lyrics_scroll += 12;
                        return Outcome::Redraw;
                    }
                    Key::Up => Action::Move(-1),
                    Key::Down => Action::Move(1),
                    Key::Enter => Action::Play,
                    Key::Space => Action::Toggle,
                    _ => return Outcome::Idle,
                }
            }
            Event::Wheel { rows, pixels } => {
                // Pixel scroll: a trackpad sends px directly, a wheel notch is a
                // third of a row. Quantize pixel scroll to `SCALE` design px so
                // trackpads step crisply instead of 1 design px at a time.
                const WHEEL_LINES_PER_ROW: f64 = 3.0;
                let step = if pixels {
                    rows
                } else {
                    rows * self.ui.list.stride().max(1) as f64 / WHEEL_LINES_PER_ROW
                };
                self.wheel_accum += step;
                let quant = if pixels { fluyer_pxui::theme::SCALE as f64 } else { 1.0 };
                let whole = (self.wheel_accum / quant).trunc() * quant;
                if whole == 0.0 {
                    return Outcome::Idle;
                }
                self.wheel_accum -= whole;
                if self.ui.lyrics_open {
                    self.ui.lyrics_scroll = (self.ui.lyrics_scroll + whole as i32).max(0);
                    return Outcome::Redraw;
                }
                Action::Scroll(whole as i32)
            }
            Event::MediaToggle => Action::Toggle,
            Event::MediaStep(d) => Action::Step(d),
            Event::Tick => {
                // Cursor blink is UI-only: repaint without touching the model.
                if self.ui.input.tick(0.25) {
                    return Outcome::Redraw;
                }
                Action::Tick
            }
            Event::MouseDown { x, y } => match view::hit(&self.ui, self.area(), x, y) {
                Some(Hit(id)) => {
                    // Focus follows the click: only the search field keeps it.
                    self.ui.input.set_focused(id == view::ID_INPUT);
                    if id == view::ID_INPUT {
                        // Paint the ring + caret on this very click.
                        return Outcome::Redraw;
                    }
                    if id == view::ID_FOLDER {
                        self.ui.folder.down = true;
                        return Outcome::PickFolder;
                    }
                    if id == view::ID_NOW_PLAYING {
                        self.ui.lyrics_open = !self.ui.lyrics_open;
                        self.ui.lyrics_scroll = 0;
                        return Outcome::Redraw;
                    }
                    self.dispatch(id, x)
                }
                None => {
                    self.ui.input.set_focused(false);
                    return Outcome::Redraw;
                }
            },
            Event::MouseUp => {
                let any_down = self.ui.folder.down
                    || self.ui.prev.down
                    || self.ui.play.down
                    || self.ui.next.down;
                self.ui.folder.down = false;
                self.ui.prev.down = false;
                self.ui.play.down = false;
                self.ui.next.down = false;
                return if any_down { Outcome::Redraw } else { Outcome::Idle };
            }
        };
        self.after(action)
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

    fn save_snapshot(&mut self, psp: bool) {
        let dir = crate::config::snapshot_dir();
        let _ = std::fs::create_dir_all(&dir);
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let stem = format!("Snapshot-{ts}");
        let area = self.area();
        let (path, bytes) = if psp {
            let Some(b) = view::export_psp(&mut self.ui, &self.model, self.w, self.h, area, &stem) else {
                return;
            };
            (dir.join(format!("{stem}.psp")), b)
        } else {
            let Some(b) = view::export_png(&mut self.ui, &self.model, self.w, self.h, area) else {
                return;
            };
            (dir.join(format!("{stem}.png")), b)
        };
        if std::fs::write(&path, bytes).is_ok() {
            println!("snapshot: {}", path.display());
        }
    }
}
