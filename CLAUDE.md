# Exile Lens

Rust/Tauri 2 overlay for PoE 1 and PoE 2 price checks; the two Vue UIs are
submodules (`frontends/poe1`, `frontends/poe2`) of our forks
(`awakened-poe-trade`, `exiled-exchange-2`). This repo is also the hub:
shared workflows, Claude skills and the rules for all three repos. The forks'
`CLAUDE.md` files import this one.

When a session starts in the workspace folder, `scripts/status.sh` prints the
state of all repos (SessionStart hook). Mention anything in it that needs the
user (unpushed work, new upstream commits, failed CI, missing BOT_TOKEN)
before starting on the request.

## How requests map to skills

| The user asks to... | Skill |
|---|---|
| add, change, fix or improve anything | `make-change` |
| grab updates from the original apps / new league / bring back a feature they have | `update-from-upstream` |
| resolve an upstream merge / the "Upstream: N new commits" PR | `upstream-sync` |
| put new UI commits into the app | `bump-frontends` |
| finish work: branch, version, PR, merge, release (always, without being asked) | `merge-and-release` |
| test overlay focus, Esc, hotkeys | `overlay-test` |
| know the state of things | `repo-status` |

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
- Licences: `THIRD-PARTY-NOTICES.md`; every build ships the full texts
  (`scripts/third-party-licenses.mjs`). Only bundle fonts, images or packages
  whose licence allows redistribution.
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
