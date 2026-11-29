//! AGENT C. Port of `main/src/host-files/GameConfig.ts` (both games) and
//! `guessFileLocation` from `host-files/utils.ts`.
//! PoE 1: Documents\My Games\Path of Exile\production_Config.ini
//! PoE 2: Documents\My Games\Path of Exile 2\poe2_production_Config.ini
//! Reads `[ACTION_KEYS] show_advanced_item_descriptions` ("<code> <mod>",
//! mod 1=Shift 2=Ctrl 3=Alt) -> shortcut string; default "Alt".

use crate::keys::{hotkey_to_string, vk_to_key, Vk};
use crate::logger::Logger;
use crate::types::Game;
use parking_lot::Mutex;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const MSG_NOT_FOUND: &str =
    "error [GameConfig] Failed to find game configuration file in the default location.";
const MSG_READ_FAILED: &str = "error [GameConfig] Failed to read game configuration file.";

pub struct GameConfig {
    game: Game,
    logger: Arc<Logger>,
    wanted_path: Mutex<Option<String>>,
    actual_path: Mutex<Option<PathBuf>>,
    show_mods_key: Mutex<Option<String>>,
}

impl GameConfig {
    pub fn new(game: Game, logger: Arc<Logger>) -> Self {
        Self {
            game,
            logger,
            wanted_path: Mutex::new(None),
            actual_path: Mutex::new(None),
            show_mods_key: Mutex::new(None),
        }
    }

    /// `path` empty = guess the default location. No-op if unchanged.
    pub async fn read_config(&self, path: &str) {
        {
            let mut wanted = self.wanted_path.lock();
            if wanted.as_deref() == Some(path) {
                return;
            }
            *wanted = Some(path.to_string());
            *self.actual_path.lock() = None;
        }

        let file_path = if path.is_empty() {
            match guess_file_location(&possible_paths(self.game)).await {
                Some(found) => found,
                None => {
                    self.logger.write(MSG_NOT_FOUND);
                    return;
                }
            }
        } else {
            PathBuf::from(path)
        };

        match tokio::fs::read(&file_path).await {
            Ok(bytes) => {
                let contents = String::from_utf8_lossy(&bytes);
                let (key, log) = parse_show_mods_key(&contents);
                for line in log {
                    self.logger.write(&line);
                }
                *self.show_mods_key.lock() = key;
                *self.actual_path.lock() = Some(file_path);
            }
            Err(_) => self.logger.write(MSG_READ_FAILED),
        }
    }

    /// `showModsKey`: the parsed key, or "Alt".
    pub fn show_mods_key(&self) -> String {
        self.show_mods_key_nullable()
            .unwrap_or_else(|| "Alt".to_string())
    }

    /// `showModsKeyNullable`.
    pub fn show_mods_key_nullable(&self) -> Option<String> {
        self.show_mods_key.lock().clone()
    }

    /// `actualPath`: the file last read successfully for the wanted path.
    pub fn actual_path(&self) -> Option<PathBuf> {
        self.actual_path.lock().clone()
    }
}

/// `POSSIBLE_PATH` (Windows).
pub fn possible_paths(game: Game) -> Vec<PathBuf> {
    let Some(documents) = documents_dir() else {
        return Vec::new();
    };
    let rel = match game {
        Game::Poe1 => r"My Games\Path of Exile\production_Config.ini",
        Game::Poe2 => r"My Games\Path of Exile 2\poe2_production_Config.ini",
    };
    vec![documents.join(rel)]
}

/// Port of `guessFileLocation`: the only readable entry, `None` if none or
/// more than one (e.g. standalone + Steam).
pub async fn guess_file_location(entries: &[PathBuf]) -> Option<PathBuf> {
    let mut found: Option<PathBuf> = None;
    for path in entries {
        if is_readable(path).await {
            if found.is_some() {
                return None;
            }
            found = Some(path.clone());
        }
    }
    found
}

async fn is_readable(path: &Path) -> bool {
    tokio::fs::File::open(path).await.is_ok()
}

/// The user's Documents folder (`app.getPath('documents')`).
#[cfg(windows)]
pub fn documents_dir() -> Option<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Documents, SHGetKnownFolderPath, KF_FLAG_DEFAULT};

    // SAFETY: FFI call with a valid GUID pointer; the returned buffer is
    // freed with CoTaskMemFree as documented, even on conversion failure.
    unsafe {
        let pwstr = SHGetKnownFolderPath(&FOLDERID_Documents, KF_FLAG_DEFAULT, None).ok()?;
        let path = pwstr.to_string().ok();
        CoTaskMemFree(Some(pwstr.0 as *const core::ffi::c_void));
        path.filter(|p| !p.is_empty()).map(PathBuf::from)
    }
}

#[cfg(not(windows))]
pub fn documents_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Documents"))
}

