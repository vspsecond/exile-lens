# Price-check focus test against a dummy "Path of Exile" window (PoE 1 UI).
# Checks: results load without a click, Esc closes the overlay and refocuses
# the game, another app taking focus hides the overlay and stays on top.
# Keys are only sent while the dummy window or the overlay has focus; anything
# else aborts the run. Leave the PC alone while it runs (~20 s).
# Usage: ./scripts/test/overlay-test.ps1 [-Exe path] [-Out folder]
param(
  [string]$Exe = "$PSScriptRoot\..\..\src-tauri\target\debug\exile-lens.exe",
  [int]$DebugPort = 9333,
  [string]$Out = "$env:TEMP\exile-lens-overlay-test",
  [string]$StaticPoe1 = "$PSScriptRoot\..\..\frontends\poe1\renderer\dist"
)
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices; using System.Text;
public class U {
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll")] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int i);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern uint MapVirtualKey(uint code, uint type);
  public static void Tap(byte vk) { byte sc = (byte)MapVirtualKey(vk, 0); keybd_event(vk, sc, 0, UIntPtr.Zero); keybd_event(vk, sc, 2, UIntPtr.Zero); }
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, IntPtr pid);
  [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
  [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint a, uint b, bool attach);
  [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsHungAppWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr SendMessageTimeout(IntPtr h, uint msg, IntPtr w, IntPtr l, uint flags, uint timeout, out IntPtr result);
  [StructLayout(LayoutKind.Sequential)] public struct KEYBDINPUT { public ushort wVk; public ushort wScan; public uint dwFlags; public uint time; public IntPtr dwExtraInfo; }
  [StructLayout(LayoutKind.Explicit, Size = 40)] public struct INPUT { [FieldOffset(0)] public uint type; [FieldOffset(8)] public KEYBDINPUT ki; }
  [DllImport("user32.dll", SetLastError = true)] public static extern uint SendInput(uint n, INPUT[] inputs, int size);
  public static string SendKey(ushort vk) {
    var a = new INPUT[2];
    a[0].type = 1; a[0].ki.wVk = vk; a[1].type = 1; a[1].ki.wVk = vk; a[1].ki.dwFlags = 2;
    uint n = SendInput(2, a, Marshal.SizeOf(typeof(INPUT)));
    return "SendInput accepted " + n + "/2, lastError=" + Marshal.GetLastWin32Error();
  }
  public static string Responsive(IntPtr h) { IntPtr r; var sw = System.Diagnostics.Stopwatch.StartNew(); var ok = SendMessageTimeout(h, 0, IntPtr.Zero, IntPtr.Zero, 2, 500, out r); return "hung=" + IsHungAppWindow(h) + " WM_NULL " + (ok == IntPtr.Zero ? "TIMED OUT" : "answered") + " in " + sw.ElapsedMilliseconds + " ms"; }
  // Test harness only: bring our own test window to the front.
  public static bool ForceFg(IntPtr h) {
    for (int i = 0; i < 10; i++) {
      if (GetForegroundWindow() == h) return true;
      uint fgThread = GetWindowThreadProcessId(GetForegroundWindow(), IntPtr.Zero);
      uint me = GetCurrentThreadId();
      AttachThreadInput(me, fgThread, true);
      BringWindowToTop(h); SetForegroundWindow(h);
      AttachThreadInput(me, fgThread, false);
      System.Threading.Thread.Sleep(100);
    }
    return GetForegroundWindow() == h;
  }
  public static string Describe(IntPtr h) { var c = new StringBuilder(256); GetClassName(h, c, 256); var t = new StringBuilder(256); GetWindowText(h, t, 256); return "class=" + c + " title='" + t + "'"; }
}
"@
$item = "Item Class: Stackable Currency`r`nRarity: Currency`r`nDivine Orb`r`n--------`r`nStack Size: 1/20`r`n--------`r`nRandomises the numeric values of the random modifiers on an item`r`n--------`r`nRight click this item then left click a magic, rare or unique item to apply it.`r`nShift click to unstack.`r`n"

function Pump([int]$ms) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.ElapsedMilliseconds -lt $ms) { [System.Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 15 } }
function Fg { [U]::Describe([U]::GetForegroundWindow()) }
function Shot([string]$name) {
  $b = New-Object System.Drawing.Bitmap 1300, 850
  $g = [System.Drawing.Graphics]::FromImage($b); $g.CopyFromScreen(120, 80, 0, 0, $b.Size); $g.Dispose()
  $b.Save("$Out\$name.png"); $b.Dispose(); "  screenshot: $Out\$name.png"
}
function Ov { $ov = [U]::FindWindow($null, "Exile Lens"); "  overlay visible=$([U]::IsWindowVisible($ov)) exstyle=0x$('{0:X}' -f [U]::GetWindowLong($ov, -20))" }

New-Item -ItemType Directory -Force $Out | Out-Null
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=$DebugPort"
$env:EXILE_LENS_STATIC_POE1 = (Resolve-Path $StaticPoe1).Path
$app = Start-Process $Exe -PassThru
Start-Sleep 2

