# Changelog

What changed in each Exile Lens release. Entries go under `[Unreleased]`;
the section decides the next version:
`Breaking` → major, `Added` / `Changed` → minor, `Fixed` / `Updated` → patch.

## [Unreleased]

## 0.24.3 - 2027-01-02

### Fixed
- PoE 2: complex trade searches retry without pseudo stats when the trade site rejects the full query

## 0.24.2 - 2026-12-27

### Fixed
- Prices also load when your provider blocks poe.ninja: Exile Lens then reads a copy on GitHub, saved about every 30 minutes
- When prices cannot be loaded, a message says so and why
- PoE 2: prices are updated every half hour while you play; they could stay up to 4 hours old, or missing
- PoE 2: prices load from poe.ninja itself when the price service in between is blocked, slow or has no prices for a new league yet, instead of showing "?"

## 0.24.1 - 2026-12-26

### Updated
- PoE 2: the new unique tablet Anoint in Blood and its modifiers, such as The Crimson Wildwood and Bloodbound Feeder, can be price checked

## 0.24.0 - 2026-12-25

### Added
- PoE 2: the price check of unique weapons offers physical, elemental and total DPS as search filters

## 0.23.0 - 2026-12-24

### Changed
- PoE 2: a high physical damage roll of a unique weapon is selected in the search right away

### Fixed
- PoE 2: the search for stats where lower is better no longer lets slightly worse items in
- PoE 2: Redemption is found again; its search excluded the item itself

## 0.22.0 - 2026-12-22

### Added
- PoE 1: a maximum price in the listing filter
- PoE 1: the typical asking price above the listings, and a mark on listings far below it
- PoE 1: saved searches: star a search in the price check and check its price again later
- PoE 1: item info with links to the wiki, poedb and Craft of Exile, each with a hotkey of its own if you want
- PoE 1: map check marks the dangerous and good modifiers of a map, in three profiles (set the "Item info" hotkey first)
- PoE 1: stash search buttons and hotkeys, with ready-made searches for map rolling and dump sorting

### Fixed
- PoE 2: letters in the map check settings are no longer cut off, and map modifiers use the whole width of the window

## 0.21.0 - 2026-12-22

### Added
- PoE 1: load more trade listings, ten at a time, under the list

### Fixed
- The price prediction is gone from the settings: poeprices.info has closed
- Settings that cannot be read no longer leave the overlay blank
- Related items are shown even when one of their names is unknown
- PoE 1: Hardcore can be chosen as a league, and a hardcore choice stays hardcore when the league ends
- PoE 2: a maximum price typed as 1,000 or 1 000 means a thousand
- PoE 2: the corrupted lines of Headhunter ("When stealing ..., instead ...") are read, in English and Russian
- A price check that finds nothing says so and what to change, instead of an empty table
- Listings stay on the screen when the trade site refuses the next ones, with the time to wait
- Map statistics are kept when their file is locked or damaged, and the last maps are saved when the app closes or updates

## 0.20.1 - 2026-12-21

### Fixed
- The two price check hotkeys and the automatic search setting have clear names: "Quick, closes by itself", "Stays open" and "Load prices automatically", each with an explanation behind the ? icon

## 0.20.0 - 2026-12-21

### Changed
- Map statistics are deleted in the statistics window, no longer in the settings
- The map timer settings are short: turn through the styles with two arrows, the rest is in two closed lists

### Fixed
- The icons next to the prices in PoE 1 stand in one even column and no longer run into the item level

## 0.19.0 - 2026-12-21

### Changed
- The settings are short and easy to scan: one line per setting, explanations behind a ? icon, rare settings under Advanced

### Added
- The map timer has eight ready-made styles, and you can change its fonts, colours, frame, text outline, opacity and alignment, show icons instead of words and colour the time by your pace

## 0.18.0 - 2026-12-20

### Added
- The map timer has three layouts (box, plain text, big time) in one to three lines: choose what each line shows, the size, background and colour of the time

## 0.17.2 - 2026-12-20

### Fixed
- PoE 2: Mageblood is searched for exactly the Legacies it has, so a belt with Legacy of Gold twice only finds belts with Gold twice; "Duplicates" (any of them twice) is still there under Hidden

## 0.17.1 - 2026-12-20

