// shell: the winit side of the app. Owns window, presenter and the event loop;
// translates platform events into `input::Event` and presents on demand. All
// winit types stop here — `app`, `ui` and `core` never see them.

use std::rc::Rc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};
use winit::window::{Window, WindowId};

use fluyer_pxui::platform::Presenter;

use crate::app::{App, Outcome};
use crate::input::{Event, Key, Mods};

const W: u32 = 800;
const H: u32 = 450;
const TICK: Duration = Duration::from_millis(250);

/// How many extra paints at startup: the window can appear after the first one.
const EARLY_FRAMES: u8 = 4;

struct Shell {
    window: Rc<Window>,
    presenter: Presenter,
    app: App,
    cursor: (f64, f64), // design px
    mods: ModifiersState,
    last_tick: Instant,
    last_title_click: Option<(Instant, (i32, i32))>,
    early_frames: u8,
    quit: bool,
}

impl Shell {
    fn present(&mut self) {
        self.presenter.draw(|c| self.app.draw(c));
    }

    /// Seek strip only when the presenter keeps a single persistent buffer;
    /// double-buffered presenters repaint the whole frame to avoid stale flips.
    fn present_progress(&mut self) {
        if Presenter::PERSISTENT {
            self.presenter.draw(|c| self.app.draw_progress(c));
        } else {
            self.present();
        }
    }

    fn dispatch(&mut self, ev: Event) {
        match self.app.handle(ev) {
            Outcome::Quit => self.quit = true,
            Outcome::Redraw => self.present(),
            Outcome::Progress => self.present_progress(),
            Outcome::PickFolder => {
                #[cfg(not(target_os = "android"))]
                {
                    self.present();
                    let mut dialog = rfd::FileDialog::new();
                    let cur = self.app.folder();
                    if !cur.is_empty() {
                        dialog = dialog.set_directory(cur);
                    }
                    if let Some(dir) = dialog.pick_folder() {
                        self.app.set_folder(dir.to_string_lossy().into_owned());
                    } else {
                        self.app.clear_folder_press();
                    }
                    self.present();
                }
                #[cfg(target_os = "android")]
                {
                    self.app.clear_folder_press();
                    self.present();
                }
            }
            Outcome::Idle => {}
        }
    }

    fn resize(&mut self, size: winit::dpi::PhysicalSize<u32>) {
        self.presenter.resize(&self.window, size);
        self.app.resize(self.presenter.size().0, self.presenter.size().1);
        self.present();
    }
}

fn map_key(k: PhysicalKey) -> Key {
    let PhysicalKey::Code(c) = k else { return Key::Other };
    match c {
        KeyCode::Escape => Key::Escape,
        KeyCode::KeyQ => Key::Q,
        KeyCode::KeyS => Key::S,
        KeyCode::Enter => Key::Enter,
        KeyCode::Space => Key::Space,
        KeyCode::Backspace => Key::Backspace,
        KeyCode::ArrowLeft => Key::Left,
        KeyCode::ArrowRight => Key::Right,
        KeyCode::ArrowUp => Key::Up,
        KeyCode::ArrowDown => Key::Down,
        _ => Key::Other,
    }
}

fn map_mods(m: ModifiersState) -> Mods {
    Mods::new(m.super_key(), m.shift_key(), m.control_key(), m.alt_key())
}

struct Handler {
    shell: Option<Shell>,
}

impl ApplicationHandler for Handler {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.shell.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("fluyer-light")
            .with_inner_size(LogicalSize::new(W, H))
            .with_min_inner_size(LogicalSize::new(64, 48));
        #[cfg(target_os = "macos")]
        let attrs = {
            use winit::platform::macos::WindowAttributesExtMacOS;
            attrs
                .with_titlebar_transparent(true)
                .with_fullsize_content_view(true)
                .with_title_hidden(true)
        };
        let window = match el.create_window(attrs) {
            Ok(w) => Rc::new(w),
            Err(e) => {
                eprintln!("window: {e}");
                el.exit();
                return;
            }
        };

        let size = window.inner_size();
        let Some(presenter) = Presenter::attach(&window, size) else {
            eprintln!("presenter attach failed");
            el.exit();
            return;
        };

