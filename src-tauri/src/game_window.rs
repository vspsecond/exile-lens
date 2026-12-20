//! Port of electron-overlay-window `src/lib/windows.c` + `GameWindow.ts`.
//!
//! A dedicated thread with a message loop and SetWinEventHook
//! (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND, EVENT_OBJECT_NAMECHANGE on
//! the foreground window, EVENT_OBJECT_DESTROY on an attached game window) and a
//! timer that follows the position of that window. EVENT_OBJECT_LOCATIONCHANGE
//! would also report every move of the cursor over it. A window belongs to a game when its title equals
//! that game's title EXACTLY. Emits events with the game's client area in
//! physical screen pixels (GetClientRect + ClientToScreen).
//! `has_access = Some(false)` when the game runs elevated and we don't.
//!
//! Both games are tracked at once: every foreground change runs the
//! `check_and_handle_window` logic of windows.c once per game. The
//! `GameWindow.ts` `isActive` flag (which the overlay also changes) lives in
//! `overlay::GameOverlay`; `is_focused` here is the raw native focus state.

use crate::types::{Game, Rect};
use parking_lot::Mutex;
use std::sync::{Arc, OnceLock};
use tokio::sync::{broadcast, watch};

#[derive(Debug, Clone)]
pub enum GameWindowEvent {
    Attach {
        game: Game,
        has_access: Option<bool>,
        bounds: Rect,
    },
    Focus {
        game: Game,
    },
    Blur {
        game: Game,
    },
    Detach {
        game: Game,
    },
    MoveResize {
        game: Game,
        bounds: Rect,
    },
}

impl GameWindowEvent {
    pub fn game(&self) -> Game {
        match self {
            GameWindowEvent::Attach { game, .. }
            | GameWindowEvent::Focus { game }
            | GameWindowEvent::Blur { game }
            | GameWindowEvent::Detach { game }
            | GameWindowEvent::MoveResize { game, .. } => *game,
        }
    }
}

/// State shared between the hook thread and readers.
#[derive(Debug, Clone, Default)]
struct TargetShared {
    title: String,
    /// HWND as isize, 0 = not attached.
    hwnd: isize,
    focused: bool,
    /// Last known bounds (kept after detach, like `OverlayController.targetBounds`).
    bounds: Option<Rect>,
}

struct Inner {
    targets: Mutex<[TargetShared; 2]>,
    tx: broadcast::Sender<GameWindowEvent>,
    /// Current (validated) foreground window, as isize.
    fg_tx: watch::Sender<isize>,
    /// Hook thread id (0 until started).
    thread_id: Mutex<u32>,
}

fn idx(game: Game) -> usize {
    match game {
        Game::Poe1 => 0,
        Game::Poe2 => 1,
    }
}

pub struct GameTracker {
    inner: Arc<Inner>,
}

static TRACKER: OnceLock<Arc<GameTracker>> = OnceLock::new();

