// library: fs walk + lofty metadata scan + rkyv zero-copy cache (`tracks.rkyv`).
// Unchanged files (same mtime + size) reuse cached labels without touching disk.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::Path;
use std::time::UNIX_EPOCH;

use lofty::config::ParseOptions;
use lofty::file::TaggedFileExt;
use lofty::probe::Probe;
use lofty::tag::Accessor;
use rkyv::rancor::Error as RkyvError;
use rkyv::util::AlignedVec;
use rkyv::{Archive, Deserialize, Serialize};

use crate::config;

const CACHE_VERSION: u8 = 2;

const AUDIO: &[&str] = &[
    "m4a", "mp3", "flac", "wav", "aiff", "aif", "aifc", "ogg", "oga", "opus", "wma", "aac", "alac",
    "m4b", "caf",
];

#[derive(Archive, Serialize, Deserialize)]
pub struct Track {
    pub path: String,
    pub label: String,
    /// Last-modified timestamp as unix nanoseconds (0 if unavailable).
    pub mtime: u64,
    pub size: u64,
}

#[derive(Archive, Serialize, Deserialize)]
pub struct Cache {
    pub version: u8,
    pub folder: String,
    pub tracks: Vec<Track>,
}

/// Validated zero-copy `rkyv` archive of the library cache.
#[derive(Clone)]
pub struct Library {
    buf: AlignedVec,
}

impl Library {
    pub fn empty(folder: &str) -> Self {
        let cache = Cache { version: CACHE_VERSION, folder: folder.to_string(), tracks: Vec::new() };
        let buf = rkyv::to_bytes::<RkyvError>(&cache).expect("serialize empty cache");
        Self { buf }
    }

    pub fn from_bytes(buf: AlignedVec) -> Option<Self> {
        let archived = rkyv::access::<ArchivedCache, RkyvError>(&buf).ok()?;
        if archived.version != CACHE_VERSION {
            return None;
        }
        Some(Self { buf })
    }

    fn archived(&self) -> &ArchivedCache {
        // SAFETY: `self.buf` was validated in `from_bytes` or produced by `rkyv::to_bytes`.
        unsafe { rkyv::access_unchecked::<ArchivedCache>(&self.buf) }
    }

    pub fn folder(&self) -> &str {
        self.archived().folder.as_str()
    }

    pub fn len(&self) -> usize {
        self.archived().tracks.len()
    }

    pub fn path(&self, i: usize) -> Option<&str> {
        self.archived().tracks.get(i).map(|t| t.path.as_str())
    }

    pub fn label(&self, i: usize) -> Option<&str> {
        self.archived().tracks.get(i).map(|t| t.label.as_str())
    }

    pub fn as_bytes(&self) -> &[u8] {
        self.buf.as_slice()
    }
}

pub fn load_cache() -> Option<Library> {
    let raw = fs::read(config::cache_path()).ok()?;
    let mut buf = AlignedVec::with_capacity(raw.len());
    buf.extend_from_slice(&raw);
    Library::from_bytes(buf)
}

pub fn save_cache(lib: &Library) {
    let path = config::cache_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, lib.as_bytes());
}

/// Walk `root`, reuse cached labels whose `(mtime, size)` match, read metadata
/// with `lofty` for new/modified files, and persist the updated `rkyv` cache.
pub fn scan(root: &str, prev: Option<&Library>) -> Library {
    let mut cached: HashMap<&str, (&str, u64, u64)> = HashMap::new();
    if let Some(lib) = prev {
        for t in lib.archived().tracks.iter() {
            cached.insert(t.path.as_str(), (t.label.as_str(), t.mtime.to_native(), t.size.to_native()));
        }
    }

    let mut paths = Vec::new();
    walk(Path::new(root), &mut paths);
    paths.sort();

    let opts = ParseOptions::new().read_properties(false).read_cover_art(false);
    let mut tracks = Vec::with_capacity(paths.len());
    for path in paths {
        let (mtime, size) = file_stamp(&path);
        let label = match cached.get(path.as_str()) {
            Some(&(lbl, cm, cs)) if cm == mtime && cs == size && mtime != 0 => lbl.to_string(),
            _ => read_label(&path, opts),
        };
        tracks.push(Track { path, label, mtime, size });
    }

    let cache = Cache { version: CACHE_VERSION, folder: root.to_string(), tracks };
    let buf = rkyv::to_bytes::<RkyvError>(&cache).expect("serialize cache");
    let lib = Library { buf };
    save_cache(&lib);
    lib
}

fn file_stamp(path: &str) -> (u64, u64) {
    let Ok(meta) = fs::metadata(path) else { return (0, 0) };
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos().min(u64::MAX as u128) as u64)
        .unwrap_or(0);
    (mtime, meta.len())
}

fn read_label(path: &str, opts: ParseOptions) -> String {
    let Ok(file) = File::open(path) else {
        return stem(path).to_string();
    };
    let mut br = BufReader::new(file);
    let Ok(probe) = Probe::new(&mut br).guess_file_type() else {
        return stem(path).to_string();
    };
    let Ok(tf) = probe.options(opts).read() else {
        return stem(path).to_string();
    };
    let Some(tag) = tf.primary_tag().or_else(|| tf.first_tag()) else {
        return stem(path).to_string();
    };

    let artist = tag.artist();
    let artist = artist.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let title = tag.title();
    let title = title.as_deref().map(str::trim).filter(|s| !s.is_empty());

    match (artist, title) {
        (Some(a), Some(t)) => format!("{a} - {t}"),
        (None, Some(t)) => t.to_string(),
        _ => stem(path).to_string(),
    }
}

fn walk(dir: &Path, out: &mut Vec<String>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        let path = entry.path();
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_dir() {
            walk(&path, out);
        } else if ft.is_file() {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase());
            if ext.as_deref().is_some_and(|e| AUDIO.contains(&e)) {
                out.push(path.to_string_lossy().into_owned());
            }
        }
    }
}

pub fn stem(path: &str) -> &str {
    Path::new(path).file_stem().and_then(|s| s.to_str()).unwrap_or(path)
}