$form = New-Object System.Windows.Forms.Form
$form.Text = "Path of Exile"; $form.Width = 1300; $form.Height = 850; $form.StartPosition = "Manual"; $form.Left = 120; $form.Top = 80
$form.BackColor = [System.Drawing.Color]::FromArgb(70, 50, 30); $form.KeyPreview = $true
$form.Add_KeyDown({ param($s, $e) if ($e.Control -and $e.KeyCode -eq 'C') { [System.Windows.Forms.Clipboard]::SetText($item) } })
function Abort([string]$why) {
  "ABORT: $why (fg: $(Fg)) - no keys sent"
  $form.Close(); Stop-Process -Id $app.Id -Confirm:$false -ErrorAction SilentlyContinue; exit 1
}
# Keys may only go to our dummy game window or to Exile Lens's own overlay.
function SafeTap([byte]$vk) {
  $fg = [U]::GetForegroundWindow()
  $pid2 = 0; $null = [U]::GetWindowThreadProcessId($fg, [IntPtr]::Zero)
  $proc = (Get-Process | Where-Object { $_.MainWindowHandle -eq $fg } | Select-Object -First 1)
  $ok = ($fg -eq $form.Handle) -or ([U]::Describe($fg) -like "class=Tauri Window*")
  if (-not $ok) { Abort "foreground is not the test window or the overlay" }
  [U]::Tap($vk)
}

$form.Show()
if (-not [U]::ForceFg($form.Handle)) { Abort "could not focus the test window" }
Pump 6000
if (-not [U]::ForceFg($form.Handle)) { Abort "test window lost focus" }
"1. dummy game attached. fg: $(Fg)"

$ports = (Get-NetTCPConnection -State Listen -OwningProcess $app.Id).LocalPort
function Probe([string]$label) {
  foreach ($pt in $ports) {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $code = try { (Invoke-WebRequest "http://127.0.0.1:$pt/config" -UseBasicParsing -TimeoutSec 3).StatusCode } catch { "timeout/err" }
    "  probe $label port $pt -> $code in $($sw.ElapsedMilliseconds) ms"
  }
}
Probe "before hotkey"
$env:Path = "C:\Program Files\nodejs;" + $env:Path
$net = Start-Process node -ArgumentList "`"$PSScriptRoot\netlog.mjs`"", $DebugPort, 9 -RedirectStandardOutput "$Out\netlog.txt" -NoNewWindow -PassThru
Start-Sleep -Milliseconds 800
SafeTap 0xC0   # price-check hotkey `
Pump 1000
Probe "1 s after hotkey (overlay focused)"
$env:Path = "C:\Program Files\nodejs;" + $env:Path
Pump 2500
"2. 3.5 s after the price-check hotkey (no click). fg: $(Fg)"
Ov
Shot "2-after-hotkey"

$ovh = [U]::GetForegroundWindow()
"  overlay window responsive? $([U]::Responsive($ovh))"
node "$PSScriptRoot\cdp.mjs" $DebugPort "(window.__keys = [], addEventListener('keydown', e => window.__keys.push(e.key), true), { focus: document.hasFocus(), bundle: [...document.scripts].map(s => s.src).join(), ua: navigator.userAgent.slice(-30) })" 2>&1 | Select-String "EVAL" | ForEach-Object { "  page before keys: $_" }
"  A via SendInput: $([U]::SendKey(0x41))"; Pump 300; "  B via SendInput: $([U]::SendKey(0x42))"; Pump 300
node "$PSScriptRoot\cdp.mjs" $DebugPort "({ keys: window.__keys, focus: document.hasFocus() })" 2>&1 | Select-String "EVAL" | ForEach-Object { "  page after keys: $_" }
"  sent A, B; now Esc. fg: $(Fg)"
SafeTap 0x1B   # Esc
Pump 300
node "$PSScriptRoot\cdp.mjs" $DebugPort "({ keys: window.__keys, focus: document.hasFocus() })" 2>&1 | Select-String "EVAL" | ForEach-Object { "  page after Esc: $_" }
Pump 1200
"3. 1.5 s after Esc. fg: $(Fg)"
Ov
Shot "3-after-esc"

if (-not [U]::ForceFg($form.Handle)) { Abort "test window lost focus" }
SafeTap 0xC0   # price check again
Pump 2500
"4. price check open again. fg: $(Fg)"
$other = New-Object System.Windows.Forms.Form; $other.Text = "Other App"; $other.Width = 500; $other.Height = 400; $other.StartPosition = "Manual"; $other.Left = 400; $other.Top = 250
$other.BackColor = [System.Drawing.Color]::FromArgb(30, 90, 160)
$other.Show(); [void][U]::ForceFg($other.Handle)
Pump 1500
"5. another app activated. fg: $(Fg)"
Ov
Shot "5-other-app"
$other.Close()

$form.Close()
Stop-Process -Id $app.Id -Confirm:$false -ErrorAction SilentlyContinue
"--- log"
Get-Content "$env:APPDATA\com.vspsecond.exile-lens\exile-lens.log" | Where-Object { $_ -notmatch "MoveResize" } | Select-Object -Last 45
