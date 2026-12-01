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
- The rules are enforced by the pre-commit hook and the CI identity check.
  A ruleset "Protect default branch" on `main` (exile-lens) and `lite`
  (forks) blocks force-pushes and deleting the branch; fast-forwards from
  `land.sh` and the bots still go through.
- Dependabot **alerts** are on in all three (e-mail on a vulnerable
  dependency). Dependabot security *updates* stay off: they would commit as
  a bot (`deps.yml` updates as vspsecond instead).
- Pull requests from other people's forks run CI without secrets
  (`pull_request`, never `pull_request_target`), so `BOT_TOKEN` cannot leak.

## Supply chain (automatic)

- Every `uses:` in `.github/workflows` names a commit hash with the version
  as a comment (`actions/checkout@<sha> # v6.1.0`), so a moved or hijacked
  tag cannot change a build. `deps.yml` moves them weekly to the newest
  release of the same major version (`scripts/update-action-pins.sh`) and
  pushes as vspsecond; a new major version is a manual change.
- `ci.yml` runs `cargo audit` (RustSec advisories) on every push and PR and
  every Monday, so a new advisory fails CI even without code changes.
- Each release carries `SHA256SUMS.txt` and a GitHub build attestation for
  the installer and the zip. Anyone can check a download with
  `gh attestation verify <file> -R vspsecond/exile-lens`. The download page
  shows the SHA-256 as the buttons' tooltip.

## Code signing (SignPath, needs the owner)

Free for open-source projects; removes the SmartScreen warning and most
antivirus false alarms. Steps for vspsecond:

1. Turn on two-factor authentication on the GitHub account (required).
2. Apply at https://signpath.org (SignPath Foundation, "Apply for free code
   signing"): project `vspsecond/exile-lens`, MIT, built by GitHub Actions
   (`release.yml`), download page and `PRIVACY.md` as the privacy policy.
3. After approval: install the SignPath GitHub App on `exile-lens`, and
   store `SIGNPATH_API_TOKEN` plus the organization id, project slug and
   signing policy slug they give you as repo secrets.
4. Ask Claude to add the signing step: `release.yml` submits the installer
   and the exe to SignPath before the updater signature and the checksums,
   and the site gets the code signing policy page SignPath asks for.

## Auto-update signing key

Installed copies update themselves (`src-tauri/src/updater.rs`): they read
`latest.json` from the latest release and only install an installer signed
with the updater key. The public half is `plugins.updater.pubkey` in
`src-tauri/tauri.conf.json`; the private half is the exile-lens secret
`TAURI_SIGNING_PRIVATE_KEY` (no password), used only by the signing step of
`release.yml`.

- The key file lives outside the repos: `%USERPROFILE%\.tauri\exile-lens-updater.key`.
  Keep a copy in a password manager. **If it is lost, no installed copy can
  update any more**: a new key needs a new `pubkey` and everyone reinstalls once.
- Never commit it or paste it anywhere else.
- Set or restore the secret (PowerShell):
  `gh secret set TAURI_SIGNING_PRIVATE_KEY -R vspsecond/exile-lens --body (Get-Content -Raw "$env:USERPROFILE\.tauri\exile-lens-updater.key")`
- Without the secret, releases still publish (installer + zip) but have no
  `latest.json`, so installed copies do not see them (`release.yml` warns).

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