        let design = presenter.size();
        let mut app = App::new(design.0, design.1);
        #[cfg(target_os = "macos")]
        app.set_inset(28 / fluyer_pxui::theme::SCALE);
        #[cfg(target_os = "android")]
        {
            app.set_inset(24 / fluyer_pxui::theme::SCALE);
            app.set_bottom_inset(48 / fluyer_pxui::theme::SCALE);
        }
        let mut sh = Shell {
            window,
            presenter,
            app,
            cursor: (0.0, 0.0),
            mods: ModifiersState::empty(),
            last_tick: Instant::now(),
            last_title_click: None,
            early_frames: EARLY_FRAMES,
            quit: false,
        };
        sh.resize(size);
        self.shell = Some(sh);
    }

    fn window_event(&mut self, _el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(sh) = self.shell.as_mut() else { return };
        match event {
            WindowEvent::CloseRequested => sh.quit = true,
            WindowEvent::Resized(size) => sh.resize(size),
            WindowEvent::RedrawRequested => sh.present(),
            WindowEvent::ModifiersChanged(m) => sh.mods = m.state(),
            WindowEvent::CursorMoved { position, .. } => {
                let (x, y) = sh.presenter.cursor(position);
                sh.cursor = (x as f64, y as f64);
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => match state {
                ElementState::Pressed => {
                    let (x, y) = (sh.cursor.0 as i32, sh.cursor.1 as i32);
                    if y < sh.app.inset() {
                        let now = Instant::now();
                        let dbl = sh.last_title_click.is_some_and(|(t, (lx, ly))| {
                            now.duration_since(t) <= Duration::from_millis(450)
                                && (x - lx).abs() <= 2
                                && (y - ly).abs() <= 2
                        });
                        if dbl {
                            sh.last_title_click = None;
                            sh.window.set_maximized(!sh.window.is_maximized());
                        } else {
                            sh.last_title_click = Some((now, (x, y)));
                            let _ = sh.window.drag_window();
                        }
                    } else {
                        sh.last_title_click = None;
                        sh.dispatch(Event::MouseDown { x, y });
                    }
                }
                ElementState::Released => sh.dispatch(Event::MouseUp),
            },
            WindowEvent::MouseWheel { delta, .. } => {
                // Positive wheel = scroll up, so negate; keep px vs lines apart.
                let (rows, pixels) = match delta {
                    MouseScrollDelta::LineDelta(_, y) => (-(y as f64), false),
                    MouseScrollDelta::PixelDelta(p) => (-sh.presenter.px_to_design(p.y), true),
                };
                if rows != 0.0 {
                    sh.dispatch(Event::Wheel { rows, pixels });
                }
            }
            WindowEvent::Touch(t) => {
                let (x, y) = sh.presenter.cursor(t.location);
                match t.phase {
                    TouchPhase::Started => {
                        sh.cursor = (x as f64, y as f64);
                        sh.dispatch(Event::MouseDown { x, y });
                    }
                    TouchPhase::Moved => {
                        let dy = sh.cursor.1 - y as f64;
                        sh.cursor = (x as f64, y as f64);
                        if dy.abs() >= 1.0 {
                            sh.dispatch(Event::Wheel { rows: dy, pixels: true });
                        }
                    }
                    TouchPhase::Ended | TouchPhase::Cancelled => {
                        sh.dispatch(Event::MouseUp);
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state != ElementState::Pressed {
                    return;
                }
                let mods = map_mods(sh.mods);
                let key = map_key(event.physical_key);
                // Auto-repeat is how holding Up/Down walks the list fast; every
                // other key is edge-triggered.
                if event.repeat && !matches!(key, Key::Up | Key::Down) {
                    return;
                }
                if key != Key::Other {
                    sh.dispatch(Event::Key { key, mods });
                }
                // Printable input: the search field consumes it when focused.
                if let Some(text) = event.text.as_ref() {
                    for c in text.chars().filter(|c| !c.is_control()) {
                        sh.dispatch(Event::Key { key: Key::Char(c), mods });
                    }
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if let Some(sh) = self.shell.as_mut() {
            if sh.quit {
                el.exit();
                return;
            }
            if sh.early_frames > 0 {
                // Window can come on screen after the first present; repaint a few
                // times so the first paint is never lost.
                sh.early_frames -= 1;
                sh.present();
            }
            if sh.app.poll_scan() {
                sh.present();
            }
            if sh.last_tick.elapsed() >= TICK {
                sh.last_tick = Instant::now();
                sh.dispatch(Event::Tick);
            }
            let next = if sh.app.is_scanning() {
                Instant::now() + Duration::from_millis(30)
            } else {
                sh.last_tick + TICK
            };
            el.set_control_flow(ControlFlow::WaitUntil(next));
            return;
        }
        el.set_control_flow(ControlFlow::WaitUntil(Instant::now() + TICK));
    }

    fn exiting(&mut self, _el: &ActiveEventLoop) {
        // Teardown goes through the app so the audio device is released.
        if let Some(mut sh) = self.shell.take() {
            sh.app.quit();
        }
    }
}

/// Run the app to completion.
pub fn run() {
    let el = EventLoop::new().expect("event loop");
    let mut h = Handler { shell: None };
    el.run_app(&mut h).expect("run");
}

#[cfg(target_os = "android")]
pub fn run_android(app: winit::platform::android::activity::AndroidApp) {
    use winit::platform::android::EventLoopBuilderExtAndroid;
    let el = EventLoop::builder().with_android_app(app).build().expect("event loop");
    let mut h = Handler { shell: None };
    el.run_app(&mut h).expect("run");
}
