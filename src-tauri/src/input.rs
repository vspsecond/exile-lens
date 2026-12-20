//! Keyboard and mouse input. Replaces uiohook-napi (Awakened PoE Trade and
//! Exiled Exchange 2 use the same kind of global hook).
//!
//! Privacy: like every low-level hook, Windows passes every key press to
//! it. Exile Lens only reacts to Esc (closes an open price check), the
//! overlay key, Alt (hold to hide the overlay) and Ctrl+mouse wheel (stash
//! scrolling). Key presses are never logged, stored, sent to the UI or sent
//! over the network: events live in memory for the moment they are checked
//! (`InputEvent` cannot even be printed), and `tests/privacy.rs` guards it.
//!
//! - Low-level keyboard + mouse hooks (WH_KEYBOARD_LL / WH_MOUSE_LL) on a
//!   dedicated thread with a message loop; events broadcast to subscribers.
//!   Hook callbacks must return fast (never block) and always CallNextHookEx;
//!   the only input held back is a plain Esc while a price check is open
//!   over the game (`set_escape_grab`), so the game does not also get it.
//! - The hooks are only there while a game or a window of ours is in front
//!   ([`listen`]), and the mouse hook only while something needs the mouse:
//!   Ctrl is held (stash scrolling), a price check or the tome prices are
//!   open, the overlay is hidden with Alt ([`WantsMouse`]).
//! - Windows removes a low-level hook without a word when the PC was too busy
//!   to answer in time (or after sleep). So the keyboard hook is renewed when
//!   Windows sees input and the hook does not (`may_be_deaf`; it can also be
//!   the mouse, renewing costs nothing), the mouse hook with every use.
//! - `key_toggle` / `key_tap` via SendInput (virtual-key codes from keys.rs).
//!   Injected events are flagged so our own hook can ignore them if needed.
//!
//! Semantics copied from libuiohook (Windows):
//! - modifier state is tracked from the hook itself (initialised with
//!   `GetAsyncKeyState`) and updated *before* the event is dispatched, so the
//!   key down of Alt has `alt == true` and its key up has `alt == false`;
//! - left/right modifier virtual keys are reported as the generic `VK_SHIFT`,
//!   `VK_CONTROL`, `VK_MENU` (16/17/18, the numbers of `KeyToCode`);
//! - mouse moves while a mouse button is held are "drag" events in uiohook and
//!   are not emitted as `mousemove`, so they are not emitted here either;
//! - wheel rotation is counted in notches (accumulated, `WHEEL_DELTA` = 120)
//!   and inverted: positive = wheel rotated towards the user (down).

use crate::keys::Vk;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::OnceLock;
use tokio::sync::broadcast;

/// One keyboard or mouse event from the low-level hooks.
///
/// Privacy: deliberately **no** `Debug`, `Display` or `Serialize`. A key
/// event cannot be written to a log, a file or the UI by accident: the code
/// that tries does not compile. Receivers (overlay, area_tracker,
/// visibility, shortcuts) only check for the keys they need (Esc, the
/// overlay key, Alt, Ctrl+wheel) and drop the event; nothing stores it.
/// `tests/privacy.rs` also fails if a log line mentions a key press.
#[derive(Clone, Copy)]
pub enum InputEvent {
    KeyDown {
        vk: Vk,
        ctrl: bool,
        alt: bool,
        shift: bool,
    },
    KeyUp {
        vk: Vk,
        ctrl: bool,
        alt: bool,
        shift: bool,
    },
    /// Physical screen pixels.
    MouseMove {
        x: i32,
        y: i32,
        ctrl: bool,
        alt: bool,
    },
    MouseDown {
        x: i32,
        y: i32,
    },
    /// rotation > 0 = wheel down (same sign as uiohook).
    Wheel {
        x: i32,
        y: i32,
        rotation: i32,
        ctrl: bool,
    },
}

/// `dwExtraInfo` put on input we inject only for internal purposes; the hook
/// does not report those events. `key_toggle` / `key_tap` do NOT use it
/// (uiohook reported its own injected keys too).
pub const IGNORED_INPUT_MARKER: usize = 0x4558_4C4E; // "EXLN"

static SENDER: OnceLock<broadcast::Sender<InputEvent>> = OnceLock::new();

