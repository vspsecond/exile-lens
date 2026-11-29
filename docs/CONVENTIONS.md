# Conventions (all three repos)

This file is the single source of truth for how `exile-lens`,
`awakened-poe-trade` and `exiled-exchange-2` are kept. The forks' `CLAUDE.md`
files point here; change the rules here first.

## Repos

| Repo | Default branch | What it is | Upstream |
|---|---|---|---|
| `vspsecond/exile-lens` | `main` | Rust/Tauri core, the hub (shared workflows, skills, these rules) | none |
| `vspsecond/awakened-poe-trade` | `lite` | PoE 1 UI, submodule `frontends/poe1` | `SnosMe/awakened-poe-trade` `master` |
| `vspsecond/exiled-exchange-2` | `lite` | PoE 2 UI, submodule `frontends/poe2` | `kvan7/Exiled-Exchange-2` `master` |

All three are **private**. Every fork keeps only `lite` on GitHub: the
upstream `master` is fetched from the `upstream` remote, never pushed to
`origin` (upstream's own workflows only run on `master`, so they stay idle).

Local layout (one folder, `poe-trade-fork/`):

```
poe-trade-fork/
  CLAUDE.md                 workspace pointer to this file (not versioned)
  .claude/skills            junction to exile-lens/.claude/skills
  awakened-poe-trade/       fork clone (lite)
  exiled-exchange-2/        fork clone (lite)
  exile-lens/               hub repo (main), frontends/ = submodule clones
  exile-lens-build/         build output (installer + portable)
```

Run `bash exile-lens/scripts/setup-workspace.sh` once on a new machine or
clone: it sets identity, hooks, line endings and remotes in every repo.

## Identity (hard rule)

- Only the **vspsecond** GitHub account. Author and committer email:
  `362398084+vspsecond@users.noreply.github.com`, name `vspsecond`.
- Never a personal email, never another account, no bot authors
  (no Dependabot or Renovate: updates are done by our own workflows, which
  commit as vspsecond).
- Enforced three times: `user.email` in each clone, the `.githooks/pre-commit`
  hook, and the identity step in CI (fails on any commit that is not
  upstream's and not vspsecond's).

## Commits

- One logical change per commit. Subject in plain English, imperative or
  descriptive sentence, no prefix, no trailing period, ≤ 72 characters:
  `Search right away on every price check`.
- Fork-only changes that exist for Exile Lens start with `Exile Lens: `.
- Upstream merges: `Merge upstream master (N commits)`.
- Submodule bumps: `Bump frontends (poe1 <sha7>, poe2 <sha7>)`.
- Commits made with Claude end with the `Co-Authored-By:` trailer.
- Push straight to the default branch for small changes; use a branch and a
  PR when CI must pass first or a change needs review.

## Line endings

- `exile-lens`: `.gitattributes` forces LF.
- Forks: upstream has some CRLF files, so the forks have no `.gitattributes`
  (it would rewrite those files and conflict with upstream). Instead every
  clone uses `core.autocrlf=false`: files are checked out byte-for-byte and
  edits keep each file's existing line endings.

## Changing the forks

- Keep the diff to upstream small so upstream merges stay easy.
- Exile Lens behaviour is guarded by `Host.isExileLens`; the plain Electron
  build must keep working.
- Mark temporary code with a `TODO(<slug>)` comment and list it below.
- Before pushing: `bash scripts/check.sh` in the fork (same script CI runs).

Open markers:

- `TODO(remove-ee2-api)`: the PoE 2 price API `api.exiledexchange2.dev`
  (EE2 `Prices.ts`, `main/src/proxy.ts`, exile-lens `proxy.rs`). Remove when
  poe.ninja serves a combined PoE 2 endpoint.

## Changing exile-lens

- `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and `cargo test`
  must pass (CI runs them on Windows).
- Version lives in `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json`
  (SemVer, both the same). Releases are tags `vX.Y.Z`.
- Logs never contain item text, clipboard text or other user data.

## Automation (GitHub Actions)

| When | Where | What |
|---|---|---|
| Daily 05:00 UTC + manual | each fork, `upstream-sync.yml` | Merge upstream `master` into `lite`, run `scripts/check.sh`, push. On conflict or failure: PR `upstream-sync → lite` labelled `upstream-sync` |
| Push / PR to `lite` | each fork, `lite-ci.yml` | `scripts/check.sh` + identity check |
| After a fork push + daily 06:00 UTC | exile-lens, `bump-frontends.yml` | Move submodules to the forks' `lite` tips, commit, push |
| Push / PR to `main` | exile-lens, `ci.yml` | rustfmt, clippy, tests, identity check (Windows) |
| Mondays 04:00 UTC + manual | exile-lens, `deps.yml` | `cargo update`, test, commit if green |
| Tag `v*` | exile-lens, `release.yml` | Build installer + portable zip, GitHub release |

The fork jobs are thin callers of the reusable workflows in
`exile-lens/.github/workflows/fork-*.yml`: change those once and both forks
follow. Workflows that push or open PRs use the `BOT_TOKEN` secret (a
fine-grained token of vspsecond, see `docs/MAINTENANCE.md`), so their pushes
trigger CI like a normal push.

## Claude Code

- Skills live in `exile-lens/.claude/skills/` (also reached from the
  workspace root through the junction). On request: `make-change` (anything
  new or changed), `update-from-upstream` (take the original apps' changes and
  adapt them, incl. porting `main/` to Rust), `repo-status`. Building blocks:
  `upstream-sync`, `bump-frontends`, `release`, `overlay-test`.
- Every session starts with `scripts/status.sh` output (workspace
  SessionStart hook from `workspace/settings.json`); the workspace
  `CLAUDE.md` comes from `workspace/CLAUDE.md` and imports this file and
  `REPO-MAP.md`.
- Tests that send keys (`overlay-test`) only run against the dummy game
  window and abort if anything else has focus.
