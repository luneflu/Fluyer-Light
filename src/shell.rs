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
    touch_start: Option<(f64, f64)>,
    touch_dragged: bool,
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
        #[cfg(target_os = "android")]
        let was_focused = self.app.is_input_focused();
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
                    self.present();
                    android_pick_folder();
                }
            }
            Outcome::Idle => {}
        }
        #[cfg(target_os = "android")]
        {
            let is_focused = self.app.is_input_focused();
            if is_focused != was_focused {
                android_show_keyboard(is_focused);
            }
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
        if let Some(sh) = self.shell.as_mut() {
            let size = sh.window.inner_size();
            if let Some(p) = Presenter::attach(&sh.window, size) {
                sh.presenter = p;
                sh.app.resize(sh.presenter.size().0, sh.presenter.size().1);
                sh.early_frames = EARLY_FRAMES;
                sh.present();
            }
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
        #[allow(unused_mut)]
        let mut app = App::new(design.0, design.1);
        #[cfg(target_os = "macos")]
        app.set_inset(28 / fluyer_pxui::theme::SCALE);
        let mut sh = Shell {
            window,
            presenter,
            app,
            cursor: (0.0, 0.0),
            mods: ModifiersState::empty(),
            last_tick: Instant::now(),
            last_title_click: None,
            touch_start: None,
            touch_dragged: false,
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
                        sh.touch_start = Some((x as f64, y as f64));
                        sh.touch_dragged = false;
                    }
                    TouchPhase::Moved => {
                        let dy = sh.cursor.1 - y as f64;
                        sh.cursor = (x as f64, y as f64);
                        if let Some((sx, sy)) = sh.touch_start {
                            if (x as f64 - sx).abs() > 2.0 || (y as f64 - sy).abs() > 2.0 {
                                sh.touch_dragged = true;
                            }
                        }
                        if sh.touch_dragged && dy.abs() >= 1.0 {
                            sh.dispatch(Event::Wheel { rows: dy, pixels: true });
                        }
                    }
                    TouchPhase::Ended | TouchPhase::Cancelled => {
                        if matches!(t.phase, TouchPhase::Ended) && !sh.touch_dragged {
                            sh.dispatch(Event::MouseDown { x, y });
                        }
                        sh.touch_start = None;
                        sh.touch_dragged = false;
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
            #[cfg(target_os = "android")]
            {
                if let Some((top_px, bottom_px)) =
                    INSET_PX.lock().ok().and_then(|mut g| g.take())
                {
                    let top = sh.presenter.px_to_design(top_px as f64) as i32;
                    let bottom = sh.presenter.px_to_design(bottom_px as f64) as i32;
                    sh.app.set_inset(top);
                    sh.app.set_bottom_inset(bottom);
                    sh.present();
                }
                if KEYBOARD_DISMISSED.swap(false, std::sync::atomic::Ordering::SeqCst) {
                    if sh.app.is_input_focused() {
                        sh.app.back();
                        sh.present();
                    }
                }
                if BACK_PRESSED.swap(false, std::sync::atomic::Ordering::SeqCst) {
                    if sh.app.back() {
                        android_show_keyboard(false);
                        sh.present();
                    }
                }
                HAS_BACK_TARGET.store(sh.app.is_input_focused() || sh.app.lyrics_open(), std::sync::atomic::Ordering::SeqCst);

                // Notification transport buttons -> model actions.
                match take_media_command() {
                    Some(MediaCmd::PlayPause) => sh.dispatch(Event::MediaToggle),
                    Some(MediaCmd::Next) => sh.dispatch(Event::MediaStep(1)),
                    Some(MediaCmd::Prev) => sh.dispatch(Event::MediaStep(-1)),
                    Some(MediaCmd::Stop) => sh.app.pause(),
                    None => {}
                }
                // Keep the notification in sync with the playing track.
                let meta = sh.app.now_playing_meta();
                match meta {
                    Some((title, artist)) => android_media_state(Some(MediaState {
                        title,
                        artist,
                        playing: sh.app.playing(),
                    })),
                    None => android_media_state(None),
                }
                android_media_sync();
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
            #[cfg(target_os = "android")]
            if let Some(picked) = take_picked_folder() {
                if let Some(dir) = picked {
                    sh.app.set_folder(dir);
                } else {
                    sh.app.clear_folder_press();
                }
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
    extern "C" {
        fn fl_http_init(vm: *mut std::ffi::c_void);
        fn fl_img_init(vm: *mut std::ffi::c_void);
    }
    unsafe {
        fl_http_init(app.vm_as_ptr());
        fl_img_init(app.vm_as_ptr());
    }
    let _ = ANDROID_APP.set(app.clone());
    let el = EventLoop::builder().with_android_app(app).build().expect("event loop");
    let mut h = Handler { shell: None };
    el.run_app(&mut h).expect("run");
}

#[cfg(target_os = "android")]
static ANDROID_APP: std::sync::OnceLock<winit::platform::android::activity::AndroidApp> =
    std::sync::OnceLock::new();
#[cfg(target_os = "android")]
static PICKED_DIR: std::sync::Mutex<Option<Option<String>>> = std::sync::Mutex::new(None);

#[cfg(target_os = "android")]
fn take_picked_folder() -> Option<Option<String>> {
    PICKED_DIR.lock().ok()?.take()
}

#[cfg(target_os = "android")]
fn android_pick_folder() {
    use std::ffi::{c_char, c_int, c_void};
    let Some(app) = ANDROID_APP.get() else { return };
    unsafe {
        let vm = app.vm_as_ptr() as *const *const *const c_void;
        let attach: extern "C" fn(*const c_void, *mut *const *const *const c_void, *const c_void) -> c_int =
            std::mem::transmute((*vm).offset(4).read());
        let mut env: *const *const *const c_void = std::ptr::null();
        if attach(vm as *const c_void, &mut env, std::ptr::null()) != 0 || env.is_null() {
            return;
        }
        let act = app.activity_as_ptr();
        let get_cls: extern "C" fn(*const c_void, *const c_void) -> *const c_void =
            std::mem::transmute((*env).offset(31).read());
        let get_mid: extern "C" fn(*const c_void, *const c_void, *const c_char, *const c_char) -> *const c_void =
            std::mem::transmute((*env).offset(33).read());
        let call_void: extern "C" fn(*const c_void, *const c_void, *const c_void) =
            std::mem::transmute((*env).offset(61).read());
        let cls = get_cls(env as *const c_void, act);
        if cls.is_null() {
            return;
        }
        let mid = get_mid(env as *const c_void, cls, c"pickFolder".as_ptr(), c"()V".as_ptr());
        if !mid.is_null() {
            call_void(env as *const c_void, act, mid);
        }
    }
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "C" fn Java_dev_fluyer_light_FluyerActivity_nativeOnFolderPicked(
    env: *const *const *const std::ffi::c_void,
    _obj: *const std::ffi::c_void,
    jstr: *const std::ffi::c_void,
) {
    use std::ffi::{c_char, c_void, CStr};
    let path = if jstr.is_null() {
        None
    } else {
        unsafe {
            let get_utf: extern "C" fn(*const c_void, *const c_void, *mut u8) -> *const c_char =
                std::mem::transmute((*env).offset(169).read());
            let rel_utf: extern "C" fn(*const c_void, *const c_void, *const c_char) =
                std::mem::transmute((*env).offset(170).read());
            let ptr = get_utf(env as *const c_void, jstr, std::ptr::null_mut());
            let s = if ptr.is_null() {
                None
            } else {
                Some(CStr::from_ptr(ptr).to_string_lossy().into_owned())
            };
            if !ptr.is_null() {
                rel_utf(env as *const c_void, jstr, ptr);
            }
            s
        }
    };
    if let Ok(mut slot) = PICKED_DIR.lock() {
        *slot = Some(path);
    }
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "C" fn Java_dev_fluyer_light_FluyerActivity_nativeOnUsbDac(
    env: *const *const *const std::ffi::c_void,
    _obj: *const std::ffi::c_void,
    fd: i32,
    vid: i32,
    pid: i32,
    jname: *const std::ffi::c_void,
) {
    use std::ffi::{c_char, c_void, CStr};
    let name = if jname.is_null() {
        String::new()
    } else {
        unsafe {
            let get_utf: extern "C" fn(*const c_void, *const c_void, *mut u8) -> *const c_char =
                std::mem::transmute((*env).offset(169).read());
            let rel_utf: extern "C" fn(*const c_void, *const c_void, *const c_char) =
                std::mem::transmute((*env).offset(170).read());
            let ptr = get_utf(env as *const c_void, jname, std::ptr::null_mut());
            let s = if ptr.is_null() {
                String::new()
            } else {
                CStr::from_ptr(ptr).to_string_lossy().into_owned()
            };
            if !ptr.is_null() {
                rel_utf(env as *const c_void, jname, ptr);
            }
            s
        }
    };
    fluyer_audio::set_usb_dac(fd, vid as u16, pid as u16, &name);
}

/// Volume keys: step the DAC's own hardware volume while it plays. Returns
/// false when no DAC control is live so Java can fall back to the system mixer.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "C" fn Java_dev_fluyer_light_FluyerActivity_nativeUsbVolume(
    _env: *const std::ffi::c_void,
    _obj: *const std::ffi::c_void,
    step: i32,
) -> u8 {
    fluyer_audio::set_usb_volume(step) as u8
}

/// Android system-bar heights in physical px, pushed from Java on resume and
/// applied to the design-px layout by the event loop.
#[cfg(target_os = "android")]
static INSET_PX: std::sync::Mutex<Option<(i32, i32)>> = std::sync::Mutex::new(None);
#[cfg(target_os = "android")]
static BACK_PRESSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(target_os = "android")]
static KEYBOARD_DISMISSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(target_os = "android")]
static HAS_BACK_TARGET: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "C" fn Java_dev_fluyer_light_FluyerActivity_nativeOnBackPressed(
    _env: *const std::ffi::c_void,
    _obj: *const std::ffi::c_void,
) -> u8 {
    if HAS_BACK_TARGET.load(std::sync::atomic::Ordering::SeqCst) {
        BACK_PRESSED.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(app) = ANDROID_APP.get() {
            // Wake up native looper so about_to_wait handles it immediately
            let _ = app;
        }
        1
    } else {
        0
    }
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "C" fn Java_dev_fluyer_light_FluyerActivity_nativeOnKeyboardDismissed(
    _env: *const std::ffi::c_void,
    _obj: *const std::ffi::c_void,
) {
    KEYBOARD_DISMISSED.store(true, std::sync::atomic::Ordering::SeqCst);
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "C" fn Java_dev_fluyer_light_FluyerActivity_nativeOnInsets(
    _env: *const std::ffi::c_void,
    _obj: *const std::ffi::c_void,
    top_px: i32,
    bottom_px: i32,
) {
    if let Ok(mut g) = INSET_PX.lock() {
        *g = Some((top_px.max(0), bottom_px.max(0)));
    }
}

#[cfg(target_os = "android")]
fn android_show_keyboard(show: bool) {
    use std::ffi::{c_char, c_int, c_uchar, c_void};
    let Some(app) = ANDROID_APP.get() else { return };
    unsafe {
        let vm = app.vm_as_ptr() as *const *const *const c_void;
        let attach: extern "C" fn(*const c_void, *mut *const *const *const c_void, *const c_void) -> c_int =
            std::mem::transmute((*vm).offset(4).read());
        let mut env: *const *const *const c_void = std::ptr::null();
        if attach(vm as *const c_void, &mut env, std::ptr::null()) != 0 || env.is_null() {
            return;
        }
        let act = app.activity_as_ptr();
        let get_cls: extern "C" fn(*const c_void, *const c_void) -> *const c_void =
            std::mem::transmute((*env).offset(31).read());
        let get_mid: extern "C" fn(*const c_void, *const c_void, *const c_char, *const c_char) -> *const c_void =
            std::mem::transmute((*env).offset(33).read());
        let call_void: extern "C" fn(*const c_void, *const c_void, *const c_void, c_uchar) =
            std::mem::transmute((*env).offset(61).read());
        let cls = get_cls(env as *const c_void, act);
        if cls.is_null() {
            return;
        }
        let mid = get_mid(env as *const c_void, cls, c"showKeyboard".as_ptr(), c"(Z)V".as_ptr());
        if !mid.is_null() {
            call_void(env as *const c_void, act, mid, if show { 1 } else { 0 });
        }
    }
}

// ---- Android foreground media service bridge ------------------------------
// Playback must outlive the activity, so a foreground service keeps the process
// alive and posts a MediaStyle notification. Java owns the notification; Rust
// pushes state and receives the transport buttons as one byte.

/// Notification transport actions, mirrored in FluyerActivity/mediaService.
#[cfg(target_os = "android")]
#[derive(Clone, Copy)]
pub enum MediaCmd {
    PlayPause = 0,
    Next = 1,
    Prev = 2,
    Stop = 3,
}

/// Snapshot the service notification shows. `None` fields hide a line.
#[cfg(target_os = "android")]
pub struct MediaState {
    pub title: String,
    pub artist: String,
    pub playing: bool,
}

#[cfg(target_os = "android")]
static MEDIA_CMD: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);
#[cfg(target_os = "android")]
static MEDIA_DIRTY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(target_os = "android")]
static MEDIA_STATE: std::sync::Mutex<Option<MediaState>> = std::sync::Mutex::new(None);

/// Called from Java when the user taps a notification button.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "C" fn Java_dev_fluyer_light_FluyerActivity_nativeMediaCommand(
    _env: *const std::ffi::c_void,
    _obj: *const std::ffi::c_void,
    cmd: i32,
) {
    queue_media_command(cmd);
}

/// The notification lives in `FluyerMediaService`, which declares the native
/// itself, so JNI needs a symbol named after that class too.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "C" fn Java_dev_fluyer_light_FluyerMediaService_nativeMediaCommand(
    _env: *const std::ffi::c_void,
    _obj: *const std::ffi::c_void,
    cmd: i32,
) {
    queue_media_command(cmd);
}

/// Picked up by `Handler::about_to_wait`, which already wakes on `TICK`.
#[cfg(target_os = "android")]
fn queue_media_command(cmd: i32) {
    MEDIA_CMD.store(cmd, std::sync::atomic::Ordering::SeqCst);
}

/// Take a pending notification command, if one arrived.
#[cfg(target_os = "android")]
fn take_media_command() -> Option<MediaCmd> {
    match MEDIA_CMD.swap(-1, std::sync::atomic::Ordering::SeqCst) {
        0 => Some(MediaCmd::PlayPause),
        1 => Some(MediaCmd::Next),
        2 => Some(MediaCmd::Prev),
        3 => Some(MediaCmd::Stop),
        _ => None,
    }
}

#[cfg(target_os = "android")]
fn android_media_state(state: Option<MediaState>) {
    let (was_playing, was_key) = MEDIA_STATE
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| (s.playing, format!("{}{}", s.title, s.artist))))
        .unwrap_or((false, String::new()));
    let playing = state.as_ref().is_some_and(|s| s.playing);
    let key = state
        .as_ref()
        .map(|s| format!("{}{}", s.title, s.artist))
        .unwrap_or_default();
    if let Ok(mut g) = MEDIA_STATE.lock() {
        *g = state;
    }
    if key != was_key {
        MEDIA_DIRTY.store(true, std::sync::atomic::Ordering::SeqCst);
    }
    // Foreground service only while something is actually playing.
    if playing != was_playing {
        android_media_service(playing);
        // The service may not exist yet; republish once it is up.
        MEDIA_DIRTY.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

#[cfg(target_os = "android")]
fn android_media_service(foreground: bool) {
    use std::ffi::{c_char, c_int, c_uchar, c_void};
    let Some(app) = ANDROID_APP.get() else { return };
    unsafe {
        let vm = app.vm_as_ptr() as *const *const *const c_void;
        let attach: extern "C" fn(*const c_void, *mut *const *const *const c_void, *const c_void) -> c_int =
            std::mem::transmute((*vm).offset(4).read());
        let mut env: *const *const *const c_void = std::ptr::null();
        if attach(vm as *const c_void, &mut env, std::ptr::null()) != 0 || env.is_null() {
            return;
        }
        let act = app.activity_as_ptr();
        let get_cls: extern "C" fn(*const c_void, *const c_void) -> *const c_void =
            std::mem::transmute((*env).offset(31).read());
        let get_mid: extern "C" fn(*const c_void, *const c_void, *const c_char, *const c_char) -> *const c_void =
            std::mem::transmute((*env).offset(33).read());
        let call_void: extern "C" fn(*const c_void, *const c_void, *const c_void, c_uchar) =
            std::mem::transmute((*env).offset(61).read());
        let cls = get_cls(env as *const c_void, act);
        if cls.is_null() {
            return;
        }
        let mid = get_mid(env as *const c_void, cls, c"mediaService".as_ptr(), c"(Z)V".as_ptr());
        if !mid.is_null() {
            call_void(env as *const c_void, act, mid, if foreground { 1 } else { 0 });
        }
    }
}

/// Push the current track/state to the notification when it changed.
#[cfg(target_os = "android")]
fn android_media_sync() {
    if !MEDIA_DIRTY.swap(false, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    use std::ffi::{c_char, c_int, c_uchar, c_void, CString};
    let (title, artist, playing) = {
        let Ok(g) = MEDIA_STATE.lock() else { return };
        let Some(s) = g.as_ref() else { return };
        (s.title.clone(), s.artist.clone(), s.playing)
    };
    let Some(app) = ANDROID_APP.get() else { return };
    let (Ok(jt), Ok(ja)) = (CString::new(title), CString::new(artist)) else { return };
    unsafe {
        let vm = app.vm_as_ptr() as *const *const *const c_void;
        let attach: extern "C" fn(*const c_void, *mut *const *const *const c_void, *const c_void) -> c_int =
            std::mem::transmute((*vm).offset(4).read());
        let mut env: *const *const *const c_void = std::ptr::null();
        if attach(vm as *const c_void, &mut env, std::ptr::null()) != 0 || env.is_null() {
            return;
        }
        let new_utf: extern "C" fn(*const c_void, *const c_char) -> *const c_void =
            std::mem::transmute((*env).offset(167).read());
        let call_void: extern "C" fn(
            *const c_void,
            *const c_void,
            *const c_void,
            *const c_void,
            *const c_void,
            c_uchar,
        ) = std::mem::transmute((*env).offset(61).read());
        let act = app.activity_as_ptr();
        let get_cls: extern "C" fn(*const c_void, *const c_void) -> *const c_void =
            std::mem::transmute((*env).offset(31).read());
        let get_mid: extern "C" fn(*const c_void, *const c_void, *const c_char, *const c_char) -> *const c_void =
            std::mem::transmute((*env).offset(33).read());
        let cls = get_cls(env as *const c_void, act);
        if cls.is_null() {
            return;
        }
        let mid = get_mid(
            env as *const c_void,
            cls,
            c"mediaState".as_ptr(),
            c"(Ljava/lang/String;Ljava/lang/String;Z)V".as_ptr(),
        );
        if !mid.is_null() {
            let jt = new_utf(env as *const c_void, jt.as_ptr());
            let ja = new_utf(env as *const c_void, ja.as_ptr());
            call_void(env as *const c_void, act, mid, jt, ja, if playing { 1 } else { 0 });
        }
    }
}
