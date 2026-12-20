//! Port of `OverlayWindow.ts` (PoE 2 version: hideOverlayOnBlur,
//! render-state) + the window half of electron-overlay-window (`index.js`).
//!
//! One `GameOverlay` per game: a transparent, frameless, skip-taskbar,
//! always-on-top WebView window loading the game's UI URL, user agent with
//! " ExileLens" appended (the UI treats that like Electron). Created lazily
//! on the first Attach of its game. Click-through (`set_ignore_cursor_events`)
//! except while interactable. Follows game bounds (physical -> logical by scale
//! factor, throttled ~30 fps). Attach: show inactive, on top. Blur: hide unless
//! focus moved to the overlay. Detach: hide.
//! Sends `MAIN->OVERLAY::overlay-attached` / `focus-change` like the TS code,
//! listens to `OVERLAY->MAIN::focus-game`, `CLIENT->MAIN::used-recently`,
//! `OVERLAY->MAIN::render-state`.
//! Escape / Ctrl+W / overlay key while the overlay is focused: handled from the
//! low-level keyboard hook (input.rs) while the overlay is the foreground window.
//! Elevated game (has_access = false): message box like the TS code.
//! Windows built here must go through `hardening::harden_window` and
//! `hardening::navigation_allowed`.
//!
//! Implementation notes:
//! - The decisions of `OverlayWindow.ts` + `index.js` are a pure state machine
//!   (`Machine`) that returns window operations (`Op`); `GameOverlay` runs them.
//! - After creation the window is shown / hidden / made click-through / moved
//!   with plain Win32 calls (physical pixels, never activating) instead of the
//!   Tauri setters: tao's `show()` activates the window (SW_SHOW) once the
//!   creation-time "don't focus" marker is gone, and its style bookkeeping
//!   would re-hide a window shown behind its back. Tauri is used only to build
//!   the window.
//! - `GameWindow.ts` `isActive` (+ 'active-change') is `subscribe_game_active`
//!   / `OverlayControl::is_game_active`.
//! - WebView2 runs the page in other processes. When one of them dies, the
//!   overlay is started again (`recover`): the page is reloaded, or, without
//!   its browser process, the window is built anew.

use crate::control::OverlayControl;
use crate::game_window::{GameTracker, GameWindowEvent};
use crate::input::InputEvent;
use crate::logger::Logger;
use crate::notice::Notice;
use crate::server::ServerHandle;
use crate::types::{Game, IpcEvent, Rect, Target};
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{broadcast, mpsc, watch};
use tokio::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FocusNext {
    Overlay,
    Target,
}

/// Window / IPC side effects decided by `Machine`.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Op {
    /// `showInactive()` + `setAlwaysOnTop(true, 'screen-saver')`.
    ShowInactive,
    Hide,
    /// `setIgnoreMouseEvents`.
    IgnoreMouse(bool),
    /// `electronWindow.focus()`.
    FocusOverlay,
    /// `lib.focusTarget()`.
    FocusGame,
    /// `updateOverlayBounds()` right now.
    UpdateBounds,
    FocusChange {
        game: bool,
        overlay: bool,
        using_hotkey: bool,
    },
    OverlayAttached,
    NoAccessDialog,
    /// `GameWindow.isActive` changed.
    GameActive(bool),
}

/// State of `OverlayWindow.ts` + `OverlayController` (index.js) + `GameWindow.isActive`.
#[derive(Debug)]
struct Machine {
    // OverlayWindow.ts
    is_interactable: bool,
    was_used_recently: bool,
    overlay_key: String,
    is_overlay_key_used: bool,
    should_show_overlay: bool,
    hide_overlay_on_blur: bool,
    // GameWindow.ts
    game_active: bool,
    // index.js
    target_has_focus: bool,
    focus_next: Option<FocusNext>,
    target_bounds: Rect,
    // window
    has_window: bool,
    visible: bool,
}

impl Machine {
    fn new() -> Self {
        Machine {
            is_interactable: false,
            was_used_recently: true,
            overlay_key: "Shift + Space".into(),
            is_overlay_key_used: false,
            should_show_overlay: true,
            hide_overlay_on_blur: false,
            game_active: false,
            target_has_focus: false,
            focus_next: None,
            target_bounds: Rect::default(),
            has_window: false,
            visible: false,
        }
    }

    fn show(&mut self, ops: &mut Vec<Op>) {
        ops.push(Op::ShowInactive);
        self.visible = true;
    }

    fn hide(&mut self, ops: &mut Vec<Op>) {
        ops.push(Op::Hide);
        self.visible = false;
    }

    // ---- GameWindow.ts ----

    fn set_game_active(&mut self, active: bool, ops: &mut Vec<Op>) {
        if self.game_active != active {
            self.game_active = active;
            ops.push(Op::GameActive(active));
            self.handle_poe_window_active_change(active, ops);
        }
    }

    // ---- OverlayWindow.ts ----

    fn assert_overlay_active(&mut self, ops: &mut Vec<Op>) {
        if !self.is_interactable {
            self.is_interactable = true;
            // onOverlayActive
            self.show_overlay(ops);
            self.activate_overlay(ops);
            self.set_game_active(false, ops);
        }
    }

    fn assert_game_active(&mut self, ops: &mut Vec<Op>) {
        if self.is_interactable {
            self.is_interactable = false;
            self.focus_target(ops);
            self.set_game_active(true, ops);
            // onGameActive
            self.sync_window_visibility(ops);
        }
    }

    fn toggle_active_state(&mut self, ops: &mut Vec<Op>) {
        self.is_overlay_key_used = true;
        if self.is_interactable {
            self.assert_game_active(ops);
        } else {
            self.assert_overlay_active(ops);
        }
    }

    /// `handleExtraCommands` after the key code was formatted.
    fn extra_command(&mut self, code: &str, ops: &mut Vec<Op>) {
        match code {
            "Escape" | "Ctrl + W" => self.assert_game_active(ops),
            c if c == self.overlay_key => self.toggle_active_state(ops),
            _ => {}
        }
    }

    fn handle_overlay_attached(&mut self, has_access: Option<bool>, ops: &mut Vec<Op>) {
        if has_access == Some(false) {
            ops.push(Op::NoAccessDialog);
        } else {
            ops.push(Op::OverlayAttached);
        }
        self.sync_window_visibility(ops);
    }

