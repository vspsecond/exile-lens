# Stores the BOT_TOKEN secret in all three repos (see docs/MAINTENANCE.md).
# 1. Create the fine-grained token as vspsecond (this opens the page).
# 2. Copy the token, then run this script: it reads the clipboard, sets the
#    secret through gh and clears the clipboard. The token is never printed.
# Usage (PowerShell): ./exile-lens/scripts/set-bot-token.ps1 [-Open]
param([switch]$Open)
$ErrorActionPreference = "Stop"
$repos = "exile-lens", "awakened-poe-trade", "exiled-exchange-2"

if ($Open) {
  Start-Process "https://github.com/settings/personal-access-tokens/new"
  Write-Host @"
Create it with:
  Name: exile-lens-bot     Expiration: 1 year     Resource owner: vspsecond
  Repository access: Only select repositories -> $($repos -join ', ')
  Permissions (Repository): Actions RW, Contents RW, Issues RW,
    Pull requests RW, Workflows RW (Metadata R is added by itself)
Then copy the token and run this script again without -Open.
"@
  return
}

$login = gh api user --jq .login
if ($login -ne "vspsecond") { throw "gh is logged in as '$login', not vspsecond" }
$token = (Get-Clipboard -Raw).Trim()
if ($token -notmatch '^github_pat_[A-Za-z0-9_]{20,}$') { throw "The clipboard does not hold a fine-grained token (github_pat_...)" }
try {
  foreach ($r in $repos) {
    $token | gh secret set BOT_TOKEN -R "vspsecond/$r"
    if ($LASTEXITCODE -ne 0) { throw "gh secret set failed for $r" }
    Write-Host "BOT_TOKEN set in vspsecond/$r"
  }
} finally {
  Set-Clipboard -Value " "
  $token = $null
}
Write-Host "Done. Clipboard cleared."
