# Exile Lens

Rust/Tauri 2 overlay for PoE 1 and PoE 2 price checks; the two Vue UIs are
submodules (`frontends/poe1`, `frontends/poe2`). This repo is also the hub:
shared workflows, Claude skills and the rules for all three repos.

@docs/CONVENTIONS.md

@docs/REPO-MAP.md

## Working here

- Shell: PowerShell needs `$env:Path = "C:\Program Files\nodejs;$env:USERPROFILE\.cargo\bin;" + $env:Path`.
- Checks: in `src-tauri/`, `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.
- Full build: `./scripts/build.ps1` (both UIs, installer + portable into `../exile-lens-build`).
  Commit a submodule bump before building, or `submodule update` resets it.
- UI changes belong in the fork repos (`../awakened-poe-trade`, `../exiled-exchange-2`),
  then bump the submodules (skill `bump-frontends`).
- Architecture: `docs/ARCHITECTURE.md`. Look and tokens: `docs/DESIGN.md`.
- Log file: `%APPDATA%\com.vspsecond.exile-lens\exile-lens.log` (app events only).
- Debug-only env vars: `EXILE_LENS_SERVERS_ONLY=<dir>`, `EXILE_LENS_STATIC_POE1` / `EXILE_LENS_STATIC_POE2`.

## Win32 lessons (do not re-learn them)

- `SetForegroundWindow` is asynchronous; never inject an Alt tap to beat the
  foreground lock (menu-key mode stalls WebView2 and swallows keys).
- The WebView needs `ICoreWebView2Controller::MoveFocus(PROGRAMMATIC)` to get
  keyboard focus; do not use `put_IsVisible` to pause rendering.
- Keys typed into our own focused overlay do not reach the global LL hook:
  Esc / Ctrl+W / overlay key are handled in the page (`OverlayWindow.vue`).
- Verify focus changes with `scripts/test/overlay-test.ps1` (skill `overlay-test`).
