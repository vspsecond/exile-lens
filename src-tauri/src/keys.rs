//! AGENT C. Port of `ipc/KeyToCode.ts`.
//! Key names ("Ctrl", "A", "F5", "Numpad1", ...) <-> Windows virtual-key codes
//! (the same numbers as `KeyToCode`), and shortcut string helpers.
//! Shortcut strings look like "Ctrl + Shift + D".

pub type Vk = u16;

pub fn key_to_vk(_name: &str) -> Option<Vk> {
    todo!("agent C")
}

pub fn vk_to_key(_vk: Vk) -> Option<&'static str> {
    todo!("agent C")
}

/// "Ctrl + Shift + D" -> accelerator string accepted by
/// `tauri-plugin-global-shortcut` (equivalent of `KeyToElectron`).
pub fn shortcut_to_accelerator(_shortcut: &str) -> Option<String> {
    todo!("agent C")
}

pub fn hotkey_to_string(_keys: &[&str], _ctrl: bool, _shift: bool, _alt: bool) -> String {
    todo!("agent C")
}

pub fn merge_two_hotkeys(_a: &str, _b: &str) -> String {
    todo!("agent C")
}

pub fn is_mod_key(_key: &str) -> bool {
    todo!("agent C")
}
