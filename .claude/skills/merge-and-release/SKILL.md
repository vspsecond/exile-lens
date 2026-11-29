---
name: merge-and-release
description: Finish any piece of work the Exile Lens way without being told - work on a feat/fix/chore branch, decide the SemVer level yourself by writing the CHANGELOG entry (Breaking=major, Added/Changed=minor, Fixed/Updated=patch, none for docs/CI), open the PR, land it with scripts/land.sh (waits for CI, fast-forwards main or lite; never GitHub merge commits), and let release.yml bump the version, tag vX.Y.Z and publish the installer and portable zip. Use whenever work is ready to land, or the user asks to release, publish, push to main or make a version.
---

# Merge and release

Rules: `exile-lens/docs/CONVENTIONS.md` ("Branches and pull requests",
"Versions and releases"). Never commit on `main`/`lite`, never edit the
version or create tags by hand: `release.yml` does both from the changelog.

## 1. Branch (at the start of the work)

In every repo the work touches, from the up-to-date default branch:
`git switch main` (or `lite`) `&& git pull --ff-only && git switch -c <kind>/<slug>`
- `feat/` new or changed behaviour, `fix/` bug fix, `chore/` docs, CI,
  skills, refactors, dependencies. Same name in all repos involved.

## 2. Decide the version: the CHANGELOG entry (exile-lens)

Pick the section yourself from what the user will notice:

| If the change... | Section | Release |
|---|---|---|
| resets or breaks settings/data, removes a feature or a game, changes how it installs or updates | `Breaking` | major |
| adds a feature, widget, setting, hotkey, restored upstream feature | `Added` | minor |
| visibly changes behaviour or design | `Changed` | minor |
| fixes a bug, crash, wrong price, slowness | `Fixed` | patch |
| brings new game data / fixes from the original apps, useful dependency updates | `Updated` | patch |
| only docs, CI, skills, tests, invisible refactors | no entry | no release |

`bash scripts/changelog.sh add Fixed "Esc closes the price check in PoE 2"`
(one line per user-visible change, user's point of view). Check the result:
`bash scripts/changelog.sh plan` → e.g. `patch 0.1.1`. Commit the entry with
the change on the branch.

## 3. PR and merge

Forks first (when they changed), then exile-lens:

1. Fork: `bash scripts/check.sh`, push the branch,
   `gh pr create -R vspsecond/<fork> --base lite --title "<subject>" --body "<what and why>"`,
   then `bash ../exile-lens/scripts/land.sh` (waits for CI, fast-forwards `lite`).
2. exile-lens: on its branch, `git submodule update --remote frontends/poe1 frontends/poe2`
   if a fork changed (commit `Bump frontends (...)`; if `bump-frontends` already
   moved them on main, `git rebase origin/main` drops that part), Rust checks,
   CHANGELOG entry, push, `gh pr create -R vspsecond/exile-lens --base main ...`.
3. `bash scripts/land.sh` (waits for CI, fast-forwards `main`, deletes the
   branch). The PR's `changelog` job prints the release the merge will make;
   a warning means an app change has no entry - add one or confirm that no
   release is intended.

Every commit on the branch lands as it is (no squash): keep them clean, each
one following the Commits rules. Never `gh pr merge` or the GitHub merge
button: their commits carry the account's personal email.

Upstream merges are made locally on `lite` (merge commit as vspsecond) and
pushed; an open `upstream-sync` PR then closes itself.

## 4. The release (automatic)

The merge to `main` starts `release.yml`: it commits `Release X.Y.Z`, then
builds, tags `vX.Y.Z` and publishes `Exile Lens_X.Y.Z_x64-setup.exe` and
`Exile Lens_X.Y.Z_x64-portable.zip` with the changelog section as notes.
Follow it: `gh run watch -R vspsecond/exile-lens $(gh run list -R vspsecond/exile-lens -w Release -L 1 --json databaseId --jq '.[0].databaseId')`
(there are two runs: prepare, then build). Then `git pull --ff-only` on
`main` to get the release commit, and give the user the release link:
`gh release view vX.Y.Z -R vspsecond/exile-lens --json url --jq .url`.

No `BOT_TOKEN` → the plan job warns and nothing is released; ask the user to
run `scripts/set-bot-token.ps1` (docs/MAINTENANCE.md). A local build for
testing is always possible: `./scripts/build.ps1` → `..\exile-lens-build`.
