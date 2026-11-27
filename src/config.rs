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
