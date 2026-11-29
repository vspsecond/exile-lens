//! AGENT C. Port of `main/src/shortcuts/Shortcuts.ts` + `text-box.ts`.
//!
//! - `update_actions`: same reserved-key and duplicate filtering, same log
//!   messages; adds the `test-only` copy shortcut probe (PoE 2).
//! - Shortcuts are registered (tauri-plugin-global-shortcut) only while this
//!   game's window is active (`set_game_active`). Deactivation unregisters
//!   only this game's accelerators (the other game may own the same keys).
//! - On trigger (key press only; RegisterHotKey uses MOD_NOREPEAT, so holding
//!   a key never repeats the action): release keys (keepModKeys rules), then
//!   run the action: toggle-overlay / paste-in-chat (`type_in_chat`, incl.
//!   `@last`) / trigger-event (`MAIN->CLIENT::widget-action`) / copy-item
//!   (`clipboard.read_item_text` with `press_keys_to_copy_item_text`, then
//!   `MAIN->CLIENT::item-text` to last-active, then focus overlay if asked).
//! - Ctrl+wheel stash tab scrolling (`stash_scroll`) using the input hook and
//!   the game's bounds (`isStashArea`).
//! - Key logging when `log_keys`.
//!
//! The plugin's handler runs on the event-loop thread: it only spawns a task.
//! The app must install `tauri_plugin_global_shortcut::Builder::new().build()`.

use crate::area_tracker::AreaTracker;
use crate::clipboard::HostClipboard;
use crate::control::OverlayControl;
use crate::game_config::GameConfig;
use crate::game_window::GameTracker;
use crate::input::{self, InputEvent};
use crate::keys::{self, is_mod_key, merge_two_hotkeys, Vk};
use crate::logger::Logger;
use crate::server::ServerHandle;
use crate::types::{Action, Game, IpcEvent, Rect, ShortcutAction, Target};
use parking_lot::Mutex;
use std::collections::HashSet;
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use tokio::sync::broadcast;

pub struct ShortcutsDeps<R: tauri::Runtime> {
    pub app: tauri::AppHandle<R>,
    pub game: Game,
    pub server: Arc<ServerHandle>,
    pub logger: Arc<Logger>,
    pub overlay: Arc<dyn OverlayControl>,
    pub area_tracker: Arc<AreaTracker>,
    pub tracker: Arc<GameTracker>,
    pub game_config: Arc<GameConfig>,
    pub input: broadcast::Receiver<InputEvent>,
}

pub struct Shortcuts {
    pub clipboard: Arc<HostClipboard>,
    inner: Arc<Inner>,
}

impl Shortcuts {
    pub fn new<R: tauri::Runtime>(deps: ShortcutsDeps<R>) -> Arc<Self> {
        let clipboard = Arc::new(HostClipboard::for_game(deps.game, deps.logger.clone()));
        let inner = Arc::new(Inner {
            game: deps.game,
            server: deps.server,
            logger: deps.logger,
            overlay: deps.overlay,
            area_tracker: deps.area_tracker,
            tracker: deps.tracker,
            game_config: deps.game_config,
            clipboard: clipboard.clone(),
            registrar: Box::new(TauriRegistrar(deps.app)),
            settings: Mutex::new(Settings::default()),
            want_active: AtomicBool::new(false),
            dirty: AtomicBool::new(false),
            registered: Mutex::new(None),
        });
        spawn_input_listener(Arc::downgrade(&inner), deps.input);
        Arc::new(Self { clipboard, inner })
    }

    pub fn update_actions(
        &self,
        actions: Vec<ShortcutAction>,
        stash_scroll: bool,
        log_keys: bool,
        restore_clipboard: bool,
    ) {
        let inner = &self.inner;
        inner.clipboard.update_options(restore_clipboard);

        let show_mods_key = inner.game_config.show_mods_key();
        let filtered = filter_actions(inner.game, actions, &show_mods_key);
        for line in &filtered.log {
            inner.logger.write(line);
        }
        {
            let mut settings = inner.settings.lock();
            settings.stash_scroll = stash_scroll;
            settings.log_keys = log_keys;
            settings.actions = filtered.actions;
        }
        // Electron only picked up new actions on the next focus; we
        // re-register right away if the game is active.
        if inner.want_active.load(Ordering::SeqCst) {
            inner.dirty.store(true, Ordering::SeqCst);
            inner.spawn_sync();
        }
    }

    pub fn update_delay(&self, ms: u64) {
        self.inner.clipboard.update_delay(ms);
    }

    /// Register on true, unregister all of this game's shortcuts on false.
    /// Non-blocking: the change is applied on a blocking worker; rapid
    /// toggles collapse to the latest state (like the `nextTick` check).
    pub fn set_game_active(&self, active: bool) {
        self.inner.want_active.store(active, Ordering::SeqCst);
        self.inner.spawn_sync();
    }
}