    fn handle_poe_window_active_change(&mut self, is_active: bool, ops: &mut Vec<Op>) {
        if is_active && self.is_interactable {
            self.is_interactable = false;
        }
        ops.push(Op::FocusChange {
            game: is_active,
            overlay: self.is_interactable,
            using_hotkey: self.is_overlay_key_used,
        });
        self.is_overlay_key_used = false;
        self.sync_window_visibility(ops);
    }

    fn sync_window_visibility(&mut self, ops: &mut Vec<Op>) {
        if !self.has_window || !self.hide_overlay_on_blur {
            return;
        }
        if self.is_interactable || (self.should_show_overlay && self.game_active) {
            self.show_overlay(ops);
        } else if self.visible {
            self.hide(ops);
        }
    }

    fn show_overlay(&mut self, ops: &mut Vec<Op>) {
        if !self.has_window || self.visible || !self.hide_overlay_on_blur {
            return;
        }
        self.show(ops);
    }

    fn render_state(&mut self, should_show: bool, ops: &mut Vec<Op>) {
        self.should_show_overlay = should_show;
        self.sync_window_visibility(ops);
    }

    // ---- index.js (OverlayController) ----

    fn activate_overlay(&mut self, ops: &mut Vec<Op>) {
        if !self.has_window {
            return; // "tracking mode"
        }
        self.focus_next = Some(FocusNext::Overlay);
        ops.push(Op::IgnoreMouse(false));
        ops.push(Op::FocusOverlay);
    }

    fn focus_target(&mut self, ops: &mut Vec<Op>) {
        self.focus_next = Some(FocusNext::Target);
        if self.has_window {
            ops.push(Op::IgnoreMouse(true));
        }
        ops.push(Op::FocusGame);
    }

    fn on_attach(&mut self, has_access: Option<bool>, bounds: Rect, ops: &mut Vec<Op>) {
        self.target_has_focus = true;
        if self.has_window {
            ops.push(Op::IgnoreMouse(true));
            self.show(ops);
        }
        self.target_bounds = bounds;
        ops.push(Op::UpdateBounds);
        self.handle_overlay_attached(has_access, ops);
    }

    fn on_focus(&mut self, ops: &mut Vec<Op>) {
        self.focus_next = None;
        self.target_has_focus = true;
        if self.has_window {
            ops.push(Op::IgnoreMouse(true));
            if !self.visible {
                self.show(ops);
            }
        }
        self.set_game_active(true, ops);
    }

    /// `overlay_focused`: the overlay is the foreground window right now.
    fn on_blur(&mut self, overlay_focused: bool, ops: &mut Vec<Op>) {
        self.target_has_focus = false;
        if self.has_window && self.focus_next != Some(FocusNext::Overlay) && !overlay_focused {
            self.hide(ops);
        }
        self.set_game_active(false, ops);
    }

    fn on_detach(&mut self, ops: &mut Vec<Op>) {
        self.target_has_focus = false;
        if self.has_window {
            self.hide(ops);
        }
    }

    fn on_moveresize(&mut self, bounds: Rect) {
        self.target_bounds = bounds;
    }

    /// Overlay window 'blur'. `target_focused_now`: the tracker already saw the
    /// game window take focus (its Focus event may still be queued for us).
    fn on_overlay_blur(&mut self, target_focused_now: bool, ops: &mut Vec<Op>) {
        let target_has_focus = self.target_has_focus || target_focused_now;
        if self.has_window && !target_has_focus && self.focus_next != Some(FocusNext::Target) {
            self.hide(ops);
        }
    }

    /// Overlay window 'focus'.
    fn on_overlay_focus(&mut self) {
        self.focus_next = None;
    }

    /// Another app (not the game, not the overlay) became the foreground
    /// window: the overlay must stop being interactive and get out of the way,
    /// so it can never cover other apps or pull the game back to the front.
    fn on_foreground_elsewhere(&mut self, ops: &mut Vec<Op>) {
        self.focus_next = None;
        self.target_has_focus = false;
        if self.is_interactable {
            self.is_interactable = false;
            if self.has_window {
                ops.push(Op::IgnoreMouse(true));
            }
            ops.push(Op::FocusChange {
                game: false,
                overlay: false,
                using_hotkey: false,
            });
        }
        if self.has_window && self.visible {
            self.hide(ops);
        }
        if self.game_active {
            self.game_active = false;
            ops.push(Op::GameActive(false));
        }
    }
}

/// `handleExtraCommands` key formatting (`code` already has "Key"/"Digit"
/// stripped, i.e. it is a `KeyToCode` name).
fn format_extra_command(key: &str, ctrl: bool, shift: bool, alt: bool) -> String {
    if shift && alt {
        format!("Shift + Alt + {key}")
    } else if ctrl && shift {
        format!("Ctrl + Shift + {key}")
    } else if ctrl && alt {
        format!("Ctrl + Alt + {key}")
    } else if alt {
        format!("Alt + {key}")
    } else if ctrl {
        format!("Ctrl + {key}")
    } else if shift {
        format!("Shift + {key}")
    } else {
        key.to_string()
    }
}

/// `throttle(34, updateOverlayBounds)` (leading + trailing call).
#[derive(Debug)]
struct Throttle {
    interval: Duration,
    last: Option<Instant>,
    timer: Option<Instant>,
}

#[derive(Debug, PartialEq, Eq)]
enum ThrottleAction {
    Now,
    Wait,
}

impl Throttle {
    fn new(interval: Duration) -> Self {
        Self {
            interval,
            last: None,
            timer: None,
        }
    }

    fn hit(&mut self, now: Instant) -> ThrottleAction {
        if self.timer.is_some() {
            return ThrottleAction::Wait;
        }
        match self.last {
            Some(last) if now.saturating_duration_since(last) < self.interval => {
                self.timer = Some(last + self.interval);
                ThrottleAction::Wait
            }
            _ => {
                self.last = Some(now);
                ThrottleAction::Now
            }
        }
    }

    /// The trailing timer fired: run now.
    fn fire(&mut self, now: Instant) {
        self.timer = None;
        self.last = Some(now);
    }

    /// An immediate (unthrottled) update happened.
    fn reset(&mut self, now: Instant) {
        self.timer = None;
        self.last = Some(now);
    }
}

/// WebView2 default user agent + " ExileLens" (Chrome UA reduction format).
fn build_user_agent(browser_version: &str) -> String {
    let major = browser_version.split('.').next().unwrap_or("0");
    format!(
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) \
         Chrome/{major}.0.0.0 Safari/537.36 Edg/{browser_version} ExileLens"
    )
}

