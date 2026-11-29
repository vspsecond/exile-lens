//! AGENT A. Port of `OverlayVisibility.ts`: holding Alt alone hides the overlay
//! (after 85 ms if interactable, else 275 ms); any other key / key up / mouse
//! move shows it again. Sends `MAIN->OVERLAY::visibility {isVisible}` broadcast.
//! Only reacts while this game (or its overlay) is active: hiding is only
//! started then (both games' instances see the same global hook), showing again
//! always works so the overlay can never stay hidden.

use crate::control::OverlayControl;
use crate::input::InputEvent;
use crate::server::ServerHandle;
use crate::types::{IpcEvent, Target};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::broadcast;
use tokio::time::Instant;

const VK_ALT: u16 = 18;
const DELAY_INTERACTABLE: Duration = Duration::from_millis(85);
const DELAY_DEFAULT: Duration = Duration::from_millis(275);

/// The timer state machine of `OverlayVisibility`.
#[derive(Debug)]
struct VisState {
    is_overlay_visible: bool,
    /// `timerId`: deadline of the pending hide.
    timer: Option<Instant>,
}

impl VisState {
    fn new() -> Self {
        Self {
            is_overlay_visible: true,
            timer: None,
        }
    }

    /// Returns `Some(isVisible)` when an event must be sent.
    fn make_visible(&mut self) -> Option<bool> {
        if self.is_overlay_visible && self.timer.is_none() {
            return None;
        }
        if self.timer.is_some() {
            self.timer = None;
            None
        } else {
            self.is_overlay_visible = true;
            Some(true)
        }
    }

    fn make_invisible(&mut self, now: Instant, is_interactable: bool) {
        if !self.is_overlay_visible || self.timer.is_some() {
            return;
        }
        self.timer = Some(
            now + if is_interactable {
                DELAY_INTERACTABLE
            } else {
                DELAY_DEFAULT
            },
        );
    }

    /// The hide timer fired.
    fn on_timer(&mut self) -> Option<bool> {
        self.timer.take()?;
        self.is_overlay_visible = false;
        Some(false)
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Reaction {
    Invisible,
    Visible,
    None,
}

fn classify(e: &InputEvent) -> Reaction {
    match *e {
        InputEvent::KeyDown {
            vk,
            ctrl,
            alt,
            shift,
        } => {
            if alt && !shift && !ctrl && vk == VK_ALT {
                Reaction::Invisible
            } else {
                Reaction::Visible
            }
        }
        InputEvent::KeyUp { alt, .. } | InputEvent::MouseMove { alt, .. } => {
            if !alt {
                Reaction::Visible
            } else {
                Reaction::None
            }
        }
        _ => Reaction::None,
    }
}

pub fn start(
    server: Arc<ServerHandle>,
    overlay: Arc<dyn OverlayControl>,
    mut input: broadcast::Receiver<InputEvent>,
) {
    tauri::async_runtime::spawn(async move {
        let send = |is_visible: bool| {
            server.send_event(
                Target::Broadcast,
                IpcEvent::new(
                    "MAIN->OVERLAY::visibility",
                    serde_json::json!({ "isVisible": is_visible }),
                ),
            );
        };
        let mut st = VisState::new();
        loop {
            let deadline = st.timer;
            tokio::select! {
                ev = input.recv() => match ev {
                    Ok(ev) => match classify(&ev) {
                        Reaction::Invisible => {
                            if overlay.is_game_active() || overlay.is_interactable() {
                                st.make_invisible(Instant::now(), overlay.is_interactable());
                            }
                        }
                        Reaction::Visible => {
                            if let Some(v) = st.make_visible() {
                                send(v);
                            }
                        }
                        Reaction::None => {}
                    },
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                },
                _ = async { tokio::time::sleep_until(deadline.unwrap()).await }, if deadline.is_some() => {
                    if let Some(v) = st.on_timer() {
                        send(v);
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kd(vk: u16, ctrl: bool, alt: bool, shift: bool) -> InputEvent {
        InputEvent::KeyDown {
            vk,
            ctrl,
            alt,
            shift,
        }
    }

    #[test]
    fn classify_events() {
        assert_eq!(
            classify(&kd(VK_ALT, false, true, false)),
            Reaction::Invisible
        );
        assert_eq!(classify(&kd(VK_ALT, true, true, false)), Reaction::Visible);
        assert_eq!(classify(&kd(VK_ALT, false, true, true)), Reaction::Visible);
        assert_eq!(classify(&kd(0x44, false, true, false)), Reaction::Visible);
        assert_eq!(
            classify(&InputEvent::KeyUp {
                vk: VK_ALT,
                ctrl: false,
                alt: false,
                shift: false
            }),
            Reaction::Visible
        );
        assert_eq!(
            classify(&InputEvent::KeyUp {
                vk: 0x44,
                ctrl: false,
                alt: true,
                shift: false
            }),
            Reaction::None
        );
        assert_eq!(
            classify(&InputEvent::MouseMove {
                x: 0,
                y: 0,
                ctrl: false,
                alt: true
            }),
            Reaction::None
        );
        assert_eq!(
            classify(&InputEvent::MouseMove {
                x: 0,
                y: 0,
                ctrl: false,
                alt: false
            }),
            Reaction::Visible
        );
        assert_eq!(
            classify(&InputEvent::MouseDown { x: 0, y: 0 }),
            Reaction::None
        );
    }

    #[test]
    fn hold_alt_hides_after_delay() {
        let now = Instant::now();
        let mut st = VisState::new();
        // Visible and no timer: make_visible is a no-op.
        assert_eq!(st.make_visible(), None);
        st.make_invisible(now, false);
        assert_eq!(st.timer, Some(now + DELAY_DEFAULT));
        // Repeated Alt keydown does not restart the timer.
        st.make_invisible(now + Duration::from_millis(50), false);
        assert_eq!(st.timer, Some(now + DELAY_DEFAULT));
        assert_eq!(st.on_timer(), Some(false));
        assert!(!st.is_overlay_visible);
        // Already invisible: no new timer.
        st.make_invisible(now, false);
        assert_eq!(st.timer, None);
        // Key up shows again with an event.
        assert_eq!(st.make_visible(), Some(true));
        assert!(st.is_overlay_visible);
    }

    #[test]
    fn release_before_timeout_cancels() {
        let now = Instant::now();
        let mut st = VisState::new();
        st.make_invisible(now, true);
        assert_eq!(st.timer, Some(now + DELAY_INTERACTABLE));
        // Cancelled without sending an event.
        assert_eq!(st.make_visible(), None);
        assert_eq!(st.timer, None);
        assert!(st.is_overlay_visible);
        assert_eq!(st.on_timer(), None);
    }
}