/// Parse the contents of a game config file: returns `showModsKey` (or
/// `None`) and the log lines `GameConfig.ts` would write. Strips a BOM and
/// leading whitespace (`trimStart()`).
pub fn parse_show_mods_key(contents: &str) -> (Option<String>, Vec<String>) {
    let contents = contents.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    let value = ini_value(contents, "ACTION_KEYS", "show_advanced_item_descriptions");
    match parse_config_hotkey(value.as_deref()) {
        Ok(key) => (key, Vec::new()),
        Err(line) => (None, vec![line]),
    }
}

/// Port of `parseConfigHotkey`: `"<code> <mod>"` -> shortcut string.
/// `Err` carries the log line.
pub fn parse_config_hotkey(cfg_key: Option<&str>) -> Result<Option<String>, String> {
    let Some(cfg_key) = cfg_key.filter(|s| !s.is_empty()) else {
        return Ok(None);
    };

    let mut parts = cfg_key.split(' ');
    let key_main = parts.next().unwrap_or("");
    let key_mod = parts.next().filter(|s| !s.is_empty());

    // `CodeToKey[keyMain]`: object lookup by the exact decimal string
    let key1 = key_main
        .parse::<Vk>()
        .ok()
        .filter(|vk| vk.to_string() == key_main)
        .and_then(vk_to_key)
        .ok_or_else(|| format!("error [GameConfig] Failed to read key: {cfg_key}."))?;

    let key2 = match key_mod {
        None => None,
        Some("1") => Some("Shift"),
        Some("2") => Some("Ctrl"),
        Some("3") => Some("Alt"),
        Some(_) => {
            return Err(format!(
                "error [GameConfig] Failed to read modifier key: {cfg_key}."
            ))
        }
    };

    Ok(Some(hotkey_to_string(
        &[key1],
        key2 == Some("Ctrl"),
        key2 == Some("Shift"),
        key2 == Some("Alt"),
    )))
}

/// `ini.parse(contents)[section]?.[key]`: the last value wins, like the npm
/// `ini` package. Uses rust-ini; falls back to a lenient line scan if the
/// file does not parse (the npm parser never fails).
fn ini_value(contents: &str, section: &str, key: &str) -> Option<String> {
    let opt = ini::ParseOption {
        enabled_quote: true,
        enabled_escape: false,
        ..Default::default()
    };
    match ini::Ini::load_from_str_opt(contents, opt) {
        Ok(parsed) => parsed
            .section_all(Some(section))
            .flat_map(|props| props.get_all(key))
            .next_back()
            .map(str::to_string),
        Err(_) => scan_ini_value(contents, section, key),
    }
}

