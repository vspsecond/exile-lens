//! Short messages the overlay shows to the player (`MAIN->CLIENT::notice`)
//! when something they asked for did not work. Before, these failures only
//! reached the log. The texts are in the UIs (`notices.*` in app_i18n.json).

/// What went wrong. `detail` (for hotkeys: the hotkey from the settings) is
/// passed next to it, see [`crate::server::ServerHandle::notice`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Notice {
    /// The game copied nothing: no item under the cursor, or it was too slow.
    NoItemText,
    /// Another program holds the clipboard open.
    ClipboardBusy,
    /// Windows refused the hotkey: another program has it.
    HotkeyTaken,
    /// The same hotkey for two actions.
    HotkeyDuplicate,
    /// A hotkey the game itself uses.
    HotkeyReserved,
    HotkeyInvalid,
    /// The game did not get the focus back in time.
    StashSearchSkipped,
    ConfigNotSaved,
    /// The config could not be read: this session starts from defaults.
    ConfigReset,
    /// The overlay crashed and was started again.
    OverlayRestarted,
}

impl Notice {
    /// The key of the text in the UI.
    pub fn code(self) -> &'static str {
        match self {
            Notice::NoItemText => "no_item_text",
            Notice::ClipboardBusy => "clipboard_busy",
            Notice::HotkeyTaken => "hotkey_taken",
            Notice::HotkeyDuplicate => "hotkey_duplicate",
            Notice::HotkeyReserved => "hotkey_reserved",
            Notice::HotkeyInvalid => "hotkey_invalid",
            Notice::StashSearchSkipped => "stash_search_skipped",
            Notice::ConfigNotSaved => "config_not_saved",
            Notice::ConfigReset => "config_reset",
            Notice::OverlayRestarted => "overlay_restarted",
        }
    }
}