fn no_access_texts(game: Game) -> (&'static str, &'static str, &'static str) {
    match game {
        Game::Poe1 => (
            "error [Overlay] PoE is running with administrator rights",
            "PoE window - No access",
            "Path of Exile is running with administrator rights.\n\nYou need to restart Exile Lens with administrator rights.",
        ),
        Game::Poe2 => (
            "error [Overlay] PoE2 is running with administrator rights",
            "PoE2 window - No access",
            "Path of Exile 2 is running with administrator rights.\n\nYou need to restart Exile Lens with administrator rights.",
        ),
    }
}

/// Which WebView2 process died.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Crash {
    /// The page's own process: the window is there, with an empty page.
    Page,
    /// The main browser process: the WebView in the window is closed.
    Browser,
}

/// Stops an overlay that crashes again and again from restarting forever.
#[derive(Default)]
struct CrashLoop {
    restarts: Vec<Instant>,
}

impl CrashLoop {
    const MAX: usize = 3;
    const WITHIN: Duration = Duration::from_secs(120);

    fn may_restart(&mut self, now: Instant) -> bool {
        self.restarts
            .retain(|t| now.saturating_duration_since(*t) < Self::WITHIN);
        if self.restarts.len() >= Self::MAX {
            return false;
        }
        self.restarts.push(now);
        true
    }
}

type Creator = Box<dyn Fn() -> anyhow::Result<isize> + Send + Sync>;

/// What needs the Tauri app (keeps `GameOverlay` non-generic).
struct WindowActions {
    create: Creator,
    /// Give keyboard focus to the page inside the overlay.
    focus_webview: Box<dyn Fn() + Send + Sync>,
    reload: Box<dyn Fn() + Send + Sync>,
    destroy: Box<dyn Fn() + Send + Sync>,
    /// The window label is free again after `destroy`.
    is_gone: Box<dyn Fn() -> bool + Send + Sync>,
}

pub struct GameOverlay {
    game: Game,
    server: Arc<ServerHandle>,
    logger: Arc<Logger>,
    tracker: Arc<GameTracker>,
    machine: Mutex<Machine>,
    /// Overlay HWND (0 = not created). Only changed under the `machine` lock.
    hwnd: Mutex<isize>,
    ignore_mouse: Mutex<Option<bool>>,
    window: WindowActions,
    told_no_window: AtomicBool,
    game_active_tx: watch::Sender<bool>,
}

/// After the overlay window becomes the foreground window, keyboard focus is
/// still nowhere: move it into the WebView (what Tauri's `set_focus` does).
/// Without this, keys typed into the overlay reached nobody (Esc did nothing).
fn focus_webview_content<R: tauri::Runtime>(app: &tauri::AppHandle<R>, label: &str) {
    use tauri::Manager;
    let Some(window) = app.get_webview_window(label) else {
        return;
    };
    let _ = window.with_webview(|wv| {
        #[cfg(windows)]
        unsafe {
            use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC;
            if let Err(err) = wv.controller().MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC) {
                log::warn!("[overlay] MoveFocus failed: {err}");
            }
        }
        #[cfg(not(windows))]
        let _ = wv;
    });
}

// Note: do not pause WebView rendering (`ICoreWebView2Controller::put_IsVisible`)
// when the overlay hides. The page then counts as hidden and stalls (price
// check data only loaded after a click), and focus changes race with it.

impl GameOverlay {
    pub fn new<R: tauri::Runtime>(
        app: tauri::AppHandle<R>,
        game: Game,
        server: Arc<ServerHandle>,
        logger: Arc<Logger>,
        tracker: Arc<GameTracker>,
        game_events: broadcast::Receiver<GameWindowEvent>,
        input: broadcast::Receiver<InputEvent>,
    ) -> Arc<Self> {
        let url = server.app_url();
        let origin = format!("http://127.0.0.1:{}", server.port);
        let (crash_tx, crashes) = mpsc::unbounded_channel();
        let window = window_actions(app, game, url, origin, crash_tx);
        let (game_active_tx, _) = watch::channel(false);
        let this = Arc::new(GameOverlay {
            game,
            server: server.clone(),
            logger,
            tracker: tracker.clone(),
            machine: Mutex::new(Machine::new()),
            hwnd: Mutex::new(0),
            ignore_mouse: Mutex::new(None),
            window,
            told_no_window: AtomicBool::new(false),
            game_active_tx,
        });
        let server_events = server.subscribe();
        let foreground = tracker.subscribe_foreground();
        let task = this.clone();
        tauri::async_runtime::spawn(async move {
            task.run(game_events, server_events, input, foreground, crashes)
                .await;
        });
        this
    }

    /// From `HostConfig` (overlayKey, hideOverlayOnBlur).
    pub fn update_opts(&self, overlay_key: &str, hide_overlay_on_blur: bool) {
        let mut m = self.machine.lock();
        m.overlay_key = overlay_key.to_string();
        m.hide_overlay_on_blur = hide_overlay_on_blur;
    }

    /// `GameWindow.isActive` and its 'active-change' event: true on game focus
    /// and in `assert_game_active`, false on game blur and in
    /// `assert_overlay_active`. Only changes when the value changes.
    pub fn subscribe_game_active(&self) -> watch::Receiver<bool> {
        self.game_active_tx.subscribe()
    }

    /// Overlay window handle (HWND as isize) once created.
    pub fn hwnd(&self) -> Option<isize> {
        let h = *self.hwnd.lock();
        (h != 0).then_some(h)
    }

    fn with_machine(&self, f: impl FnOnce(&mut Machine, &mut Vec<Op>)) {
        let mut m = self.machine.lock();
        let mut ops = Vec::new();
        f(&mut m, &mut ops);
        // Run under the lock so concurrent callers can't reorder window ops.
        for op in ops {
            self.exec(&m, op);
        }
    }

    fn exec(&self, m: &Machine, op: Op) {
        let hwnd = *self.hwnd.lock();
        if !matches!(op, Op::UpdateBounds) {
            log::info!(
                "[{}] op {op:?} (interactable={})",
                self.game.id(),
                m.is_interactable
            );
        }
        let log_focus = matches!(op, Op::FocusOverlay | Op::FocusGame);
        self.exec_op(m, op, hwnd);
        if log_focus {
            log::info!(
                "[{}]   -> foreground now {}",
                self.game.id(),
                native::describe(native::foreground())
            );
        }
    }

