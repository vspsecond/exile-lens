---
name: upstream-sync
description: Merge upstream (SnosMe/awakened-poe-trade or kvan7/Exiled-Exchange-2) master into a fork's lite branch, resolve conflicts while keeping the lite trim, Dark glass design and Exile Lens patches, check, push and bump exile-lens. Use when an "upstream-sync" PR or failed Upstream sync run appears, or when asked to update a fork from upstream or pick up a new league.
---

# Upstream sync (forks)

Forks: `awakened-poe-trade` (upstream `SnosMe/awakened-poe-trade`) and
`exiled-exchange-2` (upstream `kvan7/Exiled-Exchange-2`), both in the
workspace folder next to `exile-lens`. Rules: `exile-lens/docs/CONVENTIONS.md`.

Nothing merges upstream automatically: our fork differs a lot, so every
update is merged here, by hand. The daily `Upstream sync` workflow only
mirrors upstream into the `upstream-sync` branch and keeps one PR
("Upstream: N new commits") open that lists the new commits and the files
that will conflict - read it first (`gh pr view -R vspsecond/<fork> upstream-sync`).
Merging `upstream/master` (or `origin/upstream-sync`, the same commit) into
`lite` here closes that PR by itself.

## Steps

1. In the fork clone: `git status` must be clean, branch `lite`.
   `git fetch upstream && git pull --ff-only origin lite`.
2. See what is coming: `git log --oneline lite..upstream/master` and
   `git diff --stat lite...upstream/master`.
3. `bash ../exile-lens/scripts/merge-upstream.sh`: merges `upstream/master`
   (message `Merge upstream master (N commits)`, not committed yet), deletes
   the `remove` paths of `scripts/trimmed-paths.txt` again (Electron `main/`,
   docs, upstream CI, trimmed features) and keeps our `README.md`. It lists
   the conflicts that are left.
4. Resolve each remaining conflict by intent:
   - **Deleted on lite but not in the list**: keep it deleted (`git rm`)
     and add its path to `scripts/trimmed-paths.txt`, unless the price
     check, settings or chat hotkeys now import it; then restore only what
     is needed (and if a listed path is needed, remove its line).
   - **Styling** (`.vue` templates and classes, `tailwind.config.js`,
     `src/assets/theme.css`): keep our Dark glass classes (`el-*` tokens,
     see `exile-lens/docs/DESIGN.md`) and take upstream's logic and new
     fields.
   - **Exile Lens patches** (`Host.isExileLens`, `IPC.ts`, `ipc/types.ts`
     `IpcOpenBrowser`, `OverlayWindow.vue` keydown, `PriceCheckWindow.vue`
     open-browser, `CheckedItem.vue` immediate search): keep ours, adapt to
     upstream's new code.
   - **Data and parsers** (`renderer/public/data/**`, parser, stat matching,
     `client_strings.js`): take upstream's, they carry the new league.
   - Keep each file's existing line endings (`core.autocrlf=false`).
5. `bash scripts/check.sh` must pass. Fix what upstream changes broke.
6. `git -c core.autocrlf=false commit --no-edit` (finishes the merge), then
   `git push origin lite`. An open `upstream-sync` PR closes as merged by
   itself once its commits are in `lite`.
7. CI bumps exile-lens automatically; to do it locally, use the
   `bump-frontends` skill.

Never push `master`, never push to `upstream`, commit only as vspsecond.
