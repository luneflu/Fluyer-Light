// config: where the library lives. Env var first, then the per-OS music folder.

use std::path::PathBuf;

/// `$FLUYER_MUSIC`, else `<home>/Music` (`HOME` on unix, `USERPROFILE` on Windows).
pub fn music_dir() -> PathBuf {
    if let Ok(p) = std::env::var("FLUYER_MUSIC") {
        if !p.is_empty() {
            return PathBuf::from(p);
        }
    }
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_default();
    PathBuf::from(home).join("Music")
}

/// Binary track/state cache (`tracks.rkyv`) in the OS app-data folder.
pub fn cache_path() -> PathBuf {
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

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let base = std::env::var("XDG_DATA_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let h = std::env::var("HOME").unwrap_or_default();
            PathBuf::from(h).join(".local/share")
        });

    base.join("fluyer-light").join("tracks.rkyv")
}