/// Game window (HWND) in which a physical Escape press is held back from the
/// game (it closes the open price check instead); 0 = off. Set by the area
/// tracker while a price check is shown without overlay focus.
static ESCAPE_GRAB_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

pub fn set_escape_grab(game_hwnd: isize) {
    ESCAPE_GRAB_HWND.store(game_hwnd, std::sync::atomic::Ordering::SeqCst);
}

/// Turn the grab off, but only if it is still the one for `game_hwnd`.
pub fn clear_escape_grab(game_hwnd: isize) {
    use std::sync::atomic::Ordering::SeqCst;
    let _ = ESCAPE_GRAB_HWND.compare_exchange(game_hwnd, 0, SeqCst, SeqCst);
}

const VK_ESCAPE: u32 = 0x1B;

/// Start the hook thread once; returns the sender (call `.subscribe()`).
pub fn start_hooks() -> broadcast::Sender<InputEvent> {
    SENDER
        .get_or_init(|| {
            let (tx, _) = broadcast::channel(1024);
            #[cfg(windows)]
            win::spawn_hook_thread();
            tx
        })
        .clone()
}

/// How many want the mouse right now. Nearly always none, and then there is no
/// mouse hook: Windows would wait for it on every move, up to thousands a
/// second while playing.
static MOUSE_USERS: AtomicUsize = AtomicUsize::new(0);

/// Asks for [`InputEvent::MouseMove`] and [`InputEvent::MouseDown`] while it is
/// set. Without it no moves come, and clicks only now and then.
#[derive(Default)]
pub struct WantsMouse(AtomicBool);

