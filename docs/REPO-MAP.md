# Repo map

Where everything is, for people and for Claude. Rules: `CONVENTIONS.md`.
Routes for common requests: the `make-change` skill.

## Workspace (one folder, e.g. `poe-trade-fork/`)

| Path | Git | What |
|---|---|---|
| `exile-lens/` | `vspsecond/exile-lens` `main` (public) | The app: Rust core + hub (rules, shared CI, skills) |
| `awakened-poe-trade/` | `vspsecond/awakened-poe-trade` `lite` (public) | PoE 1 UI. `upstream` = `SnosMe/awakened-poe-trade` `master` |
| `exiled-exchange-2/` | `vspsecond/exiled-exchange-2` `lite` (public) | PoE 2 UI. `upstream` = `kvan7/Exiled-Exchange-2` `master` |
| `exile-lens/frontends/poe1`, `poe2` | submodules of the two forks | What the app build uses (pinned commits) |
| `exile-lens-build/` | no | Build output: `Exile Lens_X.Y.Z_x64-setup.exe`, `portable/` |
| `CLAUDE.md`, `.claude/` | no | Workspace entry for Claude (made by `scripts/setup-workspace.sh`) |

Edit the UI in the **sibling fork clones**, not in `exile-lens/frontends/*`
(those are checkouts the build resets).

## How the pieces talk

```
PoE window ──(Win32 hooks, hotkeys, clipboard)──▶ Rust core (exile-lens/src-tauri)
                                                  │  per game: axum on 127.0.0.1:<random>
                                                  │    /config  /proxy/<host>/…  /events (WS)  static UI
                                                  ▼
                         WebView2 overlay ◀── Vue UI (frontends/poe1 or poe2, built dist)
                                                  │
                     /proxy ──▶ pathofexile.com trade API, poe.ninja, (PoE 2) api.exiledexchange2.dev
```

## exile-lens

```
src-tauri/src/
  app.rs           wiring: per-game logger, config, server, overlay, trackers, tray, log file
  updater.rs       auto-update: checks latest.json of the latest release, tray item, signed installer
  server.rs        axum HTTP + WebSocket per game; trust checks (Host/Origin/Sec-Fetch-Site)
  proxy.rs         allowlisted hosts per game, cookies, header rules, 64 MiB body cap
  config_store.rs  config.json per game; first-run import from the old lite / upstream apps
  hardening.rs     navigation lock, external links, permission denial
  game_window.rs   finds and tracks "Path of Exile" / "Path of Exile 2" (SetWinEventHook)
  overlay.rs       overlay window state machine, focus, click-through, Esc/Ctrl+W/overlay key
  input.rs         low-level keyboard/mouse hooks, SendInput, Esc grab
  shortcuts.rs     hotkeys → actions (price check, chat commands, stash scroll)
  clipboard.rs     copy-item flow (save, clear, Ctrl+C, poll, restore)
  area_tracker.rs  closes widgets when clicking/Esc outside; price-check Esc
  visibility.rs    hold Alt hides the overlay
  game_config.rs   reads the game's production_Config.ini (show-mods key)
  keys.rs          key names ↔ codes (port of KeyToCode.ts)
  control.rs types.rs logger.rs lib.rs main.rs
src-tauri/tests/   server and integration tests
src-tauri/tauri.conf.json, tauri.release.conf.json, icons/ (source: icons/source/exile-lens.svg)
static/            placeholder frontendDist
site/              download page: index.html, privacy.html, style.css + build.mjs (GitHub Pages, pages.yml)
PRIVACY.md         privacy policy (rendered to privacy.html on the download page)
scripts/build.ps1  full build → exile-lens-build
scripts/changelog.sh  CHANGELOG entries → next SemVer version, release notes (used by release.yml)
scripts/status.sh  state of all repos (runs at the start of every Claude session)
scripts/land.sh    land a work branch: wait for CI, fast-forward main/lite (no GitHub merge commits)
scripts/merge-upstream.sh  merge upstream master into a fork's lite, applying its trimmed-paths.txt
scripts/setup-workspace.sh, scripts/set-bot-token.ps1
scripts/test/      overlay-test.ps1 (+ cdp.mjs, netlog.mjs)
docs/              ARCHITECTURE, DESIGN (Dark glass tokens), CONVENTIONS, MAINTENANCE, this map
CHANGELOG.md       [Unreleased] entries decide the next version (see CONVENTIONS)
.github/workflows/ ci, bump-frontends, deps, release, pages, + reusable fork-ci, fork-sync, identity
.claude/skills/    repo-status, make-change, update-from-upstream, merge-and-release, upstream-sync, bump-frontends, overlay-test
```

