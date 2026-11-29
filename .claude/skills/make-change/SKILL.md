---
name: make-change
description: Implement anything the user asks for Exile Lens (new feature, fix, setting, design change, hotkey, price-check behaviour) end to end across the right repos - find where it lives, change the fork UI(s) and/or the Rust core, check, commit as vspsecond, push, bump, build and verify. Use for any request to add, change, fix or improve something in Exile Lens or the PoE 1 / PoE 2 UIs.
---

# Make a change (on request)

Map: `exile-lens/docs/REPO-MAP.md`. Rules: `exile-lens/docs/CONVENTIONS.md`.
Lessons: `exile-lens/CLAUDE.md`. Start with `bash exile-lens/scripts/status.sh`:
all clones clean and up to date (pull first if not). Then start a branch in each
repo you will touch (`feat/`, `fix/` or `chore/<slug>`, `merge-and-release` step 1).

## 1. Decide where it goes

| Request is about | Change it in |
|---|---|
| Price-check results, filters, stats, item parsing, trade search | forks: `renderer/src/web/price-check/**`, `renderer/src/parser/**` |
| Look and feel, layout, colours | forks: `.vue` files, `renderer/src/assets/theme.css`, `tailwind.config.js`; tokens in `exile-lens/docs/DESIGN.md` |
| Settings pages, options | forks: `renderer/src/web/settings/**` (+ `Config.ts`); a host-side option also in `types.rs` / `app.rs` |
| Hotkeys, overlay focus, Esc, click-through, game detection | exile-lens: `shortcuts.rs`, `overlay.rs`, `input.rs`, `area_tracker.rs`, `game_window.rs` |
| Network, new site or API | exile-lens `proxy.rs` allowlist (+ the fork's request code) |
| Tray, startup, logs, config files, installer, icon | exile-lens: `app.rs`, `logger.rs`, `config_store.rs`, `tauri*.conf.json`, `icons/` |
| Something upstream already has | `update-from-upstream` skill (reuse their code) |

UI changes usually apply to **both games**: make it in `awakened-poe-trade`
(no semicolons, single quotes) and in `exiled-exchange-2` (Prettier: double
quotes, semicolons). Keep the diff to upstream small; guard Exile Lens-only
behaviour with `Host.isExileLens`.

## 2. Implement and check

- Forks: `bash scripts/check.sh` in each changed fork.
- exile-lens: in `src-tauri`, `cargo fmt`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test`; add a unit test for new logic.
- Focus, hotkey or Esc changes: also the `overlay-test` skill.

## 3. Ship it

1. Commit on the work branch in each repo (plain sentence; `Exile Lens: `
   prefix for fork changes that exist only for Exile Lens).
2. Add the CHANGELOG entry - its section is the version decision
   (`merge-and-release` skill, step 2). Do this yourself; never ask the user
   which version.
3. `./scripts/build.ps1` → `exile-lens-build\` (installer + portable) so the
   user can try it before merging.
4. Land it with `merge-and-release`: PRs, CI, `scripts/land.sh`; the merge to
   `main` publishes the release.
5. Tell the user what changed, where, how it was verified, which version it
   released as (link), and what to test in game.
