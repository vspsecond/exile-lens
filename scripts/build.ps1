# Builds both UIs and Exile Lens (installer + portable folder).
# Usage (PowerShell, from the repo root):  ./scripts/build.ps1 [-OutDir ..\exile-lens-build] [-SkipUi]
# -SkipUi: use the UI builds already in frontends/*/renderer/dist (the release
# workflow builds them on Linux, as upstream does).
param([string]$OutDir = "$PSScriptRoot\..\..\exile-lens-build", [switch]$SkipUi)
$root = Resolve-Path "$PSScriptRoot\.."
$env:Path = "C:\Program Files\nodejs;$env:USERPROFILE\.cargo\bin;" + $env:Path

# Tools write warnings to stderr; judge each step by its exit code instead.
function Invoke-Step([string]$name, [scriptblock]$cmd) {
  & $cmd 2>&1 | ForEach-Object { "$_" }
  if ($LASTEXITCODE -ne 0) { throw "$name failed (exit code $LASTEXITCODE)" }
}

Invoke-Step "submodule update" { git -C $root submodule update --init --recursive }

foreach ($game in "poe1", "poe2") {
  Push-Location "$root\frontends\$game\renderer"
  try {
    if (-not $SkipUi) {
      Invoke-Step "$game npm ci" { npm ci --no-audit --no-fund }
      # The PoE 2 build also generates its *.index.bin lookup files.
      Invoke-Step "$game build" { npm run build }
      Invoke-Step "$game licences" { node "$root\scripts\third-party-licenses.mjs" ui . dist\THIRD-PARTY-LICENSES.txt }
    }
    if (-not (Test-Path "dist\index.html")) { throw "$game UI build has no index.html" }
    # Licence texts must ship with every build (release.yml writes them on Linux).
    if (-not (Test-Path "dist\THIRD-PARTY-LICENSES.txt")) { throw "$game UI build has no THIRD-PARTY-LICENSES.txt" }
  } finally { Pop-Location }
}
if (-not (Test-Path "$root\frontends\poe2\renderer\dist\data\en\items-ref.index.bin")) {
  throw "PoE 2 UI build is missing its index files (price checks would fail)"
}

Push-Location "$root\src-tauri"
try {
  # Bundled by tauri.release.conf.json next to the exe.
  Invoke-Step "app licences" { node "$root\scripts\third-party-licenses.mjs" app gen\THIRD-PARTY-LICENSES.txt }
  # Only this build's installer may be copied out below.
  Remove-Item "$root\src-tauri\target\release\bundle\nsis\*.exe" -ErrorAction SilentlyContinue
  Invoke-Step "tauri build" { npx --yes @tauri-apps/cli@2.13.1 build --config tauri.release.conf.json }
} finally { Pop-Location }

$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force $OutDir | Out-Null
Get-ChildItem "$root\src-tauri\target\release\bundle\nsis\*.exe" | Copy-Item -Destination $OutDir -Force

# Portable folder: the exe with the UIs next to it (resource dir = exe dir).
$portable = "$OutDir\portable"
New-Item -ItemType Directory -Force "$portable\frontends" | Out-Null
Copy-Item "$root\src-tauri\target\release\exile-lens.exe" "$portable\Exile Lens.exe" -Force
Copy-Item "$root\src-tauri\gen\THIRD-PARTY-LICENSES.txt" "$portable\THIRD-PARTY-LICENSES.txt" -Force
foreach ($game in "poe1", "poe2") {
  if (Test-Path "$portable\frontends\$game") { Remove-Item -Recurse -Force "$portable\frontends\$game" }
  Copy-Item -Recurse "$root\frontends\$game\renderer\dist" "$portable\frontends\$game"
}
Write-Host "Built into $(Resolve-Path $OutDir)"