#[derive(Default)]
struct Settings {
    actions: Vec<ShortcutAction>,
    stash_scroll: bool,
    log_keys: bool,
}

type Handler = Arc<dyn Fn() + Send + Sync>;

/// Type-erased access to the app (keeps `Shortcuts` non-generic).
trait Registrar: Send + Sync {
    fn register(&self, shortcut: Shortcut, handler: Handler) -> Result<(), String>;
    fn unregister(&self, shortcut: Shortcut);
    /// Scale factor of the monitor containing a physical screen point.
    fn scale_factor_at(&self, x: i32, y: i32) -> f64;
}

struct TauriRegistrar<R: tauri::Runtime>(tauri::AppHandle<R>);

impl<R: tauri::Runtime> Registrar for TauriRegistrar<R> {
    fn register(&self, shortcut: Shortcut, handler: Handler) -> Result<(), String> {
        self.0
            .global_shortcut()
            .on_shortcut(shortcut, move |_app, _shortcut, event| {
                if event.state == ShortcutState::Pressed {
                    handler();
                }
            })
            .map_err(|e| e.to_string())
    }

    fn unregister(&self, shortcut: Shortcut) {
        let _ = self.0.global_shortcut().unregister(shortcut);
    }

    fn scale_factor_at(&self, x: i32, y: i32) -> f64 {
        self.0
            .monitor_from_point(x as f64, y as f64)
            .ok()
            .flatten()
            .or_else(|| self.0.primary_monitor().ok().flatten())
            .map(|m| m.scale_factor())
            .filter(|s| *s > 0.0)
            .unwrap_or(1.0)
    }
}

/// Which game owns each registered hotkey id. Also serialises (un)registration
/// across both games' `Shortcuts`.
static OWNERS: std::sync::Mutex<Vec<(u32, Game)>> = std::sync::Mutex::new(Vec::new());

struct Inner {
    game: Game,
    server: Arc<ServerHandle>,
    logger: Arc<Logger>,
    overlay: Arc<dyn OverlayControl>,
    area_tracker: Arc<AreaTracker>,
    tracker: Arc<GameTracker>,
    game_config: Arc<GameConfig>,
    clipboard: Arc<HostClipboard>,
    registrar: Box<dyn Registrar>,
    settings: Mutex<Settings>,
    want_active: AtomicBool,
    /// Actions changed while registered.
    dirty: AtomicBool,
    /// `Some(list)` while this game's shortcuts are registered.
    registered: Mutex<Option<Vec<Shortcut>>>,
}

impl Inner {
    fn spawn_sync(self: &Arc<Self>) {
        let inner = self.clone();
        tauri::async_runtime::spawn_blocking(move || inner.sync_registration());
    }

    /// Bring the registration in line with `want_active` (blocking: the
    /// plugin dispatches to the main thread and waits).
    fn sync_registration(self: &Arc<Self>) {
        let mut owners = OWNERS.lock().unwrap_or_else(|e| e.into_inner());
        let mut registered = self.registered.lock();
        let want = self.want_active.load(Ordering::SeqCst);
        let dirty = self.dirty.swap(false, Ordering::SeqCst);
        if let Some(list) = registered.take_if(|_| !want || dirty) {
            self.unregister_locked(&mut owners, list);
        }
        if want && registered.is_none() {
            *registered = Some(self.register_locked(&mut owners));
        }
    }

    fn register_locked(self: &Arc<Self>, owners: &mut Vec<(u32, Game)>) -> Vec<Shortcut> {
        let actions = self.settings.lock().actions.clone();
        let mut mine: Vec<Shortcut> = Vec::new();
        for entry in actions {
            let Some(shortcut) = keys::shortcut_to_accelerator(&entry.shortcut)
                .and_then(|accel| Shortcut::from_str(&accel).ok())
            else {
                self.logger.write(&format!(
                    "error [Shortcuts] Failed to register a shortcut \"{}\". It is not a valid shortcut.",
                    entry.shortcut
                ));
                continue;
            };
            let id = shortcut.id();
            let failed = format!(
                "error [Shortcuts] Failed to register a shortcut \"{}\". It is already registered by another application.",
                entry.shortcut
            );
            if mine.iter().any(|s| s.id() == id) {
                // same accelerator twice in this game (e.g. kept toggle-overlay duplicates)
                self.logger.write(&failed);
                continue;
            }
            // Owned by the other (now inactive) game: take it over.
            if let Some(pos) = owners.iter().position(|(i, g)| *i == id && *g != self.game) {
                self.registrar.unregister(shortcut);
                owners.remove(pos);
            }

            let is_test_only = matches!(entry.action, Action::TestOnly);
            let handler = make_handler(Arc::downgrade(self), entry);
            match self.registrar.register(shortcut, handler) {
                Ok(()) if is_test_only => self.registrar.unregister(shortcut),
                Ok(()) => {
                    mine.push(shortcut);
                    owners.push((id, self.game));
                }
                Err(_) => self.logger.write(&failed),
            }
        }
        mine
    }

