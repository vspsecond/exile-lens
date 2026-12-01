---
name: update-from-upstream
description: On request, take what changed in the original projects (SnosMe/awakened-poe-trade, kvan7/Exiled-Exchange-2) and bring it into our forks and Exile Lens without redoing anything from zero - merge new data, items, parser and UI fixes, port upstream Electron main/ changes into the Rust core, and restore trimmed upstream features from their code. Use when the user asks to update, pull or grab changes from upstream/main/the original apps, to get a new league or patch, or to bring back a feature the originals have.
---

# Update from upstream (on request)

Map of everything: `exile-lens/docs/REPO-MAP.md`. Rules: `exile-lens/docs/CONVENTIONS.md`.
Upstream remotes: `upstream/master` in `awakened-poe-trade` (SnosMe, PoE 1)
and `exiled-exchange-2` (kvan7, PoE 2). We **reuse** upstream code: merge
it, port it, or check it out - never rewrite what upstream already has.

## 1. See what is new

```
bash exile-lens/scripts/status.sh
```
For each fork with new upstream commits:
```
base=$(git merge-base lite upstream/master)
git log --oneline $base..upstream/master
git diff --stat $base upstream/master
```
Group the changes for the user before merging:

| Area | Paths | What to do |
|---|---|---|
| Game data, new items/stats/translations | `renderer/public/data/**`, `renderer/src/assets/data/**` | Merge as is |
| Parser, price check, filters, trade | `renderer/src/parser/**`, `renderer/src/web/price-check/**` | Merge, keep Exile Lens patches |
| UI of kept widgets | `renderer/src/web/{overlay,settings,ui}/**`, `.vue` | Merge logic, keep Dark glass styling |
| Trimmed features | `web/map-check`, `item-check`, ... (`scripts/trimmed-paths.txt`) | Dropped by `merge-upstream.sh` unless the user wants them |
| Electron host | `main/src/**` | Not in lite (dropped on merge): port to Rust (step 3) |
| IPC contract | `ipc/types.ts`, `ipc/KeyToCode.ts` | Merge, then port to `types.rs` / `keys.rs` |
| Build, deps | `renderer/package*.json`, `vite`/`tailwind` config | Merge; fix the build if needed |
| Docs site, upstream CI, tooling | `docs/**`, `.github/**`, `dataParser/**` | Dropped by `merge-upstream.sh` |

## 2. Merge into the forks

Follow the `upstream-sync` skill (merge, resolve by intent, `bash scripts/check.sh`,
commit as vspsecond, `git push origin lite`). One fork at a time.

## 3. Port host changes into exile-lens

For every upstream change under `main/src/` or `ipc/` since `$base`:
`git diff $base upstream/master -- main/src ipc`. Using the mapping table in
`REPO-MAP.md`, apply the same behaviour change to the Rust module (same
names, same order of operations, same constants; keep our Win32 lessons in
`exile-lens/CLAUDE.md`). Typical ones: a new proxied host (`PROXY_HOSTS` →
`proxy.rs` allowlist), a new `HostConfig` field or event (`types.rs`, and
handle it in `app.rs`), a new shortcut action (`shortcuts.rs`), a changed
clipboard timing (`clipboard.rs`). Add or update a unit test for each port.
Then in `src-tauri`: `cargo fmt`, `cargo clippy --all-targets -- -D warnings`,
`cargo test`.

## 4. Restore a trimmed feature (only when asked)

1. In the fork: delete the feature's lines from `scripts/trimmed-paths.txt`, then
   `git checkout upstream/master -- renderer/src/web/<feature>`
   (plus any files it imports that `lite` deleted: `git diff --stat lite upstream/master`).
2. Register it again where upstream does (widget registry, settings pages,
   i18n keys) - copy upstream's lines, do not invent new ones.
3. Restyle to Dark glass (`el-*` classes, `docs/DESIGN.md`).
4. If it needs host support from `main/` (e.g. client.txt log reading for
   `client-log`/`stopwatch`), port that part to Rust (step 3).
5. `bash scripts/check.sh`, commit `Restore <feature> from upstream`, push.

## 5. Finish

- Bump the submodules (`bump-frontends` skill), commit the Rust ports in
  exile-lens, push.
- Build and test: `./scripts/build.ps1`; for focus/hotkey changes also the
  `overlay-test` skill.
- Land it with `merge-and-release` (fork PRs, then the exile-lens PR with an
  `Updated` entry, plus `Added` for restored features); the merge releases it.
- Report to the user: what came from upstream (new items/league, fixes),
  what was ported to Rust, anything left out and why.
