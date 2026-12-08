// usb: Android direct USB DAC playback via `usbdac-core` (bypasses AudioFlinger).
// Uses `au_dec_*` from `backend.c` at native sample rate, converts f32 -> i32
// left-justified PCM, and streams straight to the DAC over USB isochronous transfers.

use std::ffi::{c_char, c_double, c_float, c_void, CString};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use usbdac_core::{
    Dac, DacConfig, DacEvent, DacListener, DeviceInfo, StreamRequest, VolumeControl,
};

extern "C" {
    fn au_dec_open(path: *const c_char, rate: *mut u32, ch: *mut u32, len: *mut c_double) -> *mut c_void;
    fn au_dec_read(dec: *mut c_void, out: *mut c_float, frames: u64) -> u64;
    fn au_dec_seek(dec: *mut c_void, seconds: c_double, rate: u32) -> i32;
    fn au_dec_pos(dec: *mut c_void, rate: u32) -> c_double;
    fn au_dec_close(dec: *mut c_void);
}

#[derive(Clone)]
struct UsbInfo {
    fd: i32,
    vid: u16,
    pid: u16,
    name: String,
}

static USB_INFO: Mutex<Option<UsbInfo>> = Mutex::new(None);
static ACTIVE: AtomicBool = AtomicBool::new(false);
static PLAYING: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);
static ADVANCED: AtomicBool = AtomicBool::new(false);
static SEEK_MS: AtomicI32 = AtomicI32::new(-1);
static POS_MS: AtomicU64 = AtomicU64::new(0);
static LEN_MS: AtomicU64 = AtomicU64::new(0);
static NEXT_PATH: Mutex<Option<String>> = Mutex::new(None);
static WORKER: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
/// Live stream format (rate, channels) so a same-format track swap can reuse
/// the open DAC instead of paying another `Dac::open` (descriptor scan + clock).
static FORMAT: Mutex<Option<(u32, u32)>> = Mutex::new(None);
/// Decoder handed to the running worker for a same-format track swap.
static SWITCH: Mutex<Option<(usize, f64)>> = Mutex::new(None);
static OPEN: AtomicBool = AtomicBool::new(false);
static VOLUME: Mutex<Option<VolumeControl>> = Mutex::new(None);

struct NoopListener;
impl DacListener for NoopListener {
    fn on_event(&self, _ev: DacEvent) {}
}

/// Android: libusb's default init enumerates /dev/bus/usb, which SELinux denies
/// for apps (`avc: denied { read } for name="usb"`). NO_DEVICE_DISCOVERY (2)
/// makes init skip enumeration so `open_device_with_fd` works. Option must be
/// passed to `libusb_init_context`; `libusb_set_option(NULL, ..)` inits first
/// (and enumerates) before applying, which is why it alone did not help.
#[repr(C)]
struct InitOption {
    option: i32,
    _pad: i32,
    value: i64,
}

fn disable_libusb_discovery() {
    extern "C" {
        fn libusb_init_context(
            ctx: *mut *mut std::ffi::c_void,
            options: *const InitOption,
            num_options: i32,
        ) -> i32;
    }
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let opt = InitOption { option: 2, _pad: 0, value: 0 };
        unsafe { libusb_init_context(std::ptr::null_mut(), &opt, 1) };
    });
}

pub fn set_usb_dac(fd: i32, vid: u16, pid: u16, name: &str) {
    if fd < 0 {
        stop_worker();
        if let Ok(mut g) = USB_INFO.lock() {
            *g = None;
        }
        ACTIVE.store(false, Ordering::SeqCst);
        return;
    }
    if let Ok(mut g) = USB_INFO.lock() {
        *g = Some(UsbInfo { fd, vid, pid, name: name.to_string() });
    }
}

pub fn has_dac() -> bool {
    USB_INFO.lock().map(|g| g.is_some()).unwrap_or(false)
}

pub fn is_active() -> bool {
    ACTIVE.load(Ordering::SeqCst)
}

fn stop_worker() {
    STOP.store(true, Ordering::SeqCst);
    PLAYING.store(false, Ordering::SeqCst);
    if let Ok(mut w) = WORKER.lock() {
        if let Some(h) = w.take() {
            let _ = h.join();
        }
    }
    ACTIVE.store(false, Ordering::SeqCst);
}

