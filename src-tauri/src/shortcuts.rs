//! AGENT C. Port of `main/src/shortcuts/Shortcuts.ts` + `text-box.ts`.
//!
//! - `update_actions`: same reserved-key and duplicate filtering, same log
//!   messages; adds the `test-only` copy shortcut probe.
//! - Shortcuts are registered (tauri-plugin-global-shortcut) only while this
//!   game's window is active (`set_game_active`).
//! - On trigger: release keys (keepModKeys rules), then run the action:
//!   toggle-overlay / paste-in-chat (`type_in_chat`, incl. `@last`) /
//!   trigger-event (`MAIN->CLIENT::widget-action`) / copy-item
//!   (`clipboard.read_item_text` with `press_keys_to_copy_item_text`, then
//!   `MAIN->CLIENT::item-text` to last-active, then focus overlay if asked).
//! - Ctrl+wheel stash tab scrolling (`stash_scroll`) using the input hook and
//!   the game's bounds (`isStashArea`).
//! - Key logging when `log_keys`.

use crate::area_tracker::AreaTracker;
use crate::clipboard::HostClipboard;
use crate::control::OverlayControl;
use crate::game_config::GameConfig;
use crate::game_window::GameTracker;
use crate::input::InputEvent;
use crate::logger::Logger;
use crate::server::ServerHandle;
use crate::types::{Game, ShortcutAction};
use std::sync::Arc;
use tokio::sync::broadcast;

pub struct ShortcutsDeps<R: tauri::Runtime> {
    pub app: tauri::AppHandle<R>,
    pub game: Game,
    pub server: Arc<ServerHandle>,
    pub logger: Arc<Logger>,
    pub overlay: Arc<dyn OverlayControl>,
    pub area_tracker: Arc<AreaTracker>,
    pub tracker: Arc<GameTracker>,
    pub game_config: Arc<GameConfig>,
    pub input: broadcast::Receiver<InputEvent>,
}

pub struct Shortcuts {
    pub clipboard: Arc<HostClipboard>,
}

impl Shortcuts {
    pub fn new<R: tauri::Runtime>(_deps: ShortcutsDeps<R>) -> Arc<Self> {
        todo!("agent C")
    }

    pub fn update_actions(
        &self,
        _actions: Vec<ShortcutAction>,
        _stash_scroll: bool,
        _log_keys: bool,
        _restore_clipboard: bool,
    ) {
        todo!("agent C")
    }

    pub fn update_delay(&self, _ms: u64) {
        todo!("agent C")
    }

    /// Register on true, unregister all of this game's shortcuts on false.
    pub fn set_game_active(&self, _active: bool) {
        todo!("agent C")
    }
}
