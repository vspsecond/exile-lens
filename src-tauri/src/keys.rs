//! AGENT C. Port of `ipc/KeyToCode.ts` (identical in both apps).
//! Key names ("Ctrl", "A", "F5", "Numpad1", ...) <-> Windows virtual-key codes
//! (the same numbers as `KeyToCode`), and shortcut string helpers.
//! Shortcut strings look like "Ctrl + Shift + D".

pub type Vk = u16;

/// One row of the key table: the UI key name, its Windows virtual-key code
/// (`KeyToCode`), its Electron accelerator name (`KeyToElectron`, kept for
/// reference/parity) and the name accepted by the `global-hotkey` parser used
/// by `tauri-plugin-global-shortcut`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyDef {
    pub name: &'static str,
    pub vk: Vk,
    pub electron: &'static str,
    pub accelerator: &'static str,
}

const fn k(
    name: &'static str,
    vk: Vk,
    electron: &'static str,
    accelerator: &'static str,
) -> KeyDef {
    KeyDef {
        name,
        vk,
        electron,
        accelerator,
    }
}

/// `KeyToCode` + `KeyToElectron`, in the order of `KeyToCode`.
/// (`Cancel` and `Pause` are commented out in the TS tables and omitted here.)
pub const KEYS: &[KeyDef] = &[
    k("Backspace", 8, "Backspace", "Backspace"),
    k("Tab", 9, "Tab", "Tab"),
    k("Enter", 13, "Enter", "Enter"),
    k("Shift", 16, "Shift", "Shift"),
    k("Ctrl", 17, "Ctrl", "Ctrl"),
    k("Alt", 18, "Alt", "Alt"),
    k("CapsLock", 20, "CapsLock", "CapsLock"),
    k("Escape", 27, "Escape", "Escape"),
    k("Space", 32, "Space", "Space"),
    k("PageUp", 33, "PageUp", "PageUp"),
    k("PageDown", 34, "PageDown", "PageDown"),
    k("End", 35, "End", "End"),
    k("Home", 36, "Home", "Home"),
    k("ArrowLeft", 37, "Left", "ArrowLeft"),
    k("ArrowUp", 38, "Up", "ArrowUp"),
    k("ArrowRight", 39, "Right", "ArrowRight"),
    k("ArrowDown", 40, "Down", "ArrowDown"),
    k("Insert", 45, "Insert", "Insert"),
    k("Delete", 46, "Delete", "Delete"),
    k("0", 48, "0", "Digit0"),
    k("1", 49, "1", "Digit1"),
    k("2", 50, "2", "Digit2"),
    k("3", 51, "3", "Digit3"),
    k("4", 52, "4", "Digit4"),
    k("5", 53, "5", "Digit5"),
    k("6", 54, "6", "Digit6"),
    k("7", 55, "7", "Digit7"),
    k("8", 56, "8", "Digit8"),
    k("9", 57, "9", "Digit9"),
    k("A", 65, "A", "KeyA"),
    k("B", 66, "B", "KeyB"),
    k("C", 67, "C", "KeyC"),
    k("D", 68, "D", "KeyD"),
    k("E", 69, "E", "KeyE"),
    k("F", 70, "F", "KeyF"),
    k("G", 71, "G", "KeyG"),
    k("H", 72, "H", "KeyH"),
    k("I", 73, "I", "KeyI"),
    k("J", 74, "J", "KeyJ"),
    k("K", 75, "K", "KeyK"),
    k("L", 76, "L", "KeyL"),
    k("M", 77, "M", "KeyM"),
    k("N", 78, "N", "KeyN"),
    k("O", 79, "O", "KeyO"),
    k("P", 80, "P", "KeyP"),
    k("Q", 81, "Q", "KeyQ"),
    k("R", 82, "R", "KeyR"),
    k("S", 83, "S", "KeyS"),
    k("T", 84, "T", "KeyT"),
    k("U", 85, "U", "KeyU"),
    k("V", 86, "V", "KeyV"),
    k("W", 87, "W", "KeyW"),
    k("X", 88, "X", "KeyX"),
    k("Y", 89, "Y", "KeyY"),
    k("Z", 90, "Z", "KeyZ"),
    k("Numpad0", 96, "num0", "Numpad0"),
    k("Numpad1", 97, "num1", "Numpad1"),
    k("Numpad2", 98, "num2", "Numpad2"),
    k("Numpad3", 99, "num3", "Numpad3"),
    k("Numpad4", 100, "num4", "Numpad4"),
    k("Numpad5", 101, "num5", "Numpad5"),
    k("Numpad6", 102, "num6", "Numpad6"),
    k("Numpad7", 103, "num7", "Numpad7"),
    k("Numpad8", 104, "num8", "Numpad8"),
    k("Numpad9", 105, "num9", "Numpad9"),
    k("NumpadMultiply", 106, "nummult", "NumpadMultiply"),
    k("NumpadAdd", 107, "numadd", "NumpadAdd"),
    k("NumpadSubtract", 109, "numsub", "NumpadSubtract"),
    k("NumpadDecimal", 110, "numdec", "NumpadDecimal"),
    k("NumpadDivide", 111, "numdiv", "NumpadDivide"),
    k("F1", 112, "F1", "F1"),
    k("F2", 113, "F2", "F2"),
    k("F3", 114, "F3", "F3"),
    k("F4", 115, "F4", "F4"),
    k("F5", 116, "F5", "F5"),
    k("F6", 117, "F6", "F6"),
    k("F7", 118, "F7", "F7"),
    k("F8", 119, "F8", "F8"),
    k("F9", 120, "F9", "F9"),
    k("F10", 121, "F10", "F10"),
    k("F11", 122, "F11", "F11"),
    k("F12", 123, "F12", "F12"),
    k("F13", 124, "F13", "F13"),
    k("F14", 125, "F14", "F14"),
    k("F15", 126, "F15", "F15"),
    k("F16", 127, "F16", "F16"),
    k("F17", 128, "F17", "F17"),
    k("F18", 129, "F18", "F18"),
    k("F19", 130, "F19", "F19"),
    k("F20", 131, "F20", "F20"),
    k("F21", 132, "F21", "F21"),
    k("F22", 133, "F22", "F22"),
    k("F23", 134, "F23", "F23"),
    k("F24", 135, "F24", "F24"),
    k("Semicolon", 186, ";", "Semicolon"),
    k("Equal", 187, "=", "Equal"),
    k("Comma", 188, ",", "Comma"),
    k("Minus", 189, "-", "Minus"),
    k("Period", 190, ".", "Period"),
    k("Slash", 191, "/", "Slash"),
    k("Backquote", 192, "`", "Backquote"),
    k("BracketLeft", 219, "[", "BracketLeft"),
    k("Backslash", 220, "\\", "Backslash"),
    k("BracketRight", 221, "]", "BracketRight"),
    k("Quote", 222, "'", "Quote"),
];

