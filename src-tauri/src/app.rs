//! Integration: port of `main.ts` + `AppTray.ts`. One server, overlay,
//! shortcut set and config per game; one shared game-window tracker and input
//! hook. Only the game whose window (or overlay) is active has hotkeys.

use crate::area_tracker::AreaTracker;
use crate::config_store::ConfigStore;
use crate::control::OverlayControl;
use crate::game_config::GameConfig;
use crate::game_window::GameTracker;
use crate::logger::Logger;
use crate::map_timer::MapTimer;
use crate::overlay::GameOverlay;
use crate::server::{self, ServerOptions};
use crate::shortcuts::{Shortcuts, ShortcutsDeps};
use crate::types::{Game, HostConfig};
use crate::updater::Updater;
use crate::{hardening, input, overlay, visibility};
use parking_lot::Mutex;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, RunEvent};

const PRODUCT: &str = "Exile Lens";

/// `log` macros go to `%APPDATA%\com.vspsecond.exile-lens\exile-lens.log`
/// (`exile-lens.old.log` = before the last start or the last full megabyte)
/// and to stderr in debug builds.
/// Only app events are logged: never clipboard or item text.
struct AppLog {
    /// `None`: no log file (UI dev mode).
    dir: Option<PathBuf>,
    file: Mutex<Option<LogFile>>,
    start: std::time::Instant,
}

const LOG_LIMIT: usize = 1024 * 1024;
const LOG_FILE: &str = "exile-lens.log";
const OLD_LOG_FILE: &str = "exile-lens.old.log";

struct LogFile {
    file: std::fs::File,
    written: usize,
}

impl LogFile {
    /// Keeps the last log and starts a new one, or writes on in the last one
    /// when it cannot be renamed (open in another program). `None` while
    /// another copy of the app has the log open: it must not lose it to a
    /// second launch.
    fn start(dir: &Path) -> Option<Self> {
        use std::io::Seek;
        let log = dir.join(LOG_FILE);
        let moved = std::fs::rename(&log, dir.join(OLD_LOG_FILE));
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(false);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            // others may only read it
            options.share_mode(windows::Win32::Storage::FileSystem::FILE_SHARE_READ.0);
        }
        let mut file = options.open(log).ok()?;
        let mut written = 0;
        if moved.is_err_and(|err| err.kind() != std::io::ErrorKind::NotFound) {
            written = file.seek(std::io::SeekFrom::End(0)).ok()? as usize;
            // full, and still there: start over
            if written > LOG_LIMIT / 4 * 3 {
                file.set_len(0).ok()?;
                file.rewind().ok()?;
                written = 0;
            }
        }
        Some(Self { file, written })
    }

    fn write(&mut self, line: &str) {
        use std::io::Write;
        let _ = self.file.write_all(line.as_bytes());
        self.written += line.len();
    }
}

impl log::Log for AppLog {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Info
    }
    fn log(&self, r: &log::Record) {
        if !self.enabled(r.metadata()) {
            return;
        }
        let line = format!(
            "{:>9.3}s [{}] {}: {}\n",
            self.start.elapsed().as_secs_f64(),
            r.level(),
            r.target().trim_start_matches("exile_lens_lib::"),
            r.args()
        );
        if cfg!(debug_assertions) {
            eprint!("{line}");
        }
        let mut file = self.file.lock();
        // closed before it is renamed
        drop(file.take_if(|f| f.written + line.len() > LOG_LIMIT));
        if file.is_none() {
            // also when it was not free before
            *file = self.dir.as_deref().and_then(LogFile::start);
        }
        if let Some(file) = file.as_mut() {
            file.write(&line);
        }
    }
    fn flush(&self) {}
}

fn init_log() {
    // The UI dev mode must not replace the log of a normal running copy.
    let dir = std::env::var_os("APPDATA")
        .filter(|_| !servers_only())
        .and_then(|appdata| {
            let dir = PathBuf::from(appdata).join("com.vspsecond.exile-lens");
            std::fs::create_dir_all(&dir).ok()?;
            Some(dir)
        });
    let logger = Box::leak(Box::new(AppLog {
        file: Mutex::new(dir.as_deref().and_then(LogFile::start)),
        dir,
        start: std::time::Instant::now(),
    }));
    let _ = log::set_logger(logger).map(|()| log::set_max_level(log::LevelFilter::Info));
    log_panics();
}

/// A crash ends the app (`panic = "abort"`): note where. Not the message: it
/// can quote the text that was being read.
fn log_panics() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(at) = info.location() {
            log::error!("crashed at {}:{}", at.file(), at.line());
        }
        default(info);
    }));
}

