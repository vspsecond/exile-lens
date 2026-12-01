// Builds the download page (GitHub Pages) from site/index.html and the latest
// GitHub release: two download buttons and a version line.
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

let downloads, meta
if (rel && (setup || zip)) {
  const version = rel.tag_name.replace(/^v/, '')
  const button = (a, cls, label) => a
    ? `<a class="btn ${cls}" href="${esc(a.browser_download_url)}">${label}<small>.${esc(a.name.split('.').pop())} · ${mb(a.size)}</small></a>`
    : ''
  downloads = `<div class="buttons">${button(setup, 'btn-primary', 'Installer')}${button(zip, 'btn-secondary', 'Portable')}</div>`
  meta = `v${esc(version)} · Windows 10/11 · <a href="${esc(rel.html_url)}">Release notes</a> · <a href="${repoUrl}">Source code</a> · <a href="${repoUrl}#privacy">Privacy</a>`
} else {
  downloads = `<div class="buttons"><a class="btn btn-primary" href="${releasesUrl}">Releases</a></div>`
  meta = `Windows 10/11 · <a href="${repoUrl}">Source code</a> · <a href="${repoUrl}#privacy">Privacy</a>`
}

const values = { downloads, meta, pageUrl }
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
