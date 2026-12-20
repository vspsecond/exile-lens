//! Port of `WidgetAreaTracker.ts`.
//! On `OVERLAY->MAIN::track-area {holdKey, closeThreshold, from, area, dpr}`
//! (DIP coords): convert to physical (multiply by dpr), then watch mouse
//! move/down: moving farther than threshold without the hold key ->
//! `MAIN->OVERLAY::hide-exclusive-widget`; entering the area (or clicking in
//! it) -> overlay active; leaving it while interactable -> game active.
//! Prices of a screen read (Expedition tome) close with the game's panel:
//! on Esc, which still reaches the game, or on a click in the game.

use crate::control::OverlayControl;
use crate::game_window::GameTracker;
use crate::input::{self, InputEvent, WantsMouse};
use crate::server::ServerHandle;
use crate::types::{Game, IpcEvent, Target};
use parking_lot::Mutex;
use serde::Deserialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::broadcast;

#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
struct Point {
    x: f64,
    y: f64,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
struct Area {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TrackAreaPayload {
    hold_key: String,
    close_threshold: f64,
    from: Point,
    area: Area,
    dpr: f64,
}

/// Tracking options in physical screen pixels.
#[derive(Debug, Clone, PartialEq)]
struct Tracking {
    hold_key: String,
    close_threshold: f64,
    from: Point,
    area: Area,
}

impl Tracking {
    /// Windows branch of the TS: `closeThreshold * dpr`, `dipToScreenPoint(from)`,
    /// `dipToScreenRect(round(area))` (approximated as multiplying by `dpr`).
    fn from_payload(p: &TrackAreaPayload) -> Self {
        let dpr = if p.dpr.is_finite() && p.dpr > 0.0 {
            p.dpr
        } else {
            1.0
        };
        Tracking {
            hold_key: p.hold_key.clone(),
            close_threshold: p.close_threshold * dpr,
            from: Point {
                x: (p.from.x * dpr).round(),
                y: (p.from.y * dpr).round(),
            },
            area: Area {
                x: (p.area.x.round() * dpr).round(),
                y: (p.area.y.round() * dpr).round(),
                width: (p.area.width.round() * dpr).round(),
                height: (p.area.height.round() * dpr).round(),
            },
        }
    }
}

fn is_point_inside_rect(x: f64, y: f64, r: &Area) -> bool {
    x > r.x && x < r.x + r.width && y > r.y && y < r.y + r.height
}

#[derive(Debug, PartialEq, Eq)]
enum Action {
    None,
    /// Send `hide-exclusive-widget` and stop tracking.
    HideWidget,
    /// `assertOverlayActive`, keep tracking.
    ActivateOverlay,
    /// Stop tracking and `assertOverlayActive`.
    StopAndActivateOverlay,
    /// Stop tracking and `assertGameActive`.
    StopAndActivateGame,
}

/// `handleMouseMove`.
fn on_mouse_move(
    t: &Tracking,
    x: i32,
    y: i32,
    ctrl: bool,
    alt: bool,
    is_interactable: bool,
) -> Action {
    let modifier = if ctrl {
        Some("Ctrl")
    } else if alt {
        Some("Alt")
    } else {
        None
    };
    let (x, y) = (f64::from(x), f64::from(y));
    if !is_interactable && modifier != Some(t.hold_key.as_str()) {
        let distance = (x - t.from.x).hypot(y - t.from.y);
        if distance > t.close_threshold {
            Action::HideWidget
        } else {
            Action::None
        }
    } else if is_point_inside_rect(x, y, &t.area) {
        Action::ActivateOverlay
    } else if is_interactable {
        Action::StopAndActivateGame
    } else {
        Action::None
    }
}

/// `handleMouseDown`.
fn on_mouse_down(t: &Tracking, x: i32, y: i32) -> Action {
    if is_point_inside_rect(f64::from(x), f64::from(y), &t.area) {
        Action::StopAndActivateOverlay
    } else {
        Action::None
    }
}

pub struct AreaTracker {
    tracking: Mutex<Option<Tracking>>,
    /// On with `tracking` or `screen_text_prices`; changed under that lock.
    mouse: WantsMouse,
    game: Game,
    tracker: Arc<GameTracker>,
    /// Game window for which Escape is held back (closes the price check).
    escape_hwnd: Mutex<Option<isize>>,
    /// Prices of a screen read are shown over the game panel they belong to.
    screen_text_prices: AtomicBool,
}

const VK_ESCAPE: u16 = 0x1B;

/// Closes the game panel under the prices of a screen read: Esc (not held
/// back, so the game closes the panel too) or a click (its close button, a
/// page or rune in it, the world).
fn closes_game_panel(ev: &InputEvent) -> bool {
    matches!(
        *ev,
        InputEvent::KeyDown {
            vk: VK_ESCAPE,
            ctrl: false,
            alt: false,
            shift: false,
        } | InputEvent::MouseDown { .. }
    )
}

impl AreaTracker {
    pub fn new(
        server: Arc<ServerHandle>,
        overlay: Arc<dyn OverlayControl>,
        mut input: broadcast::Receiver<InputEvent>,
        tracker: Arc<GameTracker>,
        game: Game,
    ) -> Arc<Self> {
        let this = Arc::new(AreaTracker {
            tracking: Mutex::new(None),
            mouse: WantsMouse::default(),
            game,
            tracker,
            escape_hwnd: Mutex::new(None),
            screen_text_prices: AtomicBool::new(false),
        });
        let mut events = server.subscribe();
        let tracker = this.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                tokio::select! {
                    ev = events.recv() => match ev {
                        Ok(ev) if ev.name == "OVERLAY->MAIN::track-area" => {
                            match serde_json::from_value::<TrackAreaPayload>(ev.payload) {
                                Ok(p) => {
                                    let mut tracking = tracker.tracking.lock();
                                    *tracking = Some(Tracking::from_payload(&p));
                                    tracker.mouse.set(true);
                                    drop(tracking);
                                    tracker.grab_escape();
                                }
                                Err(err) => log::warn!("[WidgetAreaTracker] bad track-area payload: {err}"),
                            }
                        }
                        Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                        Err(broadcast::error::RecvError::Closed) => break,
                    },
                    ev = input.recv() => match ev {
                        Ok(ev) => tracker.handle_input(&ev, &server, overlay.as_ref()),
                        Err(broadcast::error::RecvError::Lagged(_)) => {}
                        Err(broadcast::error::RecvError::Closed) => break,
                    },
                }
            }
        });
        this
    }

    fn handle_input(&self, ev: &InputEvent, server: &ServerHandle, overlay: &dyn OverlayControl) {
        if closes_game_panel(ev)
            && self.screen_text_prices.load(Ordering::Relaxed)
            && overlay.is_game_active()
        {
            log::info!(
                "[{}] closing the screen-text prices with the game panel",
                self.game.id()
            );
            self.hide_widget(server);
            return;
        }
        if let InputEvent::KeyDown {
            vk: VK_ESCAPE,
            ctrl,
            alt,
            shift,
        } = *ev
        {
            if !(ctrl || alt || shift) && self.escape_hwnd.lock().is_some() {
                if overlay.is_interactable() {
                    // The overlay itself handles this Esc (back to the game,
                    // which hides the price check): just stop holding Esc.
                    self.remove_listeners();
                    return;
                }
                if overlay.is_game_active() {
                    // Esc in the game closes the open price check (the hook
                    // keeps that key press away from the game).
                    self.close_widget(server);
                    return;
                }
            }
        }
        let action = {
            let guard = self.tracking.lock();
            let Some(t) = guard.as_ref() else { return };
            match *ev {
                InputEvent::MouseMove { x, y, ctrl, alt } => {
                    on_mouse_move(t, x, y, ctrl, alt, overlay.is_interactable())
                }
                InputEvent::MouseDown { x, y } => on_mouse_down(t, x, y),
                _ => Action::None,
            }
        };
        match action {
            Action::None => {}
            Action::HideWidget => self.close_widget(server),
            Action::ActivateOverlay => overlay.assert_overlay_active(),
            Action::StopAndActivateOverlay => {
                self.remove_listeners();
                overlay.assert_overlay_active();
            }
            Action::StopAndActivateGame => {
                self.remove_listeners();
                overlay.assert_game_active();
            }
        }
    }

    pub fn remove_listeners(&self) {
        {
            let mut tracking = self.tracking.lock();
            *tracking = None;
            self.screen_text_prices.store(false, Ordering::Relaxed);
            self.mouse.set(false);
        }
        if let Some(hwnd) = self.escape_hwnd.lock().take() {
            input::clear_escape_grab(hwnd);
        }
    }

    fn close_widget(&self, server: &ServerHandle) {
        log::info!(
            "[{}] closing price check (Esc or mouse moved away)",
            self.game.id()
        );
        self.hide_widget(server);
    }

    fn hide_widget(&self, server: &ServerHandle) {
        server.send_event(
            Target::Broadcast,
            IpcEvent::new(
                "MAIN->OVERLAY::hide-exclusive-widget",
                serde_json::Value::Null,
            ),
        );
        self.remove_listeners();
    }

    /// A price check was just shown (with or without overlay focus): from now
    /// on Esc in the game closes it.
    pub fn price_check_shown(&self) {
        self.grab_escape();
    }

    /// Prices of a screen read were just shown over a game panel, without
    /// overlay focus: they close with that panel (Esc or a click in the game).
    pub fn screen_text_shown(&self) {
        let _tracking = self.tracking.lock();
        self.screen_text_prices.store(true, Ordering::Relaxed);
        self.mouse.set(true);
    }

    fn grab_escape(&self) {
        let hwnd = self.tracker.hwnd(self.game);
        log::info!(
            "[{}] price check shown: tracking area, Esc grab on game window {hwnd:?}",
            self.game.id()
        );
        if let Some(hwnd) = hwnd {
            *self.escape_hwnd.lock() = Some(hwnd);
            input::set_escape_grab(hwnd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tracking() -> Tracking {
        Tracking::from_payload(&TrackAreaPayload {
            hold_key: "Ctrl".into(),
            close_threshold: 40.0,
            from: Point { x: 100.0, y: 100.0 },
            area: Area {
                x: 200.4,
                y: 50.0,
                width: 100.0,
                height: 60.0,
            },
            dpr: 1.5,
        })
    }

    #[test]
    fn hit_test_is_strict() {
        let a = Area {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        };
        assert!(is_point_inside_rect(5.0, 5.0, &a));
        assert!(!is_point_inside_rect(0.0, 5.0, &a));
        assert!(!is_point_inside_rect(10.0, 5.0, &a));
        assert!(!is_point_inside_rect(5.0, 10.0, &a));
    }

    #[test]
    fn move_beyond_threshold_hides() {
        let t = tracking();
        // Within 60px of (150,150): nothing.
        assert_eq!(
            on_mouse_move(&t, 190, 150, false, false, false),
            Action::None
        );
        // Beyond threshold without hold key.
        assert_eq!(
            on_mouse_move(&t, 211, 150, false, false, false),
            Action::HideWidget
        );
        // Alt is not the hold key (Ctrl).
        assert_eq!(
            on_mouse_move(&t, 211, 150, false, true, false),
            Action::HideWidget
        );
        // Ctrl wins over Alt when both are held.
        assert_eq!(on_mouse_move(&t, 211, 150, true, true, false), Action::None);
    }

    #[test]
    fn hold_key_enters_area() {
        let t = tracking();
        // Holding Ctrl, inside area -> overlay active (keeps tracking).
        assert_eq!(
            on_mouse_move(&t, 350, 100, true, false, false),
            Action::ActivateOverlay
        );
        // Holding Ctrl outside area, not interactable -> nothing.
        assert_eq!(
            on_mouse_move(&t, 500, 500, true, false, false),
            Action::None
        );
        // Interactable and inside (no modifier) -> stays active.
        assert_eq!(
            on_mouse_move(&t, 350, 100, false, false, true),
            Action::ActivateOverlay
        );
        // Interactable and leaves -> game active.
        assert_eq!(
            on_mouse_move(&t, 500, 500, false, false, true),
            Action::StopAndActivateGame
        );
    }

    #[test]
    fn click_in_area() {
        let t = tracking();
        assert_eq!(on_mouse_down(&t, 350, 100), Action::StopAndActivateOverlay);
        assert_eq!(on_mouse_down(&t, 0, 0), Action::None);
    }
}
