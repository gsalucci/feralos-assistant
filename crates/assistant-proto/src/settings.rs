//! The settings of the assistant, read by the service and by the window. One file format, lines
//! of `key = value`, `#` starts a comment. Where the files are, by the XDG base directory rules:
//! the system's `feralos-assistant/settings.conf` in each folder of `$XDG_CONFIG_DIRS` (default
//! `/etc/xdg`), then the user's in `$XDG_CONFIG_HOME` (default `~/.config`). A later file changes
//! only the keys it names, so the user's file wins key by key, and a missing file is no error.
//!
//! A key or a value that is not known is an error that names the file and the line: a setting
//! that silently does nothing is worse than a refusal.

use std::path::{Path, PathBuf};

/// The file inside a configuration folder.
pub const FILE: &str = "feralos-assistant/settings.conf";
/// The cap of the model server's cache of earlier prompts, in MiB: the value of `--cache-ram` in
/// `data/model-servers/chat.args` (a test of the service holds the two together). Measured with
/// `bench/cache-cap.sh`; `docs/designs/launcher-and-windows.md`, "The prompt cache".
pub const PROMPT_CACHE_MIB: u64 = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Corner {
    BottomRight,
    BottomLeft,
    TopRight,
    TopLeft,
}

impl Corner {
    pub fn top(self) -> bool {
        matches!(self, Corner::TopRight | Corner::TopLeft)
    }

    pub fn left(self) -> bool {
        matches!(self, Corner::BottomLeft | Corner::TopLeft)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// The service stops after this many seconds without a message; 0: it never stops by itself.
    pub idle_seconds: u64,
    /// The floating button with its balloon. Off: no button, and the key opens the ordinary window.
    pub overlay: bool,
    pub overlay_corner: Corner,
    /// The model files, when they are not `chat.gguf` and `embedding.gguf` of the models folders.
    pub chat_model: Option<PathBuf>,
    pub embedding_model: Option<PathBuf>,
    /// 0 switches the cache off.
    pub prompt_cache_mib: u64,
    /// The debug record of every conversation (`docs/designs/debug-record.md`); `--debug` and
    /// `--no-debug` win over this.
    pub debug: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            idle_seconds: 600,
            overlay: true,
            overlay_corner: Corner::BottomRight,
            chat_model: None,
            embedding_model: None,
            prompt_cache_mib: PROMPT_CACHE_MIB,
            debug: true,
        }
    }
}

/// Which window the one key (`assistant-window --toggle`) opens or closes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Form {
    /// The floating button and its balloon.
    Overlay,
    /// The ordinary window.
    Window,
}

impl Settings {
    /// The form the key toggles: the balloon while the overlay is on, else the ordinary window.
    pub fn toggled_form(&self) -> Form {
        if self.overlay {
            Form::Overlay
        } else {
            Form::Window
        }
    }

    /// Takes the keys of one file's text; `origin` names the file in an error.
    pub fn apply(&mut self, text: &str, origin: &str) -> Result<(), String> {
        for (number, raw) in text.lines().enumerate() {
            let line = raw.split('#').next().unwrap_or_default().trim();
            if line.is_empty() {
                continue;
            }
            let wrong = |why: &str| format!("{origin}, line {}: {why}", number + 1);
            let (key, value) = line
                .split_once('=')
                .map(|(k, v)| (k.trim(), v.trim()))
                .ok_or_else(|| wrong("expected `key = value`"))?;
            let number_of = || {
                value
                    .parse::<u64>()
                    .map_err(|_| wrong(&format!("{key} takes a whole number, not `{value}`")))
            };
            let path = || (!value.is_empty()).then(|| PathBuf::from(value));
            match key {
                "idle_seconds" => self.idle_seconds = number_of()?,
                "prompt_cache_mib" => self.prompt_cache_mib = number_of()?,
                "chat_model" => self.chat_model = path(),
                "embedding_model" => self.embedding_model = path(),
                "debug" => {
                    self.debug = match value {
                        "on" => true,
                        "off" => false,
                        _ => return Err(wrong("debug is `on` or `off`")),
                    }
                }
                "overlay" => {
                    self.overlay = match value {
                        "on" => true,
                        "off" => false,
                        _ => return Err(wrong("overlay is `on` or `off`")),
                    }
                }
                "overlay_corner" => {
                    self.overlay_corner = match value {
                        "bottom-right" => Corner::BottomRight,
                        "bottom-left" => Corner::BottomLeft,
                        "top-right" => Corner::TopRight,
                        "top-left" => Corner::TopLeft,
                        _ => return Err(wrong(
                            "overlay_corner is bottom-right, bottom-left, top-right or top-left",
                        )),
                    }
                }
                _ => return Err(wrong(&format!("unknown setting `{key}`"))),
            }
        }
        Ok(())
    }

    /// The settings from `files`, the first with the least say.
    pub fn from_files(files: &[PathBuf]) -> Result<Settings, String> {
        let mut settings = Settings::default();
        for file in files {
            match std::fs::read_to_string(file) {
                Ok(text) => settings.apply(&text, &file.display().to_string())?,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("{}: {e}", file.display())),
            }
        }
        Ok(settings)
    }

    /// Whether a settings file of this user or machine names `key` (a key that is only commented
    /// out does not count): the record of the service says where its switch came from.
    pub fn names(key: &str) -> bool {
        let var = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
        files(
            var("XDG_CONFIG_DIRS").as_deref(),
            var("XDG_CONFIG_HOME").as_deref(),
            var("HOME").as_deref(),
        )
        .iter()
        .filter_map(|f| std::fs::read_to_string(f).ok())
        .any(|text| {
            text.lines().any(|l| {
                l.split('#')
                    .next()
                    .and_then(|l| l.split_once('='))
                    .is_some_and(|(k, _)| k.trim() == key)
            })
        })
    }

    /// The settings of this user on this machine.
    pub fn load() -> Result<Settings, String> {
        let var = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
        Settings::from_files(&files(
            var("XDG_CONFIG_DIRS").as_deref(),
            var("XDG_CONFIG_HOME").as_deref(),
            var("HOME").as_deref(),
        ))
    }
}