    fn unregister_locked(&self, owners: &mut Vec<(u32, Game)>, list: Vec<Shortcut>) {
        for shortcut in list {
            let id = shortcut.id();
            if let Some(pos) = owners.iter().position(|(i, g)| *i == id && *g == self.game) {
                self.registrar.unregister(shortcut);
                owners.remove(pos);
            }
        }
    }

    async fn run_action(self: Arc<Self>, entry: ShortcutAction) {
        if self.settings.lock().log_keys {
            self.logger.write(&format!(
                "debug [Shortcuts] Action type: {}",
                action_type(&entry.action)
            ));
        }

        for key in keys_to_release(&entry.shortcut, entry.keep_mod_keys.unwrap_or(false)) {
            if let Some(vk) = keys::key_to_vk(&key) {
                input::key_toggle(vk, false);
            }
        }

        match &entry.action {
            Action::ToggleOverlay => {
                self.area_tracker.remove_listeners();
                self.overlay.toggle_active_state();
            }
            Action::PasteInChat { text, send } => {
                type_in_chat(&self.clipboard, text, *send).await;
            }
            Action::TriggerEvent { target } => {
                self.server.send_event(
                    Target::Broadcast,
                    IpcEvent::new(
                        "MAIN->CLIENT::widget-action",
                        serde_json::json!({ "target": target }),
                    ),
                );
            }
            Action::CopyItem {
                focus_overlay,
                target,
            } => {
                log::info!(
                    "[{}] hotkey {:?}: copy item for {target} (focus overlay: {focus_overlay})",
                    self.game.id(),
                    entry.shortcut
                );
                self.copy_item(&entry, target, *focus_overlay).await;
            }
            Action::TestOnly => {}
        }
    }

    async fn copy_item(
        self: &Arc<Self>,
        entry: &ShortcutAction,
        target: &str,
        focus_overlay: bool,
    ) {
        let position = {
            let inner = self.clone();
            // cursor + monitor lookup (the latter waits for the main thread)
            tauri::async_runtime::spawn_blocking(move || {
                let (x, y) = input::cursor_pos();
                let scale = inner.registrar.scale_factor_at(x, y);
                physical_to_dip(x, y, scale)
            })
            .await
            .unwrap_or((0, 0))
        };

        let pressed_mod_keys: Vec<String> = if entry.keep_mod_keys.unwrap_or(false) {
            entry
                .shortcut
                .split(" + ")
                .filter(|k| is_mod_key(k))
                .map(str::to_string)
                .collect()
        } else {
            Vec::new()
        };
        let copy_keys = copy_item_keys(
            self.game,
            &pressed_mod_keys,
            &self.game_config.show_mods_key(),
        );

        // keys are pressed once the clipboard is prepared
        let result = self
            .clipboard
            .read_item_text(move || press_copy_keys(copy_keys))
            .await;
        let Ok(clipboard) = result else {
            return;
        };

        self.area_tracker.remove_listeners();
        self.server.send_event(
            Target::LastActive,
            IpcEvent::new(
                "MAIN->CLIENT::item-text",
                serde_json::json!({
                    "target": target,
                    "clipboard": clipboard,
                    "position": { "x": position.0, "y": position.1 },
                    "focusOverlay": focus_overlay,
                }),
            ),
        );
        if target == "price-check" {
            // Esc in the game closes it, also after a click back into the game.
            self.area_tracker.price_check_shown();
        }
        if focus_overlay && self.overlay.was_used_recently() {
            self.overlay.assert_overlay_active();
        }
    }

    fn on_input(&self, event: InputEvent) {
        match event {
            InputEvent::KeyDown {
                vk,
                ctrl,
                alt,
                shift,
            } => {
                if self.settings.lock().log_keys {
                    self.logger.write(&format!(
                        "debug [Shortcuts] Keydown {}",
                        event_to_string(vk, ctrl, shift, alt)
                    ));
                }
            }
            InputEvent::KeyUp { vk, .. } => {
                if self.settings.lock().log_keys {
                    let name = keys::vk_to_log_name(vk).unwrap_or("not_supported_key");
                    self.logger
                        .write(&format!("debug [Shortcuts] Keyup {name}"));
                }
            }
            InputEvent::Wheel {
                x,
                y,
                rotation,
                ctrl,
            } => {
                if !ctrl
                    || !self.settings.lock().stash_scroll
                    || !self.tracker.is_focused(self.game)
                {
                    return;
                }
                let bounds = self.tracker.bounds(self.game);
                let sidebar = self.tracker.ui_sidebar_width(self.game);
                if !is_stash_area(x, y, bounds, sidebar) {
                    if rotation > 0 {
                        tap("ArrowRight", false);
                    } else if rotation < 0 {
                        tap("ArrowLeft", false);
                    }
                }
            }
            InputEvent::MouseMove { .. } | InputEvent::MouseDown { .. } => {}
        }
    }
}