impl WantsMouse {
    pub fn set(&self, wanted: bool) {
        if self.0.swap(wanted, Ordering::SeqCst) == wanted {
            return;
        }
        if wanted {
            MOUSE_USERS.fetch_add(1, Ordering::SeqCst);
            #[cfg(windows)]
            win::wake_hook_thread();
        } else {
            MOUSE_USERS.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

impl Drop for WantsMouse {
    fn drop(&mut self) {
        self.set(false);
    }
}

static LISTEN: AtomicBool = AtomicBool::new(false);

/// Whether a game or a window of ours is in front. Elsewhere the hooks are
/// removed, so the app gets no key and no mouse event at all.
pub fn listen(wanted: bool) {
    LISTEN.store(wanted, Ordering::SeqCst);
    #[cfg(windows)]
    win::wake_hook_thread();
}

fn emit(event: InputEvent) {
    if let Some(tx) = SENDER.get() {
        // Non-blocking; an error only means there are no subscribers.
        let _ = tx.send(event);
    }
}

pub fn key_toggle(vk: Vk, down: bool) {
    #[cfg(windows)]
    win::send_keys(&[(vk, down)], 0);
    #[cfg(not(windows))]
    let _ = (vk, down);
}

/// Press modifiers, tap `vk`, release modifiers (uiohook `keyTap(key, mods)`).
pub fn key_tap(vk: Vk, modifiers: &[Vk]) {
    let seq = tap_sequence(vk, modifiers);
    #[cfg(windows)]
    win::send_keys(&seq, 0);
    #[cfg(not(windows))]
    let _ = seq;
}

/// Physical screen pixels (`screen.getCursorScreenPoint` equivalent).
pub fn cursor_pos() -> (i32, i32) {
    #[cfg(windows)]
    {
        win::cursor_pos()
    }
    #[cfg(not(windows))]
    {
        (0, 0)
    }
}

const VK_SHIFT: Vk = 0x10;
const VK_CTRL: Vk = 0x11;
const VK_ALT: Vk = 0x12;

/// uiohook `keyTap(key, modifiers)`: mods down in order, key down+up, mods up
/// in reverse order.
fn tap_sequence(vk: Vk, modifiers: &[Vk]) -> Vec<(Vk, bool)> {
    let mut seq = Vec::with_capacity(modifiers.len() * 2 + 2);
    seq.extend(modifiers.iter().map(|&m| (m, true)));
    seq.push((vk, true));
    seq.push((vk, false));
    seq.extend(modifiers.iter().rev().map(|&m| (m, false)));
    seq
}

/// Keys that need `KEYEVENTF_EXTENDEDKEY` when injected.
fn is_extended_key(vk: Vk) -> bool {
    matches!(
        vk,
        0x03        // VK_CANCEL
        | 0x21
            ..=0x28 // PageUp, PageDown, End, Home, arrows
        | 0x2C      // VK_SNAPSHOT
        | 0x2D      // VK_INSERT
        | 0x2E      // VK_DELETE
        | 0x5B      // VK_LWIN
        | 0x5C      // VK_RWIN
        | 0x5D      // VK_APPS
        | 0x6F      // VK_DIVIDE
        | 0x90      // VK_NUMLOCK
        | 0xA3      // VK_RCONTROL
        | 0xA5 // VK_RMENU
    )
}

/// Left/right modifier VKs reported by the LL hook -> generic VK (KeyToCode).
fn normalize_vk(vk: u32) -> Vk {
    match vk {
        0xA0 | 0xA1 => VK_SHIFT,
        0xA2 | 0xA3 => VK_CTRL,
        0xA4 | 0xA5 => VK_ALT,
        other => other as Vk,
    }
}

const MOD_LSHIFT: u8 = 1;
const MOD_RSHIFT: u8 = 2;
const MOD_LCTRL: u8 = 4;
const MOD_RCTRL: u8 = 8;
const MOD_LALT: u8 = 16;
const MOD_RALT: u8 = 32;

/// Modifier bit of a raw (left/right specific) virtual key.
fn modifier_bit(vk: u32) -> u8 {
    match vk {
        0xA0 => MOD_LSHIFT,
        0xA1 => MOD_RSHIFT,
        0xA2 => MOD_LCTRL,
        0xA3 => MOD_RCTRL,
        0xA4 => MOD_LALT,
        0xA5 => MOD_RALT,
        // Generic codes (rare in LL hooks, but injected input may use them).
        0x10 => MOD_LSHIFT,
        0x11 => MOD_LCTRL,
        0x12 => MOD_LALT,
        _ => 0,
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Mods {
    ctrl: bool,
    alt: bool,
    shift: bool,
}

fn mods_from_mask(mask: u8) -> Mods {
    Mods {
        shift: mask & (MOD_LSHIFT | MOD_RSHIFT) != 0,
        ctrl: mask & (MOD_LCTRL | MOD_RCTRL) != 0,
        alt: mask & (MOD_LALT | MOD_RALT) != 0,
    }
}

/// libuiohook `get_scroll_wheel_rotation` (vertical): accumulate deltas,
/// report whole notches, inverted. Returns (rotation, remainder).
fn wheel_rotation(accum: i16, delta: i16) -> (i32, i16) {
    let total = accum.wrapping_add(delta);
    let value = total / -120;
    (i32::from(value), total % 120)
}

/// The last input that Windows saw was not a key the hook got (both are
/// `GetTickCount` times, which wrap around; the hook gets a key within
/// milliseconds).
fn may_be_deaf(last_input_ms: u32, last_key_ms: u32) -> bool {
    last_input_ms.wrapping_sub(last_key_ms) as i32 > 1000
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::sync::atomic::{AtomicI16, AtomicU32, AtomicU8};
    use windows::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::{
        GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
    };
    use windows::Win32::UI::HiDpi::{
        SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, GetLastInputInfo, MapVirtualKeyW, SendInput, INPUT, INPUT_0,
        INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
        LASTINPUTINFO, MAPVK_VK_TO_VSC, VIRTUAL_KEY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetMessageW, GetPhysicalCursorPos, PostThreadMessageW,
        SetTimer, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, HC_ACTION, HHOOK,
        KBDLLHOOKSTRUCT, MSG, MSLLHOOKSTRUCT, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_APP, WM_KEYDOWN,
        WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE,
        WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER,
        WM_XBUTTONDOWN, WM_XBUTTONUP,
    };

    static MODS: AtomicU8 = AtomicU8::new(0);
    /// Bitmask of held mouse buttons (1 = left, 2 = right, 4 = middle, 8 = x).
    static BUTTONS: AtomicU8 = AtomicU8::new(0);
    static WHEEL_ACCUM: AtomicI16 = AtomicI16::new(0);
    /// `MSLLHOOKSTRUCT.time` of the last emitted mouse move.
    static LAST_MOVE_MS: AtomicU32 = AtomicU32::new(0);
    /// Time (not which) of the last key that reached the hook.
    static LAST_KEY_MS: AtomicU32 = AtomicU32::new(0);

    const TICK_MS: u32 = 2000;
    /// A keyboard hook that may be lost is renewed this often.
    const RENEW_MS: u32 = 10_000;
    const WM_WAKE: u32 = WM_APP + 1;
    static HOOK_THREAD: AtomicU32 = AtomicU32::new(0);

    pub(super) fn wake_hook_thread() {
        let id = HOOK_THREAD.load(Ordering::SeqCst);
        if id != 0 {
            let _ = unsafe { PostThreadMessageW(id, WM_WAKE, WPARAM(0), LPARAM(0)) };
        }
    }

    pub(super) fn spawn_hook_thread() {
        let res = std::thread::Builder::new()
            .name("input-hooks".into())
            .spawn(|| unsafe { hook_thread() });
        if let Err(err) = res {
            log::error!("[input] failed to start hook thread: {err}");
        }
    }

    fn key_held(vk: u16) -> bool {
        unsafe { GetAsyncKeyState(i32::from(vk)) < 0 }
    }

    fn init_modifiers() {
        let mut mask = 0;
        for (vk, bit) in [
            (0xA0u16, MOD_LSHIFT),
            (0xA1, MOD_RSHIFT),
            (0xA2, MOD_LCTRL),
            (0xA3, MOD_RCTRL),
            (0xA4, MOD_LALT),
            (0xA5, MOD_RALT),
        ] {
            if key_held(vk) {
                mask |= bit;
            }
        }
        MODS.store(mask, Ordering::Relaxed);
    }

    fn init_buttons() {
        let mut buttons = 0;
        for (vk, bit) in [(0x01u16, 1u8), (0x02, 2), (0x04, 4), (0x05, 8), (0x06, 8)] {
            if key_held(vk) {
                buttons |= bit;
            }
        }
        BUTTONS.store(buttons, Ordering::Relaxed);
    }

    unsafe fn hook_thread() {
        let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let mut keyboard: Option<HHOOK> = None;
        let mut mouse: Option<HHOOK> = None;
        let mut renewed_ms = 0;
        // ticks of the timer since the keyboard was last wanted
        let mut unwanted = 0;
        // also makes the thread's message queue, so `wake_hook_thread` can post
        if SetTimer(None, 0, TICK_MS, None) == 0 {
            log::warn!("[input] no timer to watch the hooks");
        }
        HOOK_THREAD.store(GetCurrentThreadId(), Ordering::SeqCst);
        wake_hook_thread();
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.hwnd.0.is_null() && matches!(msg.message, WM_WAKE | WM_TIMER) {
                let tick = msg.message == WM_TIMER;
                let listen = LISTEN.load(Ordering::SeqCst);
                let input = last_input_ms();
                unwanted = if listen {
                    0
                } else {
                    unwanted + u32::from(tick)
                };
                let lost = input.wrapping_sub(renewed_ms) >= RENEW_MS
                    && may_be_deaf(input, LAST_KEY_MS.load(Ordering::Relaxed));
                if listen && (keyboard.is_none() || (tick && lost)) {
                    // the new hook first, so no key is missed in between
                    let old = std::mem::replace(&mut keyboard, hook_keyboard());
                    unhook(old);
                    renewed_ms = input;
                } else if unwanted > 1 {
                    // not at once: the keys held while leaving (Alt+Tab) are
                    // let go a moment later
                    unhook(keyboard.take());
                }
                let wanted = listen && mouse_wanted();
                if wanted && mouse.is_none() {
                    mouse = hook_mouse();
                } else if tick && !wanted {
                    unhook(mouse.take());
                }
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        log::error!("[input] the hook thread ended");
    }

    /// Starts with the modifiers (below: the buttons) that are held now.
    unsafe fn hook_keyboard() -> Option<HHOOK> {
        init_modifiers();
        LAST_KEY_MS.store(last_input_ms(), Ordering::Relaxed);
        let hmod = GetModuleHandleW(None).ok().map(|m| m.into());
        SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), hmod, 0)
            .inspect_err(|err| log::error!("[input] WH_KEYBOARD_LL failed: {err}"))
            .ok()
    }

    unsafe fn hook_mouse() -> Option<HHOOK> {
        init_buttons();
        let hmod = GetModuleHandleW(None).ok().map(|m| m.into());
        SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), hmod, 0)
            .inspect_err(|err| log::error!("[input] WH_MOUSE_LL failed: {err}"))
            .ok()
    }

    unsafe fn unhook(hook: Option<HHOOK>) {
        if let Some(hook) = hook {
            let _ = UnhookWindowsHookEx(hook);
        }
    }

    /// Ctrl + wheel switches stash tabs; the rest asks with [`WantsMouse`].
    fn mouse_wanted() -> bool {
        MOUSE_USERS.load(Ordering::SeqCst) > 0 || mods_from_mask(MODS.load(Ordering::Relaxed)).ctrl
    }

    /// When Windows last saw any input, in `GetTickCount` time.
    fn last_input_ms() -> u32 {
        let mut info = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        let _ = unsafe { GetLastInputInfo(&mut info) };
        info.dwTime
    }

    /// A swallowed Escape down also swallows its key up.
    static ESCAPE_SWALLOWED: std::sync::atomic::AtomicBool =
        std::sync::atomic::AtomicBool::new(false);

    /// Hold back a physical, unmodified Escape from the game while a price
    /// check is open over it. Injected input (our chat macros) always passes.
    unsafe fn swallow_escape(flags: u32, down: bool, m: Mods) -> bool {
        const LLKHF_INJECTED: u32 = 0x10;
        if !down {
            return ESCAPE_SWALLOWED.swap(false, Ordering::SeqCst);
        }
        let grab = ESCAPE_GRAB_HWND.load(Ordering::SeqCst);
        let ok = grab != 0
            && flags & LLKHF_INJECTED == 0
            && !m.ctrl
            && !m.alt
            && !m.shift
            && windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow().0 as isize == grab;
        if ok {
            ESCAPE_SWALLOWED.store(true, Ordering::SeqCst);
        }
        ok
    }

    unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code == HC_ACTION as i32 && lparam.0 != 0 {
            let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            LAST_KEY_MS.store(kb.time, Ordering::Relaxed);
            if kb.dwExtraInfo != IGNORED_INPUT_MARKER {
                let msg = wparam.0 as u32;
                let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
                let up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
                if down || up {
                    let bit = modifier_bit(kb.vkCode);
                    let mask = if bit == 0 {
                        MODS.load(Ordering::Relaxed)
                    } else if down {
                        let before = MODS.fetch_or(bit, Ordering::Relaxed);
                        if bit & (MOD_LCTRL | MOD_RCTRL) & !before != 0 {
                            wake_hook_thread(); // the mouse is wanted now
                        }
                        before | bit
                    } else {
                        MODS.fetch_and(!bit, Ordering::Relaxed) & !bit
                    };
                    let m = mods_from_mask(mask);
                    let vk = normalize_vk(kb.vkCode);
                    emit(if down {
                        InputEvent::KeyDown {
                            vk,
                            ctrl: m.ctrl,
                            alt: m.alt,
                            shift: m.shift,
                        }
                    } else {
                        InputEvent::KeyUp {
                            vk,
                            ctrl: m.ctrl,
                            alt: m.alt,
                            shift: m.shift,
                        }
                    });
                    if kb.vkCode == VK_ESCAPE && swallow_escape(kb.flags.0, down, m) {
                        return LRESULT(1);
                    }
                }
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }

    unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code == HC_ACTION as i32 && lparam.0 != 0 {
            let ms = &*(lparam.0 as *const MSLLHOOKSTRUCT);
            if ms.dwExtraInfo != IGNORED_INPUT_MARKER {
                let (x, y) = (ms.pt.x, ms.pt.y);
                let m = mods_from_mask(MODS.load(Ordering::Relaxed));
                match wparam.0 as u32 {
                    WM_MOUSEMOVE => {
                        // uiohook reports moves with a held button as "drag".
                        // At most one move per 8 ms: gaming mice send 1000/s
                        // and nothing here needs more than ~125/s.
                        let last = LAST_MOVE_MS.load(Ordering::Relaxed);
                        if MOUSE_USERS.load(Ordering::Relaxed) > 0
                            && BUTTONS.load(Ordering::Relaxed) == 0
                            && ms.time.wrapping_sub(last) >= 8
                        {
                            LAST_MOVE_MS.store(ms.time, Ordering::Relaxed);
                            emit(InputEvent::MouseMove {
                                x,
                                y,
                                ctrl: m.ctrl,
                                alt: m.alt,
                            });
                        }
                    }
                    msg @ (WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN) => {
                        BUTTONS.fetch_or(button_bit(msg), Ordering::Relaxed);
                        emit(InputEvent::MouseDown { x, y });
                    }
                    msg @ (WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP | WM_XBUTTONUP) => {
                        BUTTONS.fetch_and(!button_bit(msg), Ordering::Relaxed);
                    }
                    WM_MOUSEWHEEL => {
                        let delta = (ms.mouseData >> 16) as u16 as i16;
                        let accum = WHEEL_ACCUM.load(Ordering::Relaxed);
                        let (rotation, rest) = wheel_rotation(accum, delta);
                        WHEEL_ACCUM.store(rest, Ordering::Relaxed);
                        emit(InputEvent::Wheel {
                            x,
                            y,
                            rotation,
                            ctrl: m.ctrl,
                        });
                    }
                    _ => {}
                }
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }

    fn button_bit(msg: u32) -> u8 {
        match msg {
            WM_LBUTTONDOWN | WM_LBUTTONUP => 1,
            WM_RBUTTONDOWN | WM_RBUTTONUP => 2,
            WM_MBUTTONDOWN | WM_MBUTTONUP => 4,
            _ => 8,
        }
    }

    pub(super) fn send_keys(keys: &[(Vk, bool)], extra_info: usize) {
        let inputs: Vec<INPUT> = keys
            .iter()
            .map(|&(vk, down)| {
                let scan = unsafe { MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC) } as u16;
                let mut flags = KEYBD_EVENT_FLAGS(0);
                if is_extended_key(vk) {
                    flags |= KEYEVENTF_EXTENDEDKEY;
                }
                if !down {
                    flags |= KEYEVENTF_KEYUP;
                }
                INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: VIRTUAL_KEY(vk),
                            wScan: scan,
                            dwFlags: flags,
                            time: 0,
                            dwExtraInfo: extra_info,
                        },
                    },
                }
            })
            .collect();
        if inputs.is_empty() {
            return;
        }
        let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
        if sent as usize != inputs.len() {
            log::warn!(
                "[input] SendInput injected {sent} of {} events",
                inputs.len()
            );
        }
    }