pub fn play(path: &str) -> bool {
    // Same format still streaming: swap the decoder in the running worker so the
    // DAC stays open (a fresh Dac::open costs descriptor scan + clock + volume).
    if OPEN.load(Ordering::SeqCst) {
        let cur = FORMAT.lock().ok().and_then(|g| *g);
        if let (Some((rate, ch)), Ok(c_path)) = (cur, CString::new(path)) {
            let (mut nr, mut nc, mut nl) = (0u32, 0u32, 0.0f64);
            let ndec = unsafe { au_dec_open(c_path.as_ptr(), &mut nr, &mut nc, &mut nl) };
            if !ndec.is_null() && nr == rate && nc == ch {
                if let Ok(mut g) = SWITCH.lock() {
                    *g = Some((ndec as usize, nl));
                }
                PLAYING.store(true, Ordering::SeqCst);
                return true;
            }
            if !ndec.is_null() {
                unsafe { au_dec_close(ndec) };
            }
        }
    }
    stop_worker();
    let Some(info) = USB_INFO.lock().ok().and_then(|g| g.clone()) else {
        return false;
    };
    let Ok(c_path) = CString::new(path) else {
        return false;
    };
    let (mut rate, mut ch, mut len) = (0u32, 0u32, 0.0f64);
    let dec = unsafe { au_dec_open(c_path.as_ptr(), &mut rate, &mut ch, &mut len) };
    if dec.is_null() || rate == 0 || ch == 0 {
        return false;
    }

    let dev_info = DeviceInfo {
        vendor_id: info.vid,
        product_id: info.pid,
        product_name: info.name,
        manufacturer_name: None,
        device_name: None,
        claimed_interfaces: vec![0, 1],
        configuration_id: None,
        unavailable_feedback_interfaces: Vec::new(),
    };
    disable_libusb_discovery();
    let dac = match Dac::open(info.fd, dev_info, DacConfig::default()) {
        Ok(d) => d,
        Err(_) => {
            unsafe { au_dec_close(dec) };
            return false;
        }
    };

    let req = StreamRequest::pcm(rate, ch as u16, 24);
    let Ok(fmt) = dac.negotiate(&req) else {
        let _ = dac.close();
        unsafe { au_dec_close(dec) };
        return false;
    };
    let Ok(stream) = dac.open_stream(&fmt, Arc::new(NoopListener)) else {
        let _ = dac.close();
        unsafe { au_dec_close(dec) };
        return false;
    };

    if let Ok(mut g) = VOLUME.lock() {
        *g = dac.volume();
    }
    if let Ok(mut g) = FORMAT.lock() {
        *g = Some((rate, ch));
    }
    OPEN.store(true, Ordering::SeqCst);

    STOP.store(false, Ordering::SeqCst);
    PLAYING.store(true, Ordering::SeqCst);
    ACTIVE.store(true, Ordering::SeqCst);
    ADVANCED.store(false, Ordering::SeqCst);
    SEEK_MS.store(-1, Ordering::SeqCst);
    POS_MS.store(0, Ordering::SeqCst);
    LEN_MS.store((len * 1000.0) as u64, Ordering::SeqCst);

    let dec_ptr = dec as usize;
    let handle = thread::spawn(move || {
        let mut dec = dec_ptr as *mut c_void;
        let cur_rate = rate;
        let frame_bytes = fmt.subslot_bytes as usize * ch as usize;
        let mut fbuf = vec![0.0f32; 2048 * ch as usize];
        let mut ibuf = vec![0i32; 2048 * ch as usize];

        while !STOP.load(Ordering::Relaxed) {
            if !PLAYING.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(20));
                continue;
            }
            if let Some((np, nl)) = SWITCH.lock().ok().and_then(|mut g| g.take()) {
                unsafe { au_dec_close(dec) };
                dec = np as *mut c_void;
                LEN_MS.store((nl * 1000.0) as u64, Ordering::SeqCst);
                POS_MS.store(0, Ordering::SeqCst);
                continue;
            }
            let sk = SEEK_MS.swap(-1, Ordering::SeqCst);
            if sk >= 0 {
                unsafe { au_dec_seek(dec, sk as f64 / 1000.0, cur_rate) };
            }
            let got = unsafe { au_dec_read(dec, fbuf.as_mut_ptr(), 2048) };
            if got == 0 {
                let next = NEXT_PATH.lock().ok().and_then(|mut g| g.take());
                if let Some(np) = next.and_then(|p| CString::new(p).ok()) {
                    let (mut nr, mut nc, mut nl) = (0u32, 0u32, 0.0f64);
                    let ndec = unsafe { au_dec_open(np.as_ptr(), &mut nr, &mut nc, &mut nl) };
                    if !ndec.is_null() && nr == cur_rate && nc == ch {
                        unsafe { au_dec_close(dec) };
                        dec = ndec;
                        LEN_MS.store((nl * 1000.0) as u64, Ordering::SeqCst);
                        ADVANCED.store(true, Ordering::SeqCst);
                        continue;
                    }
                    if !ndec.is_null() {
                        unsafe { au_dec_close(ndec) };
                    }
                }
                PLAYING.store(false, Ordering::SeqCst);
                break;
            }
            let samples = (got as usize) * (ch as usize);
            for i in 0..samples {
                ibuf[i] = (fbuf[i].clamp(-1.0, 1.0) * 2_147_483_647.0) as i32;
            }
            // Ring is bounded: only push what fits, never drop samples (partial
            // write_i32 counts leave gaps on the wire -> watery warble).
            let mut off = 0;
            while off < samples && !STOP.load(Ordering::Relaxed) {
                let frames = stream.writable_bytes() / frame_bytes;
                if frames == 0 {
                    thread::sleep(Duration::from_millis(2));
                    continue;
                }
                let take = (frames * ch as usize).min(samples - off);
                match stream.write_i32(&ibuf[off..off + take]) {
                    Ok(0) => thread::sleep(Duration::from_millis(2)),
                    Ok(n) => off += n,
                    Err(_) => {
                        PLAYING.store(false, Ordering::SeqCst);
                        return;
                    }
                }
            }
            let pos = unsafe { au_dec_pos(dec, cur_rate) };
            POS_MS.store((pos * 1000.0) as u64, Ordering::Relaxed);
        }

        let _ = stream.close();
        let _ = dac.close();
        unsafe { au_dec_close(dec) };
        OPEN.store(false, Ordering::SeqCst);
        if let Ok(mut g) = FORMAT.lock() {
            *g = None;
        }
        if let Ok(mut g) = VOLUME.lock() {
            *g = None;
        }
    });

    if let Ok(mut w) = WORKER.lock() {
        *w = Some(handle);
    }
    true
}

