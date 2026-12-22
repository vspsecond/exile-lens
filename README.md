# Exile Lens

English · [Русский](README.ru.md)

A price check overlay for Path of Exile 1 and Path of Exile 2 on Windows.
Hover an item, press the hotkey, and see trade listings and poe.ninja prices
right next to it. Exile Lens detects which game is in front and shows that
game's price check, so one app covers both games.

- Price check with the official trade site and poe.ninja
- Saved trade searches: star a search and check its price again later
- Chat hotkeys (hideout, trade channel, your own commands)
- Stash search: buttons and hotkeys for the searches you use often
- Map check: marks the dangerous and good modifiers of a map or waystone, plus quick item links to the wiki, poedb and more
- Expedition: every reward of the Runeshape Tome page priced at once, its value right next to its row (PoE 2)
- Map timer over the game, in the style, colours and lines you choose, and map statistics: time per map, maps per hour, deaths, AFK (off until you turn it on)
- Stash tab scrolling with Ctrl + mouse wheel
- Small and fast: a Rust core with the system's WebView2

<table>
<tr>
<td rowspan="2"><img src="site/screenshots/price-check-poe2.en.webp" width="320" alt="Price check of a rare bow: damage per second filters, the typical asking price and trade listings"></td>
<td><img src="site/screenshots/map-timer.en.webp" width="440" alt="The map timer over the game in six styles: a box, a big time, a framed one, coloured by pace and more"></td>
</tr>
<tr>
<td><img src="site/screenshots/map-stats.en.webp" width="440" alt="Map statistics: maps per hour, average time, deaths, and a table of the maps played"></td>
</tr>
</table>

More pictures: [vspsecond.github.io/exile-lens](https://vspsecond.github.io/exile-lens/).

Not affiliated with or endorsed by Grinding Gear Games.

## Download

Windows 10/11, 64-bit: **[vspsecond.github.io/exile-lens](https://vspsecond.github.io/exile-lens/)**
or the [latest release](https://github.com/vspsecond/exile-lens/releases/latest).

- **Installer**: installs for your user and updates itself (the tray menu
  offers *Install update* when a new version is out).
- **Portable**: unzip anywhere and run `Exile Lens.exe`.

The installer is not code-signed, so Windows SmartScreen may warn:
choose *More info → Run anyway*.

### Verify a download

Every release is built by GitHub Actions from this repository and lists its
SHA-256 checksums in `SHA256SUMS.txt`. To check that a file was built here:

```
gh attestation verify "Exile.Lens_<version>_x64-setup.exe" -R vspsecond/exile-lens
```

## Privacy

No accounts, analytics or tracking, and key presses are never recorded or
sent. See the [Privacy Policy](PRIVACY.md).

## Report a problem

Something does not work, or an item gets a wrong search?
[Open an issue](https://github.com/vspsecond/exile-lens/issues/new/choose),
in English or Russian. For an item, add its text (Ctrl+Alt+C in the game).

## Building from source

Requirements: Windows 10/11, [Rust](https://rustup.rs) (stable),
[Node.js](https://nodejs.org) 24, and the WebView2 runtime (part of
Windows 11).

```
git clone --recursive https://github.com/vspsecond/exile-lens.git
cd exile-lens
./scripts/build.ps1
```

The installer and a portable folder are written to `../exile-lens-build`.
For development, build the UIs once (`npm ci && npm run build` in
`frontends/poe1/renderer` and `frontends/poe2/renderer`), then `cargo run` in
`src-tauri` starts the app with them. How the parts fit together:
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

The UIs live in their own repositories:
[awakened-poe-trade](https://github.com/vspsecond/awakened-poe-trade) (PoE 1) and
[exiled-exchange-2](https://github.com/vspsecond/exiled-exchange-2) (PoE 2).

## Security

Please report vulnerabilities privately, as described in
[SECURITY.md](SECURITY.md).

## License

MIT, see [LICENSE](LICENSE). The UIs are based on
[Awakened PoE Trade](https://github.com/SnosMe/awakened-poe-trade) by SnosMe and
[Exiled Exchange 2](https://github.com/Kvan7/Exiled-Exchange-2) by kvan7, both
MIT; bundled third-party licences are listed in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