    pub(super) fn cursor_pos() -> (i32, i32) {
        let mut pt = POINT::default();
        if unsafe { GetPhysicalCursorPos(&mut pt) }.is_ok() {
            (pt.x, pt.y)
        } else {
            (0, 0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tap_sequence_orders_modifiers() {
        assert_eq!(tap_sequence(0x43, &[]), vec![(0x43, true), (0x43, false)]);
        assert_eq!(
            tap_sequence(0x43, &[VK_CTRL, VK_ALT]),
            vec![
                (VK_CTRL, true),
                (VK_ALT, true),
                (0x43, true),
                (0x43, false),
                (VK_ALT, false),
                (VK_CTRL, false)
            ]
        );
    }

    #[test]
    fn the_mouse_is_counted_per_user() {
        let users = || MOUSE_USERS.load(Ordering::SeqCst);
        let (a, b) = (WantsMouse::default(), WantsMouse::default());
        let before = users();
        a.set(true);
        a.set(true);
        b.set(true);
        assert!(users() >= before + 2);
        a.set(false);
        a.set(false);
        drop(b);
        assert_eq!(users(), before);
    }

    #[test]
    fn notices_a_hook_that_may_be_deaf() {
        assert!(!may_be_deaf(5000, 5000));
        assert!(!may_be_deaf(5900, 5000));
        assert!(may_be_deaf(7000, 5000));
        // the hook can be a little ahead of Windows
        assert!(!may_be_deaf(5000, 5016));
        // GetTickCount starts again at 0 after 49.7 days
        assert!(!may_be_deaf(100, u32::MAX - 100));
        assert!(may_be_deaf(2000, u32::MAX - 100));
    }

    #[test]
    fn normalizes_left_right_modifiers() {
        assert_eq!(normalize_vk(0xA0), 16);
        assert_eq!(normalize_vk(0xA1), 16);
        assert_eq!(normalize_vk(0xA2), 17);
        assert_eq!(normalize_vk(0xA3), 17);
        assert_eq!(normalize_vk(0xA4), 18);
        assert_eq!(normalize_vk(0xA5), 18);
        assert_eq!(normalize_vk(0x41), 0x41);
    }
}