fn make_handler(inner: Weak<Inner>, entry: ShortcutAction) -> Handler {
    Arc::new(move || {
        // event-loop thread: never block here
        if let Some(inner) = inner.upgrade() {
            let entry = entry.clone();
            tauri::async_runtime::spawn(inner.run_action(entry));
        }
    })
}

fn spawn_input_listener(inner: Weak<Inner>, mut rx: broadcast::Receiver<InputEvent>) {
    tauri::async_runtime::spawn(async move {
        loop {
            let event = match rx.recv().await {
                Ok(event) => event,
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => break,
            };
            let Some(inner) = inner.upgrade() else { break };
            inner.on_input(event);
        }
    });
}

fn tap(key: &str, ctrl: bool) {
    if let Some(vk) = keys::key_to_vk(key) {
        let mods: &[Vk] = if ctrl { &[keys::VK_CTRL] } else { &[] };
        input::key_tap(vk, mods);
    }
}

/// `pressKeysToCopyItemText`: hold the modifiers, tap C, release them
/// (PoE 2: release after 10 ms, the game was dropping immediate releases).
fn press_copy_keys(keys_: CopyKeys) {
    let vks: Vec<Vk> = keys_
        .hold
        .iter()
        .filter_map(|k| keys::key_to_vk(k))
        .collect();
    for vk in &vks {
        input::key_toggle(*vk, true);
    }
    // finally press `C` to copy text
    tap("C", false);

    let release = move || {
        for vk in vks.iter().rev() {
            input::key_toggle(*vk, false);
        }
    };
    if keys_.release_delay_ms == 0 {
        release();
    } else {
        let delay = keys_.release_delay_ms;
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(delay)).await;
            release();
        });
    }
}

/// `typeInChat` (text-box.ts), throttled by `restore_shortly`.
pub async fn type_in_chat(clipboard: &HostClipboard, text: &str, send: bool) {
    let steps = type_in_chat_steps(text, send);
    clipboard
        .restore_shortly(move |clip| {
            for step in steps {
                match step {
                    ChatStep::WriteClipboard(text) => clip.write_text(&text)?,
                    ChatStep::Tap { key, ctrl } => tap(key, ctrl),
                }
            }
            Ok(())
        })
        .await;
}

// ---------------------------------------------------------------------------
// Pure logic (unit tested)

/// Hotkeys the game itself uses.
pub const RESERVED_SHORTCUTS: [&str; 11] = [
    "Ctrl + C",
    "Ctrl + V",
    "Ctrl + A",
    "Ctrl + F",
    "Ctrl + Enter",
    "Home",
    "Delete",
    "Enter",
    "ArrowUp",
    "ArrowRight",
    "ArrowLeft",
];

#[derive(Debug, Clone)]
pub struct FilteredActions {
    pub actions: Vec<ShortcutAction>,
    /// Log lines, in order.
    pub log: Vec<String>,
}

pub fn action_type(action: &Action) -> &'static str {
    match action {
        Action::CopyItem { .. } => "copy-item",
        Action::TriggerEvent { .. } => "trigger-event",
        Action::ToggleOverlay => "toggle-overlay",
        Action::PasteInChat { .. } => "paste-in-chat",
        Action::TestOnly => "test-only",
    }
}

/// `updateActions` filtering. PoE 2 adds the `test-only` probe for the copy
/// shortcut (`Ctrl + C` merged with the show-mods key) and reserves it;
/// PoE 1 always copies with `Ctrl + C` (3.29), so it has neither.
pub fn filter_actions(
    game: Game,
    mut actions: Vec<ShortcutAction>,
    show_mods_key: &str,
) -> FilteredActions {
    let mut log = Vec::new();
    let mut all: HashSet<String> = RESERVED_SHORTCUTS.iter().map(|s| s.to_string()).collect();

    if game == Game::Poe2 {
        let copy_item_shortcut = merge_two_hotkeys("Ctrl + C", show_mods_key);
        if copy_item_shortcut != "Ctrl + C" {
            actions.push(ShortcutAction {
                shortcut: copy_item_shortcut.clone(),
                keep_mod_keys: None,
                action: Action::TestOnly,
            });
        }
        all.insert(copy_item_shortcut);
    }

    for action in &actions {
        if all.contains(&action.shortcut) && !matches!(action.action, Action::TestOnly) {
            log.push(format!(
                "error [Shortcuts] Hotkey \"{}\" reserved by the game will not be registered.",
                action.shortcut
            ));
        }
    }
    actions.retain(|a| !all.contains(&a.shortcut));

    let mut duplicates = HashSet::new();
    for action in &actions {
        if all.contains(&action.shortcut) {
            log.push(format!(
                "error [Shortcuts] It is not possible to use the same hotkey \"{}\" for multiple actions.",
                action.shortcut
            ));
            duplicates.insert(action.shortcut.clone());
        } else {
            all.insert(action.shortcut.clone());
        }
    }
    actions
        .retain(|a| !duplicates.contains(&a.shortcut) || matches!(a.action, Action::ToggleOverlay));

    FilteredActions { actions, log }
}

