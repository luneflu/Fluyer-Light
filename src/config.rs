// config: where the library lives. Env var first, then the per-OS music folder.

use std::path::PathBuf;

/// `$FLUYER_MUSIC`, else `<home>/Music` (`HOME` on unix, `USERPROFILE` on Windows).
pub fn music_dir() -> PathBuf {
    if let Ok(p) = std::env::var("FLUYER_MUSIC") {
        if !p.is_empty() {
            return PathBuf::from(p);
        }
    }
    #[cfg(target_os = "android")]
    {
        return PathBuf::from("/sdcard/Music");
    }
    #[cfg(not(target_os = "android"))]
    {
        let home = std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .unwrap_or_default();
        PathBuf::from(home).join("Music")
    }
}

/// Binary track/state cache (`tracks.rkyv`) in the OS app-data folder.
pub fn cache_path() -> PathBuf {
    data_dir().join("tracks.rkyv")
}

/// Developer screenshot output directory (prefers Pixel Studio folder).
pub fn snapshot_dir() -> PathBuf {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_default();
    let pics = PathBuf::from(&home).join("Pictures");
    let ps_fluyer = pics.join("Pixel Studio").join("Fluyer Light");
    if ps_fluyer.is_dir() {
        return ps_fluyer;
    }
    let ps = pics.join("Pixel Studio");
    if ps.is_dir() {
        return ps;
    }
    if pics.is_dir() {
        return pics;
    }
    data_dir()
}

/// Cached synced LRC file fetched from lrclib for `track_path`.
pub fn lyrics_cache_path(track_path: &str) -> PathBuf {
    data_dir().join("lyrics").join(format!("{:016x}.lrc", path_hash(track_path)))
}

/// Cached cover art image fetched for `track_path`.
pub fn cover_cache_path(track_path: &str) -> PathBuf {
    data_dir().join("covers").join(format!("{:016x}.img", path_hash(track_path)))
}

fn path_hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn data_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    let base = std::env::var("HOME")
        .map(|h| PathBuf::from(h).join("Library/Application Support"))
        .unwrap_or_else(|_| PathBuf::from("."));

    #[cfg(target_os = "windows")]
    let base = std::env::var("APPDATA")
        .map(PathBuf::from)
        .or_else(|_| {
            std::env::var("USERPROFILE")
                .map(|h| PathBuf::from(h).join("AppData").join("Roaming"))
        })
        .unwrap_or_else(|_| PathBuf::from("."));

    #[cfg(target_os = "android")]
    let base = PathBuf::from("/data/data/dev.fluyer.light/files");

    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "android")))]
    let base = std::env::var("XDG_DATA_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let h = std::env::var("HOME").unwrap_or_default();
            PathBuf::from(h).join(".local/share")
        });

    base.join("fluyer-light")
}
