# Architecture

Exile Lens is a Rust (Tauri 2) app that shows the price check UIs of
[Awakened PoE Trade](https://github.com/SnosMe/awakened-poe-trade) (PoE 1)
and [Exiled Exchange 2](https://github.com/Kvan7/Exiled-Exchange-2) (PoE 2)
in a WebView2 overlay. The UIs come from trimmed forks, included as git
submodules in `frontends/poe1` and `frontends/poe2`; the Rust core replaces
their Electron main process.

```
Path of Exile window ── hooks, hotkeys, clipboard ──▶ Rust core (src-tauri)
                                                      │  one local server per game
                                                      │  127.0.0.1:<random port>
                                                      │  /config  /proxy/<host>/…  /events  UI files
                                                      ▼
                            WebView2 overlay ◀── Vue UI (frontends/poe1 or poe2)
                                                      │
                          /proxy ──▶ pathofexile.com trade API, poe.ninja,
                                     api.exiledexchange2.dev (PoE 2),
                                     our copy of the prices on GitHub
```

## How the UIs talk to the core

The UIs only need a host that speaks their protocol (`ipc/types.ts` in the
forks):

- HTTP: `GET /config`, `/proxy/<host>/<path>` and the UI's own files;
- a WebSocket at `/events` carrying JSON events in both directions.

Two small additions in the forks, guarded by `Host.isExileLens`: the core
marks the WebView user agent with `ExileLens`, and the trade-site browser
opens as a separate window (`CLIENT->MAIN::open-browser`) because WebView2
has no `<webview>` tag. The PoE 2 UI also has an `ocr-text` hotkey: the
core answers with upstream's `MAIN->CLIENT::ocr-text` event, plus where
each line is on the window. The UI draws each Runeshape Tome reward's
price next to its row, over the game, which keeps focus. Windows reads a
picture a bit differently each time, now and then askew (every line
garbled, the words it still reads given where they would stand in the
picture turned straight) or not at all. So the core reads the picture three
ways at once: as it is, in another tone and at another size, the last two
with the game's cursor painted over. It puts the words of a read taken for
askew back where they are, and the UI takes the rows any read found, most
reads deciding where they disagree (`readPage`). The cursor is a disc the
game draws into the picture, hiding the letters under it: the UI prices a
row under it only when its item is still clear (its tag asks to move the
cursor otherwise). The UI joins rows Windows reads in pieces and cuts off
the tome's frame read as letters after a row. A row shows its count before
the name ("2x Runic Alloy") or, as the Russian game writes it, after the
name ("Рунный сплав (2)"). The game data's lists of
tome rewards (`remnants.json`, shipped with the PoE 2 UI) tell which
rewards a page can show between the rows read clearly. A row the cursor or
the OCR spoiled is read against only those. Esc (which the game still gets,
so the tome closes too) or a click in the game hides these prices.

The **map timer** is off until the player turns it on. Then the core reads
the log of the running game (`logs\Client.txt` next to its program), from
16 MB before its end on, so maps played since the app last ran are added. It
picks the lines that name an area, AFK, a death or a level up, in English
and Russian. Chat lines never match, as a name or a channel sign comes first. An
area is a map, a place to rest (hideout, town) or the campaign by its id and
level. A map entered again, or a side area entered from it, is still the
same run: the game gives each area a seed that tells it apart. Time is counted with
the log's own uptime column. The core sends the current run when it changes
(`MAIN->CLIENT::map-timer`) and the finished ones (`MAIN->CLIENT::map-runs`);
the UI counts the seconds in between (not while another program is in front)
and computes the statistics. The log stays open and is asked once a second
for the bytes added since; the runs are saved at most every two minutes and
when the game closes, as lost ones are read from the log again. Nothing
in the app acts on the game because of the log, as GGG's rules require.

## Modules (`src-tauri/src`)

| Module | Does |
|---|---|
| `app.rs` | start-up, tray, per-game wiring, log file |
| `server.rs` | local HTTP + WebSocket server per game, request trust checks, security headers |
| `proxy.rs` | forwards UI requests to an allowlist of hosts per game, own User-Agent, rate-limit headers passed through |
| `game_window.rs` | finds and follows the "Path of Exile" / "Path of Exile 2" window |
| `overlay.rs` | overlay window per game: show, focus, click-through, Esc / Ctrl+W / overlay key |
| `input.rs` | low-level keyboard and mouse hooks, key taps (`SendInput`) |
| `shortcuts.rs` | hotkeys: price check, Expedition tome, chat commands, stash search, stash tab scrolling |
| `clipboard.rs` | copy the hovered item and restore the clipboard |
| `screen_text.rs` | on the Expedition key only: one picture of the game window (our overlay kept out of it), read three ways at once with Windows' text recognition (PoE 2 Runeshape Tome) |
| `area_tracker.rs` | closes the price check on Esc or when the mouse leaves it, the tome prices on Esc or a click in the game |
| `visibility.rs` | hold Alt to hide the overlay |
| `client_log.rs` | follows the game's `Client.txt` and picks the lines the map timer needs |
| `map_timer.rs` | map timer: turns those lines into runs, keeps them in `map-history.json` |
| `game_config.rs` | reads the game's `production_Config.ini` for key bindings |
| `config_store.rs` | settings per game, first-run import from the original apps |
| `hardening.rs` | navigation lock, external links, WebView permissions |
| `updater.rs` | auto-update from the signed GitHub releases |
| `keys.rs` | key names and codes |
| `notice.rs` | the messages shown when something failed without the player seeing it |
| `logger.rs` | the app's events for the log file and the Debug page |

## Design

- **One server per game** on its own random port, so each UI keeps its own
  origin, settings and proxy allowlist.
- **Game detection** follows the foreground window by exact title; the
  focused game decides which overlay is shown and which hotkeys are active
  (hotkeys are registered with Windows only while that game is in front).
- **Overlay states**: attached (shown, click-through), active (takes focus
  for a price check), back to the game (click-through), hidden when another
  app is in front.
- **No silent failures**: the core sends `MAIN->CLIENT::notice` with a code
  (no item copied, hotkey taken, settings not saved, ...) and the UI shows
  the text `notices.<code>` of its language over the game. Events sent while
  the page is loading or restarting wait for it.
- **Recovery**: when the WebView2 page or browser process ends, the overlay
  is loaded again and put back over the game, at most three times in two
  minutes. A keyboard hook that Windows may have dropped is set again.
- **Light while playing**: Windows waits for a low-level hook on every event,
  and a gaming mouse sends thousands of moves a second. So the keyboard hook
  is only there while a game or a window of ours is in front, and the mouse
  hook only while something needs it (`WantsMouse` in `input.rs`): Ctrl is
  held, a price check or the tome prices are open, the overlay is hidden with
  Alt. The game window is compared with its last place 12 times a second (twice
  while no game runs) instead of listening to every object that moves on the
  screen. Keep it that way: no event hook for object moves, no mouse hook
  without a use, no animation in a widget that stays on the screen.
- **One action per key press**: a hotkey sends one copy, one chat message,
  one stash search or one stash tab switch, as GGG's rules for third-party tools require.
- **Privacy**: the keyboard hook only reacts to the keys listed in
  [PRIVACY.md](../PRIVACY.md); key events cannot be logged
  (`tests/privacy.rs`).

## Security

- The servers listen on 127.0.0.1 only and refuse every request whose
  Host, Origin or Sec-Fetch-Site shows that it comes from another page.
  Origin and Sec-Fetch-Site are sent by browsers, so a request without them
  (another program on the PC) is not refused.
- UI pages get a strict Content-Security-Policy: only their own scripts, and
  network access only to the local server.
- Pages have no access to Tauri APIs; navigation stays on the local page,
  and external links open in the default browser (http/https only).
- The proxy forwards only to its allowlist and never passes page cookies.
- WebView permission requests are denied; release builds ignore `WEBVIEW2_*`
  environment variables (no remote debugging from outside).
- Updates are only installed if signed with the project's key.

## Build

`scripts/build.ps1` builds both UIs (`npm run build` in each submodule) and
the Rust app, and writes the installer and a portable folder to
`../exile-lens-build`. Releases are built the same way by
`.github/workflows/release.yml`.