### Fixed
- The map timer reads only the new lines of the game's log, once a second, and saves the statistics less often
- While another program is in front, Exile Lens gets no key and no mouse movement at all, and the map timer stops drawing
- Far less load on your PC while you play: Exile Lens follows the mouse only while a price check or the Expedition tome prices are open or while you hold Ctrl or Alt, no longer on every movement

## 0.17.0 - 2026-12-20

### Added
- The map timer reads the game's log file (Client.txt) only while it is on, skips the chat in it and sends nothing (see the privacy policy)
- Map statistics (stopwatch in the overlay menu): maps per hour, average time, deaths, level ups, hideout and AFK time, per map and per day
- Map timer: the time of your current map next to the mana globe, with today's count and average; drag it where you like. Off until you turn it on in Settings, Map timer

## 0.16.5 - 2026-12-20

### Fixed
- Stats where less is better (mana cost, damage taken, life loss, requirements) are searched for items as good as yours or better, for example Praxis; until now the search also found worse ones
- PoE 2: "reduced" and "slower" stats are searched with the sign the trade site uses, and rune and fractured stats that were left out are searched
- PoE 2: short Runes of Aldur pages are read next to the cursor, not only away from it
- PoE 2: unique flasks show their price, and the wiki and poe2db buttons open the right page for waystones, tablets, shields and gems
- PoE 2: the rarity of items found on Russian items and Runeforged Array Buckler are read right, and one wording of Mageblood no longer stops the price check
- PoE 1: maps, Vaal gems, Empower and similar gems, bases with two influences, tinctures, Mageblood, Ralakesh's Impatience and Grand Spectrum show their own price, and Foulborn uniques no longer show the price of the ordinary one
- PoE 1: leaving Foulborn uniques out of a search uses the trade site's current filter
- PoE 1: uniques on a base they had before a game change, Reefbane, Song of the Sirens, Demigod's Beacon and Russian mercenaries with Eruptor can be price checked
- PoE 1: modifiers of two lines and the added damage of Heist gear are recognised

## 0.16.4 - 2026-12-20

### Fixed
- Long seller names also fit the window for gems, wands, staves and sceptres, and in the bulk prices

## 0.16.3 - 2026-12-20

### Fixed
- PoE 2: tablet searches use the value range from the settings, so similar tablets show up instead of only equal or better ones
- PoE 2: unidentified items are compared with other unidentified ones, also below tier 5
- PoE 2: the ready-made stash searches work in a Russian game, and the one for burning ground uses the wording of the game (Ignited Ground)
- PoE 2: all text and buttons follow the font size setting
- PoE 1: the Russian unique Нечестивый сообщник (Unholy Accomplice) is recognised
- The last English texts in the Russian window are translated, and times such as "10 sec. ago" follow the app's language
- Long seller names end with … instead of being cut off together with the "in demand" label
- Very low prices such as 0.04 are no longer shown as 0
- The New Year snow lies still after about 20 seconds, so it no longer uses the processor while you play
- The message about an overlay that keeps crashing waits until you leave the game
- The log file also works when another program has the last one open

## 0.16.2 - 2026-12-19

### Fixed
- PoE 2: Thai items with fractured, desecrated or crafted modifiers can be price checked

## 0.16.1 - 2026-12-19

### Fixed
- PoE 1: Chinese life flasks and talismans with two names are recognised
- PoE 2: the button and messages shown for an unknown item are translated
- PoE 2: the bulk prices table shows CHAOS / BULK with even spacing, and large amounts no longer run into the slash
- PoE 2: Russian items such as Заражённая плитка, Наряд аскета and Скипетр святыни are recognised, as are bases with two names in other languages

## 0.16.0 - 2026-12-19

### Added
- Starting Exile Lens a second time says that it is already running
- A short message over the game says why nothing happened: no item copied, the clipboard in use, a hotkey that another program uses, settings that could not be saved

### Fixed
- PoE 2: the typical asking price also shows when a few sellers use an uncommon currency
- PoE 2: prices are no longer shown in the wrong currency when the exchange rate is missing
- PoE 2: the app starts even when the trade site is down
- PoE 1: the trade search says what went wrong, and how long to wait when the search limit is reached
- A damaged settings file is kept as a copy, and Cancel in the settings also undoes the language
- When a league ends, prices switch to the new league of the same kind (hardcore or softcore) and a message says so
- Prices load again soon after a failed download, also after a league change
- Hotkeys, Esc and closing with the mouse work again by themselves when Windows drops the app's keyboard and mouse hooks
- A price check that you press while the overlay is still loading is shown as soon as it is ready
- A price check always puts back what you had copied, also pictures and files
- The overlay comes back by itself after a crash, instead of staying gone until you restart the app