/// The versions and the time, for bug reports.
fn log_start() {
    log::info!(
        "{PRODUCT} v{} starting, {}",
        env!("CARGO_PKG_VERSION"),
        local_time()
    );
    #[cfg(windows)]
    log::info!(
        "Windows {}, WebView2 {}",
        windows_version::OsVersion::current().build,
        crate::overlay::webview2_version()
            .as_deref()
            .unwrap_or("missing")
    );
}

fn local_time() -> String {
    #[cfg(windows)]
    {
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
        )
    }
    #[cfg(not(windows))]
    {
        String::new()
    }
}

/// The map timers of both games, to save them when the app ends.
#[derive(Default)]
struct MapTimers(Mutex<Vec<Arc<MapTimer>>>);

pub(crate) fn save_before_exit(app: &AppHandle) {
    if let Some(timers) = app.try_state::<MapTimers>() {
        for timer in timers.0.lock().iter() {
            timer.flush();
        }
    }
}

pub fn run() {
    ignore_webview_env();
    init_log();
    log_start();
    let mut builder = tauri::Builder::default();
    if !servers_only() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            log::info!("started a second time");
            already_running(app);
        }));
    }
    builder
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let handle = app.handle().clone();
            if servers_only() {
                start_servers_only(&handle);
            } else {
                setup(&handle)?;
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("failed to start Exile Lens")
        .run(|app, event| {
            if matches!(event, RunEvent::Exit) {
                save_before_exit(app);
            }
            // Tray app: closing windows must not quit; only Quit (exit code) does.
            if let RunEvent::ExitRequested { api, code, .. } = event {
                if code.is_none() {
                    api.prevent_exit();
                }
            }
        });
}

/// The app was started while it runs: say where it is instead of nothing.
fn already_running(app: &AppHandle) {
    static SHOWN: AtomicBool = AtomicBool::new(false);
    if SHOWN.swap(true, Ordering::SeqCst) {
        return;
    }
    let key = app
        .try_state::<Arc<TrayState>>()
        .map(|state| state.overlay_key.lock().clone())
        .unwrap_or_default();
    std::thread::spawn(move || {
        message_box(
            PRODUCT,
            &format!(
                "{PRODUCT} is already running: see its icon next to the clock.\n\n\
                 Open Path of Exile (1 or 2) and press \"{key}\" to show the overlay."
            ),
        );
        SHOWN.store(false, Ordering::SeqCst);
    });
}

/// WebView2 reads `WEBVIEW2_*` environment variables in every app that uses
/// it: extra browser flags (e.g. `--remote-debugging-port`, which would let
/// another program on the PC drive the overlay), another runtime folder or
/// data folder. Release builds drop them before any WebView starts; debug
/// builds keep them for `scripts/test/overlay-test.ps1`.
fn ignore_webview_env() {
    if cfg!(debug_assertions) {
        return;
    }
    let names: Vec<_> = std::env::vars_os()
        .map(|(name, _)| name)
        .filter(|n| {
            n.to_str()
                .is_some_and(|n| n.to_ascii_uppercase().starts_with("WEBVIEW2_"))
        })
        .collect();
    for name in names {
        // Still single-threaded: nothing else reads the environment yet.
        std::env::remove_var(name);
    }
}

/// Debug builds only: `EXILE_LENS_SERVERS_ONLY=<data dir>` runs just the two
/// UI servers (no overlay, hotkeys, input hooks, tray or single-instance lock),
/// with config saved under that dir. For UI development next to a normal copy.
fn servers_only() -> bool {
    cfg!(debug_assertions) && std::env::var_os("EXILE_LENS_SERVERS_ONLY").is_some()
}

fn start_servers_only(app: &AppHandle) {
    let data_root = PathBuf::from(std::env::var_os("EXILE_LENS_SERVERS_ONLY").unwrap_or_default());
    for game in Game::ALL {
        let app = app.clone();
        let data_root = data_root.clone();
        tauri::async_runtime::spawn(async move {
            let store = Arc::new(ConfigStore::new(
                data_root.join(game.id()),
                import_sources(game),
            ));
            let result = server::start(ServerOptions {
                game,
                static_dir: static_dir(&app, game),
                listen: "127.0.0.1:0".parse().expect("valid address"),
                version: app.package_info().version.to_string(),
                config: store,
                logger: Logger::new(),
            })
            .await;
            match result {
                Ok(server) => {
                    eprintln!("[servers-only] {} {}", game.id(), server.app_url());
                    // keep the handle alive for the life of the process
                    std::mem::forget(server);
                }
                Err(err) => eprintln!("[servers-only] {} failed: {err:#}", game.id()),
            }
        });
    }
}

