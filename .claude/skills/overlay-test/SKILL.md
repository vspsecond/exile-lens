---
name: overlay-test
description: Run the automated focus test of the Exile Lens overlay against a dummy "Path of Exile" window - price check loads without a click, Esc closes and refocuses the game, another app taking focus hides the overlay. Use after changing overlay.rs, input.rs, area_tracker.rs, shortcuts.rs or the overlay keydown handling, or when focus/Esc/Windows-key bugs are reported.
---

# Overlay focus test (exile-lens)

`scripts/test/overlay-test.ps1` opens a WinForms window titled
"Path of Exile" that answers Ctrl+C with a Divine Orb item, starts Exile Lens
with WebView2 remote debugging, and drives a price check.

Safety: it sends keys only while the dummy window or the overlay is the
foreground window and aborts otherwise ("ABORT: foreground is not the test
window..."). Ask the user to leave the PC alone for ~20 s and to close the
real game first; never run it while PoE is running.

1. Build: debug (`cargo build` in `src-tauri`). Release builds ignore the
   `WEBVIEW2_*` variables the test needs for remote debugging (`app.rs`
   `ignore_webview_env`), so they cannot be driven by this test.
   The PoE 1 UI build must exist (`frontends/poe1/renderer/dist`, or pass
   `-StaticPoe1`).
2. Kill stray instances (single-instance lock):
   `Get-Process exile-lens, "Exile Lens" -ErrorAction SilentlyContinue | Stop-Process`.
3. Run (PowerShell, from exile-lens):
   `./scripts/test/overlay-test.ps1 [-Exe <path>] [-Out <folder>]`
4. Read the output and the screenshots in `-Out` (default
   `%TEMP%\exile-lens-overlay-test`):
   - step 2: trade results without a click (`netlog.txt` shows RESP 200 for the
     search and fetch within ~1 s), foreground = overlay;
   - step 3: after Esc, foreground = the dummy game, overlay click-through;
   - step 5: "Other App" stays the foreground, overlay hidden.
   The script ends with the app log tail.