    fn exec_op(&self, m: &Machine, op: Op, hwnd: isize) {
        match op {
            Op::ShowInactive => native::show_inactive(hwnd),
            Op::Hide => native::hide(hwnd),
            Op::IgnoreMouse(ignore) => {
                let mut cur = self.ignore_mouse.lock();
                if *cur != Some(ignore) {
                    native::set_ignore_mouse(hwnd, ignore);
                    *cur = Some(ignore);
                }
            }
            Op::FocusOverlay => {
                native::force_foreground(hwnd);
                (self.window.focus_webview)();
            }
            Op::FocusGame => self.tracker.focus_game(self.game),
            Op::UpdateBounds => native::set_bounds(hwnd, m.target_bounds),
            Op::FocusChange { game, overlay, using_hotkey } => self.server.send_event(
                Target::Broadcast,
                IpcEvent::new(
                    "MAIN->OVERLAY::focus-change",
                    serde_json::json!({ "game": game, "overlay": overlay, "usingHotkey": using_hotkey }),
                ),
            ),
            Op::OverlayAttached => self.server.send_event(
                Target::Broadcast,
                IpcEvent::new("MAIN->OVERLAY::overlay-attached", serde_json::Value::Null),
            ),
            Op::NoAccessDialog => {
                let (log_line, title, text) = no_access_texts(self.game);
                self.logger.write(log_line);
                // dialog.showErrorBox: blocking, so keep it off the async runtime.
                std::thread::spawn(move || native::error_box(title, text));
            }
            Op::GameActive(active) => {
                self.game_active_tx.send_replace(active);
            }
        }
    }

    fn ensure_window(&self) {
        if self.hwnd().is_some() {
            return;
        }
        match (self.window.create)() {
            Ok(hwnd) => {
                *self.hwnd.lock() = hwnd;
                self.machine.lock().has_window = true;
            }
            Err(err) => {
                self.logger.write(&format!(
                    "error [Overlay] failed to create the {} overlay window: {err}",
                    self.game.id()
                ));
                if !self.told_no_window.swap(true, Ordering::SeqCst) {
                    let text = no_window_text(native::webview2_version().is_some());
                    std::thread::spawn(move || native::error_box("Exile Lens", text));
                }
            }
        }
    }

    /// The game window is already there: do what its events would have done.
    fn replay_attach(&self, throttle: &mut Throttle) {
        let game = self.game;
        let (Some(_), Some(bounds)) = (self.tracker.hwnd(game), self.tracker.bounds(game)) else {
            return;
        };
        self.handle_game_event(
            GameWindowEvent::Attach {
                game,
                has_access: None,
                bounds,
            },
            throttle,
        );
        if self.tracker.is_focused(game) {
            self.handle_game_event(GameWindowEvent::Focus { game }, throttle);
        } else {
            self.handle_game_event(GameWindowEvent::Blur { game }, throttle);
        }
    }