## 0.15.0 - 2026-12-19

### Added
- PoE 2: the star in a price check saves the trade search; the saved searches widget checks its price again with one click (saved searches are stored on your PC, see the privacy policy)
- PoE 2: hover a listing to see which of its stats are higher or lower than your item's
- PoE 2: set a maximum price for the listings, next to the listing options
- PoE 2: "Load more" under the trade listings shows the next ones

### Fixed
- PoE 2: attribute requirements on an item search for the same or a lower requirement
- PoE 2: the maximum you type for waystone properties such as pack size or rarity is used in the search

## 0.14.1 - 2026-12-18

### Updated
- PoE 2: game data and fixes from the original app (4 upstream commits).

## 0.14.0 - 2026-12-17

### Added
- New Year theme: snow, a string of lights and a Santa hat from 1 December to 14 January; Settings > General turns it off.

## 0.13.7 - 2026-12-17

### Updated
- PoE 2: game data and fixes from the original app (8 upstream commits).

## 0.13.6 - 2026-12-17

### Fixed
- Russian PoE 2 client: Pale Sovereign's Demand, Flesh Crucible, Duality, Elemental Confluence and the new league's gems, bases, uniques and modifiers price check

## 0.13.5 - 2026-12-16

### Fixed
- PoE 2 bases, uniques and runes that showed no picture in the price check now have one

### Updated
- The newest PoE 2 Runeforged bases, Killjoy and Zerphi's Serape forms and Legacy runes are recognized

## 0.13.4 - 2026-12-16

### Fixed
- New PoE 2 lineage supports such as Silas' Hunger show their picture in the price check

## 0.13.3 - 2026-12-16

### Fixed
- PoE 2 gems that showed no picture in the price check now have one

## 0.13.2 - 2026-12-15

### Fixed
- PoE 2: Runeshape Tome rows without a price, such as Unique Jewellery, Verisium Pile or a Boon, show a joke instead of nothing

## 0.13.1 - 2026-12-15

### Fixed
- PoE 2: the price check shows the poe.ninja price of the league's Forgemarks and Bloodmarks currency (Incurable Hide, bloodvials, gold, iron)

## 0.13.0 - 2026-12-14

### Changed
- PoE 2: the joke on a Runeshape Tome reward with no price suits the item: Headhunter jokes on a unique belt, "5 random currency" on currency, and their own for runes, gems and alloys.

## 0.12.0 - 2026-12-14

### Changed
- PoE 2: a Runeshape Tome reward with no price shows a joke instead of "no price" ("Headhunter for 5 random currency + 5 ex"), in grey italics so it never passes for a price.

## 0.11.5 - 2026-12-14

### Fixed
- PoE 2: the Runeshape Tome is priced in the Russian game too: the count after a reward's name ("Рунный сплав (2)") is read as its count, also under the mouse cursor.

### Updated
- PoE 2: the new league's items (Sable Edge, Molten Tenet, Covetous Blade and others) are recognized in the Russian game.

## 0.11.4 - 2026-12-14

### Fixed
- PoE 2: traps no longer list "Grants Skill: Shrapnel Trap" as an unrecognized modifier, in every game language.

## 0.11.3 - 2026-12-14

### Fixed
- PoE 2: Runeshape Tome prices stay next to their rows, and rows the text recognition missed now and then are found: the screen is read three ways at once.

## 0.11.2 - 2026-12-14

### Fixed
- PoE 2: the Runeshape Tome prices rows that the text recognition reads in pieces, and more rows under the mouse cursor, checked against the game's own lists of tome rewards.

## 0.11.1 - 2026-12-14

### Fixed
- PoE 2: a Runeshape Tome row under the mouse cursor no longer gets a wrong item or count: it is priced when its item is still clear (per item if the cursor hides the count), otherwise its tag asks you to move the cursor. A page the cursor made unreadable is read again.

## 0.11.0 - 2026-12-14

### Changed
- PoE 2: the Runeshape Tome prices disappear when you close the tome: Esc now reaches the game and closes both, and a click in the game hides them too.

