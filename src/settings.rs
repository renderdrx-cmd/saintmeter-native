// the settings that survive a restart. one small text file, key = value,
// nothing else in it yet.

use std::path::{Path, PathBuf};

/// the file name, inside the app data folder.
const FILE: &str = "settings";

/// the app data folder for this platform.
pub fn dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join("Library").join("Application Support"));
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
    base.map(|b| b.join("saintmeter"))
}

pub fn path() -> Option<PathBuf> {
    dir().map(|d| d.join(FILE))
}

/// the saved genre index, when the file is there and readable.
pub fn genre() -> Option<usize> {
    read_genre(&path()?)
}

pub fn save_genre(index: usize) {
    if let Some(path) = path() {
        let _ = write_genre(&path, index);
    }
}

pub fn read_genre(path: &Path) -> Option<usize> {
    let text = std::fs::read_to_string(path).ok()?;
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() == "genre" {
            return value.trim().parse().ok();
        }
    }
    None
}

pub fn write_genre(path: &Path, index: usize) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, format!("genre = {index}\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("saintmeter-settings-{}-{name}", std::process::id()));
        p.push(FILE);
        p
    }

    #[test]
    fn genre_round_trip() {
        let path = temp("round");
        assert_eq!(read_genre(&path), None);
        write_genre(&path, 7).unwrap();
        assert_eq!(read_genre(&path), Some(7));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "genre = 7\n");
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn a_file_without_a_genre_gives_nothing() {
        let path = temp("junk");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "volume = -6\n").unwrap();
        assert_eq!(read_genre(&path), None);
        std::fs::write(&path, "genre = loud\n").unwrap();
        assert_eq!(read_genre(&path), None);
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }
}