/// Overlay keys shown in the tray "Settings" hint.
struct TrayState {
    overlay_key: Mutex<String>,
}

fn setup(app: &AppHandle) -> anyhow::Result<()> {
    let tracker = GameTracker::start();
    let input_tx = input::start_hooks();
    tauri::async_runtime::spawn(listen_while_in_front(tracker.clone()));
    let tray_state = Arc::new(TrayState {
        overlay_key: Mutex::new("Shift + Space".into()),
    });
    app.manage(tray_state.clone());
    app.manage(MapTimers::default());
    let updater = build_tray(app, tray_state.clone())?;
    updater.start();

    for game in Game::ALL {
        let app = app.clone();
        let tracker = tracker.clone();
        let input_tx = input_tx.clone();
        let tray_state = tray_state.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(err) = start_game(app, game, tracker, input_tx, tray_state).await {
                log::error!("[{}] failed to start: {err:#}", game.id());
                let name = game.default_window_title();
                let text = format!("{PRODUCT} could not start for {name}.\n\n{err}");
                std::thread::spawn(move || message_box(PRODUCT, &text));
            }
        });
    }
    Ok(())
}

/// Keyboard and mouse are only listened to while a game or a window of ours
/// is in front.
async fn listen_while_in_front(tracker: Arc<GameTracker>) {
    use tokio::sync::broadcast::error::RecvError;
    let mut games = tracker.subscribe();
    let mut foreground = tracker.subscribe_foreground();
    loop {
        let in_front = *foreground.borrow_and_update();
        input::listen(
            Game::ALL.iter().any(|&game| tracker.is_focused(game))
                || overlay::is_own_window(in_front),
        );
        tokio::select! {
            changed = foreground.changed() => if changed.is_err() { return },
            // a window can become the game's while it is in front: it gets its
            // title a bit later
            event = games.recv() => if matches!(event, Err(RecvError::Closed)) { return },
        }
    }
}

