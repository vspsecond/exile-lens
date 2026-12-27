# Privacy Policy

Last updated: 27 December 2026 · [Русский](PRIVACY.ru.md)

This policy covers the Exile Lens app (installer and portable version), its
download page and its auto-update. Exile Lens is a free, open-source price
check overlay for Path of Exile 1 and 2, made by vspsecond. It is a fan-made
tool, not affiliated with or endorsed by Grinding Gear Games.

## In short

- We collect **no** personal data. There are no accounts, no analytics, no
  telemetry, no ads and no tracking.
- We run **no servers**. Nothing the app does is sent to us.
- The app **never records, stores or sends the keys you press**.
- It reads your screen only when you press the Expedition key (Path of
  Exile 2), on your PC; nothing of it is saved or sent.
- It reads the game's log file only when you turn on the map timer (off at
  first). Chat in that file is skipped, and nothing of it is sent.
- Everything stays on your PC, except the requests a price check needs,
  which go straight to the services listed below.

## Your keyboard and mouse

To react to a few keys while you play, Exile Lens uses a keyboard and mouse
hook, as Awakened PoE Trade and Exiled Exchange 2 do. Windows passes every
key press to such a hook. The hooks are only there while the game or an Exile
Lens window is in front: a few seconds after you switch to another program
they are removed, and Exile Lens gets no key and no mouse movement from it.
The mouse hook is only there while it is needed: while you hold Ctrl, while a
price check or the Expedition tome prices are open, and while Alt hides the
overlay. Exile Lens only acts on these:

- Esc: closes an open price check, and the Expedition tome prices along
  with the tome
- the overlay key and your hotkeys (price check, Expedition tome, chat
  commands, stash search)
- Alt: hold it to hide the overlay
- Ctrl + mouse wheel: switches stash tabs
- the mouse: moving it away from a price check closes it; a click in the
  game hides the Expedition tome prices

Every other key press is ignored on the spot. Key presses are never written
to a log or a file, never shown and never sent anywhere, also not in debug
builds or behind any option. This is enforced in the code: the key event
type cannot be printed, and an automated check fails the build if a log line
mentions a key press (`src-tauri/src/input.rs`, `src-tauri/tests/privacy.rs`).

Windows sometimes drops such a hook without a word. So Exile Lens compares the
time of your last input (Windows gives only the time) with the last time the
keyboard hook was called, and sets the hook again when they differ.

## Your clipboard

Only when you press a price-check hotkey, Exile Lens copies the item under
the cursor (Ctrl+C), reads that text and then puts back what was on your
clipboard before: text, a picture or copied files. That content is only held
in memory for this moment, and Windows is asked to keep it out of the
clipboard history. Text that is not a Path of Exile item is ignored. The item
text is used only for the check or link you asked for and is never logged or
saved. Only when
you press the star in a price check does the app keep that
search (see "What stays on your PC").

Chat commands and stash searches (on your hotkey or a click in the overlay)
put their own text on the clipboard and paste it into the game. That text
stays on the clipboard, unless you turn on the setting that puts back what
was there before (Settings, General).

## Your screen

Only when you press the Expedition key of Path of Exile 2 (Settings,
Hotkeys; off until you set it), Exile Lens takes one picture of the game
window and reads its text with the text recognition built into Windows, on
your PC. From that text it picks the rewards of the Runeshape Tome page and
prices them with the prices it has already downloaded. The picture is
dropped right away; neither it nor its text is saved, logged or sent
anywhere.

## The game's log file

Only when you turn on the map timer (Settings, Map timer; off until you do),
Exile Lens reads the log file that the game writes next to its program
(`logs\Client.txt`), while the game runs. From it the app takes the areas you
enter, the times, whether you are AFK, deaths and level ups, to show how long
your maps take.

The file also holds your chat. Those lines are skipped on the spot: they are
not kept, logged, shown or sent, and neither are character names. The game
writes the deaths and level ups of your party without saying which are yours,
so they count too.

