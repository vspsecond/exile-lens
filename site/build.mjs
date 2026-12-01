// Builds the download page (GitHub Pages) from site/index.html and the latest
// GitHub release: download buttons, version, release notes, source links.
// Run by .github/workflows/pages.yml after every release; locally:
//   node site/build.mjs [outDir]          (default: site/dist)
// Env: GITHUB_REPOSITORY (default vspsecond/exile-lens), GH_TOKEN (optional).
import { readFile, writeFile, mkdir, copyFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const out = process.argv[2] || join(root, 'site', 'dist')
const repo = process.env.GITHUB_REPOSITORY || 'vspsecond/exile-lens'
const [owner, name] = repo.split('/')
const repoUrl = `https://github.com/${repo}`
const pageUrl = `https://${owner.toLowerCase()}.github.io/${name}/`

const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c])
const mb = (bytes) => `${(bytes / 1048576).toFixed(1)} MB`

// The release notes are the CHANGELOG section: "### Section" and "- entry" lines.
function inline (s) {
  return esc(s)
    .replace(/`([^`]+)`/g, '<code>$1</code>')
    .replace(/\*\*([^*]+)\*\*/g, '<b>$1</b>')
    .replace(/\[([^\]]+)\]\((https?:\/\/[^)\s]+)\)/g, '<a href="$2">$1</a>')
}
function notesHtml (md) {
  const html = []
  let list = false
  for (const line of (md || '').split(/\r?\n/)) {
    const item = line.match(/^\s*[-*]\s+(.*)$/)
    if (list && !item) { html.push('</ul>'); list = false }
    if (item) {
      if (!list) { html.push('<ul>'); list = true }
      html.push(`<li>${inline(item[1])}</li>`)
    } else if (/^#{1,6}\s/.test(line)) {
      html.push(`<h3>${inline(line.replace(/^#+\s*/, ''))}</h3>`)
    } else if (line.trim()) {
      html.push(`<p>${inline(line)}</p>`)
    }
  }
  if (list) html.push('</ul>')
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

let downloads, meta, sourceZip, notesTitle, notes
if (rel && (setup || zip)) {
  const version = rel.tag_name.replace(/^v/, '')
  const date = new Date(rel.published_at).toLocaleDateString('en-GB', { day: 'numeric', month: 'short', year: 'numeric', timeZone: 'UTC' })
  const button = (a, cls, label) => a
    ? `<a class="btn ${cls}" href="${esc(a.browser_download_url)}">${label}<small class="num">.${esc(a.name.split('.').pop())} · ${mb(a.size)}</small></a>`
    : ''
  downloads = `<div class="buttons">${button(setup, 'btn-primary', 'Download installer')}${button(zip, 'btn-secondary', 'Download portable')}</div>`
  meta = `<span class="num">Version ${esc(version)}</span> · ${esc(date)} · Windows 10/11, 64-bit · <a href="${esc(rel.html_url)}">Release page</a> · <a href="${releasesUrl}">All releases</a>`
  sourceZip = `; <a href="${repoUrl}/archive/refs/tags/${esc(rel.tag_name)}.zip">source of ${esc(version)} (zip)</a>, without the UIs`
  notesTitle = `What's new in ${esc(version)}`
  notes = notesHtml(rel.body) || '<p>See the release page.</p>'
} else {
  downloads = `<div class="buttons"><a class="btn btn-primary" href="${releasesUrl}">Go to the releases</a></div>`
  meta = 'Windows 10/11, 64-bit'
  sourceZip = ''
  notesTitle = 'Releases'
  notes = `<p>No release yet. <a href="${releasesUrl}">Releases on GitHub</a>.</p>`
}

const values = { downloads, meta, sourceZip, notesTitle, notes, repoUrl, pageUrl }
const page = (await readFile(join(root, 'site', 'index.html'), 'utf8'))
  .replace(/\{\{(\w+)\}\}/g, (m, key) => {
    if (!(key in values)) throw new Error(`site/index.html: unknown placeholder ${m}`)
    return values[key]
  })

await mkdir(out, { recursive: true })
await writeFile(join(out, 'index.html'), page)
await copyFile(join(root, 'src-tauri', 'icons', 'source', 'exile-lens.svg'), join(out, 'icon.svg'))
await copyFile(join(root, 'src-tauri', 'icons', '128x128@2x.png'), join(out, 'icon.png'))
await writeFile(join(out, '.nojekyll'), '')
console.log(`Built ${out} (${rel ? rel.tag_name : 'no release'})`)
