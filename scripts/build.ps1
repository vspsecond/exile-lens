# Builds both UIs and Exile Lens (installer + portable folder).
# Usage (PowerShell, from the repo root):  ./scripts/build.ps1 [-OutDir ..\exile-lens-build]
param([string]$OutDir = "$PSScriptRoot\..\..\exile-lens-build")
$ErrorActionPreference = "Stop"
$root = Resolve-Path "$PSScriptRoot\.."
$env:Path = "C:\Program Files\nodejs;$env:USERPROFILE\.cargo\bin;" + $env:Path

git -C $root submodule update --init --recursive

foreach ($game in "poe1", "poe2") {
  Push-Location "$root\frontends\$game\renderer"
  npm ci --no-audit --no-fund
  npm run build
  Pop-Location
}

Push-Location "$root\src-tauri"
npx --yes @tauri-apps/cli@2 build --config tauri.release.conf.json
Pop-Location

New-Item -ItemType Directory -Force $OutDir | Out-Null
Get-ChildItem "$root\src-tauri\target\release\bundle\nsis\*.exe" | Copy-Item -Destination $OutDir -Force

# Portable folder: the exe with the UIs next to it (resource dir = exe dir).
$portable = "$OutDir\portable"
New-Item -ItemType Directory -Force "$portable\frontends" | Out-Null
Copy-Item "$root\src-tauri\target\release\exile-lens.exe" "$portable\Exile Lens.exe" -Force
foreach ($game in "poe1", "poe2") {
  if (Test-Path "$portable\frontends\$game") { Remove-Item -Recurse -Force "$portable\frontends\$game" }
  Copy-Item -Recurse "$root\frontends\$game\renderer\dist" "$portable\frontends\$game"
}
Write-Host "Built into $(Resolve-Path $OutDir)"