## 0.10.1 - 2026-12-14

### Fixed
- PoE 2: the Runeshape Tome hotkey reads pages of skill and support gems; rewards poe.ninja has no price for (such as runeforged gems) say "no price".

## 0.10.0 - 2026-12-14

### Changed
- PoE 2: the Runeshape Tome hotkey no longer opens a window: the prices appear only next to the rows, the game keeps focus (no pause), and Esc hides them.

### Fixed
- PoE 2: Runeshape Tome rows whose "1x" the screen text misreads (such as "nx") are priced.

## 0.9.0 - 2026-12-14

### Changed
- PoE 2: the Runeshape Tome hotkey also shows each reward's value right next to its row on the page, the most valuable one in gold.

### Fixed
- PoE 2: Runeshape Tome rows that give one item ("1x") are priced too.

## 0.8.0 - 2026-12-13

### Added
- PoE 2: a new hotkey prices every reward on the Expedition Runeshape Tome page at once: it reads the page from the screen with Windows' text recognition and lists each reward's poe.ninja value, the best one marked (Settings > Hotkeys > Price check, off until you set a key).

### Fixed
- PoE 2: a price check no longer fails when an item has a modifier the trade site lists only for another modifier type.
- PoE 2: six modifiers that start with a plus sign are recognized, such as "+1% to Maximum Cold Resistance per Blue Support Gem Socketed" and "+1 to Armour per Strength".
- PoE 2: a unique on a base the app does not know yet no longer breaks the price check.

## 0.7.10 - 2026-12-13

### Fixed
- PoE 2: the Trade button of a bulk exchange opens it with its currencies on the trade site's new address (pathofexile2.com).

## 0.7.9 - 2026-12-13

### Fixed
- PoE 2: the Trade button opens the search with all its filters on the trade site's new address (pathofexile2.com).
- PoE 2: the poe.ninja link of Delirium emotions opens poe.ninja's renamed page.

### Updated
- PoE 2: more of the new league's uniques, bases, currency and modifiers are recognized, and Byrnabas, Splinter of Lorrata and The Road Warrior find listings.

## 0.7.8 - 2026-12-13

### Updated
- PoE 2: game data and fixes from the original app (6 upstream commits).

## 0.7.7 - 2026-12-13

### Fixed
- PoE 2: the Base item search of fractured jewels with an "Allocates" notable that the trade site lists only as explicit finds listings.

## 0.7.6 - 2026-12-13

### Fixed
- PoE 2: the rune editor shows that Save worked (a check mark) and which runes are saved, and Clear Saved is disabled when nothing is saved.

## 0.7.5 - 2026-12-13

### Fixed
- PoE 2: price checks of rare weapons with increased Critical Hit Chance and of wands or foci with more Spell Damage find listings (they use the 1.0 trade stats), and modifiers like "Skills have +1 to Limit" are recognized.

## 0.7.4 - 2026-12-13

### Fixed
- PoE 2: searches for the new league's uniques use the trade site's ids: Greentusk's Parried implicit is found, granted skills such as Fangs of Agnar can be a filter, and modifiers the trade site does not list no longer show as unknown.

## 0.7.3 - 2026-12-13

### Updated
- PoE 2: the new league's uniques and bases are known to the price check, with their pictures and modifiers.

## 0.7.2 - 2026-12-13

### Fixed
- PoE 2: Greentusk and its Parried modifiers are recognized in the price check instead of showing "Not recognized modifier".

## 0.7.1 - 2026-12-13

### Fixed
- PoE 2: items newer than the app's data, such as this league's uniques, show their picture from the trade listings instead of a placeholder.

## 0.7.0 - 2026-12-12

### Added
- PoE 2: the item check is back: its hotkey marks a waystone's dangerous, warning and good mods (map check), or gives other items quick links to the wiki, poe2db, FilterBlade, Craft of Exile and your stash.

## 0.6.0 - 2026-12-12

