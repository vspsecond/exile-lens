//! AGENT B. Port of `main/src/windowing/hardening.ts`, for Tauri/WebView2.
//!
//! - `open_external_safe`: open only http/https URLs in the default browser
//!   (`ShellExecuteW` on a re-serialized URL, never file:, ms-*, or other
//!   protocol handlers that could start programs).
//! - Overlay windows may navigate only within their own origin; other http(s)
//!   navigations are cancelled and opened in the browser. New-window requests
//!   go to `open_external_safe` and are denied in-app.
//! - Every WebView2 permission request is denied (clipboard *writes* need no
//!   permission in WebView2, so the trade site's "copy whisper" still works;
//!   clipboard reads are denied). Downloads, external URI scheme launches and
//!   certificate-error bypasses are cancelled. Host objects and web messages
//!   (`chrome.webview.postMessage`) are disabled; in release builds dev tools,
//!   the default context menu and (overlay windows) browser accelerator keys are
//!   disabled too.
//! - `open_trade_browser`: separate window for the built-in trade browser
//!   (replaces Electron's <webview>): http/https only, no Tauri IPC, own data dir.
//!
//! Usage for windows built elsewhere (overlay): build the window, then call
//! `harden_window(&window, Some(server.origin()))` right away, and pass
//! `on_navigation(move |u| navigation_allowed(u, Some(&origin)))` to the
//! builder. Do NOT set `on_new_window` on the builder (wry then denies new
//! windows itself and `harden_window` opens them in the browser). Event
//! handlers apply immediately; some WebView2 settings (web messages, host
//! objects) apply from the next navigation, so for the strictest setup build
//! with `about:blank`, call `harden_window`, then `navigate` to the app URL
//! (both go through the event loop in order).

