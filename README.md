# Exile Lens

One fast overlay for Path of Exile 1 and 2 price checks and chat hotkeys.
Detects which game is focused and shows that game's UI.

- Core: Rust + Tauri 2 (`src-tauri/`), uses the system WebView2.
- UIs: `frontends/poe1` (Awakened PoE Trade lite fork) and `frontends/poe2`
  (Exiled Exchange 2 lite fork), as git submodules.

See `docs/ARCHITECTURE.md`; repo rules and automation: `docs/CONVENTIONS.md`. Not affiliated with or endorsed by Grinding Gear Games.

## Download

Windows 10/11: **[vspsecond.github.io/exile-lens](https://vspsecond.github.io/exile-lens/)**
(installer or portable zip of the latest version), or the
[latest release](https://github.com/vspsecond/exile-lens/releases/latest) on GitHub.
The installer is not code-signed, so Windows SmartScreen may warn: choose
**More info → Run anyway**. Installed copies update themselves: when a new
version is out, the tray icon gets a dot and its menu offers **Install update**.

## Privacy

Everything below can be checked in the code.

- **Keys.** Like Awakened PoE Trade and Exiled Exchange 2, Exile Lens has a
  keyboard and mouse hook, so Windows passes every key press to it. It only
  reacts to Esc, the overlay key, Alt (hold to hide the overlay) and
  Ctrl + mouse wheel (stash tabs). Key presses are **never logged, saved,
  shown or sent anywhere**: see `src-tauri/src/input.rs` (the key event type
  cannot even be printed) and `src-tauri/tests/privacy.rs` (CI fails if a
  log line mentions a key press).
- **Clipboard.** Only when you press a price-check hotkey: it copies the item
  under the cursor, reads that text and puts your previous clipboard back.
- **Network.** Only what the price check needs: the pathofexile.com trade
  API (your search), poe.ninja (prices), poeprices.info (price prediction for
  rare items: gets the item text), api.exiledexchange2.dev (PoE 2 prices),
  the game's image server (icons) and GitHub (update check). No analytics,
  no tracking, no account.
- **Files.** Settings and a log of app events in
  `%APPDATA%\com.vspsecond.exile-lens\`. It reads the game's
  `production_Config.ini` for your key bindings. The log never contains item
  text, clipboard text or key presses.

## License

MIT, see `LICENSE`. The UIs come from Awakened PoE Trade and Exiled
Exchange 2 (MIT): see `THIRD-PARTY-NOTICES.md`.
