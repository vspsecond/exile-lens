// Checks a release folder as an installed copy would before updating to it
// (src-tauri/src/updater.rs): latest.json must name this version and this
// installer, and its signature must match the public key built into the app.
// Also checks SHA256SUMS.txt.
// Usage: node scripts/verify-update.mjs <folder> <X.Y.Z>
import crypto from 'node:crypto'
import fs from 'node:fs'
import path from 'node:path'

const [folder, version] = process.argv.slice(2)
const read = (name) => fs.readFileSync(path.join(folder, name))
const config = JSON.parse(fs.readFileSync(new URL('../src-tauri/tauri.conf.json', import.meta.url), 'utf8'))
const problems = []
const check = (ok, what) => {
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}`)
  if (!ok) problems.push(what)
}

const manifest = JSON.parse(read('latest.json'))
const { url, signature } = manifest.platforms['windows-x86_64']
const setup = `Exile.Lens_${version}_x64-setup.exe`
check(config.version === version, `the app's version is ${version}`)
check(manifest.version === version, `latest.json names version ${version}`)
check(url.endsWith(`/releases/download/v${version}/${setup}`), `latest.json points at ${setup}`)

// minisign: "<comment>\n<algorithm, key id, signature>\n<trusted comment>\n<signature of both>"
const lines = (base64) => Buffer.from(base64, 'base64').toString().split('\n')
const publicKey = Buffer.from(lines(config.plugins.updater.pubkey)[1], 'base64')
const signed = lines(signature)
const sig = Buffer.from(signed[1], 'base64')
const key = crypto.createPublicKey({
  key: Buffer.concat([Buffer.from('302a300506032b6570032100', 'hex'), publicKey.subarray(10)]),
  format: 'der',
  type: 'spki'
})
const installer = read(setup)
const message = sig.subarray(0, 2).toString() === 'ED'
  ? crypto.createHash('blake2b512').update(installer).digest()
  : installer
const comment = Buffer.from(signed[2].replace(/^trusted comment: /, ''))
check(publicKey.subarray(2, 10).equals(sig.subarray(2, 10)), "signed with the key the app knows")
check(crypto.verify(null, message, key, sig.subarray(10)), 'the signature fits the installer')
check(crypto.verify(null, Buffer.concat([sig.subarray(10), comment]), key, Buffer.from(signed[3], 'base64')),
  'the signature of its comment is right')

const sums = read('SHA256SUMS.txt').toString().trim().split('\n')
check(sums.length === 2, 'SHA256SUMS.txt lists the installer and the zip')
for (const line of sums) {
  const [sum, name] = line.split('  ')
  check(crypto.createHash('sha256').update(read(name)).digest('hex') === sum, `SHA-256 of ${name}`)
}
if (problems.length) process.exit(1)