pub const VK_SHIFT: Vk = 16;
pub const VK_CTRL: Vk = 17;
pub const VK_ALT: Vk = 18;

fn find(name: &str) -> Option<&'static KeyDef> {
    KEYS.iter().find(|d| d.name == name)
}

/// `KeyToCode[name]`.
pub fn key_to_vk(name: &str) -> Option<Vk> {
    find(name).map(|d| d.vk)
}

/// `CodeToKey[vk]`.
pub fn vk_to_key(vk: Vk) -> Option<&'static str> {
    KEYS.iter().find(|d| d.vk == vk).map(|d| d.name)
}

/// `KeyToElectron[name]` (reference only; Electron is not used).
pub fn key_to_electron(name: &str) -> Option<&'static str> {
    find(name).map(|d| d.electron)
}

/// Key name -> `global-hotkey` accelerator token.
pub fn key_to_accelerator(name: &str) -> Option<&'static str> {
    find(name).map(|d| d.accelerator)
}

/// "Ctrl + Shift + D" -> accelerator string accepted by
/// `tauri-plugin-global-shortcut` (equivalent of `shortcutToElectron` with
/// `KeyToElectron`), e.g. "Ctrl+Shift+KeyD". `None` if a key is unknown.
pub fn shortcut_to_accelerator(shortcut: &str) -> Option<String> {
    shortcut
        .split(" + ")
        .map(key_to_accelerator)
        .collect::<Option<Vec<_>>>()
        .map(|keys| keys.join("+"))
}

