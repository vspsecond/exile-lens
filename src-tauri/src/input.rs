//! AGENT A. Replaces uiohook-napi.
//! - Low-level keyboard + mouse hooks (WH_KEYBOARD_LL / WH_MOUSE_LL) on a
//!   dedicated thread with a message loop; events broadcast to subscribers.
//!   Hook callbacks must return fast (never block) and always CallNextHookEx;
//!   the hook never swallows input.
//! - `key_toggle` / `key_tap` via SendInput (virtual-key codes from keys.rs).
//!   Injected events are flagged so our own hook can ignore them if needed.

use crate::keys::Vk;
use tokio::sync::broadcast;

#[derive(Debug, Clone, Copy)]
pub enum InputEvent {
    KeyDown { vk: Vk, ctrl: bool, alt: bool, shift: bool },
    KeyUp { vk: Vk, ctrl: bool, alt: bool, shift: bool },
    /// Physical screen pixels.
    MouseMove { x: i32, y: i32, ctrl: bool, alt: bool },
    MouseDown { x: i32, y: i32 },
    /// rotation > 0 = wheel down (same sign as uiohook).
    Wheel { x: i32, y: i32, rotation: i32, ctrl: bool },
}

/// Start the hook thread once; returns the sender (call `.subscribe()`).
pub fn start_hooks() -> broadcast::Sender<InputEvent> {
    todo!("agent A")
}

pub fn key_toggle(_vk: Vk, _down: bool) {
    todo!("agent A")
}

/// Press modifiers, tap `vk`, release modifiers (uiohook `keyTap(key, mods)`).
pub fn key_tap(_vk: Vk, _modifiers: &[Vk]) {
    todo!("agent A")
}

/// Physical screen pixels (`screen.getCursorScreenPoint` equivalent).
pub fn cursor_pos() -> (i32, i32) {
    todo!("agent A")
}
