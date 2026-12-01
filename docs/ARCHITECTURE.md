# Exile Lens architecture

One overlay app for PoE 1 and PoE 2: a Rust (Tauri 2) core that replaces both Electron main processes, serving the unchanged Vue UIs of the lite forks (submodules in `frontends/`).

## Key finding: the UIs are host-agnostic
Both renderers talk to the host only through:
- **HTTP:** `GET /config`, `/proxy/<host>/<path>`, static files.
- **WebSocket:** `/events`, carrying JSON `IpcEvent`s.

The bridge is `renderer/src/web/background/IPC.ts` (`HostTransport`). The contract is `ipc/types.ts`; it is the same in both apps, except PoE 2 adds `initialDelay` and `hideOverlayOnBlur` to `HostConfig` and the `OVERLAY->MAIN::render-state` event.
So if the Rust core speaks the **same protocol on 127.0.0.1**, the UIs run as-is inside WebView2 (already installed, v158).

The UI changes needed are tiny:
1. `IPC.ts` `isElectron` checks `userAgent.includes('Electron')`. Extend it to also accept `ExileLens`; the core appends `ExileLens` to the WebView user agent.
2. `PriceCheckWindow.vue` uses `<webview>` for the built-in trade-site browser, which Tauri doesn't have. When not running in Electron, send a new event `CLIENT->MAIN::open-browser {url}`. The core opens a separate sandboxed WebView window (http/https only).

Both changes are guarded by `Host.isExileLens`, which keeps the diff to upstream's renderer small. They are committed to the `lite` branches of both forks (which no longer carry upstream's Electron `main/`).

## Repository layout (`vspsecond/exile-lens`)
```
exile-lens/
  src-tauri/            Rust core (Tauri 2)
    src/main.rs         startup, single instance, tray
    src/server.rs       axum HTTP+WS per game: /config /proxy /events + static; trust checks
    src/proxy.rs        reqwest, host allowlist per game, cookie jar, UA, rate headers passthrough
    src/game_window.rs  win32 SetWinEventHook tracking: exact titles "Path of Exile" / "Path of Exile 2"
    src/overlay.rs      transparent, always-on-top, click-through overlay per game; follows game bounds (DPI aware)
    src/input.rs        global hotkeys (RegisterHotKey), low-level kb/mouse hook, SendInput key taps
    src/clipboard.rs    port of HostClipboard (save → clear → press copy → poll → restore)
    src/shortcuts.rs    port of Shortcuts.ts + text-box.ts (reserved keys, copy-item, paste-in-chat, @last)
    src/keys.rs         port of ipc/KeyToCode.ts (key names ↔ codes)
    src/visibility.rs   port of OverlayVisibility (hold Alt hides overlay)
    src/area_tracker.rs port of WidgetAreaTracker
    src/game_config.rs  read production_Config.ini / poe2_production_Config.ini (show-mods key)
    src/config_store.rs per-game config.json; one-time import from the existing lite apps' configs
    src/hardening.rs    navigation lock, open-external http(s) only, no Tauri IPC for page origins
    tauri.conf.json     no capabilities granted to remote (localhost) origins (the UI CSP comes from server.rs)
  frontends/poe1        git submodule → vspsecond/awakened-poe-trade (lite)
  frontends/poe2        git submodule → vspsecond/exiled-exchange-2 (lite)
  scripts/build.ps1     build both renderers (npm run build) → copy dist into src-tauri resources → cargo tauri build
```
Upstream updates flow: SnosMe or kvan7 → the fork's `lite` branch (merge as today) → bump the submodule in exile-lens.

## Core design
- **One server per game**, each on its own random port on 127.0.0.1.
  - The UIs use root-relative `/config`, `/proxy` and `/events`, so separate ports keep each game's paths, origin, localStorage and config isolated.
  - Each server has its own `HostConfig`, game state, proxy allowlist and config folder.
  - The allowlists port `PROXY_HOSTS` from both `main/src/proxy.ts`. PoE 2 adds `api.exiledexchange2.dev`, keeping its `TODO(remove-ee2-api)` note.
