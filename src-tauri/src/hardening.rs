//! AGENT B. Port of `main/src/windowing/hardening.ts`, for Tauri/WebView2.
//!
//! - `open_external_safe`: open only http/https URLs in the default browser.
//! - Overlay windows may navigate only within their own origin; new-window
//!   requests go to `open_external_safe` and are denied in-app.
//! - WebView2 permission requests are denied, except clipboard writes
//!   (trade-site "copy whisper" buttons).
//! - `open_trade_browser`: separate window for the built-in trade browser
//!   (replaces Electron's <webview>): http/https only, no Tauri IPC, own data dir.

use tauri::{AppHandle, Runtime, WebviewWindow};

pub fn is_web_url(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

pub fn open_external_safe(_url: &str) {
    todo!("agent B")
}

/// Call right after building any window we create (overlay or trade browser).
/// `allowed_origin`: e.g. `http://127.0.0.1:1234`; `None` = any http(s).
pub fn harden_window<R: Runtime>(_window: &WebviewWindow<R>, _allowed_origin: Option<String>) {
    todo!("agent B")
}

/// Navigation filter for `WebviewWindowBuilder::on_navigation`.
pub fn navigation_allowed(_url: &tauri::Url, _allowed_origin: Option<&str>) -> bool {
    todo!("agent B")
}

pub fn open_trade_browser<R: Runtime>(_app: &AppHandle<R>, _url: &str) -> anyhow::Result<()> {
    todo!("agent B")
}
