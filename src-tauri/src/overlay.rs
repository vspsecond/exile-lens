//! AGENT A. Port of `OverlayWindow.ts` (PoE 2 version: hideOverlayOnBlur,
//! render-state) + the window half of electron-overlay-window (`index.js`).
//!
//! One `GameOverlay` per game: a transparent, frameless, skip-taskbar,
//! always-on-top WebView window loading the game's UI URL, user agent with
//! " ExileLens" appended (the UI treats that like Electron). Created lazily
//! on the first Attach of its game. Click-through (`set_ignore_cursor_events`)
//! except while interactable. Follows game bounds (physical -> logical by scale
//! factor, throttled ~30 fps). Attach: show inactive, on top. Blur: hide unless
//! focus moved to the overlay. Detach: hide.
//! Sends `MAIN->OVERLAY::overlay-attached` / `focus-change` like the TS code,
//! listens to `OVERLAY->MAIN::focus-game`, `CLIENT->MAIN::used-recently`,
//! `OVERLAY->MAIN::render-state`.
//! Escape / Ctrl+W / overlay key while the overlay is focused: handled from the
//! low-level keyboard hook (input.rs) while the overlay is the foreground window.
//! Elevated game (has_access = false): message box like the TS code.
//! Windows built here must go through `hardening::harden_window` and
//! `hardening::navigation_allowed`.

use crate::control::OverlayControl;
use crate::game_window::{GameTracker, GameWindowEvent};
use crate::input::InputEvent;
use crate::logger::Logger;
use crate::server::ServerHandle;
use crate::types::Game;
use std::sync::Arc;
use tokio::sync::broadcast;

pub struct GameOverlay;

impl GameOverlay {
    pub fn new<R: tauri::Runtime>(
        _app: tauri::AppHandle<R>,
        _game: Game,
        _server: Arc<ServerHandle>,
        _logger: Arc<Logger>,
        _tracker: Arc<GameTracker>,
        _game_events: broadcast::Receiver<GameWindowEvent>,
        _input: broadcast::Receiver<InputEvent>,
    ) -> Arc<Self> {
        todo!("agent A")
    }

    /// From `HostConfig` (overlayKey, hideOverlayOnBlur).
    pub fn update_opts(&self, _overlay_key: &str, _hide_overlay_on_blur: bool) {
        todo!("agent A")
    }
}

impl OverlayControl for GameOverlay {
    fn assert_overlay_active(&self) {
        todo!("agent A")
    }
    fn assert_game_active(&self) {
        todo!("agent A")
    }
    fn toggle_active_state(&self) {
        todo!("agent A")
    }
    fn is_interactable(&self) -> bool {
        todo!("agent A")
    }
    fn was_used_recently(&self) -> bool {
        todo!("agent A")
    }
    fn is_game_active(&self) -> bool {
        todo!("agent A")
    }
}