/// Keys released when a shortcut fires: with `keepModKeys` only the first
/// non-modifier key, otherwise every key in reverse order.
pub fn keys_to_release(shortcut: &str, keep_mod_keys: bool) -> Vec<String> {
    let keys = shortcut.split(" + ");
    if keep_mod_keys {
        keys.filter(|k| !is_mod_key(k))
            .take(1)
            .map(str::to_string)
            .collect()
    } else {
        let mut all: Vec<String> = keys.map(str::to_string).collect();
        all.reverse();
        all
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyKeys {
    /// Held down (in order) around the `C` tap, released in reverse order.
    pub hold: Vec<String>,
    /// 0 = release right after the tap.
    pub release_delay_ms: u64,
}

/// `pressKeysToCopyItemText` key plan. PoE 1 (3.29+) always copies the
/// advanced description with `Ctrl + C`; PoE 2 merges the show-mods key and
/// releases 10 ms later. Already-pressed modifiers are not toggled.
pub fn copy_item_keys(game: Game, pressed_mod_keys: &[String], show_mods_key: &str) -> CopyKeys {
    let show_mods_key = match game {
        Game::Poe1 => "Ctrl",
        Game::Poe2 => show_mods_key,
    };
    let hold = merge_two_hotkeys("Ctrl + C", show_mods_key)
        .split(" + ")
        .filter(|k| *k != "C")
        .filter(|k| !pressed_mod_keys.iter().any(|p| p == k))
        .map(str::to_string)
        .collect();
    CopyKeys {
        hold,
        release_delay_ms: match game {
            Game::Poe1 => 0,
            Game::Poe2 => 10,
        },
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatStep {
    WriteClipboard(String),
    /// Tap `key`, with Ctrl held if `ctrl`.
    Tap {
        key: &'static str,
        ctrl: bool,
    },
}

const PLACEHOLDER_LAST: &str = "@last";
const AUTO_CLEAR: [char; 6] = [
    '#', // Global
    '%', // Party
    '@', // Whisper
    '$', // Trade
    '&', // Guild
    '/', // Command
];

/// `typeInChat` sequence. The clipboard is always written before any paste.
pub fn type_in_chat_steps(text: &str, send: bool) -> Vec<ChatStep> {
    use ChatStep::*;
    let mut steps = Vec::new();
    if let Some(rest) = text.strip_prefix(PLACEHOLDER_LAST) {
        // `text.slice('@last '.length)`: drop the placeholder and one more char
        let mut chars = rest.chars();
        chars.next();
        steps.push(WriteClipboard(chars.as_str().to_string()));
        steps.push(Tap {
            key: "Enter",
            ctrl: true,
        });
    } else if let Some(rest) = text.strip_suffix(PLACEHOLDER_LAST) {
        steps.push(WriteClipboard(rest.to_string()));
        steps.push(Tap {
            key: "Enter",
            ctrl: true,
        });
        steps.push(Tap {
            key: "Home",
            ctrl: false,
        });
        // press twice to focus input when using controller
        steps.push(Tap {
            key: "Home",
            ctrl: false,
        });
        steps.push(Tap {
            key: "Delete",
            ctrl: false,
        });
    } else {
        steps.push(WriteClipboard(text.to_string()));
        steps.push(Tap {
            key: "Enter",
            ctrl: false,
        });
        if !text.chars().next().is_some_and(|c| AUTO_CLEAR.contains(&c)) {
            steps.push(Tap {
                key: "A",
                ctrl: true,
            });
        }
    }

    steps.push(Tap {
        key: "V",
        ctrl: true,
    });

    if send {
        steps.push(Tap {
            key: "Enter",
            ctrl: false,
        });
        // restore the last chat
        steps.push(Tap {
            key: "Enter",
            ctrl: false,
        });
        steps.push(Tap {
            key: "ArrowUp",
            ctrl: false,
        });
        steps.push(Tap {
            key: "ArrowUp",
            ctrl: false,
        });
        steps.push(Tap {
            key: "Escape",
            ctrl: false,
        });
    }
    steps
}

/// `isStashArea` (physical pixels).
pub fn is_stash_area(x: i32, y: i32, bounds: Option<Rect>, ui_sidebar_width: i32) -> bool {
    let Some(b) = bounds else { return false };
    if x > b.x + ui_sidebar_width {
        return false;
    }
    let (y, top, h) = (y as f64, b.y as f64, b.height as f64);
    y > top + h * 154.0 / 1600.0 && y < top + h * 1192.0 / 1600.0
}

/// `eventToString` for key logging.
pub fn event_to_string(vk: Vk, ctrl: bool, shift: bool, alt: bool) -> String {
    let Some(code) = keys::vk_to_log_name(vk) else {
        return "not_supported_key".into();
    };
    if code == "Shift" || code == "Alt" || code == "Ctrl" {
        return code.into();
    }
    match (ctrl, shift, alt) {
        (true, true, true) => format!("Ctrl + Shift + Alt + {code}"),
        (_, true, true) => format!("Shift + Alt + {code}"),
        (true, true, _) => format!("Ctrl + Shift + {code}"),
        (true, _, true) => format!("Ctrl + Alt + {code}"),
        (_, _, true) => format!("Alt + {code}"),
        (true, _, _) => format!("Ctrl + {code}"),
        (_, true, _) => format!("Shift + {code}"),
        _ => code.into(),
    }
}

/// Electron's `screen.getCursorScreenPoint()` is in DIP; the renderer compares
/// it with `window.screenX` and sends it back in `track-area` (DIP).
pub fn physical_to_dip(x: i32, y: i32, scale: f64) -> (i32, i32) {
    let scale = if scale > 0.0 { scale } else { 1.0 };
    (
        (x as f64 / scale).round() as i32,
        (y as f64 / scale).round() as i32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ChatStep::*;

    fn sa(shortcut: &str, action: Action) -> ShortcutAction {
        ShortcutAction {
            shortcut: shortcut.into(),
            keep_mod_keys: None,
            action,
        }
    }
    fn copy() -> Action {
        Action::CopyItem {
            focus_overlay: true,
            target: "price-check".into(),
        }
    }
    fn trigger(t: &str) -> Action {
        Action::TriggerEvent { target: t.into() }
    }
    fn summary(f: &FilteredActions) -> Vec<(String, &'static str)> {
        f.actions
            .iter()
            .map(|a| (a.shortcut.clone(), action_type(&a.action)))
            .collect()
    }

    #[test]
    fn filter_reserved_and_duplicates() {
        let actions = vec![
            sa("Ctrl + D", copy()),
            sa("Ctrl + C", trigger("x")),
            sa("Enter", Action::ToggleOverlay),
            sa("Shift + Space", Action::ToggleOverlay),
            sa(
                "F5",
                Action::PasteInChat {
                    text: "/hideout".into(),
                    send: true,
                },
            ),
            sa("F5", trigger("y")),
            sa("Alt + W", trigger("a")),
            sa("Alt + W", Action::ToggleOverlay),
            sa("Alt + W", trigger("b")),
        ];
        let f = filter_actions(Game::Poe1, actions, "Alt");
        assert_eq!(
            f.log,
            vec![
                "error [Shortcuts] Hotkey \"Ctrl + C\" reserved by the game will not be registered.",
                "error [Shortcuts] Hotkey \"Enter\" reserved by the game will not be registered.",
                "error [Shortcuts] It is not possible to use the same hotkey \"F5\" for multiple actions.",
                "error [Shortcuts] It is not possible to use the same hotkey \"Alt + W\" for multiple actions.",
                "error [Shortcuts] It is not possible to use the same hotkey \"Alt + W\" for multiple actions.",
            ]
        );
        assert_eq!(
            summary(&f),
            vec![
                ("Ctrl + D".into(), "copy-item"),
                ("Shift + Space".into(), "toggle-overlay"),
                ("Alt + W".into(), "toggle-overlay"),
            ]
        );
    }

    #[test]
    fn poe1_has_no_copy_probe() {
        // PoE 1: Alt is not reserved even though the game's show-mods key is Alt.
        let f = filter_actions(Game::Poe1, vec![sa("Ctrl + Alt + C", trigger("x"))], "Alt");
        assert!(f.log.is_empty());
        assert_eq!(
            summary(&f),
            vec![("Ctrl + Alt + C".into(), "trigger-event")]
        );
    }

    #[test]
    fn poe2_copy_probe() {
        // the probe shortcut is reserved (and, as in the TS code, the probe
        // itself is filtered out silently)
        let f = filter_actions(
            Game::Poe2,
            vec![sa("Ctrl + Alt + C", trigger("x")), sa("D", copy())],
            "Alt",
        );
        assert_eq!(
            f.log,
            vec!["error [Shortcuts] Hotkey \"Ctrl + Alt + C\" reserved by the game will not be registered."]
        );
        assert_eq!(summary(&f), vec![("D".into(), "copy-item")]);

        // show-mods key Ctrl: no probe
        let f = filter_actions(Game::Poe2, vec![sa("Ctrl + Alt + C", trigger("x"))], "Ctrl");
        assert!(f.log.is_empty());
        assert_eq!(f.actions.len(), 1);

        // user test-only actions on reserved keys are dropped without a log line
        let f = filter_actions(Game::Poe2, vec![sa("Ctrl + V", Action::TestOnly)], "Alt");
        assert!(f.log.is_empty() && f.actions.is_empty());
    }

    #[test]
    fn release_rules() {
        assert_eq!(
            keys_to_release("Ctrl + Shift + D", false),
            vec!["D", "Shift", "Ctrl"]
        );
        assert_eq!(keys_to_release("Ctrl + Shift + D", true), vec!["D"]);
        assert_eq!(keys_to_release("F5", true), vec!["F5"]);
        assert!(keys_to_release("Alt", true).is_empty());
    }

    #[test]
    fn copy_keys() {
        // PoE 1 ignores the show-mods key (always Ctrl + C)
        assert_eq!(
            copy_item_keys(Game::Poe1, &[], "Alt"),
            CopyKeys {
                hold: vec!["Ctrl".into()],
                release_delay_ms: 0
            }
        );
        assert_eq!(
            copy_item_keys(Game::Poe1, &["Ctrl".into()], "Alt"),
            CopyKeys {
                hold: vec![],
                release_delay_ms: 0
            }
        );
        assert_eq!(
            copy_item_keys(Game::Poe2, &[], "Alt"),
            CopyKeys {
                hold: vec!["Ctrl".into(), "Alt".into()],
                release_delay_ms: 10
            }
        );
        assert_eq!(
            copy_item_keys(Game::Poe2, &["Alt".into()], "Alt"),
            CopyKeys {
                hold: vec!["Ctrl".into()],
                release_delay_ms: 10
            }
        );
        assert_eq!(
            copy_item_keys(Game::Poe2, &[], "Shift + Alt"),
            CopyKeys {
                hold: vec!["Ctrl".into(), "Shift".into(), "Alt".into()],
                release_delay_ms: 10
            }
        );
        assert_eq!(
            copy_item_keys(Game::Poe2, &[], "Ctrl").hold,
            vec!["Ctrl".to_string()]
        );
        // a non-modifier show-mods key is held too
        assert_eq!(
            copy_item_keys(Game::Poe2, &[], "Z").hold,
            vec!["Ctrl".to_string(), "Z".to_string()]
        );
    }

    #[test]
    fn chat_plain_text() {
        assert_eq!(
            type_in_chat_steps("thanks", false),
            vec![
                WriteClipboard("thanks".into()),
                Tap {
                    key: "Enter",
                    ctrl: false
                },
                Tap {
                    key: "A",
                    ctrl: true
                },
                Tap {
                    key: "V",
                    ctrl: true
                },
            ]
        );
        assert_eq!(
            type_in_chat_steps("thanks", true),
            vec![
                WriteClipboard("thanks".into()),
                Tap {
                    key: "Enter",
                    ctrl: false
                },
                Tap {
                    key: "A",
                    ctrl: true
                },
                Tap {
                    key: "V",
                    ctrl: true
                },
                Tap {
                    key: "Enter",
                    ctrl: false
                },
                Tap {
                    key: "Enter",
                    ctrl: false
                },
                Tap {
                    key: "ArrowUp",
                    ctrl: false
                },
                Tap {
                    key: "ArrowUp",
                    ctrl: false
                },
                Tap {
                    key: "Escape",
                    ctrl: false
                },
            ]
        );
    }

    #[test]
    fn chat_auto_clear_prefixes() {
        for prefix in ["#", "%", "@", "$", "&", "/"] {
            let text = format!("{prefix}hideout");
            for send in [false, true] {
                let steps = type_in_chat_steps(&text, send);
                assert_eq!(steps[0], WriteClipboard(text.clone()));
                assert_eq!(
                    steps[1],
                    Tap {
                        key: "Enter",
                        ctrl: false
                    }
                );
                assert_eq!(
                    steps[2],
                    Tap {
                        key: "V",
                        ctrl: true
                    },
                    "{text}"
                );
                assert!(!steps.contains(&Tap {
                    key: "A",
                    ctrl: true
                }));
                assert_eq!(steps.len(), if send { 8 } else { 3 });
            }
        }
        // "!" is not auto-clear
        assert!(type_in_chat_steps("!x", false).contains(&Tap {
            key: "A",
            ctrl: true
        }));
        // empty text: select-all (text[0] is undefined in JS)
        assert!(type_in_chat_steps("", false).contains(&Tap {
            key: "A",
            ctrl: true
        }));
    }

    #[test]
    fn chat_last_prefix() {
        assert_eq!(
            type_in_chat_steps("@last ty", false),
            vec![
                WriteClipboard("ty".into()),
                Tap {
                    key: "Enter",
                    ctrl: true
                },
                Tap {
                    key: "V",
                    ctrl: true
                }
            ]
        );
        let sent = type_in_chat_steps("@last ty", true);
        assert_eq!(sent.len(), 8);
        assert_eq!(
            sent[3],
            Tap {
                key: "Enter",
                ctrl: false
            }
        );
        assert_eq!(
            sent[7],
            Tap {
                key: "Escape",
                ctrl: false
            }
        );
        assert_eq!(
            type_in_chat_steps("@last", false)[0],
            WriteClipboard("".into())
        );
        // prefix wins over suffix
        assert_eq!(
            type_in_chat_steps("@last hi @last", false)[0],
            WriteClipboard("hi @last".into())
        );
    }

    #[test]
    fn chat_last_suffix() {
        assert_eq!(
            type_in_chat_steps("/invite @last", false),
            vec![
                WriteClipboard("/invite ".into()),
                Tap {
                    key: "Enter",
                    ctrl: true
                },
                Tap {
                    key: "Home",
                    ctrl: false
                },
                Tap {
                    key: "Home",
                    ctrl: false
                },
                Tap {
                    key: "Delete",
                    ctrl: false
                },
                Tap {
                    key: "V",
                    ctrl: true
                },
            ]
        );
        let sent = type_in_chat_steps("/invite @last", true);
        assert_eq!(sent.len(), 11);
        assert_eq!(&sent[6..], &type_in_chat_steps("x", true)[4..]);
    }

    #[test]
    fn chat_keys_exist() {
        for text in ["a", "@last a", "a @last"] {
            for step in type_in_chat_steps(text, true) {
                if let Tap { key, .. } = step {
                    assert!(keys::key_to_vk(key).is_some(), "{key}");
                }
            }
        }
    }

    #[test]
    fn stash_area() {
        let b = Some(Rect {
            x: 0,
            y: 0,
            width: 2560,
            height: 1600,
        });
        let sidebar = 986; // 1600 * 370 / 600
        assert!(is_stash_area(500, 800, b, sidebar));
        assert!(!is_stash_area(1000, 800, b, sidebar));
        assert!(!is_stash_area(500, 154, b, sidebar));
        assert!(is_stash_area(500, 155, b, sidebar));
        assert!(!is_stash_area(500, 1192, b, sidebar));
        assert!(!is_stash_area(500, 800, None, sidebar));
        let off = Some(Rect {
            x: 100,
            y: 100,
            width: 800,
            height: 600,
        });
        assert!(is_stash_area(150, 400, off, 370));
        assert!(!is_stash_area(150, 140, off, 370));
    }

    #[test]
    fn key_event_strings() {
        assert_eq!(event_to_string(65, false, false, false), "A");
        assert_eq!(event_to_string(65, true, false, false), "Ctrl + A");
        assert_eq!(
            event_to_string(65, true, true, true),
            "Ctrl + Shift + Alt + A"
        );
        assert_eq!(event_to_string(65, false, true, true), "Shift + Alt + A");
        assert_eq!(event_to_string(17, true, false, false), "Ctrl");
        assert_eq!(event_to_string(0xA2, true, false, false), "Ctrl");
        assert_eq!(
            event_to_string(0xA3, true, false, false),
            "Ctrl + CtrlRight"
        );
        assert_eq!(
            event_to_string(0xFF, true, false, false),
            "not_supported_key"
        );
    }

    #[test]
    fn dip_conversion() {
        assert_eq!(physical_to_dip(1500, 900, 1.5), (1000, 600));
        assert_eq!(physical_to_dip(10, 20, 1.0), (10, 20));
        assert_eq!(physical_to_dip(10, 20, 0.0), (10, 20));
    }

    #[test]
    fn action_types() {
        assert_eq!(action_type(&copy()), "copy-item");
        assert_eq!(action_type(&Action::ToggleOverlay), "toggle-overlay");
        assert_eq!(action_type(&Action::TestOnly), "test-only");
        assert_eq!(action_type(&trigger("x")), "trigger-event");
        assert_eq!(
            action_type(&Action::PasteInChat {
                text: String::new(),
                send: false
            }),
            "paste-in-chat"
        );
    }
}
