//! Trait that lets shortcuts / visibility / area tracking drive the overlay
//! without depending on its window implementation. Implemented by
//! `overlay::GameOverlay` (port of `OverlayWindow.ts`).

pub trait OverlayControl: Send + Sync {
    /// `assertOverlayActive`: make the overlay interactable and focused.
    fn assert_overlay_active(&self);
    /// `assertGameActive`: give focus back to the game, overlay click-through.
    fn assert_game_active(&self);
    /// `toggleActiveState` (overlay hotkey).
    fn toggle_active_state(&self);
    fn is_interactable(&self) -> bool;
    /// Last `CLIENT->MAIN::used-recently` said the overlay (not a browser tab) is in use.
    fn was_used_recently(&self) -> bool;
    /// The game window of this overlay is the foreground window.
    fn is_game_active(&self) -> bool;
    /// The overlay window (HWND as isize), once created.
    fn overlay_hwnd(&self) -> Option<isize>;
}
