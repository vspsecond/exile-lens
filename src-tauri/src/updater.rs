//! Auto-update from the GitHub releases (`tauri-plugin-updater`).
//!
//! The app checks `latest.json` of the latest release shortly after start and
//! then every few hours. It never interrupts the game: a newer version only
//! adds a dot to the tray icon, a line to the tooltip and the tray item
//! "Install update X.Y.Z". Clicking it asks first, then downloads the signed
//! installer (signature checked against the public key in `tauri.conf.json`),
//! installs it with a small progress window and starts the app again.
//! A portable copy cannot replace itself: its item opens the download page.

use parking_lot::Mutex;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::image::Image;
use tauri::menu::MenuItem;
use tauri::{AppHandle, Wry};
use tauri_plugin_updater::{Update, UpdaterExt};

pub const DOWNLOAD_PAGE: &str = "https://vspsecond.github.io/exile-lens/";
const FIRST_CHECK: Duration = Duration::from_secs(20);
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
const PRODUCT: &str = "Exile Lens";

pub struct Updater {
    app: AppHandle,
    item: MenuItem<Wry>,
    installed: bool,
    pending: Mutex<Option<Update>>,
    busy: AtomicBool,
}

impl Updater {
    pub fn new(app: &AppHandle, item: MenuItem<Wry>) -> Arc<Self> {
        let installed = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(is_installed))
            .unwrap_or(false);
        Arc::new(Self {
            app: app.clone(),
            item,
            installed,
            pending: Mutex::new(None),
            busy: AtomicBool::new(false),
        })
    }

    /// Background checks. Debug builds only check when asked from the tray.
    pub fn start(self: &Arc<Self>) {
        if cfg!(debug_assertions) {
            return;
        }
        let this = self.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(FIRST_CHECK).await;
            loop {
                this.check(false).await;
                tokio::time::sleep(CHECK_EVERY).await;
            }
        });
    }

    /// The tray item: offer the found update, or check now.
    pub fn on_menu_click(self: &Arc<Self>) {
        let pending = self.pending.lock().clone();
        match pending {
            Some(update) => self.offer(update),
            None => {
                let this = self.clone();
                tauri::async_runtime::spawn(async move { this.check(true).await });
            }
        }
    }

    async fn check(self: &Arc<Self>, manual: bool) {
        if self.busy.swap(true, Ordering::SeqCst) {
            return;
        }
        let result = match self.app.updater() {
            Ok(updater) => updater.check().await,
            Err(err) => Err(err),
        };
        self.busy.store(false, Ordering::SeqCst);
        match result {
            Ok(Some(update)) => {
                log::info!("[updater] version {} is available", update.version);
                *self.pending.lock() = Some(update.clone());
                self.show_pending(Some(&update.version));
                if manual {
                    self.offer(update);
                }
            }
            Ok(None) => {
                log::info!("[updater] up to date");
                if manual {
                    let version = self.app.package_info().version.to_string();
                    std::thread::spawn(move || {
                        crate::app::message_box(
                            "Updates",
                            &format!("You have the latest version of {PRODUCT} ({version})."),
                        )
                    });
                }
            }
            Err(err) => {
                log::warn!("[updater] check failed: {err}");
                if manual {
                    let text = format!("Could not check for updates.\n\n{err}");
                    std::thread::spawn(move || crate::app::message_box("Updates", &text));
                }
            }
        }
    }

    /// Asks the user (a message box: they just clicked the tray, not in game).
    fn offer(self: &Arc<Self>, update: Update) {
        let this = self.clone();
        std::thread::spawn(move || {
            let text = offer_text(
                &update.version,
                &update.current_version,
                update.body.as_deref(),
                this.installed,
            );
            if !ask(&format!("{PRODUCT} {}", update.version), &text) {
                return;
            }
            if !this.installed {
                crate::hardening::open_external_safe(DOWNLOAD_PAGE);
                return;
            }
            tauri::async_runtime::spawn(async move { this.install(update).await });
        });
    }

    async fn install(self: &Arc<Self>, update: Update) {
        if self.busy.swap(true, Ordering::SeqCst) {
            return;
        }
        log::info!("[updater] installing {}", update.version);
        let _ = self.item.set_enabled(false);
        let _ = self.item.set_text("Downloading update...");
        // On success the installer starts and this process exits.
        let result = update.download_and_install(|_, _| {}, || {}).await;
        self.busy.store(false, Ordering::SeqCst);
        let _ = self.item.set_enabled(true);
        self.show_pending(Some(&update.version));
        if let Err(err) = result {
            log::warn!("[updater] install failed: {err}");
            let text = format!(
                "The update could not be installed.\n\n{err}\n\nYou can download it from {DOWNLOAD_PAGE}"
            );
            std::thread::spawn(move || crate::app::message_box("Updates", &text));
        }
    }

    /// Tray item text, tooltip and icon dot for the pending version.
    fn show_pending(&self, version: Option<&str>) {
        let _ = self.item.set_text(menu_label(version, self.installed));
        let Some(tray) = self.app.tray_by_id("main") else {
            return;
        };
        let current = self.app.package_info().version.to_string();
        let tooltip = match version {
            Some(v) => format!("{PRODUCT} v{current} (update {v} available)"),
            None => format!("{PRODUCT} v{current}"),
        };
        let _ = tray.set_tooltip(Some(tooltip));
        if let Some(icon) = self.app.default_window_icon() {
            let image = match version {
                Some(_) => {
                    let (w, h) = (icon.width(), icon.height());
                    Image::new_owned(with_badge(icon.rgba(), w, h), w, h)
                }
                None => icon.clone().to_owned(),
            };
            let _ = tray.set_icon(Some(image));
        }
    }
}

