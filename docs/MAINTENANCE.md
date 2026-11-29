# Maintenance: GitHub setup and the bot token

How the three private repos are wired on GitHub. Rules and the automation
table: `CONVENTIONS.md`.

## Repo settings (all three)

- Visibility: private. `awakened-poe-trade` was a public GitHub fork, which
  cannot be made private, so it was re-created as a private repo with the
  same name and history (`lite` only); upstream stays a plain `upstream`
  remote.
- Default branch: `main` (exile-lens), `lite` (forks).
- Actions: enabled; "Allow GitHub Actions to create and approve pull
  requests" on (the sync PRs).
- exile-lens → Settings → Actions → General → Access: "Accessible from
  repositories owned by the user" (the forks call its reusable workflows).
- Forks: upstream's own workflows (`main.yml`, `pages.yml`, `test.yml`) stay
  in the tree so upstream merges do not conflict. They only trigger on
  `master` (or, APT `pages.yml`, on docs changes), so GitHub has not even
  registered them; if one shows up in the Actions tab, disable it there.
- Free plan: rulesets and branch protection do not apply to private repos,
  so the rules are enforced by the pre-commit hook and the CI identity check.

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

## Minutes

Private repos on the Free plan get 2,000 Actions minutes a month; Windows
counts double. Normal use: daily upstream mirrors and bumps (Linux, ~1 min each when
nothing changed), CI per exile-lens push (~10 Windows min), weekly
dependency update. Upstream's macOS packaging job never runs (it is
disabled, and it only triggers on `master`).
