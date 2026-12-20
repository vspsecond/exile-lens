//! Shared types. Mirrors `ipc/types.ts` of both frontends (PoE 2 adds
//! `initialDelay`, `hideOverlayOnBlur` and the `render-state` event).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Game {
    Poe1,
    Poe2,
}

impl Game {
    pub const ALL: [Game; 2] = [Game::Poe1, Game::Poe2];

    pub fn id(self) -> &'static str {
        match self {
            Game::Poe1 => "poe1",
            Game::Poe2 => "poe2",
        }
    }

    /// Default game window title (matched exactly, like strcmp).
    pub fn default_window_title(self) -> &'static str {
        match self {
            Game::Poe1 => "Path of Exile",
            Game::Poe2 => "Path of Exile 2",
        }
    }
}

/// `HostConfig` sent by the UI in `CLIENT->MAIN::update-host-config`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HostConfig {
    pub shortcuts: Vec<ShortcutAction>,
    pub restore_clipboard: bool,
    pub game_config: Option<String>,
    pub stash_scroll: bool,
    pub overlay_key: String,
    pub window_title: String,
    pub language: String,
    /// PoE 2 only (ms before the first clipboard poll).
    pub initial_delay: u64,
    /// PoE 2 only.
    pub hide_overlay_on_blur: bool,
    /// Read the game's log file for the map timer (`map_timer.rs`).
    pub map_timer: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutAction {
    pub shortcut: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_mod_keys: Option<bool>,
    pub action: Action,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Action {
    #[serde(rename_all = "camelCase")]
    CopyItem {
        #[serde(default)]
        focus_overlay: bool,
        target: String,
    },
    TriggerEvent {
        target: String,
    },
    ToggleOverlay,
    PasteInChat {
        text: String,
        send: bool,
    },
    StashSearch {
        text: String,
    },
    /// Read the text on the game window (`screen_text.rs`) for a widget.
    OcrText {
        target: String,
    },
    TestOnly,
}

/// One message on the `/events` WebSocket: `{ "name": ..., "payload": ... }`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcEvent {
    pub name: String,
    #[serde(default)]
    pub payload: serde_json::Value,
}

impl IpcEvent {
    pub fn new(name: &str, payload: serde_json::Value) -> Self {
        Self {
            name: name.to_string(),
            payload,
        }
    }
}

/// Who receives an event sent by the core.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// The client that last sent `CLIENT->MAIN::used-recently` (or connected last).
    LastActive,
    Broadcast,
}

/// Physical screen pixels (Windows reports physical coords).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x > self.x && x < self.x + self.width && y > self.y && y < self.y + self.height
    }
}
