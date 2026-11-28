//! AGENT A. Port of `OverlayVisibility.ts`: holding Alt alone hides the overlay
//! (after 85 ms if interactable, else 275 ms); any other key / key up / mouse
//! move shows it again. Sends `MAIN->OVERLAY::visibility {isVisible}` broadcast.
//! Only reacts while this game (or its overlay) is active.

use crate::control::OverlayControl;
use crate::input::InputEvent;
use crate::server::ServerHandle;
use std::sync::Arc;
use tokio::sync::broadcast;

pub fn start(
    _server: Arc<ServerHandle>,
    _overlay: Arc<dyn OverlayControl>,
    _input: broadcast::Receiver<InputEvent>,
) {
    todo!("agent A")
}
