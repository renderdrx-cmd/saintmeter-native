// the settings that survive a restart. one small text file, key = value.

use std::path::{Path, PathBuf};

use eframe::egui::Key;

use crate::model::DEFAULT_GENRE;
use crate::ui::theme::Theme;

/// the file name, inside the app data folder.
const FILE: &str = "settings";

/// one thing a key can do. play is not here: space stays fixed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    OpenFile,
    Swap,
    Basic,
    Advanced,
    Settings,
    Theme,
}

impl Action {
    /// every action the user can give a key to, in the order the list shows
    /// them.
    pub const ALL: [Action; 6] = [
        Action::OpenFile,
        Action::Swap,
        Action::Basic,
        Action::Advanced,
        Action::Settings,
        Action::Theme,
    ];

    /// the name in the shortcuts list.
    pub fn label(self) -> &'static str {
        match self {
            Action::OpenFile => "open file",
            Action::Swap => "swap track and reference",
            Action::Basic => "basic view",
            Action::Advanced => "advanced view",
            Action::Settings => "settings",
            Action::Theme => "theme",
        }
    }

    /// the name in the settings file. one word, so a line stays short.
    fn id(self) -> &'static str {
        match self {
            Action::OpenFile => "open",
            Action::Swap => "swap",
            Action::Basic => "basic",
            Action::Advanced => "advanced",
            Action::Settings => "settings",
            Action::Theme => "theme",
        }
    }

    fn from_id(id: &str) -> Option<Action> {
        Action::ALL.into_iter().find(|a| a.id() == id)
    }

    fn default_binding(self) -> Binding {
        match self {
            Action::OpenFile => Binding::with_command(Key::O),
            Action::Swap => Binding::new(Key::S),
            Action::Basic => Binding::new(Key::Num1),
            Action::Advanced => Binding::new(Key::Num2),
            Action::Settings => Binding::with_command(Key::Comma),
            Action::Theme => Binding::new(Key::T),
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// the keys that keep their job: space plays, escape cancels.
pub fn reserved(key: Key) -> bool {
    matches!(key, Key::Space | Key::Escape)
}

/// one key, and whether it needs the command key: ctrl on windows, cmd on mac.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    pub key: Key,
    pub command: bool,
}

impl Binding {
    const fn new(key: Key) -> Self {
        Self {
            key,
            command: false,
        }
    }

    const fn with_command(key: Key) -> Self {
        Self { key, command: true }
    }

    /// the words in the settings file: o, command+o, down.
    fn text(self) -> String {
        if self.command {
            format!("command+{}", self.key.name())
        } else {
            self.key.name().to_string()
        }
    }

    fn parse(value: &str) -> Option<Self> {
        let (command, key) = match value.strip_prefix("command+") {
            Some(rest) => (true, rest),
            None => (false, value),
        };
        Some(Self {
            key: Key::from_name(key)?,
            command,
        })
    }
}

/// one key per action. every action always has a key, so a row is never empty.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcuts {
    bindings: [Binding; 6],
}

impl Default for Shortcuts {
    fn default() -> Self {
        Self {
            bindings: Action::ALL.map(Action::default_binding),
        }
    }
}

impl Shortcuts {
    pub fn get(&self, action: Action) -> Binding {
        self.bindings[action.index()]
    }

    fn set(&mut self, action: Action, binding: Binding) {
        self.bindings[action.index()] = binding;
    }

    /// give one action a key. a key that another action holds changes places
    /// with the old key, so no key ever sits on two rows. space and escape
    /// stay where they are.
    pub fn assign(&mut self, action: Action, binding: Binding) -> bool {
        if reserved(binding.key) {
            return false;
        }
        let holder = Action::ALL
            .into_iter()
            .find(|other| *other != action && self.get(*other) == binding);
        if let Some(holder) = holder {
            let old = self.get(action);
            self.set(holder, old);
        }
        self.set(action, binding);
        true
    }
}

