//! AGENT A. Port of electron-overlay-window `src/lib/windows.c` + `GameWindow.ts`.
//!
//! A dedicated thread with a message loop and SetWinEventHook
//! (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND, EVENT_OBJECT_NAMECHANGE on
//! the foreground window, EVENT_OBJECT_LOCATIONCHANGE / EVENT_OBJECT_DESTROY on
//! an attached game window). A window belongs to a game when its title equals
//! that game's title EXACTLY. Emits events with the game's client area in
//! physical screen pixels (GetClientRect + ClientToScreen).
//! `has_access = Some(false)` when the game runs elevated and we don't.

use crate::types::{Game, Rect};
use std::sync::Arc;
use tokio::sync::broadcast;

#[derive(Debug, Clone)]
pub enum GameWindowEvent {
    Attach { game: Game, has_access: Option<bool>, bounds: Rect },
    Focus { game: Game },
    Blur { game: Game },
    Detach { game: Game },
    MoveResize { game: Game, bounds: Rect },
}

pub struct GameTracker;

impl GameTracker {
    /// Starts tracking with the default titles (`Game::default_window_title`).
    pub fn start() -> Arc<Self> {
        todo!("agent A")
    }

    pub fn subscribe(&self) -> broadcast::Receiver<GameWindowEvent> {
        todo!("agent A")
    }

    /// From `HostConfig.windowTitle`.
    pub fn set_title(&self, _game: Game, _title: &str) {
        todo!("agent A")
    }

    pub fn bounds(&self, _game: Game) -> Option<Rect> {
        todo!("agent A")
    }

    pub fn is_focused(&self, _game: Game) -> bool {
        todo!("agent A")
    }

    /// `ow_focus_target`: SetForegroundWindow(game hwnd).
    pub fn focus_game(&self, _game: Game) {
        todo!("agent A")
    }

    /// `uiSidebarWidth` (370px at 800x600 => ratio of height).
    pub fn ui_sidebar_width(&self, _game: Game) -> i32 {
        todo!("agent A")
    }
}