/// The settings files, the first with the least say: the system folders from the last named to
/// the first (the first named is the most important one), then the user's.
pub fn files(
    config_dirs: Option<&str>,
    config_home: Option<&str>,
    home: Option<&str>,
) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = config_dirs
        .unwrap_or("/etc/xdg")
        .split(':')
        .filter(|d| Path::new(d).is_absolute())
        .rev()
        .map(|d| Path::new(d).join(FILE))
        .collect();
    let user = config_home
        .map(PathBuf::from)
        .or_else(|| home.map(|h| Path::new(h).join(".config")));
    files.extend(user.filter(|d| d.is_absolute()).map(|d| d.join(FILE)));
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_and_every_key() {
        let mut s = Settings::default();
        assert_eq!(
            (s.idle_seconds, s.overlay, s.overlay_corner),
            (600, true, Corner::BottomRight)
        );
        assert_eq!(
            (s.prompt_cache_mib, s.chat_model.clone()),
            (PROMPT_CACHE_MIB, None)
        );
        let text = "# the user's choices\nidle_seconds = 0   # never\noverlay=off\n\
                    overlay_corner = top-left\nchat_model = /models/other.gguf\n\
                    embedding_model =\nprompt_cache_mib = 512\n";
        s.apply(text, "settings.conf").unwrap();
        assert_eq!(
            (s.idle_seconds, s.overlay, s.overlay_corner),
            (0, false, Corner::TopLeft)
        );
        assert_eq!(s.chat_model, Some(PathBuf::from("/models/other.gguf")));
        assert_eq!((s.embedding_model.clone(), s.prompt_cache_mib), (None, 512));
        assert!(s.overlay_corner.top() && s.overlay_corner.left());
    }

    #[test]
    fn a_wrong_line_is_refused_with_its_file_and_number() {
        for (text, says) in [
            (
                "idle_seconds = soon",
                "line 1: idle_seconds takes a whole number, not `soon`",
            ),
            ("\noverlay = maybe", "line 2: overlay is `on` or `off`"),
            ("overlay_corner = middle", "overlay_corner is bottom-right"),
            ("idle = 5", "unknown setting `idle`"),
            ("just words", "expected `key = value`"),
        ] {
            let e = Settings::default().apply(text, "/etc/xdg/x").unwrap_err();
            assert!(
                e.starts_with("/etc/xdg/x, line ") && e.contains(says),
                "{e}"
            );
        }
    }

    #[test]
    fn the_users_file_wins_key_by_key_over_the_systems_and_a_missing_file_is_nothing() {
        let dir = std::env::temp_dir().join(format!("fa-settings-{}", std::process::id()));
        let (system, user) = (dir.join("xdg"), dir.join("home/.config"));
        for (folder, text) in [
            (&system, "idle_seconds = 60\noverlay_corner = top-right\n"),
            (&user, "idle_seconds = 0\n"),
        ] {
            let file = folder.join(FILE);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
        let found = files(
            Some(&format!("{}:/nonexistent/xdg:relative", system.display())),
            None,
            Some(&dir.join("home").display().to_string()),
        );
        // least say first: the last system folder, the first system folder, the user
        assert_eq!(found.len(), 3);
        assert_eq!(
            (&found[1], &found[2]),
            (&system.join(FILE), &user.join(FILE))
        );
        let s = Settings::from_files(&found).unwrap();
        assert_eq!(
            (s.idle_seconds, s.overlay_corner, s.overlay),
            (0, Corner::TopRight, true)
        );
        std::fs::remove_dir_all(&dir).unwrap();
        // the defaults of the rules: /etc/xdg and ~/.config
        let default = files(None, None, Some("/home/ada"));
        assert_eq!(default[0], Path::new("/etc/xdg").join(FILE));
        assert_eq!(default[1], Path::new("/home/ada/.config").join(FILE));
    }

    #[test]
    fn the_settings_file_of_the_package_shows_exactly_the_defaults() {
        let shipped = include_str!("../../../packaging/settings.conf");
        // every commented `#key = value` line, taken as if the person had removed the "#"
        let lines: Vec<&str> = shipped
            .lines()
            .filter_map(|l| l.strip_prefix('#'))
            .filter(|l| {
                l.split_once('=')
                    .is_some_and(|(k, _)| !k.trim().contains(' '))
            })
            .collect();
        assert_eq!(lines.len(), 7, "{lines:?}");
        let mut s = Settings {
            overlay: false,
            idle_seconds: 1,
            prompt_cache_mib: 1,
            debug: false,
            overlay_corner: Corner::TopLeft,
            ..Settings::default()
        };
        s.apply(&lines.join("\n"), "packaging/settings.conf")
            .unwrap();
        assert_eq!(s, Settings::default());
        // and as shipped, with every line a comment, it changes nothing
        let mut untouched = Settings::default();
        untouched.apply(shipped, "packaging/settings.conf").unwrap();
        assert_eq!(untouched, Settings::default());
    }

    #[test]
    fn the_key_toggles_the_balloon_with_the_overlay_on_and_the_ordinary_window_with_it_off() {
        let mut s = Settings::default();
        assert_eq!(s.toggled_form(), Form::Overlay);
        s.apply("overlay = off", "x").unwrap();
        assert_eq!(s.toggled_form(), Form::Window);
    }
}