    /// A WebView2 process of the overlay died: without this, hotkeys kept
    /// working and nothing was ever shown again until a restart of the app.
    async fn recover(&self, crash: Crash, loop_guard: &mut CrashLoop, throttle: &mut Throttle) {
        self.logger.write(&format!(
            "error [Overlay] the {} overlay stopped working ({crash:?})",
            self.game.id()
        ));
        // the player must not be left with an overlay that takes the clicks
        self.assert_game_active();
        if !loop_guard.may_restart(Instant::now()) {
            self.logger
                .write("error [Overlay] it keeps stopping, not started again");
            let game_window = self.tracker.hwnd(self.game);
            std::thread::spawn(move || {
                // the box takes the keyboard: not while the game has it
                while game_window.is_some_and(native::is_foreground) {
                    std::thread::sleep(Duration::from_millis(500));
                }
                native::error_box("Exile Lens", KEEPS_STOPPING_TEXT);
            });
            return;
        }
        match crash {
            Crash::Page => (self.window.reload)(),
            Crash::Browser => {
                {
                    let mut m = self.machine.lock();
                    m.has_window = false;
                    m.visible = false;
                    *self.hwnd.lock() = 0;
                    *self.ignore_mouse.lock() = None;
                }
                (self.window.destroy)();
                for _ in 0..60 {
                    if (self.window.is_gone)() {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                // without a game window, the next attach builds it
                self.replay_attach(throttle);
            }
        }
        self.server.notice(Notice::OverlayRestarted, None);
    }

    fn handle_game_event(&self, ev: GameWindowEvent, throttle: &mut Throttle) {
        if !matches!(ev, GameWindowEvent::MoveResize { .. }) {
            log::info!("[{}] game window: {ev:?}", self.game.id());
        }
        match ev {
            GameWindowEvent::Attach {
                has_access, bounds, ..
            } => {
                self.ensure_window();
                throttle.reset(Instant::now());
                self.with_machine(|m, ops| m.on_attach(has_access, bounds, ops));
            }
            GameWindowEvent::Focus { .. } => self.with_machine(|m, ops| m.on_focus(ops)),
            GameWindowEvent::Blur { .. } => {
                let overlay_focused = self.hwnd().is_some_and(native::is_foreground);
                self.with_machine(|m, ops| m.on_blur(overlay_focused, ops));
            }
            GameWindowEvent::Detach { .. } => self.with_machine(|m, ops| m.on_detach(ops)),
            GameWindowEvent::MoveResize { bounds, .. } => {
                self.machine.lock().on_moveresize(bounds);
                if throttle.hit(Instant::now()) == ThrottleAction::Now {
                    self.with_machine(|_, ops| ops.push(Op::UpdateBounds));
                }
            }
        }
    }

    fn handle_server_event(&self, ev: IpcEvent) {
        match ev.name.as_str() {
            "OVERLAY->MAIN::focus-game" => self.assert_game_active(),
            "CLIENT->MAIN::used-recently" => {
                if let Some(v) = ev.payload.get("isOverlay").and_then(|v| v.as_bool()) {
                    self.machine.lock().was_used_recently = v;
                }
            }
            "OVERLAY->MAIN::render-state" => {
                if let Some(v) = ev.payload.get("shouldShow").and_then(|v| v.as_bool()) {
                    self.with_machine(|m, ops| m.render_state(v, ops));
                }
            }
            _ => {}
        }
    }

    fn handle_input(&self, ev: InputEvent) {
        let InputEvent::KeyDown {
            vk,
            ctrl,
            alt,
            shift,
        } = ev
        else {
            return;
        };
        let Some(hwnd) = self.hwnd() else { return };
        let Some(key) = crate::keys::vk_to_key(vk) else {
            return;
        };
        let code = format_extra_command(key, ctrl, shift, alt);
        // Only keys typed into the overlay itself (never other apps' keys).
        let foreground = native::is_foreground(hwnd);
        if !foreground {
            return;
        }
        self.with_machine(|m, ops| m.extra_command(&code, ops));
    }

    async fn run(
        self: Arc<Self>,
        mut game_events: broadcast::Receiver<GameWindowEvent>,
        mut server_events: broadcast::Receiver<IpcEvent>,
        mut input: broadcast::Receiver<InputEvent>,
        mut foreground: watch::Receiver<isize>,
        mut crashes: mpsc::UnboundedReceiver<Crash>,
    ) {
        use broadcast::error::RecvError;
        let mut throttle = Throttle::new(Duration::from_millis(34)); // 30fps
        let mut loop_guard = CrashLoop::default();

        // The tracker starts before this task subscribes: if the game was
        // already attached (e.g. it was in front when the app started), replay it.
        self.replay_attach(&mut throttle);

        let mut overlay_focused = false;
        let mut fg_open = true;
        let mut server_open = true;
        let mut input_open = true;
        loop {
            let deadline = throttle.timer;
            tokio::select! {
                ev = game_events.recv() => match ev {
                    Ok(ev) if ev.game() == self.game => self.handle_game_event(ev, &mut throttle),
                    Ok(_) | Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => break,
                },
                ev = server_events.recv(), if server_open => match ev {
                    Ok(ev) => self.handle_server_event(ev),
                    Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => server_open = false,
                },
                ev = input.recv(), if input_open => match ev {
                    Ok(ev) => self.handle_input(ev),
                    Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => input_open = false,
                },
                res = foreground.changed(), if fg_open => {
                    if res.is_err() {
                        fg_open = false;
                        continue;
                    }
                    let fg = *foreground.borrow_and_update();
                    let Some(hwnd) = self.hwnd() else { continue };
                    // WebView2 content windows / popups resolve to the overlay.
                    let fg_root = native::root_owner(fg);
                    let focused = fg_root == hwnd;
                    let game_hwnd = self.tracker.hwnd(self.game);
                    log::info!(
                        "[{}] foreground: {} (overlay={hwnd:#x} game={:#x})",
                        self.game.id(),
                        native::describe(fg),
                        game_hwnd.unwrap_or(0)
                    );
                    if fg != 0 && !focused && Some(fg_root) != game_hwnd && !native::is_own_window(fg) {
                        log::info!("[{}] another app took focus: overlay inactive and hidden", self.game.id());
                        overlay_focused = false;
                        self.with_machine(|m, ops| m.on_foreground_elsewhere(ops));
                        continue;
                    }
                    if focused != overlay_focused {
                        overlay_focused = focused;
                        if focused {
                            self.machine.lock().on_overlay_focus();
                        } else {
                            let target_focused = self.tracker.is_focused(self.game);
                            self.with_machine(|m, ops| m.on_overlay_blur(target_focused, ops));
                        }
                    }
                },
                Some(crash) = crashes.recv() => {
                    self.recover(crash, &mut loop_guard, &mut throttle).await;
                    // both processes can report the same end
                    while crashes.try_recv().is_ok() {}
                },
                _ = async { tokio::time::sleep_until(deadline.unwrap()).await }, if deadline.is_some() => {
                    throttle.fire(Instant::now());
                    self.with_machine(|_, ops| ops.push(Op::UpdateBounds));
                },
            }
        }
    }
}

impl OverlayControl for GameOverlay {
    fn assert_overlay_active(&self) {
        self.with_machine(|m, ops| m.assert_overlay_active(ops));
    }
    fn assert_game_active(&self) {
        self.with_machine(|m, ops| m.assert_game_active(ops));
    }
    fn toggle_active_state(&self) {
        self.with_machine(|m, ops| m.toggle_active_state(ops));
    }
    fn is_interactable(&self) -> bool {
        self.machine.lock().is_interactable
    }
    fn was_used_recently(&self) -> bool {
        self.machine.lock().was_used_recently
    }
    fn is_game_active(&self) -> bool {
        self.machine.lock().game_active
    }
    fn overlay_hwnd(&self) -> Option<isize> {
        self.hwnd()
    }
}

const KEEPS_STOPPING_TEXT: &str = "The overlay keeps stopping, so Exile Lens does not start it again.\n\nQuit Exile Lens with its icon next to the clock and start it again. If that does not help, restart the PC.";

fn no_window_text(has_webview2: bool) -> &'static str {
    if has_webview2 {
        "The overlay window could not be created, so price checks will not show.\n\nQuit Exile Lens with its icon next to the clock and start it again."
    } else {
        "Exile Lens needs Microsoft Edge WebView2, which is not on this PC.\n\nInstall it from https://developer.microsoft.com/microsoft-edge/webview2 (Evergreen Bootstrapper), then start Exile Lens again."
    }
}

/// The window belongs to this app (overlay, trade window, message box).
pub fn is_own_window(hwnd: isize) -> bool {
    hwnd != 0 && native::is_own_window(hwnd)
}

/// For the log: the WebView2 version on this PC.
pub fn webview2_version() -> Option<String> {
    native::webview2_version()
}

fn window_actions<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    game: Game,
    url: String,
    origin: String,
    crash_tx: mpsc::UnboundedSender<Crash>,
) -> WindowActions {
    use tauri::Manager;
    let label = format!("overlay-{}", game.id());
    WindowActions {
        focus_webview: {
            let (app, label) = (app.clone(), label.clone());
            Box::new(move || focus_webview_content(&app, &label))
        },
        reload: {
            let (app, label) = (app.clone(), label.clone());
            Box::new(move || {
                if let Some(window) = app.get_webview_window(&label) {
                    native::reload(&window);
                }
            })
        },
        destroy: {
            let (app, label) = (app.clone(), label.clone());
            Box::new(move || {
                if let Some(window) = app.get_webview_window(&label) {
                    let _ = window.destroy();
                }
            })
        },
        is_gone: {
            let (app, label) = (app.clone(), label.clone());
            Box::new(move || app.get_webview_window(&label).is_none())
        },
        create: Box::new(move || {
            create_overlay_window(&app, &label, &url, &origin, crash_tx.clone())
        }),
    }
}

