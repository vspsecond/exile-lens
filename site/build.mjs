// Builds the download page (GitHub Pages) in English (/) and Russian (/ru/)
// from site/index.html, the texts in site/texts/ and the latest GitHub release
// (two download buttons and a version line), and privacy.html from PRIVACY.md
// and its translation PRIVACY.ru.md. A text missing in one language, or not
// used, fails the build. The pictures: site/screenshots/<feature>.<lang>.webp.
// Run by .github/workflows/pages.yml after every release; locally:
//   node site/build.mjs [outDir]          (default: site/dist)
// Env: GITHUB_REPOSITORY (default vspsecond/exile-lens), GH_TOKEN (optional).
import { readFile, writeFile, mkdir, copyFile, cp } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const out = process.argv[2] || join(root, 'site', 'dist')
const repo = process.env.GITHUB_REPOSITORY || 'vspsecond/exile-lens'
const [owner, name] = repo.split('/')
const repoUrl = `https://github.com/${repo}`
const pageUrl = `https://${owner.toLowerCase()}.github.io/${name}/`

const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c])
const mb = (bytes, lang) => (bytes / 1048576).toLocaleString(lang, { minimumFractionDigits: 1, maximumFractionDigits: 1 }) + (lang === 'ru' ? ' МБ' : ' MB')

// The links between the policy and its translation, on the page.
const POLICY_PAGES = { 'PRIVACY.md': '../privacy.html', 'PRIVACY.ru.md': 'ru/privacy.html' }

