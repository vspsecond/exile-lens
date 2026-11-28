//! AGENT C. Port of `main/src/shortcuts/HostClipboard.ts` (PoE 2 version adds
//! `initial_delay` before the first poll).
//!
//! Order matters (fixed in the Electron 45 port):
//!   read_item_text: save current text; if it is a PoE item, clear it; ONLY THEN
//!   call `press_copy_keys`; poll every 48 ms up to 500 ms for an item text;
//!   restore the saved text if `restore_clipboard`.
//!   restore_shortly: save text, run the closure (which writes text then
//!   presses paste keys), restore after 120 ms; throttled like the TS code.

use crate::logger::Logger;
use std::sync::Arc;

pub struct HostClipboard;

impl HostClipboard {
    pub fn new(_logger: Arc<Logger>) -> Self {
        todo!("agent C")
    }

    pub fn update_options(&self, _restore_clipboard: bool) {
        todo!("agent C")
    }

    /// PoE 2 `initialDelay` in ms (0 for PoE 1).
    pub fn update_delay(&self, _ms: u64) {
        todo!("agent C")
    }

    pub async fn read_item_text<F: FnOnce() + Send>(&self, _press_copy_keys: F) -> anyhow::Result<String> {
        todo!("agent C")
    }

    pub fn read_text(&self) -> Option<String> {
        todo!("agent C")
    }

    pub fn write_text(&self, _text: &str) -> anyhow::Result<()> {
        todo!("agent C")
    }
}

/// Port of `isPoeItem` (PoE 1 and PoE 2 item text headers, all languages).
pub fn is_poe_item(_text: &str) -> bool {
    todo!("agent C")
}