/// everything the app remembers, with the defaults it starts from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub genre: usize,
    pub theme: Theme,
    pub tooltips: bool,
    /// download and install a newer build when there is one. on by default.
    pub auto_update: bool,
    pub shortcuts: Shortcuts,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            genre: DEFAULT_GENRE,
            theme: Theme::Dark,
            tooltips: false,
            auto_update: true,
            shortcuts: Shortcuts::default(),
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
        let key = key.trim();
        let value = value.trim();
        if let Some(id) = key.strip_prefix("shortcut.") {
            if let (Some(action), Some(binding)) = (Action::from_id(id), Binding::parse(value)) {
                settings.shortcuts.set(action, binding);
            }
            continue;
        }
        match key {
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
            "auto update" => match value {
                "on" => settings.auto_update = true,
                "off" => settings.auto_update = false,
                _ => {}
            },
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
    let auto_update = if settings.auto_update { "on" } else { "off" };
    let mut text = format!(
        "genre = {}\ntheme = {}\ntooltips = {}\nauto update = {}\n",
        settings.genre,
        settings.theme.name(),
        tooltips,
        auto_update
    );
    for action in Action::ALL {
        text.push_str(&format!(
            "shortcut.{} = {}\n",
            action.id(),
            settings.shortcuts.get(action).text()
        ));
    }
    std::fs::write(path, text)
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
            ..Default::default()
        };
        write(&path, &saved).unwrap();
        assert_eq!(read(&path), saved);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "genre = 13\ntheme = light\ntooltips = on\nauto update = on\n\
             shortcut.open = command+O\n\
             shortcut.swap = S\n\
             shortcut.basic = 1\n\
             shortcut.advanced = 2\n\
             shortcut.settings = command+Comma\n\
             shortcut.theme = T\n"
        );
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn a_chosen_key_survives_a_restart() {
        let path = temp("keys");
        let mut settings = Settings::default();
        settings
            .shortcuts
            .assign(Action::OpenFile, Binding::new(Key::F5));
        write(&path, &settings).unwrap();
        let again = read(&path);
        assert_eq!(again.shortcuts.get(Action::OpenFile), Binding::new(Key::F5));
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn a_key_in_use_changes_places() {
        let mut shortcuts = Shortcuts::default();
        let theme = shortcuts.get(Action::Theme);
        // t is free, so it moves to open file and leaves theme without it? no:
        // open file takes t, and theme takes open file's old key.
        assert!(shortcuts.assign(Action::OpenFile, Binding::new(Key::T)));
        assert_eq!(shortcuts.get(Action::OpenFile), Binding::new(Key::T));
        assert_eq!(shortcuts.get(Action::Theme), Binding::with_command(Key::O));
        assert_ne!(shortcuts.get(Action::Theme), theme);
        // no other action holds t.
        let holders = Action::ALL
            .into_iter()
            .filter(|a| shortcuts.get(*a) == Binding::new(Key::T))
            .count();
        assert_eq!(holders, 1);
    }

    #[test]
    fn space_and_escape_are_never_given_out() {
        let mut shortcuts = Shortcuts::default();
        let before = shortcuts;
        assert!(!shortcuts.assign(Action::Swap, Binding::new(Key::Space)));
        assert!(!shortcuts.assign(Action::Swap, Binding::new(Key::Escape)));
        assert!(!shortcuts.assign(Action::Swap, Binding::with_command(Key::Space)));
        assert_eq!(shortcuts, before);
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
        // an old file has no line for it, and the default is on.
        assert!(settings.auto_update);
        assert_eq!(settings.shortcuts, Shortcuts::default());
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
        std::fs::write(
            &path,
            "genre = loud\ntheme = neon\ntooltips = maybe\nauto update = maybe\nshortcut.swap = NoSuchKey\n",
        )
        .unwrap();
        assert_eq!(read(&path), Settings::default());
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }
}
