// Builds the download page (GitHub Pages) from site/index.html and the latest
// GitHub release (two download buttons and a version line), and privacy.html
// from PRIVACY.md (the policy's single source).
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
const mb = (bytes) => `${(bytes / 1048576).toFixed(1)} MB`

// The Markdown PRIVACY.md uses: headings, paragraphs, "- " lists, one
// table, **bold**, `code`, [links](url) and bare https:// URLs.
function inline (text) {
  return text.split(/(`[^`]+`)/).map((part, i) => {
    if (i % 2) return `<code>${esc(part.slice(1, -1))}</code>`
    return esc(part)
      .replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>')
      .replace(/\[([^\]]+)\]\((https?:\/\/[^)\s]+)\)/g, '<a href="$2">$1</a>')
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

let downloads, meta
if (rel && (setup || zip)) {
  const version = rel.tag_name.replace(/^v/, '')
  const button = (a, cls, label) => a
    ? `<a class="btn ${cls}" href="${esc(a.browser_download_url)}"${a.digest ? ` title="${esc(a.digest.replace(':', ' '))}"` : ''}>${label}<small>.${esc(a.name.split('.').pop())} · ${mb(a.size)}</small></a>`
    : ''
  downloads = `<div class="buttons">${button(setup, 'btn-primary', 'Installer')}${button(zip, 'btn-secondary', 'Portable')}</div>`
  meta = `v${esc(version)} · Windows 10/11 · <a href="${esc(rel.html_url)}">Release notes</a> · <a href="${repoUrl}">Source code</a> · <a href="privacy.html">Privacy</a>`
} else {
  downloads = `<div class="buttons"><a class="btn btn-primary" href="${releasesUrl}">Releases</a></div>`
  meta = `Windows 10/11 · <a href="${repoUrl}">Source code</a> · <a href="privacy.html">Privacy</a>`
}

async function render (file, values) {
  return (await readFile(join(root, 'site', file), 'utf8')).replace(/\{\{(\w+)\}\}/g, (m, key) => {
    if (!(key in values)) throw new Error(`site/${file}: unknown placeholder ${m}`)
    return values[key]
  })
}
const policy = markdown(await readFile(join(root, 'PRIVACY.md'), 'utf8'))

await mkdir(out, { recursive: true })
await writeFile(join(out, 'index.html'), await render('index.html', { downloads, meta, pageUrl }))
await writeFile(join(out, 'privacy.html'), await render('privacy.html', { policy, repoUrl }))
await copyFile(join(root, 'site', 'style.css'), join(out, 'style.css'))
await cp(join(root, 'site', 'screenshots'), join(out, 'screenshots'), { recursive: true })
await copyFile(join(root, 'src-tauri', 'icons', 'source', 'exile-lens.svg'), join(out, 'icon.svg'))
await copyFile(join(root, 'src-tauri', 'icons', '128x128@2x.png'), join(out, 'icon.png'))
await writeFile(join(out, '.nojekyll'), '')
console.log(`Built ${out} (${rel ? rel.tag_name : 'no release'})`)
