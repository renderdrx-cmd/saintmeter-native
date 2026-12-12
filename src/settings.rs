// the settings that survive a restart. one small text file, key = value.

use std::path::{Path, PathBuf};

use eframe::egui::Key;

use crate::model::DEFAULT_GENRE;
use crate::ui::theme::Theme;

/// the file name, inside the app data folder.
const FILE: &str = "settings";

/// one thing a key can do. play is first: it is the only action that starts
/// with a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    PlayStop,
    OpenFile,
    Swap,
    Basic,
    Advanced,
    Settings,
    Theme,
    Save,
    Clear,
    Quit,
}

impl Action {
    /// every action the user can give a key to, in the order the list shows
    /// them.
    pub const ALL: [Action; 10] = [
        Action::PlayStop,
        Action::OpenFile,
        Action::Swap,
        Action::Basic,
        Action::Advanced,
        Action::Settings,
        Action::Theme,
        Action::Save,
        Action::Clear,
        Action::Quit,
    ];

    /// the name in the shortcuts list.
    pub fn label(self) -> &'static str {
        match self {
            Action::PlayStop => "play / pause",
            Action::OpenFile => "open file",
            Action::Swap => "swap track and reference",
            Action::Basic => "basic view",
            Action::Advanced => "advanced view",
            Action::Settings => "settings",
            Action::Theme => "theme",
            Action::Save => "save",
            Action::Clear => "clear track",
            Action::Quit => "quit",
        }
    }

    /// the name in the settings file. one word, so a line stays short.
    fn id(self) -> &'static str {
        match self {
            Action::PlayStop => "play",
            Action::OpenFile => "open",
            Action::Swap => "swap",
            Action::Basic => "basic",
            Action::Advanced => "advanced",
            Action::Settings => "settings",
            Action::Theme => "theme",
            Action::Save => "save",
            Action::Clear => "clear",
            Action::Quit => "quit",
        }
    }

    fn from_id(id: &str) -> Option<Action> {
        Action::ALL.into_iter().find(|a| a.id() == id)
    }

    /// the key an action starts with. play is the only one that has a key;
    /// every other action starts without one, and the user can give it one.
    fn default_binding(self) -> Option<Binding> {
        match self {
            Action::PlayStop => Some(Binding::new(Key::Space)),
            _ => None,
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// the one key that keeps its job: escape closes and cancels. every other key,
/// space too, can be given to any action.
pub fn reserved(key: Key) -> bool {
    matches!(key, Key::Escape)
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

    /// only the tests need one now: no default asks for the command key.
    #[cfg(test)]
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

/// one key per action, or none for the ones the user has not given one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcuts {
    bindings: [Option<Binding>; 10],
}

impl Default for Shortcuts {
    fn default() -> Self {
        Self {
            bindings: Action::ALL.map(Action::default_binding),
        }
    }
}

impl Shortcuts {
    pub fn get(&self, action: Action) -> Option<Binding> {
        self.bindings[action.index()]
    }

    fn set(&mut self, action: Action, binding: Option<Binding>) {
        self.bindings[action.index()] = binding;
    }

    /// give one action a key. a key that another action holds changes places
    /// with the old key, so no key ever sits on two rows. escape stays where
    /// it is.
    pub fn assign(&mut self, action: Action, binding: Binding) -> bool {
        if reserved(binding.key) {
            return false;
        }
        let holder = Action::ALL
            .into_iter()
            .find(|other| *other != action && self.get(*other) == Some(binding));
        if let Some(holder) = holder {
            let old = self.get(action);
            self.set(holder, old);
        }
        self.set(action, Some(binding));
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
            if let Some(action) = Action::from_id(id) {
                // an empty value is a key the user has not given out.
                if value.is_empty() {
                    settings.shortcuts.set(action, None);
                } else if let Some(binding) = Binding::parse(value) {
                    settings.shortcuts.set(action, Some(binding));
                }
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

/// delete the settings file and then the folder itself.
/// nothing outside the app data folder is touched.
pub fn remove() -> bool {
    match dir() {
        Some(dir) => remove_at(&dir),
        None => false,
    }
}

/// an install from before 0.1.5 kept a history file next to the settings. the
/// app does not read it any more, so it goes.
pub fn drop_old_history() {
    if let Some(dir) = dir() {
        let _ = std::fs::remove_file(dir.join("history"));
    }
}

/// the same, for a given folder. the folder goes only when it is empty, so a
/// file that is not ours stops it.
pub fn remove_at(dir: &Path) -> bool {
    let path = dir.join(FILE);
    let mut ok = true;
    if path.exists() && std::fs::remove_file(&path).is_err() {
        ok = false;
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
        let key = settings
            .shortcuts
            .get(action)
            .map(Binding::text)
            .unwrap_or_default();
        // an action without a key keeps an empty value, with no stray space.
        let tail = if key.is_empty() {
            String::new()
        } else {
            format!(" {key}")
        };
        text.push_str(&format!("shortcut.{} ={tail}\n", action.id()));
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
             shortcut.play = Space\n\
             shortcut.open =\n\
             shortcut.swap =\n\
             shortcut.basic =\n\
             shortcut.advanced =\n\
             shortcut.settings =\n\
             shortcut.theme =\n\
             shortcut.save =\n\
             shortcut.clear =\n\
             shortcut.quit =\n"
        );
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    /// only play has a key when nothing is set.
    #[test]
    fn only_play_starts_with_a_key() {
        let shortcuts = Shortcuts::default();
        assert_eq!(
            shortcuts.get(Action::PlayStop),
            Some(Binding::new(Key::Space))
        );
        for action in Action::ALL.into_iter().filter(|a| *a != Action::PlayStop) {
            assert_eq!(shortcuts.get(action), None, "{}", action.label());
        }
    }

    /// a key for play, and space can move on to another action.
    #[test]
    fn space_can_move_to_another_action() {
        let mut shortcuts = Shortcuts::default();
        assert!(shortcuts.assign(Action::Save, Binding::new(Key::Space)));
        assert_eq!(shortcuts.get(Action::Save), Some(Binding::new(Key::Space)));
        // play had the key, so it takes save's old one, which was none.
        assert_eq!(shortcuts.get(Action::PlayStop), None);
        // and back: play takes space again, save is left without a key.
        assert!(shortcuts.assign(Action::PlayStop, Binding::new(Key::Space)));
        assert_eq!(
            shortcuts.get(Action::PlayStop),
            Some(Binding::new(Key::Space))
        );
        assert_eq!(shortcuts.get(Action::Save), None);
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
        assert_eq!(
            again.shortcuts.get(Action::OpenFile),
            Some(Binding::new(Key::F5))
        );
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn a_key_in_use_changes_places() {
        let mut shortcuts = Shortcuts::default();
        let old = shortcuts.get(Action::PlayStop);
        // save takes space, and play takes save's old key, which was none.
        assert!(shortcuts.assign(Action::Save, old.unwrap()));
        assert_eq!(shortcuts.get(Action::Save), old);
        assert_eq!(shortcuts.get(Action::PlayStop), None);
        // f9 on theme, then f9 on quit: theme gets quit's old key, which was
        // none.
        assert!(shortcuts.assign(Action::Theme, Binding::new(Key::F9)));
        assert!(shortcuts.assign(Action::Quit, Binding::new(Key::F9)));
        assert_eq!(shortcuts.get(Action::Quit), Some(Binding::new(Key::F9)));
        assert_eq!(shortcuts.get(Action::Theme), None);
        // no other action holds f9.
        let holders = Action::ALL
            .into_iter()
            .filter(|a| shortcuts.get(*a) == Some(Binding::new(Key::F9)))
            .count();
        assert_eq!(holders, 1);
    }

    #[test]
    fn a_key_for_an_action_without_one_takes_nothing_from_the_others() {
        let mut shortcuts = Shortcuts::default();
        assert_eq!(shortcuts.get(Action::Save), None);
        assert_eq!(shortcuts.get(Action::Quit), None);
        // f9 is free: save takes it and the others stay as they were.
        assert!(shortcuts.assign(Action::Save, Binding::new(Key::F9)));
        assert_eq!(shortcuts.get(Action::Save), Some(Binding::new(Key::F9)));
        assert_eq!(
            shortcuts.get(Action::PlayStop),
            Some(Binding::new(Key::Space))
        );
    }

    #[test]
    fn escape_is_never_given_out() {
        let mut shortcuts = Shortcuts::default();
        let before = shortcuts;
        assert!(!shortcuts.assign(Action::Swap, Binding::new(Key::Escape)));
        assert!(!shortcuts.assign(Action::Swap, Binding::with_command(Key::Escape)));
        assert_eq!(shortcuts, before);
        // space is free to move now.
        assert!(shortcuts.assign(Action::Swap, Binding::new(Key::Space)));
        assert_eq!(shortcuts.get(Action::Swap), Some(Binding::new(Key::Space)));
        assert_eq!(shortcuts.get(Action::PlayStop), None);
    }

    /// a file from 0.1.7 and earlier has keys for the old defaults. those keys
    /// stay, and play gets its own.
    #[test]
    fn the_keys_of_an_older_file_are_kept() {
        let path = temp("older");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            "genre = 1\ntheme = system\ntooltips = off\nauto update = on\n\
             shortcut.open = command+O\nshortcut.swap = S\nshortcut.basic = 1\n\
             shortcut.advanced = 2\nshortcut.settings = command+Comma\n\
             shortcut.theme = T\nshortcut.save =\nshortcut.clear =\nshortcut.quit =\n",
        )
        .unwrap();
        let settings = read(&path);
        assert_eq!(
            settings.shortcuts.get(Action::OpenFile),
            Some(Binding::with_command(Key::O))
        );
        assert_eq!(
            settings.shortcuts.get(Action::Theme),
            Some(Binding::new(Key::T))
        );
        assert_eq!(settings.shortcuts.get(Action::Save), None);
        // the file has no line for play, so it keeps its own key.
        assert_eq!(
            settings.shortcuts.get(Action::PlayStop),
            Some(Binding::new(Key::Space))
        );
        // and space on another action reads as that action's key.
        std::fs::write(&path, "shortcut.save = Space\n").unwrap();
        let settings = read(&path);
        assert_eq!(
            settings.shortcuts.get(Action::Save),
            Some(Binding::new(Key::Space))
        );
        assert_eq!(
            settings.shortcuts.get(Action::PlayStop),
            Some(Binding::new(Key::Space))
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
        // an old file has no line for it, and the default is on.
        assert!(settings.auto_update);
        assert_eq!(settings.shortcuts, Shortcuts::default());
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    /// 0.1.4 and earlier kept a history, and turned it on or off in this file.
    #[test]
    fn the_lines_of_a_removed_setting_are_ignored() {
        let path = temp("history");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            "genre = 2\ntheme = light\ntooltips = on\nhistory = off\nhistory_rows = 12\nshortcut.history = ctrl+h\nshortcut.clear_history = ctrl+shift+h\n",
        )
        .unwrap();
        let settings = read(&path);
        assert_eq!(settings.genre, 2);
        assert_eq!(settings.theme, Theme::Light);
        assert!(settings.tooltips);
        assert!(settings.auto_update);
        assert_eq!(settings.shortcuts, Shortcuts::default());
        // and the file written back keeps the other choices.
        write(&path, &settings).unwrap();
        let again = read(&path);
        assert_eq!(again, settings);
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn uninstall_takes_the_settings_file_and_no_more() {
        let mut dir = std::env::temp_dir();
        dir.push(format!("saintmeter-uninstall-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let settings = dir.join(FILE);
        std::fs::write(&settings, "genre = 3\n").unwrap();
        assert!(remove_at(&dir));
        assert!(!settings.exists());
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