pub fn set_next(path: Option<&str>) {
    if let Ok(mut g) = NEXT_PATH.lock() {
        *g = path.map(str::to_owned);
    }
}

/// Steps the DAC's own hardware volume by `step` (0.06 of its 0..1 curve each).
/// False when no DAC volume control is live, so the caller can fall back to the
/// system mixer.
pub fn adjust_volume(step: i32) -> bool {
    let Ok(guard) = VOLUME.lock() else {
        return false;
    };
    let Some(control) = guard.as_ref() else {
        return false;
    };
    let Ok(cur) = control.get() else {
        return false;
    };
    let next = (cur.fraction + 0.06 * step as f64).clamp(0.0, 1.0);
    control.set_fraction(next).is_ok()
}

pub fn take_advanced() -> bool {
    ADVANCED.swap(false, Ordering::SeqCst)
}

pub fn toggle() {
    let cur = PLAYING.load(Ordering::SeqCst);
    PLAYING.store(!cur, Ordering::SeqCst);
}

pub fn seek(seconds: f64) -> bool {
    if !ACTIVE.load(Ordering::SeqCst) || seconds < 0.0 {
        return false;
    }
    SEEK_MS.store((seconds * 1000.0) as i32, Ordering::SeqCst);
    POS_MS.store((seconds * 1000.0) as u64, Ordering::Relaxed);
    true
}

pub fn is_playing() -> bool {
    PLAYING.load(Ordering::Relaxed)
}

pub fn progress() -> (f64, f64) {
    (
        POS_MS.load(Ordering::Relaxed) as f64 / 1000.0,
        LEN_MS.load(Ordering::Relaxed) as f64 / 1000.0,
    )
}

pub fn quit() {
    stop_worker();
}