use tauri::{AppHandle, Manager, Runtime, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub const TRADE_BROWSER_LABEL: &str = "trade-browser";

pub fn is_web_url(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

/// Parses `url` and returns it re-serialized if it is an http(s) URL with a host.
fn parse_web_url(url: &str) -> Option<Url> {
    let parsed = Url::parse(url.trim()).ok()?;
    let web = matches!(parsed.scheme(), "http" | "https")
        && parsed.host_str().is_some_and(|h| !h.is_empty());
    web.then_some(parsed)
}

pub fn open_external_safe(url: &str) {
    let Some(parsed) = parse_web_url(url) else {
        log::warn!("[hardening] refused to open a non-web URL externally");
        return;
    };
    let href = parsed.to_string();
    // ShellExecute can block (and needs COM): run it off the caller's thread.
    std::thread::spawn(move || shell_open(&href));
}

#[cfg(windows)]
fn shell_open(href: &str) {
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    // SAFETY: plain Win32 calls with valid, NUL-terminated wide strings that
    // outlive the calls; COM is initialized/uninitialized on this thread only.
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let file = HSTRING::from(href);
        let res = ShellExecuteW(
            None,
            w!("open"),
            &file,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        // values <= 32 are errors
        if res.0 as usize <= 32 {
            log::warn!("[hardening] ShellExecuteW failed ({})", res.0 as usize);
        }
        if com.is_ok() {
            CoUninitialize();
        }
    }
}

#[cfg(not(windows))]
fn shell_open(href: &str) {
    let _ = std::process::Command::new("xdg-open").arg(href).spawn();
}

/// Call right after building any window we create (overlay or trade browser).
/// `allowed_origin`: e.g. `http://127.0.0.1:1234`; `None` = any http(s).
pub fn harden_window<R: Runtime>(window: &WebviewWindow<R>, allowed_origin: Option<String>) {
    let label = window.label().to_string();
    let result = window.with_webview(move |webview| {
        #[cfg(windows)]
        {
            // SAFETY: runs on the UI thread that owns the WebView2 controller
            // (tauri dispatches `with_webview` there).
            if let Err(err) = unsafe { win::harden(&webview.controller(), allowed_origin) } {
                log::error!("[hardening] failed to harden window '{label}': {err}");
            }
        }
        #[cfg(not(windows))]
        let _ = (webview, allowed_origin, label);
    });
    if let Err(err) = result {
        log::error!("[hardening] with_webview failed: {err}");
    }
}

/// Navigation filter for `WebviewWindowBuilder::on_navigation`.
///
/// Only http(s) URLs pass (never file:, javascript:, data:, blob:, about: or
/// custom schemes). With `allowed_origin`, the URL must also have exactly
/// that origin (scheme, host and port).
pub fn navigation_allowed(url: &tauri::Url, allowed_origin: Option<&str>) -> bool {
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return false;
    }
    match allowed_origin {
        None => true,
        Some(origin) => match Url::parse(origin) {
            Ok(origin) => {
                matches!(origin.scheme(), "http" | "https") && origin.origin() == url.origin()
            }
            Err(_) => false,
        },
    }
}

/// Navigation rule used inside our own handlers: `about:blank` (the initial
/// page of a window that is navigated later) is harmless and allowed.
fn navigation_ok(uri: &str, allowed_origin: Option<&str>) -> bool {
    uri == "about:blank" || Url::parse(uri).is_ok_and(|u| navigation_allowed(&u, allowed_origin))
}

pub fn open_trade_browser<R: Runtime>(app: &AppHandle<R>, url: &str) -> anyhow::Result<()> {
    let Some(url) = parse_web_url(url) else {
        anyhow::bail!("the trade browser opens only http(s) URLs");
    };

    if let Some(window) = app.get_webview_window(TRADE_BROWSER_LABEL) {
        window.navigate(url)?;
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(());
    }

    let data_dir = app.path().app_data_dir()?.join("trade-browser");
    let window = WebviewWindowBuilder::new(
        app,
        TRADE_BROWSER_LABEL,
        WebviewUrl::External("about:blank".parse()?),
    )
    .title("Exile Lens - Trade")
    .inner_size(1100.0, 850.0)
    .decorations(true)
    .data_directory(data_dir)
    .on_navigation(|u| u.as_str() == "about:blank" || navigation_allowed(u, None))
    .build()?;
    harden_window(&window, None);
    // queued after the hardening callback, so the page loads with it applied
    window.navigate(url)?;
    let _ = window.set_focus();
    Ok(())
}

#[cfg(windows)]
mod win {
    use super::{navigation_ok, open_external_safe};
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use webview2_com::{
        take_pwstr, DownloadStartingEventHandler, LaunchingExternalUriSchemeEventHandler,
        NavigationStartingEventHandler, NewWindowRequestedEventHandler,
        PermissionRequestedEventHandler, ServerCertificateErrorDetectedEventHandler,
    };
    use windows::core::{Interface, PWSTR};

    /// # Safety
    /// Must run on the thread that owns `controller`.
    pub unsafe fn harden(
        controller: &ICoreWebView2Controller,
        allowed_origin: Option<String>,
    ) -> windows::core::Result<()> {
        unsafe {
            let webview = controller.CoreWebView2()?;
            let release = !cfg!(debug_assertions);
            let is_overlay = allowed_origin.is_some();

            let settings = webview.Settings()?;
            settings.SetAreHostObjectsAllowed(false)?;
            settings.SetIsWebMessageEnabled(false)?;
            if release {
                settings.SetAreDevToolsEnabled(false)?;
                settings.SetAreDefaultContextMenusEnabled(false)?;
                if is_overlay {
                    if let Ok(settings3) = settings.cast::<ICoreWebView2Settings3>() {
                        settings3.SetAreBrowserAcceleratorKeysEnabled(false)?;
                    }
                }
            }

            let mut token = 0i64;

            // deny every permission (camera, mic, location, notifications,
            // clipboard read, ...); registered after wry's handlers, so this wins
            webview.add_PermissionRequested(
                &PermissionRequestedEventHandler::create(Box::new(|_, args| {
                    if let Some(args) = args {
                        args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                    }
                    Ok(())
                })),
                &mut token,
            )?;

            // window.open / target=_blank -> user's browser, never in-app
            webview.add_NewWindowRequested(
                &NewWindowRequestedEventHandler::create(Box::new(|_, args| {
                    if let Some(args) = args {
                        args.SetHandled(true)?;
                        let mut uri = PWSTR::null();
                        args.Uri(&mut uri)?;
                        open_external_safe(&take_pwstr(uri));
                    }
                    Ok(())
                })),
                &mut token,
            )?;

            // navigation lock (in addition to the builder's on_navigation)
            webview.add_NavigationStarting(
                &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut uri = PWSTR::null();
                        args.Uri(&mut uri)?;
                        let uri = take_pwstr(uri);
                        if !navigation_ok(&uri, allowed_origin.as_deref()) {
                            args.SetCancel(true)?;
                            // like `will-navigate` in hardening.ts: other web pages
                            // open in the browser instead of replacing the app
                            if allowed_origin.is_some() {
                                open_external_safe(&uri);
                            }
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )?;

            if let Ok(webview4) = webview.cast::<ICoreWebView2_4>() {
                webview4.add_DownloadStarting(
                    &DownloadStartingEventHandler::create(Box::new(|_, args| {
                        if let Some(args) = args {
                            args.SetCancel(true)?;
                        }
                        Ok(())
                    })),
                    &mut token,
                )?;
            }

            if let Ok(webview14) = webview.cast::<ICoreWebView2_14>() {
                webview14.add_ServerCertificateErrorDetected(
                    &ServerCertificateErrorDetectedEventHandler::create(Box::new(|_, args| {
                        if let Some(args) = args {
                            args.SetAction(COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_CANCEL)?;
                        }
                        Ok(())
                    })),
                    &mut token,
                )?;
            }

            // ms-settings:, steam:, mailto:, ... never start other programs
            if let Ok(webview18) = webview.cast::<ICoreWebView2_18>() {
                webview18.add_LaunchingExternalUriScheme(
                    &LaunchingExternalUriSchemeEventHandler::create(Box::new(|_, args| {
                        if let Some(args) = args {
                            args.SetCancel(true)?;
                        }
                        Ok(())
                    })),
                    &mut token,
                )?;
            }

            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn navigation_rules() {
        let own = Some("http://127.0.0.1:1234");
        assert!(navigation_allowed(
            &url("http://127.0.0.1:1234/index.html#/x"),
            own
        ));
        assert!(!navigation_allowed(
            &url("http://127.0.0.1:1235/index.html"),
            own
        ));
        assert!(!navigation_allowed(
            &url("http://localhost:1234/index.html"),
            own
        ));
        assert!(!navigation_allowed(&url("https://127.0.0.1:1234/"), own));
        assert!(!navigation_allowed(
            &url("https://www.pathofexile.com/trade"),
            own
        ));
        assert!(navigation_allowed(
            &url("https://www.pathofexile.com/trade"),
            None
        ));
        assert!(navigation_allowed(&url("http://example.com/"), None));
        for bad in [
            "file:///C:/Windows/win.ini",
            "javascript:alert(1)",
            "data:text/html,hi",
            "blob:http://127.0.0.1:1234/uuid",
            "ms-settings:privacy",
            "steam://run/238960",
            "about:blank",
            "ftp://example.com/",
            "tauri://localhost/",
        ] {
            assert!(!navigation_allowed(&url(bad), None), "{bad}");
            assert!(!navigation_allowed(&url(bad), own), "{bad}");
        }
        assert!(!navigation_allowed(
            &url("http://127.0.0.1:1234/"),
            Some("not a url")
        ));
        assert!(!navigation_allowed(
            &url("http://127.0.0.1:1234/"),
            Some("file:///C:/")
        ));
        // internal rule only adds about:blank
        assert!(navigation_ok("about:blank", own));
        assert!(!navigation_ok("about:srcdoc", own));
        assert!(!navigation_ok("javascript:alert(1)", None));
    }

    #[test]
    fn web_urls() {
        assert!(parse_web_url("https://www.pathofexile.com/trade?a=b c").is_some());
        assert_eq!(
            parse_web_url("https://example.com/a b\"c")
                .unwrap()
                .as_str(),
            "https://example.com/a%20b%22c"
        );
        for bad in [
            "file:///C:/x",
            "ms-settings:",
            "javascript:1",
            "http://",
            "",
            "C:\\Windows\\notepad.exe",
            "\\\\server\\share",
        ] {
            assert!(parse_web_url(bad).is_none(), "{bad}");
        }
    }
}