- **Game detection.** `game_window.rs` tracks the foreground window: `EVENT_SYSTEM_FOREGROUND`, `MINIMIZEEND`, `NAMECHANGE`, `LOCATIONCHANGE` and `DESTROY`, as in electron-overlay-window's `windows.c`.
  - Titles must match exactly (strcmp semantics), so the PoE 1 title never matches the PoE 2 window. The titles are configurable via `HostConfig.windowTitle`.
  - The active game decides which overlay window is shown and which hotkey set is registered.
- **Overlays.** Each game gets its own overlay window, created lazily the first time that game is seen and then kept alive, so switching is instant.
  - States:
    - **attach:** show without taking focus, always on top, click-through.
    - **activate:** clicks accepted, `SetForegroundWindow(overlay)`.
    - **focusTarget:** click-through again, `SetForegroundWindow(game)`.
    - **blur or detach:** hide.
  - Bounds follow the game's client area (`GetClientRect` + `ClientToScreen`), converted from physical to logical pixels by scale factor, throttled to about 30 fps.
  - The Escape, Ctrl+W and overlay-key handling inside the overlay window, like `handleExtraCommands`, is done with a small injected keydown listener that sends `OVERLAY->MAIN::focus-game`, or with a low-level hook while the overlay is focused.
- **Hotkeys.**
  - Global shortcuts use `tauri-plugin-global-shortcut` (RegisterHotKey, as Electron's globalShortcut does). They are registered only while the matching game is focused.
  - `SendInput` handles key toggles and taps.
  - A low-level hook (WH_KEYBOARD_LL / WH_MOUSE_LL in a dedicated thread) provides Alt-hold visibility, stash Ctrl+wheel scrolling, area tracking, Esc and the overlay key. Its events stay in memory: key presses are never logged, stored or shown (upstream's "Record all key presses" debug option is removed).
  - Keep the "one action per key press" rule.
- **Clipboard.**
  - Uses `clipboard-win`.
  - Keep the fixed ordering:
    - Copy: save and clear the clipboard before pressing the copy keys, then poll (PoE 2 honours `initialDelay`).
    - Chat: write the clipboard before pasting.
    - Restore after 120 ms.
- **Proxy.** `reqwest` with rustls and a cookie store. Copy the Electron behaviour:
  - Strip `sec-*`, `host`, `origin` and `content-length` from the request.
  - Pass rate-limit headers through.
  - Strip `content-encoding` from the response.
  - Strip `Partitioned` from `set-cookie`.
  - Risk: Cloudflare may challenge non-browser TLS. The fallback, only if it's seen, is to run trade requests from a hidden WebView2 window on the pathofexile.com origin.
- **Security** (parity or better):
  - Bind 127.0.0.1 only.
  - Port `isTrustedRequest`: Host must be the loopback address and our port; Origin absent or our own; Sec-Fetch-Site same-origin or none.
  - Static files are confined to the resource folder, and missing files return 404.
  - Hostile WebSocket upgrades are dropped.
  - Page origins get **no Tauri IPC** (empty capabilities for remote URLs), so page JS can only use the guarded server.
  - Navigation is locked to our own origin; external links go to the browser only if http or https.
  - The trade-browser window: no IPC, http(s) only, separate data dir.
  - WebView permission requests are denied (WebView2 `PermissionRequested` handler).
  - Single-instance lock.
- **Config.**
  - Stored at `%APPDATA%\com.vspsecond.exile-lens\{poe1,poe2}\config.json`.
  - On first run, the core imports from `…\poe-trade-lite\apt-lite-data\config.json` and the PoE 2 lite equivalent, falling back to the upstream apps' configs (read-only, as `ConfigStore.ts` does today).
  - The `.tmp` save behaviour is kept.