The finished maps are saved on your PC only (see "What stays on your PC").
Turning the timer off stops the reading; "Delete" in the Settings tab of the
map statistics window removes the saved maps. The app never changes the log
file, and nothing in the game is done because of it.

## What stays on your PC

In `%APPDATA%\com.vspsecond.exile-lens\`:

- your settings (`poe1\config.json`, `poe2\config.json`), including the
  account name you may enter to mark your own listings; it is only compared
  on your PC and never sent. A damaged settings file is kept next to it as
  `config.broken.json`;
- in these settings, the searches you saved with the star (the newest
  50, until you remove them): the item's name, the stats you selected, the
  league, the search itself and the last prices found;
- `poe1\map-history.json`, `poe2\map-history.json`: the statistics of the map
  timer, if you turned it on: the last 10,000 maps with their name, level,
  times, deaths and level ups (damaged: `map-history.broken.json`);
- `exile-lens.log`: app events such as start-up (with the app, Windows and
  WebView2 versions), errors and which service answered. It never contains
  item text, clipboard text or key presses. Each start begins a new file and
  keeps the one before it as `exile-lens.old.log`, so an error can still be
  looked up after a restart;
- `trade-browser\`: browser data of the trade window you can open from a
  price check (for example your sign-in on pathofexile.com or
  pathofexile2.com, if you sign in there).

The app reads the game's `production_Config.ini` for your key bindings and,
for the map timer, its log file. It does not read game memory, and it does
not change game memory or game files.

Uninstalling removes the app, and the uninstaller can delete this folder
too. For the portable version, delete its folder and the one above.

## Services the app talks to

Each request goes directly from your PC to the service; price-check
requests identify themselves as Exile Lens. Like any website, these services
see your IP address, and their own privacy policies apply.

| Service | When | What it receives |
|---|---|---|
| pathofexile.com (Grinding Gear Games) | price check, saved search you check again, league list, PoE 1 trade window | the search built from the item you check |
| pathofexile2.com (Grinding Gear Games) | PoE 2 trade window | the search built from the item you check |
| poe.ninja | on start and while running | requests for current prices |
| api.exiledexchange2.dev | PoE 2 prices | requests for current prices |
| raw.githubusercontent.com (GitHub) | when the price services above do not answer | requests for our copy of the current prices of your league |
| web.poecdn.com (game image server) | showing items | requests for item icons |
| github.com and its download servers (githubusercontent.com) | update check, every few hours; downloading an update | a request for the latest version file or the installer |

If the app runs in another language, requests to pathofexile.com go to that
language's site of Grinding Gear Games instead (ru.pathofexile.com; in PoE 2
also jp, de, es, br, fr or th.pathofexile.com). If you choose the Taiwan or
Korea realm in the settings, they go to that realm's site (pathofexile.tw, or
poe.kakaogames.com and, for the PoE 2 trade window, poe2.kakaogames.com).

The app shows its windows with Microsoft Edge WebView2, which is part of
Windows 11. If your PC does not have it, the installer downloads it from
Microsoft.

Cookies that these services set are kept in memory for the running app and
are not shared with any other service.

Links you open go to your default browser, outside the app: the trade site
from a price check or a saved search, and the item info links you press or
set a hotkey for. The wiki (poewiki.net, poe2wiki.net) and the item database
(poedb.tw, poe2db.tw) get the item's name in the link; Craft of Exile and, in
PoE 2, FilterBlade get the item's text.

## Auto-update

An installed copy checks GitHub for a new version shortly after start and
every 6 hours. It installs nothing without your click, and only an installer
signed with our key. GitHub sees the request like any download.

## The download page

https://vspsecond.github.io/exile-lens/ is a static page hosted by GitHub
Pages. We add no analytics or cookies; GitHub may log visits as described in
its own privacy statement. If you switch the language there, your browser
remembers it (local storage); nobody else sees it.

## Changes to this policy

If Exile Lens starts handling data differently, this policy changes in the
same update, and the release notes say so. Earlier versions stay readable in
the history of this file on GitHub.

## Contact

Questions or concerns: open an issue at
https://github.com/vspsecond/exile-lens/issues.