/// Port of `hotkeyToString`.
pub fn hotkey_to_string(keys: &[&str], ctrl: bool, shift: bool, alt: bool) -> String {
    let ctrl = ctrl || keys.contains(&"Ctrl");
    let shift = shift || keys.contains(&"Shift");
    let alt = alt || keys.contains(&"Alt");
    let keys: Vec<&str> = keys.iter().copied().filter(|k| !is_mod_key(k)).collect();

    let m = match (ctrl, shift, alt) {
        (true, true, true) => "Ctrl + Shift + Alt",
        (_, true, true) => "Shift + Alt",
        (true, true, _) => "Ctrl + Shift",
        (true, _, true) => "Ctrl + Alt",
        (_, _, true) => "Alt",
        (true, _, _) => "Ctrl",
        (_, true, _) => "Shift",
        _ => "",
    };

    let joined = keys.join(" + ");
    if !m.is_empty() && !keys.is_empty() {
        format!("{m} + {joined}")
    } else if !joined.is_empty() {
        joined
    } else {
        m.to_string()
    }
}

/// Port of `mergeTwoHotkeys` (union of keys, first-seen order, then
/// normalised by `hotkey_to_string`).
pub fn merge_two_hotkeys(a: &str, b: &str) -> String {
    let mut keys: Vec<&str> = Vec::new();
    for key in a.split(" + ").chain(b.split(" + ")) {
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    hotkey_to_string(&keys, false, false, false)
}

pub fn is_mod_key(key: &str) -> bool {
    key == "Ctrl" || key == "Shift" || key == "Alt"
}

/// Name of a virtual-key code as reported by the low-level hook, for key
/// logging. Same as `vk_to_key`, plus the left/right modifier codes the hook
/// reports, named like uiohook does (`UiohookToName`).
pub fn vk_to_log_name(vk: Vk) -> Option<&'static str> {
    match vk {
        0xA0 => Some("Shift"),
        0xA1 => Some("ShiftRight"),
        0xA2 => Some("Ctrl"),
        0xA3 => Some("CtrlRight"),
        0xA4 => Some("Alt"),
        0xA5 => Some("AltRight"),
        0x5B => Some("Meta"),
        _ => vk_to_key(vk),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::str::FromStr;
    use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut};

    #[test]
    fn table_parity_with_key_to_code() {
        // Every entry of `KeyToCode` (TS), in order.
        let expected: &[(&str, Vk)] = &[
            ("Backspace", 8),
            ("Tab", 9),
            ("Enter", 13),
            ("Shift", 16),
            ("Ctrl", 17),
            ("Alt", 18),
            ("CapsLock", 20),
            ("Escape", 27),
            ("Space", 32),
            ("PageUp", 33),
            ("PageDown", 34),
            ("End", 35),
            ("Home", 36),
            ("ArrowLeft", 37),
            ("ArrowUp", 38),
            ("ArrowRight", 39),
            ("ArrowDown", 40),
            ("Insert", 45),
            ("Delete", 46),
            ("0", 48),
            ("1", 49),
            ("2", 50),
            ("3", 51),
            ("4", 52),
            ("5", 53),
            ("6", 54),
            ("7", 55),
            ("8", 56),
            ("9", 57),
            ("A", 65),
            ("B", 66),
            ("C", 67),
            ("D", 68),
            ("E", 69),
            ("F", 70),
            ("G", 71),
            ("H", 72),
            ("I", 73),
            ("J", 74),
            ("K", 75),
            ("L", 76),
            ("M", 77),
            ("N", 78),
            ("O", 79),
            ("P", 80),
            ("Q", 81),
            ("R", 82),
            ("S", 83),
            ("T", 84),
            ("U", 85),
            ("V", 86),
            ("W", 87),
            ("X", 88),
            ("Y", 89),
            ("Z", 90),
            ("Numpad0", 96),
            ("Numpad1", 97),
            ("Numpad2", 98),
            ("Numpad3", 99),
            ("Numpad4", 100),
            ("Numpad5", 101),
            ("Numpad6", 102),
            ("Numpad7", 103),
            ("Numpad8", 104),
            ("Numpad9", 105),
            ("NumpadMultiply", 106),
            ("NumpadAdd", 107),
            ("NumpadSubtract", 109),
            ("NumpadDecimal", 110),
            ("NumpadDivide", 111),
            ("F1", 112),
            ("F2", 113),
            ("F3", 114),
            ("F4", 115),
            ("F5", 116),
            ("F6", 117),
            ("F7", 118),
            ("F8", 119),
            ("F9", 120),
            ("F10", 121),
            ("F11", 122),
            ("F12", 123),
            ("F13", 124),
            ("F14", 125),
            ("F15", 126),
            ("F16", 127),
            ("F17", 128),
            ("F18", 129),
            ("F19", 130),
            ("F20", 131),
            ("F21", 132),
            ("F22", 133),
            ("F23", 134),
            ("F24", 135),
            ("Semicolon", 186),
            ("Equal", 187),
            ("Comma", 188),
            ("Minus", 189),
            ("Period", 190),
            ("Slash", 191),
            ("Backquote", 192),
            ("BracketLeft", 219),
            ("Backslash", 220),
            ("BracketRight", 221),
            ("Quote", 222),
        ];
        assert_eq!(KEYS.len(), expected.len());
        for (def, (name, vk)) in KEYS.iter().zip(expected) {
            assert_eq!((def.name, def.vk), (*name, *vk));
            assert_eq!(key_to_vk(name), Some(*vk), "{name}");
            assert_eq!(vk_to_key(*vk), Some(*name), "{vk}");
        }
        // CodeToKey is a bijection.
        let vks: HashSet<_> = KEYS.iter().map(|d| d.vk).collect();
        let names: HashSet<_> = KEYS.iter().map(|d| d.name).collect();
        assert_eq!(vks.len(), KEYS.len());
        assert_eq!(names.len(), KEYS.len());
        assert_eq!(key_to_vk("Pause"), None);
        assert_eq!(key_to_vk("Cancel"), None);
        assert_eq!(key_to_vk("a"), None);
        assert_eq!(vk_to_key(19), None);
        assert_eq!(vk_to_key(108), None);
    }

    #[test]
    fn electron_names_parity() {
        let samples = [
            ("ArrowLeft", "Left"),
            ("ArrowUp", "Up"),
            ("ArrowRight", "Right"),
            ("ArrowDown", "Down"),
            ("Numpad0", "num0"),
            ("Numpad9", "num9"),
            ("NumpadMultiply", "nummult"),
            ("NumpadAdd", "numadd"),
            ("NumpadSubtract", "numsub"),
            ("NumpadDecimal", "numdec"),
            ("NumpadDivide", "numdiv"),
            ("Semicolon", ";"),
            ("Equal", "="),
            ("Comma", ","),
            ("Minus", "-"),
            ("Period", "."),
            ("Slash", "/"),
            ("Backquote", "`"),
            ("BracketLeft", "["),
            ("Backslash", "\\"),
            ("BracketRight", "]"),
            ("Quote", "'"),
            ("Ctrl", "Ctrl"),
            ("Alt", "Alt"),
            ("Shift", "Shift"),
            ("F24", "F24"),
            ("7", "7"),
            ("Q", "Q"),
        ];
        for (name, electron) in samples {
            assert_eq!(key_to_electron(name), Some(electron), "{name}");
        }
    }

    #[test]
    fn every_key_accelerator_parses() {
        for def in KEYS {
            if is_mod_key(def.name) {
                continue;
            }
            for prefix in ["", "Ctrl + ", "Shift + ", "Alt + ", "Ctrl + Shift + Alt + "] {
                let shortcut = format!("{prefix}{}", def.name);
                let accel = shortcut_to_accelerator(&shortcut).unwrap();
                let parsed = Shortcut::from_str(&accel)
                    .unwrap_or_else(|e| panic!("{shortcut} -> {accel}: {e}"));
                // Same key as the parser's own name for it.
                let direct = Shortcut::from_str(def.accelerator).unwrap();
                assert_eq!(parsed.key, direct.key, "{shortcut}");
            }
        }
    }

    #[test]
    fn accelerator_keys_and_mods() {
        let s = Shortcut::from_str(&shortcut_to_accelerator("Ctrl + Shift + Alt + D").unwrap())
            .unwrap();
        assert_eq!(s.key, Code::KeyD);
        assert_eq!(
            s.mods,
            Modifiers::CONTROL | Modifiers::SHIFT | Modifiers::ALT
        );
        assert_eq!(
            shortcut_to_accelerator("Ctrl + Shift + D").as_deref(),
            Some("Ctrl+Shift+KeyD")
        );
        let cases = [
            ("Numpad5", Code::Numpad5),
            ("NumpadMultiply", Code::NumpadMultiply),
            ("NumpadAdd", Code::NumpadAdd),
            ("NumpadSubtract", Code::NumpadSubtract),
            ("NumpadDecimal", Code::NumpadDecimal),
            ("NumpadDivide", Code::NumpadDivide),
            ("F13", Code::F13),
            ("F24", Code::F24),
            ("0", Code::Digit0),
            ("ArrowLeft", Code::ArrowLeft),
            ("Backquote", Code::Backquote),
            ("Quote", Code::Quote),
            ("Backslash", Code::Backslash),
            ("BracketLeft", Code::BracketLeft),
            ("Equal", Code::Equal),
            ("Space", Code::Space),
            ("CapsLock", Code::CapsLock),
        ];
        for (name, code) in cases {
            let s = Shortcut::from_str(&shortcut_to_accelerator(&format!("Alt + {name}")).unwrap())
                .unwrap();
            assert_eq!(s.key, code, "{name}");
            assert_eq!(s.mods, Modifiers::ALT);
        }
        assert_eq!(shortcut_to_accelerator("Ctrl + Pause"), None);
        assert_eq!(shortcut_to_accelerator(""), None);
        // modifier-only shortcuts convert but are not valid hotkeys (same as Electron)
        assert!(Shortcut::from_str(&shortcut_to_accelerator("Ctrl").unwrap()).is_err());
    }

    #[test]
    fn hotkey_to_string_cases() {
        assert_eq!(hotkey_to_string(&["A"], false, false, false), "A");
        assert_eq!(hotkey_to_string(&["A"], true, false, false), "Ctrl + A");
        assert_eq!(hotkey_to_string(&["A"], false, true, false), "Shift + A");
        assert_eq!(hotkey_to_string(&["A"], false, false, true), "Alt + A");
        assert_eq!(
            hotkey_to_string(&["A"], true, true, false),
            "Ctrl + Shift + A"
        );
        assert_eq!(
            hotkey_to_string(&["A"], true, false, true),
            "Ctrl + Alt + A"
        );
        assert_eq!(
            hotkey_to_string(&["A"], false, true, true),
            "Shift + Alt + A"
        );
        assert_eq!(
            hotkey_to_string(&["A"], true, true, true),
            "Ctrl + Shift + Alt + A"
        );
        assert_eq!(
            hotkey_to_string(&["Alt", "D", "Ctrl"], false, false, false),
            "Ctrl + Alt + D"
        );
        assert_eq!(hotkey_to_string(&["Alt"], false, false, false), "Alt");
        assert_eq!(
            hotkey_to_string(&["Ctrl"], false, false, true),
            "Ctrl + Alt"
        );
        assert_eq!(hotkey_to_string(&[], false, false, false), "");
        assert_eq!(hotkey_to_string(&[], true, false, false), "Ctrl");
        assert_eq!(
            hotkey_to_string(&["D", "E"], true, false, false),
            "Ctrl + D + E"
        );
    }

    #[test]
    fn merge_two_hotkeys_cases() {
        assert_eq!(merge_two_hotkeys("Ctrl + C", "Alt"), "Ctrl + Alt + C");
        assert_eq!(merge_two_hotkeys("Ctrl + C", "Ctrl"), "Ctrl + C");
        assert_eq!(merge_two_hotkeys("Ctrl + C", "Shift"), "Ctrl + Shift + C");
        assert_eq!(
            merge_two_hotkeys("Ctrl + C", "Shift + Alt"),
            "Ctrl + Shift + Alt + C"
        );
        assert_eq!(
            merge_two_hotkeys("Ctrl + C", "Alt + Z"),
            "Ctrl + Alt + C + Z"
        );
        assert_eq!(merge_two_hotkeys("Ctrl + C", "C"), "Ctrl + C");
        // ''.split(' + ') === [''] in JS too
        assert_eq!(merge_two_hotkeys("Ctrl + C", ""), "Ctrl + C + ");
    }

    #[test]
    fn mod_keys() {
        assert!(is_mod_key("Ctrl") && is_mod_key("Shift") && is_mod_key("Alt"));
        assert!(!is_mod_key("ctrl") && !is_mod_key("Meta") && !is_mod_key("C"));
        assert_eq!(vk_to_log_name(0xA3), Some("CtrlRight"));
        assert_eq!(vk_to_log_name(65), Some("A"));
        assert_eq!(vk_to_log_name(0xFF), None);
    }
}