/// An installed copy has the installer's `uninstall.exe` next to it; a
/// portable copy (unzipped anywhere) does not.
pub fn is_installed(exe_dir: &Path) -> bool {
    exe_dir.join("uninstall.exe").is_file()
}

pub fn menu_label(pending: Option<&str>, installed: bool) -> String {
    match pending {
        None => "Check for updates".into(),
        Some(v) if installed => format!("Install update {v}"),
        Some(v) => format!("Download update {v}"),
    }
}

pub fn offer_text(version: &str, current: &str, notes: Option<&str>, installed: bool) -> String {
    let mut text = format!("{PRODUCT} {version} is available (you have {current}).");
    if let Some(notes) = notes.map(str::trim).filter(|n| !n.is_empty()) {
        let short: String = notes.chars().take(700).collect();
        text.push_str("\n\n");
        text.push_str(&short);
        if short.len() < notes.len() {
            text.push_str("...");
        }
    }
    text.push_str(if installed {
        "\n\nInstall it now? Exile Lens closes, updates and starts again."
    } else {
        "\n\nThis is a portable copy: open the download page?"
    });
    text
}

/// The icon with a green dot (dark ring) in the bottom-right corner.
pub fn with_badge(rgba: &[u8], width: u32, height: u32) -> Vec<u8> {
    let mut out = rgba.to_vec();
    let size = width.min(height) as f32;
    let r = (size * 0.2).max(3.0);
    let ring = (size / 24.0).max(1.0);
    let cx = width as f32 - r - ring;
    let cy = height as f32 - r - ring;
    let blend = |px: &mut [u8], color: [u8; 3], a: f32| {
        for i in 0..3 {
            px[i] = (px[i] as f32 * (1.0 - a) + color[i] as f32 * a).round() as u8;
        }
        px[3] = (px[3] as f32 + (255.0 - px[3] as f32) * a).round() as u8;
    };
    for y in 0..height {
        for x in 0..width {
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
            let i = ((y * width + x) * 4) as usize;
            let Some(px) = out.get_mut(i..i + 4) else {
                return out;
            };
            let outer = (r + ring + 0.5 - d).clamp(0.0, 1.0);
            if outer > 0.0 {
                blend(px, [0x0B, 0x0D, 0x11], outer);
            }
            let inner = (r + 0.5 - d).clamp(0.0, 1.0);
            if inner > 0.0 {
                blend(px, [0x4A, 0xDE, 0x80], inner);
            }
        }
    }
    out
}

#[cfg(windows)]
fn ask(title: &str, text: &str) -> bool {
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_ICONQUESTION, MB_SETFOREGROUND, MB_YESNO,
    };
    let answer = unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(text),
            &HSTRING::from(title),
            MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND,
        )
    };
    answer == IDYES
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        assert_eq!(menu_label(None, true), "Check for updates");
        assert_eq!(menu_label(Some("0.3.0"), true), "Install update 0.3.0");
        assert_eq!(menu_label(Some("0.3.0"), false), "Download update 0.3.0");
    }

    #[test]
    fn installed_copy_has_uninstaller() {
        let dir = std::env::temp_dir().join(format!("el-updater-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!is_installed(&dir));
        std::fs::write(dir.join("uninstall.exe"), b"").unwrap();
        assert!(is_installed(&dir));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn offer_text_trims_long_notes() {
        let long = "x".repeat(2000);
        let text = offer_text("0.3.0", "0.2.0", Some(&long), true);
        assert!(text.starts_with("Exile Lens 0.3.0 is available (you have 0.2.0)."));
        assert!(text.contains("...") && text.len() < 900);
        assert!(text.ends_with("starts again."));
        let portable = offer_text("0.3.0", "0.2.0", Some("  "), false);
        assert!(!portable.contains("\n\n\n") && portable.ends_with("download page?"));
    }

    #[test]
    fn badge_marks_corner_only() {
        let (w, h) = (32u32, 32u32);
        let icon = vec![0u8; (w * h * 4) as usize];
        let out = with_badge(&icon, w, h);
        assert_eq!(out.len(), icon.len());
        let px = |x: u32, y: u32| &out[((y * w + x) * 4) as usize..((y * w + x) * 4 + 4) as usize];
        assert_eq!(px(2, 2), &[0, 0, 0, 0], "top-left untouched");
        let c = px(w - 8, h - 8);
        assert!(c[1] > 150 && c[3] == 255, "green, opaque dot: {c:?}");
    }
}