### Added
- PoE 2: the stash search widget is back: saved searches as buttons or hotkeys that search the open stash.
- PoE 2: when the trade site's search limit is reached, a countdown shows when you can search again, with a Retry button.
- PoE 2: a typical asking price above the listings; suspiciously low prices are dimmed and marked.
- PoE 2: bulk exchange results show the price of one unit.
- PoE 2: right-click the Trade button to copy the search link.
- PoE 2: Normal, Magic and Rare buttons in the price check filters.
- PoE 2: stat rows show prefix or suffix and the tier's roll range, and offer the item's value or the tier's worst roll as quick values, remembered per stat.
- PoE 2: right-click a stat to always or never select it in later price checks.
- PoE 2: settings for the default listed period and for opening magic items on the Base item filter.
- PoE 2: search unrevealed modifiers by prefix and suffix count.
- PoE 2: the Korean translation is complete.

### Changed
- PoE 2: trade site errors are explained in plain words.
- PoE 2: the bulk tab opens in the currency poe.ninja's price reads best in (divine or exalted).
- PoE 2: the Hidden toggle shows how many stats it hides, and the unrevealed modifiers filter is named as on the trade site.

### Fixed
- PoE 2: the challenge league is picked by default instead of Standard.
- PoE 2: searches follow the trade site's Retry-After, skip malformed rate limits, and a search replaced by a newer price check is no longer sent or shown as an error.
- PoE 2: rolls are no longer rounded one step low, Greater and Perfect orb listings keep their trade tag, and support gems get no level filter.
- PoE 2: waystone and skill level stat ranges, emptying a socket in the augment editor, the Divine Orb exalted tab, and crashes on incomplete listing data.
- PoE 2: settings are saved right away.

## 0.5.2 - 2026-12-12

### Updated
- Both UIs are built with updated tools (Vite 6, vue-tsc 3) that fix all known security alerts in their dependencies.

## 0.5.1 - 2026-12-12

### Fixed
- PoE 2 price checks show the item picture for items that showed a placeholder, such as Runemastered bases and some soul cores and support gems.

## 0.5.0 - 2026-12-11

### Changed
- PoE 2: items are copied with plain Ctrl+C, as the 1.0 game client already gives the full item text without Alt.

### Added
- PoE 2: Thai language, with price checks on the Thai trade site (th.pathofexile.com).

## 0.4.3 - 2026-12-11

### Updated
- PoE 2: game data and fixes from the original app (50 upstream commits).

## 0.4.2 - 2026-12-01

### Fixed
- Security hardening: the overlay only runs its own code (Content-Security-Policy), and release builds ignore WebView2 debug settings from the environment.

## 0.4.1 - 2026-12-01

### Fixed
- Esc presses are no longer written to the log; the README explains what Exile Lens reads and sends (Privacy).

## 0.4.0 - 2026-12-01

### Changed
- The debug option "Record all key presses" is gone: Exile Lens never records, logs or shows the keys you press.

## 0.3.0 - 2026-12-01

### Added
- Auto-update: the app checks for new versions; the tray icon gets a dot and its menu offers "Install update" (installed copies install it and restart, portable copies open the download page).

## 0.2.0 - 2026-12-01

### Changed
- Item names and mod text use the Exo 2 font: the game's Fontin and FrizQuadrata fonts may not be redistributed.

### Fixed
- The installer and portable zip include THIRD-PARTY-LICENSES.txt with the licences of the app and everything it bundles.

## 0.1.3 - 2026-11-30

### Updated
- PoE 1: game data and fixes from the original app (2 upstream commits).

## 0.1.2 - 2026-11-29

### Fixed
- Requests to the trade site and price APIs now identify the app plainly (Exile Lens, a price checker fork of Awakened PoE Trade and Exiled Exchange 2, with a contact), as GGG asks of tools, instead of posing as a browser.

## 0.1.1 - 2026-11-29

### Fixed
- PoE 1: Originator's Exalted Orb (new in 3.30) can be price-checked; it showed "Unknown Item".

## 0.1.0 - 2026-11-29

### Added
- One app for Path of Exile 1 and 2: detects the focused game and shows its price check.
- Rust (Tauri 2) core with the system WebView2 instead of two Electron apps.
- Dark glass design for both UIs, new app icon.
- Imports settings from PoE Trade Lite, Awakened PoE Trade and Exiled Exchange 2.

### Fixed
- Price check searches right away; no click on a stat or the overlay needed.
- Esc, Ctrl+W and the overlay key close the price check and return to the game.
- Other apps (Windows key, Alt+Tab) no longer open behind the game while the overlay is up.
- PoE 2 tablets, jewels and localised clients price-check again.
