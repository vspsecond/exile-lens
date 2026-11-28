//! AGENT A. Port of `WidgetAreaTracker.ts`.
//! On `OVERLAY->MAIN::track-area {holdKey, closeThreshold, from, area, dpr}`
//! (DIP coords): convert to physical (multiply by dpr), then watch mouse
//! move/down: moving farther than threshold without the hold key ->
//! `MAIN->OVERLAY::hide-exclusive-widget`; entering the area (or clicking in
//! it) -> overlay active; leaving it while interactable -> game active.

use crate::control::OverlayControl;
use crate::input::InputEvent;
use crate::server::ServerHandle;
use std::sync::Arc;
use tokio::sync::broadcast;

pub struct AreaTracker;

impl AreaTracker {
    pub fn new(
        _server: Arc<ServerHandle>,
        _overlay: Arc<dyn OverlayControl>,
        _input: broadcast::Receiver<InputEvent>,
    ) -> Arc<Self> {
        todo!("agent A")
    }

    pub fn remove_listeners(&self) {
        todo!("agent A")
    }
}