/// Builds the overlay WebView window (hidden) and returns its HWND.
fn create_overlay_window<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    label: &str,
    url: &str,
    origin: &str,
    crash_tx: mpsc::UnboundedSender<Crash>,
) -> anyhow::Result<isize> {
    use tauri::{WebviewUrl, WebviewWindowBuilder, WindowEvent};

    let nav_origin = origin.to_string();
    let mut builder = WebviewWindowBuilder::new(app, label, WebviewUrl::External(url.parse()?))
        .title("Exile Lens")
        .inner_size(800.0, 600.0)
        .transparent(true)
        .decorations(false)
        .skip_taskbar(true)
        .shadow(false)
        .focused(false)
        .visible(false)
        .always_on_top(true)
        // tao treats the edges of undecorated resizable windows as resize handles.
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .on_navigation(move |u| crate::hardening::navigation_allowed(u, Some(&nav_origin)));
    if let Some(version) = native::webview2_version() {
        builder = builder.user_agent(&build_user_agent(&version));
    }
    let window = builder.build()?;
    crate::hardening::harden_window(&window, Some(origin.to_string()));
    native::watch_processes(&window, crash_tx);

    // Make sure the UA really contains " ExileLens" (fallback: patch + reload).
    native::ensure_user_agent(&window);

    // Alt+F4 while the overlay is focused must not destroy it.
    window.on_window_event(|e| {
        if let WindowEvent::CloseRequested { api, .. } = e {
            api.prevent_close();
        }
    });

    #[cfg(windows)]
    {
        Ok(window.hwnd()?.0 as isize)
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        anyhow::bail!("overlay windows are only supported on Windows")
    }
}

#[cfg(windows)]
mod native {
    use super::Crash;
    use crate::types::Rect;
    use windows::core::{Interface, HSTRING, PWSTR};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::HiDpi::{
        SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowLongPtrW, MessageBoxW, SetForegroundWindow,
        SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, HWND_TOPMOST, MB_ICONERROR, MB_OK,
        MB_SETFOREGROUND, MB_TOPMOST, SWP_ASYNCWINDOWPOS, SWP_HIDEWINDOW, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, WS_EX_LAYERED, WS_EX_TRANSPARENT,
    };

    fn h(v: isize) -> HWND {
        HWND(v as *mut core::ffi::c_void)
    }

