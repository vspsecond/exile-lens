//! Exile Lens core. Each module ports one part of the Electron main process
//! of Awakened PoE Trade (`main/src` upstream, plus the Exiled Exchange 2
//! differences). See `docs/ARCHITECTURE.md`.

pub mod control;
pub mod logger;
pub mod notice;
pub mod types;

// Local server for the UIs
pub mod config_store;
pub mod hardening;
pub mod proxy;
pub mod server;

// Hotkeys, clipboard, game settings, map timer
pub mod client_log;
pub mod clipboard;
pub mod game_config;
pub mod keys;
pub mod map_timer;
pub mod shortcuts;

// Windows: game window, overlay, input
pub mod area_tracker;
pub mod game_window;
pub mod input;
pub mod overlay;
pub mod screen_text;
pub mod visibility;

// App wiring, tray, updates
pub mod app;
pub mod updater;

pub fn run() {
    app::run();
}