App data on the user's PC: `%APPDATA%\com.vspsecond.exile-lens\` —
`poe1\config.json`, `poe2\config.json`, `exile-lens.log`.

## The forks (same shape, only `renderer/` and `ipc/` from upstream)

```
renderer/src/
  parser/                  item text → ParsedItem (Parser.ts, modifiers, stat-translations)
  web/price-check/         price check window (PriceCheckWindow.vue, CheckedItem.vue),
                           filters/ (stat filters: create-stat-filters.ts), trade/ (trade API,
                           RateLimiter), price-prediction/, trends/, related-items/
  web/background/          IPC.ts (host bridge, Host.isExileLens), Prices.ts (poe.ninja),
                           Leagues.ts
  web/overlay/             OverlayWindow.vue (widgets, Exile Lens keydown), widget registry
  web/settings/            settings window
  web/ui/                  shared components
  assets/theme.css         Dark glass tokens (with tailwind.config.js)
renderer/public/data/<lang>/  game data from upstream: items.ndjson, stats.ndjson,
                           client_strings.js, app_i18n.json, *.index.bin
ipc/types.ts               host ↔ UI events (IpcOpenBrowser added for Exile Lens)
scripts/check.sh           lint + build (+ vitest in PoE 2): local, CI and sync
scripts/trimmed-paths.txt  what lite leaves out of upstream (merge-upstream.sh applies it)
README.md, LICENSE         fork README crediting upstream; upstream's MIT licence as is
```

PoE 2 only: Prettier style, `make-index-files` step inside `npm run build`,
`TODO(remove-ee2-api)`.

## Upstream Electron code → our Rust core

`lite` does not carry upstream's `main/` (Electron); read it in
`upstream/master` (`git diff $base upstream/master -- main/src`). When upstream
changes a file on the left, port the change to the file on the right.

| Upstream (both forks) | exile-lens `src-tauri/src/` |
|---|---|
| `main/src/main.ts`, `AppTray.ts` | `app.rs` |
| `main/src/server.ts` | `server.rs` |
| `main/src/proxy.ts` (`PROXY_HOSTS`) | `proxy.rs` (per-game allowlist) |
| `main/src/RemoteLogger.ts` | `logger.rs` |
| `main/src/host-files/ConfigStore.ts` | `config_store.rs` |
| `main/src/host-files/GameConfig.ts` | `game_config.rs` |
| `main/src/shortcuts/Shortcuts.ts`, `text-box.ts` | `shortcuts.rs` |
| `main/src/shortcuts/HostClipboard.ts` | `clipboard.rs` |
| `main/src/windowing/GameWindow.ts` (+ electron-overlay-window) | `game_window.rs` |
| `main/src/windowing/OverlayWindow.ts` | `overlay.rs` |
| `main/src/windowing/OverlayVisibility.ts` | `visibility.rs` |
| `main/src/windowing/WidgetAreaTracker.ts` | `area_tracker.rs` |
| `main/src/windowing/hardening.ts` | `hardening.rs` |
| `ipc/types.ts` | `types.rs` (events, `HostConfig`) |
| `ipc/KeyToCode.ts` | `keys.rs` |

## Trimmed from upstream (can be restored from upstream's code)

Removed in `lite` to keep only price check, settings and chat hotkeys; the
code is still in `upstream/master` (`git diff --stat upstream/master lite`),
and every fork lists it in `scripts/trimmed-paths.txt`:

- Both: `web/map-check`, `web/item-check`, `web/stash-search`,
  `web/item-search`, `web/stopwatch`, `web/client-log`, some overlay widgets;
  outside `renderer/`: Electron `main/`, `docs/` (upstream's website),
  upstream's CI workflows, `DEVELOPING.md`, `crowdin.yml`, the editor
  workspace file, patron/Discord images.
- PoE 2 also: `web/library`, `web/leveling`, `web/help`, `web/notepad`;
  `dataParser/`, issue templates, `versionCheck.py`, `testUpdate.sh`,
  `.pre-commit-config.yaml`, `AI_POLICY.md`.

## Where new game content comes from

New items, bases, uniques, stats and translations arrive with the upstream
merge: upstream regenerates `renderer/public/data/**` and the parser after a
patch. Prices are live (trade API, poe.ninja) and need no update.
Flow: upstream → daily mirror to the fork's `upstream-sync` branch + PR →
merged by hand on request (`update-from-upstream`) into fork `lite` → `Bump frontends` → exile-lens `main` → automatic release (`merge-and-release` skill, `release.yml`).