impl GameTracker {
    /// Starts tracking with the default titles (`Game::default_window_title`).
    /// Idempotent: later calls return the same tracker.
    pub fn start() -> Arc<Self> {
        TRACKER
            .get_or_init(|| {
                let (tx, _) = broadcast::channel(256);
                let (fg_tx, _) = watch::channel(0isize);
                let targets = Game::ALL.map(|g| TargetShared {
                    title: g.default_window_title().to_string(),
                    ..Default::default()
                });
                let inner = Arc::new(Inner {
                    targets: Mutex::new(targets),
                    tx,
                    fg_tx,
                    thread_id: Mutex::new(0),
                });
                #[cfg(windows)]
                win::spawn(inner.clone());
                Arc::new(GameTracker { inner })
            })
            .clone()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<GameWindowEvent> {
        self.inner.tx.subscribe()
    }

    /// The validated foreground window (HWND as isize), updated from the same
    /// hook thread right after the per-game events for that change were sent.
    pub fn subscribe_foreground(&self) -> watch::Receiver<isize> {
        self.inner.fg_tx.subscribe()
    }

    /// From `HostConfig.windowTitle`. An empty title keeps the default title.
    pub fn set_title(&self, game: Game, title: &str) {
        let title = if title.is_empty() {
            game.default_window_title()
        } else {
            title
        };
        let changed = {
            let mut targets = self.inner.targets.lock();
            let t = &mut targets[idx(game)];
            if t.title != title {
                t.title = title.to_string();
                true
            } else {
                false
            }
        };
        if changed {
            #[cfg(windows)]
            win::request_recheck(&self.inner);
        }
    }

    pub fn bounds(&self, game: Game) -> Option<Rect> {
        self.inner.targets.lock()[idx(game)].bounds
    }

    pub fn is_focused(&self, game: Game) -> bool {
        self.inner.targets.lock()[idx(game)].focused
    }

    /// Game window handle (HWND as isize), if attached.
    pub fn hwnd(&self, game: Game) -> Option<isize> {
        let h = self.inner.targets.lock()[idx(game)].hwnd;
        (h != 0).then_some(h)
    }

    /// `ow_focus_target`: SetForegroundWindow(game hwnd).
    pub fn focus_game(&self, game: Game) {
        if let Some(hwnd) = self.hwnd(game) {
            #[cfg(windows)]
            win::set_foreground(hwnd);
            #[cfg(not(windows))]
            let _ = hwnd;
        }
    }

    /// `uiSidebarWidth` (370px at 800x600 => ratio of height).
    pub fn ui_sidebar_width(&self, game: Game) -> i32 {
        sidebar_width(self.bounds(game).map(|b| b.height).unwrap_or(0))
    }
}

/// The program a window belongs to. Asks Windows only for the path (what the
/// Task Manager shows), with no access to the program itself.
#[cfg(windows)]
pub fn exe_of_window(hwnd: isize) -> Option<std::path::PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, HWND};
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

    let mut pid = 0;
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: plain queries; the handle is closed on every path.
    unsafe {
        GetWindowThreadProcessId(HWND(hwnd as *mut _), Some(&mut pid));
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let result = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(process);
        result.ok()?;
    }
    Some(std::ffi::OsString::from_wide(&buf[..len as usize]).into())
}

#[cfg(not(windows))]
pub fn exe_of_window(_hwnd: isize) -> Option<std::path::PathBuf> {
    None
}

fn sidebar_width(height: i32) -> i32 {
    // sidebar is 370px at 800x600
    let ratio = 370.0 / 600.0;
    (f64::from(height) * ratio).round() as i32
}

/// What `check_and_handle_window` decides for one target, given the window that
/// became foreground (or `None` for the destroy case). Pure part of windows.c.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct CheckOutcome {
    blur: bool,
    detach: bool,
    /// Same window refocused.
    focus: bool,
    /// Go on and compare the title of `hwnd` (possible attach).
    check_title: bool,
}

