//! Exile Lens core. Each module ports one part of the Electron main process
//! of `frontends/poe1/main/src` (and the PoE 2 differences from
//! `frontends/poe2/main/src`). See `docs/ARCHITECTURE.md`.

pub mod control;
pub mod logger;
pub mod types;

// Agent B: server layer
pub mod config_store;
pub mod hardening;
pub mod proxy;
pub mod server;

// Agent C: logic ports
pub mod clipboard;
pub mod game_config;
pub mod keys;
pub mod shortcuts;

// Agent A: Windows layer
pub mod area_tracker;
pub mod game_window;
pub mod input;
pub mod overlay;
pub mod visibility;

// Integration (coordinator)
pub mod app;
pub mod updater;

pub fn run() {
    app::run();
}
