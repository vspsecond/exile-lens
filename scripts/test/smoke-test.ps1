# Starts Exile Lens as a user would and checks that it stays running and that
# both games' windows get their pages. For CI and test machines: it needs that
# no other copy runs, and it writes to the normal settings folder.
# Usage: ./scripts/test/smoke-test.ps1 -Exe <path to the app> [-Path /data/...]
param(
  [Parameter(Mandatory)][string]$Exe,
  # also asked for from the PoE 2 pages
  [string]$Path = "",
  [int]$Timeout = 60
)
$ErrorActionPreference = "Stop"
if (Get-Process "exile-lens", "Exile Lens" -ErrorAction SilentlyContinue) { throw "Exile Lens is already running" }
$log = "$env:APPDATA\com.vspsecond.exile-lens\exile-lens.log"
$app = Start-Process $Exe -PassThru
try {
  $ports = @()
  $until = (Get-Date).AddSeconds($Timeout)
  while ($ports.Count -lt 2 -and -not $app.HasExited -and (Get-Date) -lt $until) {
    Start-Sleep -Milliseconds 500
    $ports = @(Get-NetTCPConnection -OwningProcess $app.Id -State Listen -ErrorAction SilentlyContinue |
      Where-Object LocalAddress -eq "127.0.0.1" | Select-Object -ExpandProperty LocalPort -Unique)
  }
  if ($app.HasExited) { throw "the app ended with code $($app.ExitCode)" }
  if ($ports.Count -ne 2) { throw "expected a server for each game, found $($ports.Count)" }
  $found = 0
  foreach ($port in $ports) {
    $page = Invoke-WebRequest "http://127.0.0.1:$port/" -UseBasicParsing
    if ($page.Content -notmatch '<div id="app"') { throw "the page on port $port is not the app's" }
    Invoke-WebRequest "http://127.0.0.1:$port/config" -UseBasicParsing | Out-Null
    if ($Path) {
      try { Invoke-WebRequest "http://127.0.0.1:$port$Path" -UseBasicParsing | Out-Null; $found++ } catch { }
    }
  }
  if ($Path -and -not $found) { throw "$Path is missing" }
  Start-Sleep -Seconds 5
  if ($app.HasExited) { throw "the app ended with code $($app.ExitCode) after a few seconds" }
  Write-Host "Smoke test passed: running, both pages served."
} finally {
  if (Test-Path $log) { Get-Content $log -Tail 30 }
  if (-not $app.HasExited) { $app.Kill(); $app.WaitForExit() }
}
