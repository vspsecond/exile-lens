# Maintenance: GitHub setup and the bot token

How the three public repos are wired on GitHub. Rules and the automation
table: `CONVENTIONS.md`.

## Repo settings (all three)

- Visibility: public (since 2026-11-30), so anyone can download releases
  without an account. No repo holds a token, password or personal data;
  secret scanning and push protection are on in all three and block a push
  that contains one. The forks are standalone repos, not GitHub forks:
  upstream stays a plain `upstream` remote.
- `exile-lens` was re-created when it went public, with a cleaned history.
- Workflows that run third-party code (`npm ci`, crate build scripts) never
  get `BOT_TOKEN` in their checkout (`persist-credentials: false`); it is
  passed only to the step that pushes or publishes.
- Default branch: `main` (exile-lens), `lite` (forks).
- Actions: enabled; "Allow GitHub Actions to create and approve pull
  requests" on (the sync PRs).
- The forks call exile-lens's reusable workflows; public repos share them
  with no extra setting.
- Forks: upstream's own workflows (`main.yml`, `pages.yml`, `test.yml`) are
  deleted from `lite` (listed in `scripts/trimmed-paths.txt`). They still
  exist on the mirrored `upstream-sync` branch, so keep any that shows up in
  the Actions tab disabled (APT's Docs is: it triggers on every branch).
- The rules are enforced by the pre-commit hook and the CI identity check
  (no rulesets or branch protection are set up).
- Pull requests from other people's forks run CI without secrets
  (`pull_request`, never `pull_request_target`), so `BOT_TOKEN` cannot leak.

## BOT_TOKEN

Workflows that push or open PRs use the repo secret `BOT_TOKEN`: pushes made
with the built-in `GITHUB_TOKEN` do not start other workflows and may not
change workflow files (upstream merges sometimes do).

Create it as **vspsecond**: github.com → Settings → Developer settings →
Fine-grained tokens → Generate new token.

- Name `exile-lens-bot`, expiration 1 year (calendar the renewal).
- Repository access: only `exile-lens`, `awakened-poe-trade`,
  `exiled-exchange-2`.
- Permissions: Contents RW, Pull requests RW, Issues RW (labels),
  Workflows RW, Actions RW (start `bump-frontends`), Metadata R.

Store it in all three repos (PowerShell, from the workspace folder):

```
./exile-lens/scripts/set-bot-token.ps1 -Open   # opens the page, lists the settings
# copy the new token, then:
./exile-lens/scripts/set-bot-token.ps1         # reads the clipboard, sets the secret, clears it
```

When it expires, the sync and bump jobs fail with 401 and `status.sh` still
shows it as set: create a new token and run the script again.

A re-created repo (even with the same name) is a new repo for the token:
add it under the token's Repository access, regenerate the token and run the
script again, because a stored secret cannot be read back.

## Minutes

Public repos have unlimited free Actions minutes. Normal use: daily upstream mirrors and bumps (Linux, ~1 min each when
nothing changed), CI per exile-lens push (~10 Windows min), weekly
dependency update. Upstream's macOS packaging job never runs (it is
disabled, and it only triggers on `master`).