fn scan_ini_value(contents: &str, section: &str, key: &str) -> Option<String> {
    let mut in_section = false;
    let mut found = None;
    for line in contents.lines() {
        let line = line.trim();
        if line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            in_section = name.trim() == section;
            continue;
        }
        if !in_section {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            if k.trim() == key {
                found = Some(v.trim().to_string());
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(value: &str) -> String {
        format!(
            "[DISPLAY]\r\nfullscreen=false\r\n\r\n[ACTION_KEYS]\r\nuse_bound_skill1=1\r\nshow_advanced_item_descriptions={value}\r\nopen_inventory_panel=73\r\n\r\n[SOUND]\r\nmusic_volume=12\r\n"
        )
    }

    #[test]
    fn parses_plain_and_mods() {
        assert_eq!(
            parse_show_mods_key(&cfg("18")),
            (Some("Alt".into()), vec![])
        );
        assert_eq!(
            parse_show_mods_key(&cfg("17")),
            (Some("Ctrl".into()), vec![])
        );
        assert_eq!(parse_show_mods_key(&cfg("90")), (Some("Z".into()), vec![]));
        assert_eq!(
            parse_show_mods_key(&cfg("90 1")),
            (Some("Shift + Z".into()), vec![])
        );
        assert_eq!(
            parse_show_mods_key(&cfg("90 2")),
            (Some("Ctrl + Z".into()), vec![])
        );
        assert_eq!(
            parse_show_mods_key(&cfg("90 3")),
            (Some("Alt + Z".into()), vec![])
        );
        assert_eq!(
            parse_show_mods_key(&cfg("112 2")),
            (Some("Ctrl + F1".into()), vec![])
        );
        // modifier code + modifier flag
        assert_eq!(
            parse_show_mods_key(&cfg("18 2")),
            (Some("Ctrl + Alt".into()), vec![])
        );
        // trailing space: empty modifier is ignored like in JS
        assert_eq!(parse_show_mods_key(&cfg("90 ")), (Some("Z".into()), vec![]));
    }

    #[test]
    fn strips_bom_and_leading_whitespace() {
        let with_bom = format!("\u{feff}{}", cfg("90 3"));
        assert_eq!(parse_show_mods_key(&with_bom).0.as_deref(), Some("Alt + Z"));
        let with_ws = format!("\r\n  \u{feff}{}", cfg("90 1"));
        assert_eq!(
            parse_show_mods_key(&with_ws).0.as_deref(),
            Some("Shift + Z")
        );
    }

    #[test]
    fn invalid_values_log() {
        assert_eq!(
            parse_show_mods_key(&cfg("999")),
            (
                None,
                vec!["error [GameConfig] Failed to read key: 999.".to_string()]
            )
        );
        assert_eq!(
            parse_show_mods_key(&cfg("018")),
            (
                None,
                vec!["error [GameConfig] Failed to read key: 018.".to_string()]
            )
        );
        assert_eq!(
            parse_show_mods_key(&cfg("abc 1")),
            (
                None,
                vec!["error [GameConfig] Failed to read key: abc 1.".to_string()]
            )
        );
        assert_eq!(
            parse_show_mods_key(&cfg("90 4")),
            (
                None,
                vec!["error [GameConfig] Failed to read modifier key: 90 4.".to_string()]
            )
        );
        // Pause (19) is commented out of KeyToCode
        assert_eq!(parse_show_mods_key(&cfg("19")).0, None);
    }

    #[test]
    fn missing_values() {
        assert_eq!(parse_show_mods_key(""), (None, vec![]));
        assert_eq!(
            parse_show_mods_key("[ACTION_KEYS]\nfoo=1\n"),
            (None, vec![])
        );
        assert_eq!(parse_show_mods_key(&cfg("")), (None, vec![]));
        // other section
        assert_eq!(
            parse_show_mods_key("[OTHER]\nshow_advanced_item_descriptions=18\n"),
            (None, vec![])
        );
        // section names are case sensitive (npm ini too)
        assert_eq!(
            parse_show_mods_key("[action_keys]\nshow_advanced_item_descriptions=18\n"),
            (None, vec![])
        );
    }

    #[test]
    fn last_value_wins_and_spacing() {
        let s = "[ACTION_KEYS]\nshow_advanced_item_descriptions=18\n[ACTION_KEYS]\nshow_advanced_item_descriptions = 90 2\n";
        assert_eq!(parse_show_mods_key(s).0.as_deref(), Some("Ctrl + Z"));
        // quoted value
        let s = "[ACTION_KEYS]\nshow_advanced_item_descriptions=\"90 1\"\n";
        assert_eq!(parse_show_mods_key(s).0.as_deref(), Some("Shift + Z"));
    }

    #[test]
    fn fallback_scan_on_unparsable_ini() {
        assert_eq!(
            scan_ini_value("[A]\nx=1\n[B]\nx=2\n[A]\nx=3\n", "A", "x").as_deref(),
            Some("3")
        );
        assert_eq!(scan_ini_value("[A]\n;x=1\n", "A", "x"), None);
    }

    #[test]
    fn default_paths() {
        let p1 = possible_paths(Game::Poe1);
        let p2 = possible_paths(Game::Poe2);
        assert_eq!(p1.len(), 1);
        assert!(p1[0].ends_with(r"My Games\Path of Exile\production_Config.ini"));
        assert!(p2[0].ends_with(r"My Games\Path of Exile 2\poe2_production_Config.ini"));
        assert!(p1[0].is_absolute());
    }

    #[tokio::test]
    async fn read_config_from_file() {
        let dir = std::env::temp_dir().join(format!("exile-lens-gc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("production_Config.ini");
        std::fs::write(&file, format!("\u{feff}{}", cfg("90 2"))).unwrap();

        let logger = Logger::new();
        let gc = GameConfig::new(Game::Poe1, logger.clone());
        assert_eq!(gc.show_mods_key(), "Alt");
        let path = file.to_string_lossy().to_string();
        gc.read_config(&path).await;
        assert_eq!(gc.show_mods_key(), "Ctrl + Z");
        assert_eq!(gc.actual_path(), Some(file.clone()));

        // unchanged path: no re-read
        std::fs::write(&file, cfg("18")).unwrap();
        gc.read_config(&path).await;
        assert_eq!(gc.show_mods_key(), "Ctrl + Z");

        // missing file
        let missing = dir.join("nope.ini").to_string_lossy().to_string();
        gc.read_config(&missing).await;
        assert_eq!(logger.history(), format!("{MSG_READ_FAILED}\n"));
        assert_eq!(gc.actual_path(), None);
        // value kept on failure, like the TS code
        assert_eq!(gc.show_mods_key(), "Ctrl + Z");

        assert_eq!(
            guess_file_location(&[file.clone(), dir.join("x.ini")]).await,
            Some(file.clone())
        );
        assert_eq!(
            guess_file_location(&[file.clone(), file.clone()]).await,
            None
        );
        assert_eq!(guess_file_location(&[]).await, None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