// The Markdown PRIVACY.md uses: headings, paragraphs, "- " lists, one
// table, **bold**, `code`, [links](url) and bare https:// URLs.
function inline (text) {
  return text.split(/(`[^`]+`)/).map((part, i) => {
    if (i % 2) return `<code>${esc(part.slice(1, -1))}</code>`
    return esc(part)
      .replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>')
      .replace(/\[([^\]]+)\]\((https?:\/\/[^)\s]+)\)/g, '<a href="$2">$1</a>')
      .replace(/\[([^\]]+)\]\((PRIVACY(?:\.ru)?\.md)\)/g, (m, label, file) => `<a href="${POLICY_PAGES[file]}">${label}</a>`)
      .replace(/(^|[\s(])(https:\/\/[^\s<)]*[^\s<).,])/g, '$1<a href="$2">$2</a>')
  }).join('')
}
function markdown (md) {
  const html = []
  for (const block of md.replace(/\r/g, '').split(/\n{2,}/)) {
    const lines = block.split('\n').filter((l) => l.trim())
    if (!lines.length) continue
    const heading = lines[0].match(/^(#{1,3}) (.*)$/)
    if (heading && lines.length === 1) {
      const h = heading[1].length
      html.push(`<h${h}>${inline(heading[2])}</h${h}>`)
    } else if (lines.every((l) => l.startsWith('|'))) {
      const cells = (l) => l.slice(1, -1).split('|').map((c) => c.trim())
      const [head, , ...rows] = lines
      html.push('<div class="table"><table><thead><tr>' +
        cells(head).map((c) => `<th>${inline(c)}</th>`).join('') + '</tr></thead><tbody>' +
        rows.map((r) => '<tr>' + cells(r).map((c) => `<td>${inline(c)}</td>`).join('') + '</tr>').join('') +
        '</tbody></table></div>')
    } else if (lines[0].startsWith('- ')) {
      const items = []
      for (const l of lines) {
        if (l.startsWith('- ')) items.push(l.slice(2))
        else items[items.length - 1] += ' ' + l.trim()
      }
      html.push('<ul>' + items.map((i) => `<li>${inline(i)}</li>`).join('') + '</ul>')
    } else {
      html.push(`<p>${inline(lines.map((l) => l.trim()).join(' '))}</p>`)
    }
  }
  return html.join('\n')
}

async function latestRelease () {
  const headers = { Accept: 'application/vnd.github+json', 'User-Agent': 'exile-lens-site' }
  if (process.env.GH_TOKEN) headers.Authorization = `Bearer ${process.env.GH_TOKEN}`
  const res = await fetch(`https://api.github.com/repos/${repo}/releases/latest`, { headers })
  if (res.status === 404) return null // no release yet
  if (!res.ok) throw new Error(`GitHub API: ${res.status} ${await res.text()}`)
  return res.json()
}

const rel = await latestRelease()
const asset = (suffix) => rel?.assets.find((a) => a.name.endsWith(suffix))
const setup = asset('-setup.exe')
const zip = asset('-portable.zip')
const releasesUrl = `${repoUrl}/releases`

const LANGS = {
  en: { path: '', other: 'ru', policy: 'PRIVACY.md' },
  ru: { path: 'ru/', other: 'en', policy: 'PRIVACY.ru.md' }
}
// In the order of the page; `games`: where the feature exists (none: the title says it).
// `scene`: a picture that fills its frame.
const TALL = [
  { id: 'price-check-poe2', games: [] },
  { id: 'price-check-poe1', games: [] },
  { id: 'bulk-prices', games: [1, 2] }
]
const WIDE = [
  { id: 'map-timer', games: [1, 2], scene: true },
  { id: 'settings-timer', games: [1, 2] },
  { id: 'map-stats', games: [1, 2] },
  { id: 'tome-prices', games: [2], scene: true },
  { id: 'map-check', games: [2] },
  { id: 'saved-searches', games: [2] },
  { id: 'stash-searches', games: [2] },
  { id: 'item-links', games: [2] },
  { id: 'settings-chat', games: [1, 2] },
  { id: 'settings', games: [1, 2] }
]

// The first visit with a Russian browser goes to the Russian page; from then
// on the language chosen with the switch counts.
const REMEMBER = "document.addEventListener('click',function(e){var a=e.target.closest('[data-lang]');if(a)try{localStorage.setItem('exile-lens-lang',a.dataset.lang)}catch(e){}});"
const REDIRECT = "try{var l=localStorage.getItem('exile-lens-lang');if(l?l==='ru':/^ru\\b/i.test(navigator.language))location.replace('ru/')}catch(e){}"

/** The texts of a language; every key has to be used, and none may be missing. */
async function texts (lang) {
  const all = JSON.parse(await readFile(join(root, 'site', 'texts', `${lang}.json`), 'utf8'))
  const unused = new Set(Object.keys(all))
  return {
    t (key) {
      if (!all[key]) throw new Error(`site/texts/${lang}.json: no text for "${key}"`)
      unused.delete(key)
      return all[key]
    },
    has: (key) => key in all,
    unused
  }
}

/** Width and height of a WebP file, from its header. */
function webpSize (data) {
  const kind = data.toString('latin1', 12, 16)
  if (kind === 'VP8X') return [data.readUIntLE(24, 3) + 1, data.readUIntLE(27, 3) + 1]
  if (kind === 'VP8 ') return [data.readUInt16LE(26) & 0x3fff, data.readUInt16LE(28) & 0x3fff]
  if (kind === 'VP8L') {
    const bits = data.readUInt32LE(21)
    return [(bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1]
  }
  throw new Error('not a WebP file')
}

async function card ({ id, games, scene }, lang, t, rootPath) {
  const file = `screenshots/${id}.${lang}.webp`
  const [width, height] = webpSize(await readFile(join(root, 'site', file)))
  const tags = games.map((n) => `<span>PoE ${n}</span>`).join('')
  return `      <article>
        <a href="${rootPath}${file}" title="${esc(t('enlarge'))}"><img${scene ? ' class="scene"' : ''} src="${rootPath}${file}" width="${width}" height="${height}" loading="lazy" alt="${esc(t(`${id}.alt`))}"></a>
        <h2>${esc(t(`${id}.title`))} ${tags}</h2>
        <p>${esc(t(`${id}.text`))}</p>
      </article>`
}

function download (t, lang) {
  const link = (href, key) => `<a href="${esc(href)}">${esc(t(key))}</a>`
  const links = [link(repoUrl, 'source'), link('privacy.html', 'privacy')]
  const notes = link(rel?.html_url ?? releasesUrl, 'notes')
  if (!rel || (!setup && !zip)) {
    return {
      downloads: `<div class="buttons"><a class="btn btn-primary" href="${releasesUrl}">${esc(t('releases'))}</a></div>`,
      meta: [esc(t('system')), ...links].join(' · ')
    }
  }
  const button = (a, cls, key) => a
    ? `<a class="btn ${cls}" href="${esc(a.browser_download_url)}"${a.digest ? ` title="${esc(a.digest.replace(':', ' '))}"` : ''}>${esc(t(key))}<small>.${esc(a.name.split('.').pop())} · ${mb(a.size, lang)}</small></a>`
    : ''
  return {
    downloads: `<div class="buttons">${button(setup, 'btn-primary', 'installer')}${button(zip, 'btn-secondary', 'portable')}</div>`,
    meta: [`v${esc(rel.tag_name.replace(/^v/, ''))}`, esc(t('system')), notes, ...links].join(' · ')
  }
}

/** Fills the placeholders of a page: `values` as they are, the rest from the texts. */
async function render (file, values, { t, has }) {
  return (await readFile(join(root, 'site', file), 'utf8')).replace(/\{\{(\w+)\}\}/g, (m, key) => {
    if (key in values) return values[key]
    if (!has(key)) throw new Error(`site/${file}: unknown placeholder ${m}`)
    return esc(t(key))
  })
}

await mkdir(out, { recursive: true })
for (const [lang, { path, other, policy }] of Object.entries(LANGS)) {
  const text = await texts(lang)
  const { t } = text
  const rootPath = path && '../'
  const cards = (list) => Promise.all(list.map((feature) => card(feature, lang, t, rootPath)))
  const credit = { apt: ['https://github.com/SnosMe/awakened-poe-trade', 'Awakened PoE Trade'], ee2: ['https://github.com/Kvan7/Exiled-Exchange-2', 'Exiled Exchange 2'] }
  const page = {
    root: rootPath,
    pageUrl,
    selfUrl: pageUrl + path,
    remember: REMEMBER,
    otherLang: other,
    otherUrl: rootPath + LANGS[other].path
  }
  await mkdir(join(out, path), { recursive: true })
  await writeFile(join(out, path, 'index.html'), await render('index.html', {
    ...page,
    ...download(t, lang),
    redirect: lang === 'en' ? REDIRECT : '',
    based: esc(t('based')).replace(/\{(\w+)\}/g, (m, key) => `<a href="${credit[key][0]}">${credit[key][1]}</a>`),
    tallCards: (await cards(TALL)).join('\n'),
    wideCards: (await cards(WIDE)).join('\n')
  }, text))
  await writeFile(join(out, path, 'privacy.html'), await render('privacy.html', {
    ...page,
    repoUrl,
    policyFile: policy,
    policy: markdown(await readFile(join(root, policy), 'utf8'))
  }, text))
  // "releases" only shows while there is no release
  text.unused.delete('releases')
  if (text.unused.size) throw new Error(`site/texts/${lang}.json: unused texts: ${[...text.unused].join(', ')}`)
}
await copyFile(join(root, 'site', 'style.css'), join(out, 'style.css'))
await cp(join(root, 'site', 'screenshots'), join(out, 'screenshots'), { recursive: true })
await copyFile(join(root, 'src-tauri', 'icons', 'source', 'exile-lens.svg'), join(out, 'icon.svg'))
await copyFile(join(root, 'src-tauri', 'icons', '128x128@2x.png'), join(out, 'icon.png'))
await writeFile(join(out, '.nojekyll'), '')
console.log(`Built ${out} (${rel ? rel.tag_name : 'no release'})`)
