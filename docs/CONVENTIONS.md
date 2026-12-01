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

All three are **public** (no secrets or personal data in them; see
`MAINTENANCE.md`). Every fork keeps only `lite` on GitHub: the
upstream `master` is fetched from the `upstream` remote, never pushed to
`origin`. `lite` carries only what Exile Lens uses (`renderer/`, `ipc/` and
our own files); upstream's Electron app, docs site, CI and tooling stay in
`upstream/master` (see "Changing the forks").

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

## GGG rules for third-party tools (hard rule)

Exile Lens must stay what GGG allows: a tool that only reads what the player
copies and shows information. Never build, even when asked:

- More than one server action per key press (buying, whispering several
  players, crafting or trade loops). One hotkey = one Ctrl+C, one chat
  message, one stash-tab switch.
- Any action without the player's key press: auto-clicking, auto-replies,
  reacting to the game or to whispers by itself.
- Reading or writing game memory, injecting into the game process, or
  modifying game files (reading `production_Config.ini` / `client.txt` is fine).
- Getting around trade API limits: keep the UIs' rate limiter, pass the
  `x-rate-limit-*` / `retry-after` headers through, no parallel bursts.
- Hiding who we are: requests from the proxy use our own User-Agent
  `ExileLens/<version> (PoE price checker; fork of Awakened PoE Trade and
  Exiled Exchange 2; contact: github.com/vspsecond)` (`proxy.rs`), never a
  browser string. Changing it: test the trade APIs (incl. an exchange
  search), poe.ninja and api.exiledexchange2.dev with curl first.
- GGG branding: own name and icon, "not affiliated with GGG" in the README.

If a request needs any of these, say so and offer an allowed alternative.

## Commits

- One logical change per commit. Subject in plain English, imperative or
  descriptive sentence, no prefix, no trailing period, ≤ 72 characters:
  `Search right away on every price check`.
- Fork-only changes that exist for Exile Lens start with `Exile Lens: `.
- Upstream merges: `Merge upstream master (N commits)`.
- Submodule bumps: `Bump frontends (poe1 <sha7>, poe2 <sha7>)`.
- Release commits: `Release X.Y.Z` (made by `release.yml` only).
- Commits made with Claude end with the `Co-Authored-By:` trailer.

## Branches and pull requests

- `main` (exile-lens) and `lite` (forks) only change through pull requests.
  The pre-commit hook refuses direct commits there (merges are allowed;
  `ALLOW_PROTECTED_COMMIT=1` for emergencies). Only automation (sync, bumps, release commits) and upstream merges
  (`upstream-sync` skill, merge commits on `lite`) go to them directly.
- Work branches start from the up-to-date default branch and are named by
  kind: `feat/<slug>` (new or changed behaviour), `fix/<slug>` (bug fix),
  `chore/<slug>` (docs, CI, skills, refactors, dependencies). One topic per
  branch; use the same branch name in every repo the change touches.
- Every `gh` command names the repo: `-R vspsecond/<repo>`. With an
  `upstream` remote, gh otherwise targets the original project (SnosMe /
  kvan7); `setup-workspace.sh` also pins `gh repo set-default` to origin.
- Each commit on the branch follows the Commits rules (they all land as
  they are); PR title = the main commit subject.
- Land with `bash ../exile-lens/scripts/land.sh` (from the repo clone, on the
  branch): it waits for CI, then **fast-forwards** the default branch to the
  branch, deletes it, and GitHub marks the PR merged. Never use the GitHub
  merge button or `gh pr merge`: GitHub's merge and squash commits do not use
  the no-reply address, which breaks the identity rule. If the default
  branch moved on, `land.sh` says to rebase the branch and push it again.
  Upstream-sync PRs: merge `upstream/master` locally on `lite` (merge commit
  as vspsecond) and push; the PR closes itself.
- A change spanning a fork and exile-lens: merge the fork PR first, then
  open the exile-lens PR with the submodule bump and the CHANGELOG entry.

## Versions and releases (exile-lens)

SemVer `MAJOR.MINOR.PATCH`, one version for the app, in
`src-tauri/Cargo.toml`, `src-tauri/Cargo.lock` and `src-tauri/tauri.conf.json`.
Nobody edits it or tags by hand: it follows from `CHANGELOG.md`.

Every PR that changes what the user gets adds an entry under
`## [Unreleased]` with `bash scripts/changelog.sh add <Section> "<entry>"`.
The section is the version decision:

| Section | Use for | Release |
|---|---|---|
| `Breaking` | Settings or data reset/incompatible, a feature or game removed, a different install or update path | **major** (1.0.0 → 2.0.0) |
| `Added` | New feature, widget, setting, hotkey, restored upstream feature, support for a new game mode | **minor** (1.2.0 → 1.3.0) |
| `Changed` | Behaviour or design users will notice | **minor** |
| `Fixed` | Bug fixes, crashes, wrong prices, performance | **patch** (1.2.3 → 1.2.4) |
| `Updated` | New game data, items and fixes from the original apps; dependency updates users benefit from | **patch** |
| (no entry) | Docs, CI, skills, tests, refactors with no visible change | no release |

The highest section wins. Entries are one line, user's point of view,
present tense ("Esc closes the price check").