async fn start_game(
    app: AppHandle,
    game: Game,
    tracker: Arc<GameTracker>,
    input_tx: tokio::sync::broadcast::Sender<input::InputEvent>,
    tray_state: Arc<TrayState>,
) -> anyhow::Result<()> {
    let logger = Logger::new();
    let data_dir = app.path().app_data_dir()?.join(game.id());
    let store = Arc::new(ConfigStore::new(data_dir.clone(), import_sources(game)));
    let server = server::start(ServerOptions {
        game,
        static_dir: static_dir(&app, game),
        listen: "127.0.0.1:0".parse()?,
        version: app.package_info().version.to_string(),
        config: store,
        logger: logger.clone(),
    })
    .await?;
    logger.write(&format!(
        "info Windows / {PRODUCT} v{} ({})",
        app.package_info().version,
        game.id()
    ));

    let overlay = GameOverlay::new(
        app.clone(),
        game,
        server.clone(),
        logger.clone(),
        tracker.clone(),
        tracker.subscribe(),
        input_tx.subscribe(),
    );
    let control: Arc<dyn OverlayControl> = overlay.clone();
    let area_tracker = AreaTracker::new(
        server.clone(),
        control.clone(),
        input_tx.subscribe(),
        tracker.clone(),
        game,
    );
    visibility::start(server.clone(), control.clone(), input_tx.subscribe());
    let game_config = Arc::new(GameConfig::new(game, logger.clone()));
    let map_timer = Arc::new(MapTimer::start(
        game,
        &data_dir,
        server.clone(),
        tracker.clone(),
        logger.clone(),
    ));
    app.state::<MapTimers>().0.lock().push(map_timer.clone());
    let shortcuts = Shortcuts::new(ShortcutsDeps {
        app: app.clone(),
        game,
        server: server.clone(),
        logger: logger.clone(),
        overlay: control.clone(),
        area_tracker,
        tracker: tracker.clone(),
        input: input_tx.subscribe(),
    });

    // `poeWindow.on('active-change')` -> register / unregister hotkeys
    {
        let shortcuts = shortcuts.clone();
        let mut active = overlay.subscribe_game_active();
        tauri::async_runtime::spawn(async move {
            loop {
                let is_active = *active.borrow_and_update();
                shortcuts.set_game_active(is_active);
                if active.changed().await.is_err() {
                    break;
                }
            }
        });
    }

    // events from the UI (`onEventAnyClient`)
    let mut events = server.subscribe();
    loop {
        let event = match events.recv().await {
            Ok(event) => event,
            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
            Err(_) => break,
        };
        match event.name.as_str() {
            "CLIENT->MAIN::update-host-config" => {
                let Ok(cfg) = serde_json::from_value::<HostConfig>(event.payload) else {
                    logger.write("error [Config] Invalid host config.");
                    continue;
                };
                overlay.update_opts(&cfg.overlay_key, cfg.hide_overlay_on_blur);
                if !cfg.window_title.is_empty() {
                    tracker.set_title(game, &cfg.window_title);
                }
                shortcuts.update_actions(cfg.shortcuts, cfg.stash_scroll, cfg.restore_clipboard);
                shortcuts.update_delay(cfg.initial_delay);
                shortcuts.update_language(&cfg.language);
                map_timer.set_enabled(cfg.map_timer);
                game_config
                    .read_config(cfg.game_config.as_deref().unwrap_or(""))
                    .await;
                if overlay.is_game_active() {
                    shortcuts.set_game_active(true);
                }
                *tray_state.overlay_key.lock() = cfg.overlay_key;
            }
            "CLIENT->MAIN::user-action" => {
                match event.payload.get("action").and_then(|a| a.as_str()) {
                    Some("quit") => app.exit(0),
                    Some("stash-search") => {
                        if let Some(text) = event.payload.get("text").and_then(|t| t.as_str()) {
                            shortcuts.stash_search(text.to_string());
                        }
                    }
                    _ => {}
                }
            }
            "CLIENT->MAIN::map-timer" => {
                map_timer.on_client(event.payload.get("action").and_then(|a| a.as_str()));
            }
            "CLIENT->MAIN::open-browser" => {
                if let Some(url) = event.payload.get("url").and_then(|u| u.as_str()) {
                    if hardening::is_web_url(url) {
                        if let Err(err) = hardening::open_trade_browser(&app, url) {
                            logger.write(&format!("error [Browser] {err}"));
                        }
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Built UI of a game: next to the exe in release, the submodule's build in dev.
fn static_dir(app: &AppHandle, game: Game) -> PathBuf {
    // Debug builds only: serve a UI build from elsewhere (UI development).
    #[cfg(debug_assertions)]
    if let Some(dir) = std::env::var_os(format!("EXILE_LENS_STATIC_{}", game.id().to_uppercase())) {
        return PathBuf::from(dir);
    }
    if let Ok(dir) = app.path().resource_dir() {
        let bundled = dir.join("frontends").join(game.id());
        if bundled.join("index.html").exists() {
            return bundled;
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("frontends")
        .join(game.id())
        .join("renderer")
        .join("dist")
}

/// Configs of the old apps, read once on first run (never written).
fn import_sources(game: Game) -> Vec<PathBuf> {
    let Some(appdata) = std::env::var_os("APPDATA").map(PathBuf::from) else {
        return vec![];
    };
    match game {
        Game::Poe1 => vec![
            appdata
                .join("poe-trade-lite")
                .join("apt-lite-data")
                .join("config.json"),
            appdata
                .join("awakened-poe-trade")
                .join("apt-data")
                .join("config.json"),
        ],
        Game::Poe2 => vec![
            appdata
                .join("poe2-trade-lite")
                .join("apt-lite-data")
                .join("config.json"),
            appdata
                .join("exiled-exchange-2")
                .join("apt-data")
                .join("config.json"),
        ],
    }
}

fn build_tray(app: &AppHandle, state: Arc<TrayState>) -> anyhow::Result<Arc<Updater>> {
    let settings = MenuItem::with_id(app, "settings", "Settings/League", true, None::<&str>)?;
    let update = MenuItem::with_id(app, "update", "Check for updates", true, None::<&str>)?;
    let folder = MenuItem::with_id(app, "folder", "Open config folder", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&settings, &update, &sep, &folder, &quit])?;
    let updater = Updater::new(app, update);
    let on_update = updater.clone();

    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip(format!("{PRODUCT} v{}", app.package_info().version))
        .menu(&menu)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "settings" => {
                let key = state.overlay_key.lock().clone();
                std::thread::spawn(move || {
                    message_box(
                        "Settings",
                        &format!("Open Path of Exile (1 or 2) and press \"{key}\". Click on the button with cog icon there."),
                    )
                });
            }
            "update" => on_update.on_menu_click(),
            "folder" => {
                if let Ok(dir) = app.path().app_data_dir() {
                    let _ = std::fs::create_dir_all(&dir);
                    open_folder(&dir);
                }
            }
            "quit" => app.exit(0),
            _ => {}
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(updater)
}

#[cfg(windows)]
pub(crate) fn message_box(title: &str, text: &str) {
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_OK};
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(text),
            &HSTRING::from(title),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}

#[cfg(windows)]
fn open_folder(dir: &std::path::Path) {
    // explorer.exe with a folder path only; never a URL or file.
    if dir.is_dir() {
        let _ = std::process::Command::new("explorer.exe").arg(dir).spawn();
    }
}
