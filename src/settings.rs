// the settings that survive a restart. one small text file, key = value.

use std::path::{Path, PathBuf};

use crate::model::DEFAULT_GENRE;
use crate::ui::theme::Theme;

/// the file name, inside the app data folder.
const FILE: &str = "settings";

/// everything the app remembers, with the defaults it starts from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub genre: usize,
    pub theme: Theme,
    pub tooltips: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            genre: DEFAULT_GENRE,
            theme: Theme::Dark,
            tooltips: false,
        }
    }
}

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

/// the saved settings, or the defaults when the file is missing or unreadable.
pub fn load() -> Settings {
    match path() {
        Some(path) => read(&path),
        None => Settings::default(),
    }
}

pub fn save(settings: &Settings) {
    if let Some(path) = path() {
        let _ = write(&path, settings);
    }
}

pub fn read(path: &Path) -> Settings {
    let mut settings = Settings::default();
    let Ok(text) = std::fs::read_to_string(path) else {
        return settings;
    };
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "genre" => {
                if let Ok(index) = value.parse() {
                    settings.genre = index;
                }
            }
            "theme" => {
                if let Some(theme) = Theme::from_name(value) {
                    settings.theme = theme;
                }
            }
            "tooltips" => settings.tooltips = value == "on",
            _ => {}
        }
    }
    settings
}

/// delete the settings file, the history file and then the folder itself.
/// nothing outside the app data folder is touched.
pub fn remove() -> bool {
    match dir() {
        Some(dir) => remove_at(&dir),
        None => false,
    }
}

/// the same, for a given folder. the folder goes only when it is empty, so a
/// file that is not ours stops it.
pub fn remove_at(dir: &Path) -> bool {
    let mut ok = true;
    for name in [FILE, crate::history::FILE] {
        let path = dir.join(name);
        if path.exists() && std::fs::remove_file(&path).is_err() {
            ok = false;
        }
    }
    let _ = std::fs::remove_dir(dir);
    ok
}

pub fn write(path: &Path, settings: &Settings) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tooltips = if settings.tooltips { "on" } else { "off" };
    std::fs::write(
        path,
        format!(
            "genre = {}\ntheme = {}\ntooltips = {}\n",
            settings.genre,
            settings.theme.name(),
            tooltips
        ),
    )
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
    fn settings_round_trip() {
        let path = temp("round");
        assert_eq!(read(&path), Settings::default());
        let saved = Settings {
            genre: 13,
            theme: Theme::Light,
            tooltips: true,
        };
        write(&path, &saved).unwrap();
        assert_eq!(read(&path), saved);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "genre = 13\ntheme = light\ntooltips = on\n"
        );
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn an_old_file_with_only_the_genre_still_reads() {
        let path = temp("old");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "genre = 13\n").unwrap();
        let settings = read(&path);
        assert_eq!(settings.genre, 13);
        assert_eq!(settings.theme, Theme::Dark);
        assert!(!settings.tooltips);
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn uninstall_takes_our_two_files_and_no_more() {
        let mut dir = std::env::temp_dir();
        dir.push(format!("saintmeter-uninstall-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let settings = dir.join(FILE);
        let history = dir.join(crate::history::FILE);
        std::fs::write(&settings, "genre = 3\n").unwrap();
        std::fs::write(&history, "a\tb\t1\t2\t3\tc.wav\n").unwrap();
        assert!(remove_at(&dir));
        assert!(!settings.exists());
        assert!(!history.exists());
        // an empty folder goes too.
        assert!(!dir.exists());

        // a file that is not ours stays, and so does the folder.
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(FILE), "genre = 1\n").unwrap();
        std::fs::write(dir.join("keep.txt"), "mine").unwrap();
        remove_at(&dir);
        assert!(!dir.join(FILE).exists());
        assert!(dir.join("keep.txt").exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn junk_values_keep_the_defaults() {
        let path = temp("junk");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "genre = loud\ntheme = neon\ntooltips = maybe\n").unwrap();
        assert_eq!(read(&path), Settings::default());
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }
}