On every push to `main`, `release.yml` reads `[Unreleased]`: if it has
entries it commits `Release X.Y.Z` (version bumped everywhere, entries moved
under `## X.Y.Z - date`), then builds that commit, tags `vX.Y.Z` and
publishes the GitHub release with the installer, the portable zip,
`latest.json` (auto-update, signed with `TAURI_SIGNING_PRIVATE_KEY`) and the
changelog section as notes. Upstream data reaching `main` through
`bump-frontends` gets an `Updated` entry by itself, so it becomes a patch
release the same day. `0.x` versions follow the same table; 1.0.0 comes with
the first `Breaking` entry or when the user calls the app stable.

## Line endings

- `exile-lens`: `.gitattributes` forces LF.
- Forks: upstream has some CRLF files, so the forks have no `.gitattributes`
  (it would rewrite those files and conflict with upstream). Instead every
  clone uses `core.autocrlf=false`: files are checked out byte-for-byte and
  edits keep each file's existing line endings.

## Changing the forks

- Keep the diff to upstream's `renderer/` small so upstream merges stay
  easy; guard Exile Lens behaviour with `Host.isExileLens` instead of
  rewriting upstream code.
- Whole parts lite does not use (Electron `main/`, docs site, upstream CI,
  data builders, trimmed features) are deleted and listed in the fork's
  `scripts/trimmed-paths.txt`. Merge upstream with
  `bash ../exile-lens/scripts/merge-upstream.sh`: it drops those paths again
  and keeps our `README.md`, so they never conflict. Deleting more: add the
  path to the list in the same commit. Restoring: remove its line first.
- Keep each fork's `LICENSE` (upstream's MIT notice) unchanged; the README
  credits the original project.
- Mark temporary code with a `TODO(<slug>)` comment and list it below.
- Before pushing: `bash scripts/check.sh` in the fork (same script CI runs).

Open markers:

- `TODO(remove-ee2-api)`: the PoE 2 price API `api.exiledexchange2.dev`
  (EE2 `Prices.ts`, `main/src/proxy.ts`, exile-lens `proxy.rs`). Remove when
  poe.ninja serves a combined PoE 2 endpoint.

## Changing exile-lens

- `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and `cargo test`
  must pass (CI runs them on Windows).
- Versions and releases: see above (never edit the version by hand).
- Logs never contain item text, clipboard text, key presses or other user
  data. The keyboard hook only reacts to the keys it needs (Esc, overlay key,
  Alt, Ctrl+wheel); nothing records, stores or shows what the user types,
  not even behind a debug option. Enforced in code: `InputEvent` has no
  `Debug`/`Display`/`Serialize`, and `tests/privacy.rs` fails on any log
  statement that mentions a key press.
- `PRIVACY.md` is our privacy policy (also on the download page as
  `privacy.html`). A change in what the app reads, stores or sends (a new
  host in `proxy.rs`, a new file, a new kind of log line) updates it in the
  same PR, with its "Last updated" date.

## Automation (GitHub Actions)

| When | Where | What |
|---|---|---|
| Daily 05:00 UTC + manual | each fork, `upstream-sync.yml` | Mirror upstream `master` to the `upstream-sync` branch and keep one PR `upstream-sync → lite` ("Upstream: N new commits", label `upstream-sync`) listing the commits and the files that will conflict. Never changes `lite`: merging is done on request (`update-from-upstream` skill) |
| Push / PR to `lite` | each fork, `lite-ci.yml` | `scripts/check.sh` + identity check |
| After a fork push + daily 06:00 UTC | exile-lens, `bump-frontends.yml` | Move submodules to the forks' `lite` tips, commit, push |
| Push / PR to `main` + Mondays | exile-lens, `ci.yml` | rustfmt, clippy, tests, `cargo audit`, identity check |
| Mondays 04:00 UTC + manual | exile-lens, `deps.yml` | `cargo update`, test, commit if green; move the GitHub Actions hash pins to their newest minor/patch release |
| Push to `main` | exile-lens, `release.yml` | CHANGELOG `[Unreleased]` has entries: commit `Release X.Y.Z`; untagged version: build, tag `vX.Y.Z`, publish installer + portable zip, `latest.json`, `SHA256SUMS.txt` and build attestations |
| After each Release run, `site/**` on `main` + manual | exile-lens, `pages.yml` | Rebuild the download page (https://vspsecond.github.io/exile-lens/) from the latest release and deploy it to GitHub Pages |
| PR to `main` | exile-lens, `ci.yml` `changelog` | Warns when an app change has no CHANGELOG entry; prints the release it will make |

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
  `merge-and-release` (branch, CHANGELOG entry = version decision, PR,
  land.sh fast-forward, automatic release), `upstream-sync`, `bump-frontends`, `overlay-test`.
- Every session starts with `scripts/status.sh` output (workspace
  SessionStart hook from `workspace/settings.json`). One `CLAUDE.md` holds
  everything: exile-lens's, which imports this file and `REPO-MAP.md`; the
  workspace `CLAUDE.md` (from `workspace/CLAUDE.md`) and the forks'
  `CLAUDE.md` files only import it.
- Tests that send keys (`overlay-test`) only run against the dummy game
  window and abort if anything else has focus.