fn check_window(
    target_hwnd: isize,
    is_focused: bool,
    is_destroyed: bool,
    hwnd: isize,
) -> CheckOutcome {
    let mut out = CheckOutcome::default();
    if target_hwnd != 0 {
        if target_hwnd != hwnd {
            out.blur = is_focused;
            out.detach = is_destroyed;
        } else {
            out.focus = !is_focused;
            return out;
        }
    }
    out.check_title = true;
    out
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use windows::core::w;
    use windows::Win32::Foundation::{
        GetLastError, SetLastError, ERROR_ACCESS_DENIED, HWND, LPARAM, POINT, RECT, WIN32_ERROR,
        WPARAM,
    };
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::System::Variant::{VariantClear, VARIANT, VT_I4};
    use windows::Win32::UI::Accessibility::{
        AccessibleObjectFromEvent, IAccessible, SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK,
    };
    use windows::Win32::UI::HiDpi::{
        SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetClientRect, GetForegroundWindow, GetMessageW, GetWindowTextLengthW,
        GetWindowTextW, GetWindowThreadProcessId, IsHungAppWindow, PostMessageW,
        PostThreadMessageW, RegisterWindowMessageW, SetForegroundWindow, SetTimer,
        TranslateMessage, CHILDID_SELF, EVENT_OBJECT_DESTROY, EVENT_OBJECT_NAMECHANGE,
        EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND, MSG, OBJID_WINDOW, STATE_SYSTEM_FOCUSED,
        WINEVENT_OUTOFCONTEXT, WM_APP,
    };

    const OW_FOREGROUND_TIMER_MS: u32 = 83; // 12 fps
    /// No game is open: only a missed start is looked for.
    const NO_GAME_TIMER_MS: u32 = 500;
    const WM_RECHECK: u32 = WM_APP + 0x45;

    #[derive(Debug, Clone, Copy)]
    enum Ev {
        WinEvent {
            event: u32,
            hwnd: isize,
            id_object: i32,
            id_child: i32,
        },
        Timer,
        Recheck,
    }

    #[derive(Default)]
    struct Target {
        hwnd: isize,
        destroy_hook: Option<HWINEVENTHOOK>,
        is_focused: bool,
        is_destroyed: bool,
    }

    pub(super) struct HookState {
        inner: Arc<Inner>,
        targets: [Target; 2],
        foreground_window: isize,
        fg_namechange_hook: Option<HWINEVENTHOOK>,
        uipi_test_msg: u32,
    }

    thread_local! {
        static STATE: RefCell<Option<HookState>> = const { RefCell::new(None) };
        static QUEUE: RefCell<VecDeque<Ev>> = const { RefCell::new(VecDeque::new()) };
        static BUSY: Cell<bool> = const { Cell::new(false) };
    }

    fn h(v: isize) -> HWND {
        HWND(v as *mut core::ffi::c_void)
    }

    pub(super) fn spawn(inner: Arc<Inner>) {
        let res = std::thread::Builder::new()
            .name("game-window-tracker".into())
            .spawn(move || unsafe { hook_thread(inner) });
        if let Err(err) = res {
            log::error!("[game_window] failed to start tracker thread: {err}");
        }
    }

    pub(super) fn request_recheck(inner: &Inner) {
        let tid = *inner.thread_id.lock();
        if tid != 0 {
            let _ = unsafe { PostThreadMessageW(tid, WM_RECHECK, WPARAM(0), LPARAM(0)) };
        }
    }

    pub(super) fn set_foreground(hwnd: isize) {
        let _ = unsafe { SetForegroundWindow(h(hwnd)) };
    }

    /// Process events one at a time: Win32 calls made while handling may pump
    /// messages and re-enter the callbacks; those are queued.
    fn dispatch(ev: Ev) {
        QUEUE.with_borrow_mut(|q| q.push_back(ev));
        if BUSY.get() {
            return;
        }
        BUSY.set(true);
        while let Some(ev) = QUEUE.with_borrow_mut(|q| q.pop_front()) {
            STATE.with_borrow_mut(|s| {
                if let Some(s) = s.as_mut() {
                    unsafe { s.handle(ev) };
                }
            });
        }
        BUSY.set(false);
    }

    unsafe extern "system" fn hook_proc(
        _hook: HWINEVENTHOOK,
        event: u32,
        hwnd: HWND,
        id_object: i32,
        id_child: i32,
        _thread: u32,
        _time: u32,
    ) {
        dispatch(Ev::WinEvent {
            event,
            hwnd: hwnd.0 as isize,
            id_object,
            id_child,
        });
    }

    unsafe extern "system" fn timer_proc(_hwnd: HWND, _msg: u32, _id: usize, _time: u32) {
        dispatch(Ev::Timer);
    }

    unsafe fn hook_thread(inner: Arc<Inner>) {
        // Physical pixels no matter when the process becomes DPI aware.
        let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // MSAA (AccessibleObjectFromEvent) uses COM.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);

        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(hook_proc),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        SetWinEventHook(
            EVENT_SYSTEM_MINIMIZEEND,
            EVENT_SYSTEM_MINIMIZEEND,
            None,
            Some(hook_proc),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        // FIXES: ForegroundLockTimeout (even when = 0); Also edge cases when apps stealing FG window.
        let mut every_ms = OW_FOREGROUND_TIMER_MS;
        let mut timer = SetTimer(None, 0, every_ms, Some(timer_proc));
        // The thread has a message queue now; `set_title` may post to it.
        *inner.thread_id.lock() = GetCurrentThreadId();

        STATE.with_borrow_mut(|s| *s = Some(HookState::new(inner)));

        // Initial foreground window (like `hook_thread` in windows.c).
        let fg = GetForegroundWindow().0 as isize;
        if fg != 0 {
            dispatch(Ev::WinEvent {
                event: u32::MAX, // internal: "new foreground" without validation
                hwnd: fg,
                id_object: 0,
                id_child: 0,
            });
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.hwnd.0.is_null() && msg.message == WM_RECHECK {
                dispatch(Ev::Recheck);
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
            let game_open = STATE.with_borrow(|s| {
                s.as_ref()
                    .is_some_and(|s| s.targets.iter().any(|t| t.hwnd != 0))
            });
            let wanted_ms = if game_open {
                OW_FOREGROUND_TIMER_MS
            } else {
                NO_GAME_TIMER_MS
            };
            if wanted_ms != every_ms {
                every_ms = wanted_ms;
                // the same timer with another interval
                timer = SetTimer(None, timer, every_ms, Some(timer_proc));
            }
        }
    }

    fn get_title(hwnd: isize) -> Option<String> {
        unsafe {
            SetLastError(WIN32_ERROR(0));
            let len = GetWindowTextLengthW(h(hwnd));
            if len <= 0 {
                return None;
            }
            let mut buf = vec![0u16; len as usize + 1];
            let n = GetWindowTextW(h(hwnd), &mut buf);
            if n <= 0 {
                return None;
            }
            Some(String::from_utf16_lossy(&buf[..n as usize]))
        }
    }

    fn get_content_bounds(hwnd: isize) -> Option<Rect> {
        unsafe {
            let mut rect = RECT::default();
            GetClientRect(h(hwnd), &mut rect).ok()?;
            let mut pt = POINT {
                x: rect.left,
                y: rect.top,
            };
            if !ClientToScreen(h(hwnd), &mut pt).as_bool() {
                return None;
            }
            Some(Rect {
                x: pt.x,
                y: pt.y,
                width: rect.right,
                height: rect.bottom,
            })
        }
    }

    fn msaa_check_window_focused_state(hwnd: isize) -> bool {
        unsafe {
            let mut acc: Option<IAccessible> = None;
            let mut child = VARIANT::default();
            let hr = AccessibleObjectFromEvent(
                h(hwnd),
                OBJID_WINDOW.0 as u32,
                CHILDID_SELF,
                &mut acc,
                &mut child,
            );
            let Some(acc) = acc.filter(|_| hr.is_ok()) else {
                let _ = VariantClear(&mut child);
                return false;
            };
            let mut focused = false;
            if let Ok(mut state) = acc.get_accState(&child) {
                if state.Anonymous.Anonymous.vt == VT_I4 {
                    let val = state.Anonymous.Anonymous.Anonymous.lVal as u32;
                    focused = val & STATE_SYSTEM_FOCUSED != 0;
                }
                let _ = VariantClear(&mut state);
            }
            let _ = VariantClear(&mut child);
            focused
        }
    }

    impl HookState {
        pub(super) fn new(inner: Arc<Inner>) -> Self {
            Self {
                inner,
                targets: Default::default(),
                foreground_window: 0,
                fg_namechange_hook: None,
                uipi_test_msg: unsafe { RegisterWindowMessageW(w!("ELECTRON_OVERLAY_UIPI_TEST")) },
            }
        }

        fn emit(&self, e: GameWindowEvent) {
            #[cfg(debug_assertions)]
            eprintln!("[game_window] {e:?}");
            let _ = self.inner.tx.send(e);
        }

        unsafe fn handle(&mut self, ev: Ev) {
            match ev {
                Ev::Timer => {
                    self.follow_windows();
                    let system_fg = GetForegroundWindow().0 as isize;
                    if self.foreground_window != system_fg
                        && msaa_check_window_focused_state(system_fg)
                    {
                        self.handle_new_foreground(system_fg);
                    }
                }
                Ev::Recheck => {
                    let fg = self.foreground_window;
                    self.handle_new_foreground(fg);
                }
                Ev::WinEvent {
                    event,
                    hwnd,
                    id_object,
                    id_child,
                } => {
                    let is_self = id_object == OBJID_WINDOW.0 && id_child == CHILDID_SELF as i32;
                    match event {
                        u32::MAX => self.handle_new_foreground(hwnd),
                        EVENT_OBJECT_DESTROY => {
                            for game in Game::ALL {
                                if is_self && hwnd != 0 && hwnd == self.targets[idx(game)].hwnd {
                                    self.targets[idx(game)].is_destroyed = true;
                                    self.check_and_handle_window(0, game);
                                }
                            }
                        }
                        EVENT_OBJECT_NAMECHANGE => {
                            if is_self && hwnd == self.foreground_window {
                                let fg = self.foreground_window;
                                for game in Game::ALL {
                                    self.check_and_handle_window(fg, game);
                                }
                                self.publish_foreground();
                            }
                        }
                        EVENT_SYSTEM_FOREGROUND | EVENT_SYSTEM_MINIMIZEEND => {
                            // checks if window is really gained focus
                            // REASON: if multiple foreground windows switching too fast in short period,
                            //         Windows sends EVENT_SYSTEM_FOREGROUND for them but MAY NOT actually
                            //         focus window, so the focus is left on previous foreground window,
                            //         but from the point of hook we think that focus is changed.
                            if GetForegroundWindow().0 as isize != hwnd
                                && !msaa_check_window_focused_state(hwnd)
                            {
                                return; // false positive
                            }
                            self.handle_new_foreground(hwnd);
                        }
                        _ => {}
                    }
                }
            }
        }

        pub(super) unsafe fn handle_new_foreground(&mut self, hwnd: isize) {
            #[cfg(debug_assertions)]
            eprintln!(
                "[game_window] foreground {hwnd:#x} title={:?}",
                get_title(hwnd)
            );
            self.foreground_window = hwnd;
            if let Some(hook) = self.fg_namechange_hook.take() {
                let _ = UnhookWinEvent(hook);
            }
            let is_target = self.targets.iter().any(|t| t.hwnd != 0 && t.hwnd == hwnd);
            if hwnd != 0 && !is_target {
                let tid = GetWindowThreadProcessId(h(hwnd), None);
                let hook = SetWinEventHook(
                    EVENT_OBJECT_NAMECHANGE,
                    EVENT_OBJECT_NAMECHANGE,
                    None,
                    Some(hook_proc),
                    0,
                    tid,
                    WINEVENT_OUTOFCONTEXT,
                );
                if !hook.is_invalid() {
                    self.fg_namechange_hook = Some(hook);
                }
            }
            for game in Game::ALL {
                self.check_and_handle_window(hwnd, game);
            }
            self.publish_foreground();
        }

        fn publish_foreground(&self) {
            let fg = self.foreground_window;
            self.inner.fg_tx.send_if_modified(|v| {
                if *v != fg {
                    *v = fg;
                    true
                } else {
                    false
                }
            });
        }

        fn sync_shared(&self, game: Game, bounds: Option<Rect>) {
            let t = &self.targets[idx(game)];
            let mut shared = self.inner.targets.lock();
            let s = &mut shared[idx(game)];
            s.hwnd = t.hwnd;
            s.focused = t.is_focused;
            if bounds.is_some() {
                s.bounds = bounds;
            }
        }

        pub(super) fn follow_windows(&mut self) {
            for game in Game::ALL {
                let hwnd = self.targets[idx(game)].hwnd;
                if hwnd == 0 {
                    continue;
                }
                let Some(bounds) = get_content_bounds(hwnd) else {
                    continue;
                };
                if self.inner.targets.lock()[idx(game)].bounds != Some(bounds) {
                    self.sync_shared(game, Some(bounds));
                    self.emit(GameWindowEvent::MoveResize { game, bounds });
                }
            }
        }

        fn has_uipi_access(&self, hwnd: isize) -> bool {
            unsafe {
                SetLastError(WIN32_ERROR(0));
                let _ = PostMessageW(Some(h(hwnd)), self.uipi_test_msg, WPARAM(0), LPARAM(0));
                GetLastError() != ERROR_ACCESS_DENIED
            }
        }

        fn unhook_target(&mut self, game: Game) {
            let t = &mut self.targets[idx(game)];
            if let Some(hook) = t.destroy_hook.take() {
                let _ = unsafe { UnhookWinEvent(hook) };
            }
        }

        unsafe fn check_and_handle_window(&mut self, hwnd: isize, game: Game) {
            // ignore fake ghost windows
            if hwnd != 0 && IsHungAppWindow(h(hwnd)).as_bool() {
                return;
            }
            let i = idx(game);
            let t = &self.targets[i];
            let out = check_window(t.hwnd, t.is_focused, t.is_destroyed, hwnd);
            if out.blur {
                self.targets[i].is_focused = false;
                self.sync_shared(game, None);
                self.emit(GameWindowEvent::Blur { game });
            }
            if out.detach {
                self.unhook_target(game);
                self.targets[i].hwnd = 0;
                self.targets[i].is_destroyed = false;
                self.sync_shared(game, None);
                self.emit(GameWindowEvent::Detach { game });
            }
            if out.focus {
                self.targets[i].is_focused = true;
                self.sync_shared(game, None);
                self.emit(GameWindowEvent::Focus { game });
            }
            if !out.check_title || hwnd == 0 {
                return;
            }

            let Some(title) = get_title(hwnd) else { return };
            let wanted = self.inner.targets.lock()[i].title.clone();
            if title != wanted {
                return;
            }

            self.unhook_target(game);
            self.targets[i].hwnd = hwnd;
            self.targets[i].is_destroyed = false;

            let tid = GetWindowThreadProcessId(h(hwnd), None);
            if tid == 0 {
                return;
            }
            let destroy = SetWinEventHook(
                EVENT_OBJECT_DESTROY,
                EVENT_OBJECT_DESTROY,
                None,
                Some(hook_proc),
                0,
                tid,
                WINEVENT_OUTOFCONTEXT,
            );
            self.targets[i].destroy_hook = (!destroy.is_invalid()).then_some(destroy);

            let has_access = self.has_uipi_access(hwnd);
            if let Some(bounds) = get_content_bounds(hwnd) {
                self.targets[i].is_focused = true;
                self.sync_shared(game, Some(bounds));
                self.emit(GameWindowEvent::Attach {
                    game,
                    has_access: Some(has_access),
                    bounds,
                });
                self.emit(GameWindowEvent::Focus { game });
            } else {
                // something went wrong, did the target window die right after becoming active?
                self.unhook_target(game);
                self.targets[i].hwnd = 0;
                self.targets[i].is_focused = false;
                self.sync_shared(game, None);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_window_logic() {
        // Not attached: only title check.
        assert_eq!(
            check_window(0, false, false, 5),
            CheckOutcome {
                check_title: true,
                ..Default::default()
            }
        );
        // Same window, not focused -> focus, no title check.
        assert_eq!(
            check_window(5, false, false, 5),
            CheckOutcome {
                focus: true,
                ..Default::default()
            }
        );
        // Same window, already focused -> nothing.
        assert_eq!(check_window(5, true, false, 5), CheckOutcome::default());
        // Other window while focused -> blur, then title check.
        assert_eq!(
            check_window(5, true, false, 7),
            CheckOutcome {
                blur: true,
                check_title: true,
                ..Default::default()
            }
        );
        // Destroyed -> blur + detach.
        assert_eq!(
            check_window(5, true, true, 0),
            CheckOutcome {
                blur: true,
                detach: true,
                check_title: true,
                ..Default::default()
            }
        );
    }
    /// With a window of our own that is never activated.
    #[cfg(windows)]
    #[test]
    fn follows_the_window() {
        use windows::core::w;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER,
            WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
        };
        let (tx, mut events) = broadcast::channel(16);
        let targets = Game::ALL.map(|g| TargetShared {
            title: format!("{} test window", g.id()),
            ..Default::default()
        });
        let inner = Arc::new(Inner {
            targets: Mutex::new(targets),
            tx,
            fg_tx: watch::channel(0).0,
            thread_id: Mutex::new(0),
        });
        let rect = |x, y, width, height| Rect {
            x,
            y,
            width,
            height,
        };
        // SAFETY: the window is made, moved and destroyed on this thread.
        let moved = unsafe {
            let hwnd = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!("poe2 test window"),
                WS_POPUP,
                -3000,
                -3000,
                300,
                200,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let mut state = win::HookState::new(inner.clone());
            state.handle_new_foreground(hwnd.0 as isize);
            state.follow_windows();
            SetWindowPos(
                hwnd,
                None,
                -2900,
                -3000,
                320,
                200,
                SWP_NOACTIVATE | SWP_NOZORDER,
            )
            .unwrap();
            state.follow_windows();
            state.follow_windows();
            DestroyWindow(hwnd).unwrap();
            state.follow_windows();
            rect(-2900, -3000, 320, 200)
        };
        let mut got = Vec::new();
        while let Ok(event) = events.try_recv() {
            got.push(match event {
                GameWindowEvent::Attach { game, bounds, .. } => ("attach", game, Some(bounds)),
                GameWindowEvent::Focus { game } => ("focus", game, None),
                GameWindowEvent::MoveResize { game, bounds } => ("move", game, Some(bounds)),
                GameWindowEvent::Blur { game } => ("blur", game, None),
                GameWindowEvent::Detach { game } => ("detach", game, None),
            });
        }
        let game = Game::Poe2;
        assert_eq!(
            got,
            [
                ("attach", game, Some(rect(-3000, -3000, 300, 200))),
                ("focus", game, None),
                ("move", game, Some(moved)),
            ]
        );
        assert_eq!(inner.targets.lock()[idx(game)].bounds, Some(moved));
    }
}