    /// Top-level owner of a window: WebView2's content windows (another
    /// process) and popups resolve to the overlay window that hosts them.
    pub fn root_owner(hwnd: isize) -> isize {
        use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GA_ROOTOWNER};
        if hwnd == 0 {
            return 0;
        }
        let root = unsafe { GetAncestor(h(hwnd), GA_ROOTOWNER) }.0 as isize;
        if root == 0 {
            hwnd
        } else {
            root
        }
    }

    /// The window (after `root_owner`) belongs to this process.
    pub fn is_own_window(hwnd: isize) -> bool {
        use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(h(root_owner(hwnd)), Some(&mut pid)) };
        pid != 0 && pid == std::process::id()
    }

    /// For the log: window class, title length and process id (no titles of
    /// other apps are logged).
    pub fn describe(hwnd: isize) -> String {
        use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetWindowThreadProcessId};
        let mut class = [0u16; 128];
        let n = unsafe { GetClassNameW(h(hwnd), &mut class) };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(h(hwnd), Some(&mut pid)) };
        format!(
            "hwnd={hwnd:#x} root={:#x} class={} pid={pid} own={}",
            root_owner(hwnd),
            String::from_utf16_lossy(&class[..n.max(0) as usize]),
            is_own_window(hwnd)
        )
    }

    pub fn is_foreground(hwnd: isize) -> bool {
        hwnd != 0 && root_owner(unsafe { GetForegroundWindow() }.0 as isize) == hwnd
    }

    pub fn foreground() -> isize {
        unsafe { GetForegroundWindow() }.0 as isize
    }

    pub fn show_inactive(hwnd: isize) {
        if hwnd == 0 {
            return;
        }
        let _ = unsafe {
            SetWindowPos(
                h(hwnd),
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_ASYNCWINDOWPOS,
            )
        };
    }

    pub fn hide(hwnd: isize) {
        if hwnd == 0 {
            return;
        }
        let _ = unsafe {
            SetWindowPos(
                h(hwnd),
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE
                    | SWP_NOSIZE
                    | SWP_NOZORDER
                    | SWP_NOACTIVATE
                    | SWP_HIDEWINDOW
                    | SWP_ASYNCWINDOWPOS,
            )
        };
    }

    /// Same styles as tao's `set_ignore_cursor_events`.
    pub fn set_ignore_mouse(hwnd: isize, ignore: bool) {
        if hwnd == 0 {
            return;
        }
        use windows::Win32::UI::WindowsAndMessaging::SWP_FRAMECHANGED;
        unsafe {
            let style = GetWindowLongPtrW(h(hwnd), GWL_EXSTYLE);
            let bits = (WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0) as isize;
            let new = if ignore { style | bits } else { style & !bits };
            if new != style {
                SetWindowLongPtrW(h(hwnd), GWL_EXSTYLE, new);
                // Re-apply the frame like tao's `apply_diff`; without it the
                // WebView content isn't redrawn after WS_EX_LAYERED changes
                // (the price check stayed frozen until the next change).
                let _ = SetWindowPos(
                    h(hwnd),
                    None,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOZORDER | SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
        }
    }

    /// Physical pixels. Applied twice: when the window moves to a monitor
    /// with another DPI, the first move triggers WM_DPICHANGED (which resizes
    /// the window), the second one restores the exact size (like index.js).
    pub fn set_bounds(hwnd: isize, b: Rect) {
        if hwnd == 0 || b.width == 0 || b.height == 0 {
            return;
        }
        // Physical coordinates even on a thread that isn't per-monitor aware.
        let prev =
            unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        for _ in 0..2 {
            let _ = unsafe {
                SetWindowPos(
                    h(hwnd),
                    None,
                    b.x,
                    b.y,
                    b.width,
                    b.height,
                    SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
                )
            };
        }
        if !prev.is_invalid() {
            unsafe { SetThreadDpiAwarenessContext(prev) };
        }
    }

    /// `BrowserWindow.focus()`.
    pub fn force_foreground(hwnd: isize) {
        if hwnd == 0 || is_foreground(hwnd) {
            return;
        }
        // Our process just received the hotkey, so Windows lets it take the
        // foreground; activation completes asynchronously, so trust the return
        // value instead of re-checking GetForegroundWindow right away.
        // No Alt-tap fallback: an injected Alt put the overlay into menu-key
        // mode (price check stalled until a click, Esc swallowed, Win key
        // misbehaving) and can interfere with other apps.
        if !unsafe { SetForegroundWindow(h(hwnd)) }.as_bool() {
            log::info!("[overlay] SetForegroundWindow refused (foreground lock)");
        }
    }

    pub fn error_box(title: &str, text: &str) {
        unsafe {
            MessageBoxW(
                None,
                &HSTRING::from(text),
                &HSTRING::from(title),
                MB_OK | MB_ICONERROR | MB_TOPMOST | MB_SETFOREGROUND,
            );
        }
    }

    pub fn webview2_version() -> Option<String> {
        use webview2_com::Microsoft::Web::WebView2::Win32::GetAvailableCoreWebView2BrowserVersionString;
        let mut out = PWSTR::null();
        unsafe { GetAvailableCoreWebView2BrowserVersionString(None, &mut out) }.ok()?;
        let version = webview2_com::CoTaskMemPWSTR::from(out).to_string();
        (!version.is_empty()).then_some(version)
    }

    pub fn reload<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>) {
        let res = window.with_webview(|pw| {
            let reloaded = unsafe { pw.controller().CoreWebView2().and_then(|w| w.Reload()) };
            if let Err(err) = reloaded {
                log::error!("[overlay] reload failed: {err}");
            }
        });
        if let Err(err) = res {
            log::error!("[overlay] with_webview failed: {err}");
        }
    }

    /// Reports dead WebView2 processes. The handler only sends: windows must
    /// not be built or destroyed inside a WebView2 event.
    pub fn watch_processes<R: tauri::Runtime>(
        window: &tauri::WebviewWindow<R>,
        crash_tx: tokio::sync::mpsc::UnboundedSender<Crash>,
    ) {
        use webview2_com::Microsoft::Web::WebView2::Win32::*;
        use webview2_com::ProcessFailedEventHandler;
        let res = window.with_webview(move |pw| {
            let added = unsafe {
                pw.controller().CoreWebView2().and_then(|core| {
                    let mut token = 0i64;
                    core.add_ProcessFailed(
                        &ProcessFailedEventHandler::create(Box::new(move |_, args| {
                            let Some(args) = args else { return Ok(()) };
                            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                            args.ProcessFailedKind(&mut kind)?;
                            let mut exit_code = 0;
                            if let Ok(args) = args.cast::<ICoreWebView2ProcessFailedEventArgs2>() {
                                let _ = args.ExitCode(&mut exit_code);
                            }
                            log::error!(
                                "[overlay] WebView2 process failed: kind {}, exit code {exit_code}",
                                kind.0
                            );
                            let crash = match kind {
                                COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => {
                                    Crash::Browser
                                }
                                COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => {
                                    Crash::Page
                                }
                                // WebView2 restarts the others itself (GPU, ...);
                                // a page that only hangs can still answer
                                _ => return Ok(()),
                            };
                            let _ = crash_tx.send(crash);
                            Ok(())
                        })),
                        &mut token,
                    )
                })
            };
            if let Err(err) = added {
                log::warn!("[overlay] cannot watch the WebView2 processes: {err}");
            }
        });
        if let Err(err) = res {
            log::warn!("[overlay] with_webview failed: {err}");
        }
    }

    pub fn ensure_user_agent<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>) {
        use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings2;
        let res = window.with_webview(|pw| unsafe {
            let Ok(core) = pw.controller().CoreWebView2() else {
                return;
            };
            let Ok(settings) = core.Settings() else {
                return;
            };
            let Ok(settings) = settings.cast::<ICoreWebView2Settings2>() else {
                return;
            };
            let mut ua = PWSTR::null();
            if settings.UserAgent(&mut ua).is_err() {
                return;
            }
            let ua = webview2_com::CoTaskMemPWSTR::from(ua).to_string();
            if !ua.contains(" ExileLens") {
                let patched = format!("{ua} ExileLens");
                if settings.SetUserAgent(&HSTRING::from(patched)).is_ok() {
                    let _ = core.Reload();
                }
            }
        });
        if let Err(err) = res {
            log::warn!("[Overlay] with_webview failed: {err}");
        }
    }
}

#[cfg(not(windows))]
mod native {
    use crate::types::Rect;
    pub fn is_foreground(_: isize) -> bool {
        false
    }
    pub fn root_owner(hwnd: isize) -> isize {
        hwnd
    }
    pub fn is_own_window(_: isize) -> bool {
        false
    }
    pub fn describe(hwnd: isize) -> String {
        format!("hwnd={hwnd:#x}")
    }
    pub fn foreground() -> isize {
        0
    }
    pub fn show_inactive(_: isize) {}
    pub fn hide(_: isize) {}
    pub fn set_ignore_mouse(_: isize, _: bool) {}
    pub fn set_bounds(_: isize, _: Rect) {}
    pub fn force_foreground(_: isize) {}
    pub fn error_box(_: &str, _: &str) {}
    pub fn webview2_version() -> Option<String> {
        None
    }
    pub fn reload<R: tauri::Runtime>(_: &tauri::WebviewWindow<R>) {}
    pub fn watch_processes<R: tauri::Runtime>(
        _: &tauri::WebviewWindow<R>,
        _: tokio::sync::mpsc::UnboundedSender<super::Crash>,
    ) {
    }
    pub fn ensure_user_agent<R: tauri::Runtime>(_: &tauri::WebviewWindow<R>) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine() -> Machine {
        let mut m = Machine::new();
        m.has_window = true;
        m
    }

    fn run(m: &mut Machine, f: impl FnOnce(&mut Machine, &mut Vec<Op>)) -> Vec<Op> {
        let mut ops = Vec::new();
        f(m, &mut ops);
        ops
    }

    const B: Rect = Rect {
        x: 10,
        y: 20,
        width: 1920,
        height: 1080,
    };

    fn attached() -> Machine {
        let mut m = machine();
        run(&mut m, |m, o| m.on_attach(Some(true), B, o));
        run(&mut m, |m, o| m.on_focus(o));
        m
    }

