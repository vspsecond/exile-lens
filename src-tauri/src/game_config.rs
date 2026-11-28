//! AGENT C. Port of `main/src/host-files/GameConfig.ts` (both games).
//! PoE 1: Documents\My Games\Path of Exile\production_Config.ini
//! PoE 2: Documents\My Games\Path of Exile 2\poe2_production_Config.ini
//! Reads `[ACTION_KEYS] show_advanced_item_descriptions` ("<code> <mod>",
//! mod 1=Shift 2=Ctrl 3=Alt) -> shortcut string; default "Alt".

use crate::logger::Logger;
use crate::types::Game;
use std::sync::Arc;

pub struct GameConfig;

impl GameConfig {
    pub fn new(_game: Game, _logger: Arc<Logger>) -> Self {
        todo!("agent C")
    }

    /// `path` empty = guess the default location. No-op if unchanged.
    pub async fn read_config(&self, _path: &str) {
        todo!("agent C")
    }

    pub fn show_mods_key(&self) -> String {
        todo!("agent C")
    }
}
