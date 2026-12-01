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

Every release is built by GitHub Actions from this repo and lists its SHA-256
checksums (`SHA256SUMS.txt`). To check that a file really comes from here:
`gh attestation verify "<downloaded file>" -R vspsecond/exile-lens`.

## Privacy

No accounts, analytics or tracking, and key presses are never recorded or
sent: see the [Privacy Policy](PRIVACY.md)
([web version](https://vspsecond.github.io/exile-lens/privacy.html)).

## License

MIT, see `LICENSE`. The UIs come from Awakened PoE Trade and Exiled
Exchange 2 (MIT): see `THIRD-PARTY-NOTICES.md`.
