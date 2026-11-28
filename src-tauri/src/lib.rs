//! Exile Lens core. Each module ports one part of the Electron main process
//! of `frontends/poe1/main/src` (and the PoE 2 differences from
//! `frontends/poe2/main/src`). See `docs/ARCHITECTURE.md`.

pub mod types;
pub mod logger;
pub mod control;

// Agent B: server layer
pub mod server;
pub mod proxy;
pub mod config_store;
pub mod hardening;

// Agent C: logic ports
pub mod keys;
pub mod clipboard;
pub mod shortcuts;
pub mod game_config;

// Agent A: Windows layer
pub mod game_window;
pub mod overlay;
pub mod input;
pub mod visibility;
pub mod area_tracker;

// Integration (coordinator)
pub mod app;

pub fn run() {
    app::run();
}