    #[test]
    fn another_app_taking_focus_makes_overlay_inactive_and_hidden() {
        let mut m = attached();
        run(&mut m, |m, o| m.assert_overlay_active(o));
        assert!(m.is_interactable && m.visible);
        let ops = run(&mut m, |m, o| m.on_foreground_elsewhere(o));
        assert!(!m.is_interactable && !m.visible && !m.game_active);
        assert!(ops.contains(&Op::IgnoreMouse(true)));
        assert!(ops.contains(&Op::Hide));
        // never pulls the game (or the overlay) to the front
        assert!(!ops.contains(&Op::FocusGame) && !ops.contains(&Op::FocusOverlay));
        // nothing left to do the second time
        assert!(run(&mut m, |m, o| m.on_foreground_elsewhere(o)).is_empty());
    }

    #[test]
    fn a_crash_loop_ends() {
        let mut guard = CrashLoop::default();
        let start = Instant::now();
        for s in [0, 10, 20] {
            assert!(guard.may_restart(start + Duration::from_secs(s)));
        }
        assert!(!guard.may_restart(start + Duration::from_secs(30)));
        // crashes far apart are not a loop
        assert!(guard.may_restart(start + Duration::from_secs(125)));
    }

    #[test]
    fn attach_then_focus() {
        let mut m = machine();
        let ops = run(&mut m, |m, o| m.on_attach(Some(true), B, o));
        assert_eq!(
            ops,
            vec![
                Op::IgnoreMouse(true),
                Op::ShowInactive,
                Op::UpdateBounds,
                Op::OverlayAttached
            ]
        );
        assert_eq!(m.target_bounds, B);
        let ops = run(&mut m, |m, o| m.on_focus(o));
        assert_eq!(
            ops,
            vec![
                Op::IgnoreMouse(true),
                Op::GameActive(true),
                Op::FocusChange {
                    game: true,
                    overlay: false,
                    using_hotkey: false
                }
            ]
        );
        assert!(m.game_active);
    }

    #[test]
    fn hotkey_toggles_overlay_and_back() {
        let mut m = attached();
        let ops = run(&mut m, |m, o| m.toggle_active_state(o));
        assert_eq!(
            ops,
            vec![
                Op::IgnoreMouse(false),
                Op::FocusOverlay,
                Op::GameActive(false),
                Op::FocusChange {
                    game: false,
                    overlay: true,
                    using_hotkey: true
                }
            ]
        );
        assert!(m.is_interactable);
        assert_eq!(m.focus_next, Some(FocusNext::Overlay));
        // The game blurs because the overlay took focus: stays visible.
        let ops = run(&mut m, |m, o| m.on_blur(false, o));
        assert!(ops.is_empty(), "{ops:?}");
        m.on_overlay_focus();
        assert_eq!(m.focus_next, None);

        // Overlay key again (from the keyboard hook while the overlay is focused).
        let ops = run(&mut m, |m, o| m.extra_command("Shift + Space", o));
        assert_eq!(
            ops,
            vec![
                Op::IgnoreMouse(true),
                Op::FocusGame,
                Op::GameActive(true),
                Op::FocusChange {
                    game: true,
                    overlay: false,
                    using_hotkey: true
                }
            ]
        );
        assert!(!m.is_interactable);
        // Overlay blur while focus goes to the game: not hidden.
        let ops = run(&mut m, |m, o| m.on_overlay_blur(false, o));
        assert!(ops.is_empty());
        // Native focus event: no active change any more.
        let ops = run(&mut m, |m, o| m.on_focus(o));
        assert_eq!(ops, vec![Op::IgnoreMouse(true)]);
    }

    #[test]
    fn escape_and_ctrl_w_return_to_game() {
        for code in ["Escape", "Ctrl + W"] {
            let mut m = attached();
            run(&mut m, |m, o| m.assert_overlay_active(o));
            let ops = run(&mut m, |m, o| m.extra_command(code, o));
            assert!(ops.contains(&Op::FocusGame));
            assert!(!m.is_interactable);
            assert!(m.game_active);
        }
        // Other keys do nothing; Escape when not interactable does nothing.
        let mut m = attached();
        assert!(run(&mut m, |m, o| m.extra_command("A", o)).is_empty());
        assert!(run(&mut m, |m, o| m.extra_command("Escape", o)).is_empty());
    }

    #[test]
    fn blur_to_other_app_hides() {
        let mut m = attached();
        let ops = run(&mut m, |m, o| m.on_blur(false, o));
        assert_eq!(
            ops,
            vec![
                Op::Hide,
                Op::GameActive(false),
                Op::FocusChange {
                    game: false,
                    overlay: false,
                    using_hotkey: false
                }
            ]
        );
        assert!(!m.visible);
        // Refocus shows again.
        let ops = run(&mut m, |m, o| m.on_focus(o));
        assert_eq!(ops[..2], [Op::IgnoreMouse(true), Op::ShowInactive]);
    }

    #[test]
    fn overlay_blur_to_other_app_hides() {
        let mut m = attached();
        run(&mut m, |m, o| m.assert_overlay_active(o));
        run(&mut m, |m, o| m.on_blur(true, o));
        m.on_overlay_focus();
        // User clicks another app: overlay blur, game not focused.
        let ops = run(&mut m, |m, o| m.on_overlay_blur(false, o));
        assert_eq!(ops, vec![Op::Hide]);
        // ...but not when the tracker already saw the game take focus.
        let mut m = attached();
        run(&mut m, |m, o| m.assert_overlay_active(o));
        run(&mut m, |m, o| m.on_blur(true, o));
        m.on_overlay_focus();
        assert!(run(&mut m, |m, o| m.on_overlay_blur(true, o)).is_empty());
    }

    #[test]
    fn game_focus_while_interactable_resets() {
        let mut m = attached();
        run(&mut m, |m, o| m.assert_overlay_active(o));
        run(&mut m, |m, o| m.on_blur(true, o));
        // User clicks the game directly.
        let ops = run(&mut m, |m, o| m.on_focus(o));
        assert_eq!(
            ops,
            vec![
                Op::IgnoreMouse(true),
                Op::GameActive(true),
                Op::FocusChange {
                    game: true,
                    overlay: false,
                    using_hotkey: false
                }
            ]
        );
        assert!(!m.is_interactable);
    }
}
