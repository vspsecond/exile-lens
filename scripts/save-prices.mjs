// Saves the current poe.ninja prices of every league as files, for the players
// whose provider blocks poe.ninja: .github/workflows/prices.yml puts them on
// the `prices` branch, and the UIs read them there when poe.ninja and the
// price cache do not answer (`Prices.ts` in both UIs).
//
//   node scripts/save-prices.mjs <folder>
//
// <folder> holds the files of the last run: a league or category that fails
// now keeps its old prices. Files: poe1/<league>.json (poe.ninja's overview as
// it is), poe2/<league>.json ({ overviews: { <type>: overview } }), each with
// `savedAt`, the time of the download.
import fs from 'node:fs'
import path from 'node:path'

const out = process.argv[2]
if (!out) throw new Error('usage: node scripts/save-prices.mjs <folder>')

const HEADERS = { 'user-agent': 'ExileLens price copy (contact: github.com/vspsecond)' }
const PAUSE_MS = 250
const TIMEOUT_MS = 30_000
// older prices than this mean that the job is broken, not that one run failed
const MAX_AGE_MS = 6 * 60 * 60 * 1000

// the categories of `NINJA_CATEGORIES` in the PoE 2 UI, by their API names
const EXCHANGE = [
  'Currency', 'Fragments', 'Abyss', 'UncutGems', 'LineageSupportGems', 'Essences', 'SoulCores', 'Idols',
  'Runes', 'Ritual', 'Expedition', 'Delirium', 'Breach', 'Verisium', 'Forgemarks'
]
const STASH = [
  'UniqueWeapons', 'UniqueArmours', 'UniqueAccessories', 'UniqueFlasks', 'UniqueCharms', 'UniqueJewels',
  'UniqueTablets', 'UniqueSanctumRelics', 'PrecursorTablets'
]
const LINE_FIELDS = [
  'id', 'name', 'baseType', 'variant', 'detailsId', 'primaryValue', 'volumePrimaryValue',
  'maxVolumeCurrency', 'maxVolumeRate', 'sparkline', 'sparkLine'
]
const ITEM_FIELDS = ['id', 'name', 'detailsId']

const pick = (from, fields) =>
  Object.fromEntries(fields.filter(key => from[key] != null).map(key => [key, from[key]]))

async function get (url) {
  for (let attempt = 1; ; attempt++) {
    await new Promise(resolve => setTimeout(resolve, PAUSE_MS * attempt ** 3))
    try {
      const response = await fetch(`https://poe.ninja/${url}`, { headers: HEADERS, signal: AbortSignal.timeout(TIMEOUT_MS) })
      if (!response.ok) throw new Error(`HTTP ${response.status}`)
      return await response.text()
    } catch (e) {
      if (attempt === 3) throw new Error(`${url}: ${e.message}`)
    }
  }
}

function readSaved (file) {
  try {
    return JSON.parse(fs.readFileSync(file, 'utf8'))
  } catch {
    return undefined
  }
}

async function poe1 (league) {
  const text = await get(`poe1/api/economy/current/dense/overviews?league=${encodeURIComponent(league)}&language=en`)
  JSON.parse(text)
  if (!text.includes('"chaos":')) return undefined
  return `{"savedAt":"${new Date().toISOString()}",${text.slice(text.indexOf('{') + 1)}`
}

async function poe2 (league, saved) {
  const overviews = {}
  const categories = [
    ...EXCHANGE.map(type => ['exchange/current/overview', type]),
    ...STASH.map(type => ['stash/current/item/overview', type])
  ]
  for (const [api, type] of categories) {
    try {
      const { core, lines, items } = JSON.parse(
        await get(`poe2/api/economy/${api}?league=${encodeURIComponent(league)}&type=${type}`))
      // a league nobody trades in: do not ask for the rest
      if (type === 'Currency' && !lines.length) return undefined
      overviews[type] = {
        // not there when nobody lists such items in the league
        core: core && pick(core, ['primary', 'rates']),
        lines: (lines ?? []).map(line => pick(line, LINE_FIELDS)),
        items: items?.map(item => pick(item, ITEM_FIELDS))
      }
    } catch (e) {
      // without the exchange rates the other prices are of little use
      if (type === 'Currency') throw e
      console.warn(`::warning::${league}: ${e.message}`)
      if (saved?.overviews[type]) overviews[type] = saved.overviews[type]
    }
  }
  return JSON.stringify({ savedAt: new Date().toISOString(), overviews })
}

let newest = 0
for (const [game, save] of Object.entries({ poe1, poe2 })) {
  const dir = path.join(out, game)
  fs.mkdirSync(dir, { recursive: true })
  let leagues
  try {
    leagues = JSON.parse(await get(`${game}/api/data/index-state`)).economyLeagues
      .map(({ name }) => name)
      // the trade site does not list it any more; a name becomes a file name
      .filter(name => !name.includes('Early Access') && /^[\w' -]+$/.test(name))
  } catch (e) {
    console.warn(`::warning::${game}: ${e.message}`)
  }
  for (const league of leagues ?? []) {
    const file = path.join(dir, `${league}.json`)
    try {
      const text = await save(league, readSaved(file))
      if (text) fs.writeFileSync(file, text)
      console.log(`${game} ${league}: ${text ? `${Math.round(text.length / 1024)} KB` : 'no prices'}`)
    } catch (e) {
      console.warn(`::warning::${game} ${league}: ${e.message}`)
    }
  }
  for (const name of fs.readdirSync(dir)) {
    // leagues that have ended
    if (leagues && !leagues.includes(path.basename(name, '.json'))) fs.rmSync(path.join(dir, name))
    else newest = Math.max(newest, Date.parse(readSaved(path.join(dir, name))?.savedAt) || 0)
  }
}
fs.writeFileSync(path.join(out, 'README.md'), `# Prices for Exile Lens

A copy of the current [poe.ninja](https://poe.ninja) prices, for players of
[Exile Lens](https://github.com/vspsecond/exile-lens) whose provider blocks
poe.ninja. Written by \`.github/workflows/prices.yml\`, about every 30 minutes.
`)
if (Date.now() - newest > MAX_AGE_MS) throw new Error('no prices could be saved for hours')
