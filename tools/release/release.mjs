#!/usr/bin/env node
// The steps of a release that need care (docs/RELEASING.md, ADR 0036):
//
//   release.mjs check TAG            the tag, the versions, the notes and the key fit together
//   release.mjs sign DIR             signs the update files in DIR (writes FILE.sig)
//   release.mjs files DIR [--pubkey FILE]
//                                    checks the signatures, writes latest.json and SHA256SUMS.txt
//
// `sign` takes the key from TAURI_SIGNING_PRIVATE_KEY and its password from
// TAURI_SIGNING_PRIVATE_KEY_PASSWORD. It is the only step that sees them.
import { execFileSync } from 'node:child_process'
import { createHash, createPublicKey, verify } from 'node:crypto'
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const ROOT = fileURLToPath(new URL('../..', import.meta.url))
const REPO = 'https://github.com/pajikmuzik/dronesail-gcs'

/** What the app asks for in latest.json, and the file it gets. */
const UPDATES = {
  'darwin-aarch64': '_macos-arm64.app.tar.gz',
  'windows-x86_64': '_windows-x64-setup.exe',
  'linux-x86_64': '_linux-x64.AppImage',
}
/** Files that a release has besides those. */
const OTHERS = ['_macos-arm64.dmg', '_linux-x64.deb', '_linux-x64_AppImage-libraries.txt']

/** Start of an Ed25519 public key in the form that Node reads (RFC 8410). */
const ED25519_SPKI = Buffer.from('302a300506032b6570032100', 'hex')
const KEY_ID = [2, 10]

function fail(message) {
  console.error(`release: ${message}`)
  process.exit(1)
}

const say = (line) => process.stdout.write(`${line}\n`)
const read = (file) => readFileSync(join(ROOT, file), 'utf8')
const config = JSON.parse(read('src-tauri/tauri.conf.json'))
const version = config.version
const fileName = (end) => `DroneSail-GCS_${version}${end}`

/** Reads minisign's public key, as `tauri signer generate` writes it. */
function publicKey(text) {
  const lines = Buffer.from(text.trim(), 'base64').toString('utf8').trim().split('\n')
  const raw = Buffer.from(lines[1] ?? '', 'base64')
  if (raw.length !== 42 || raw.subarray(0, 2).toString() !== 'Ed') fail('this is not a public update key')
  const der = Buffer.concat([ED25519_SPKI, raw.subarray(10)])
  return { id: raw.subarray(...KEY_ID), key: createPublicKey({ key: der, format: 'der', type: 'spki' }) }
}

/** The same checks as in the app: the key, the file, and the version the signature names. */
function checkSignature(name, data, signature, { id, key }) {
  const [, first, trusted, second] = Buffer.from(signature, 'base64').toString('utf8').split('\n')
  const raw = Buffer.from(first ?? '', 'base64')
  if (raw.length !== 74 || raw.subarray(0, 2).toString() !== 'ED')
    fail(`${name}: the signature can't be read`)
  if (!raw.subarray(...KEY_ID).equals(id)) fail(`${name}: signed with another key than the one in the app`)
  const hash = createHash('blake2b512').update(data).digest()
  if (!verify(null, hash, key, raw.subarray(10))) fail(`${name}: the signature doesn't fit the file`)
  const comment = trusted.replace(/^trusted comment: /, '')
  const whole = Buffer.concat([raw.subarray(10), Buffer.from(comment)])
  if (!verify(null, whole, key, Buffer.from(second ?? '', 'base64')))
    fail(`${name}: the signature was changed`)
  if (!comment.split('\t').includes(`version:${version}`)) fail(`${name}: not signed for version ${version}`)
}

function check(tag) {
  const cargo = /^\[workspace\.package\][^[]*?^version = "(.+?)"/ms.exec(read('Cargo.toml'))?.[1]
  const versions = {
    'tauri.conf.json': version,
    'package.json': JSON.parse(read('package.json')).version,
    'Cargo.toml': cargo,
  }
  for (const [file, found] of Object.entries(versions)) {
    if (tag !== `v${found}`) fail(`the tag is ${tag}, but ${file} says ${found}`)
  }
  publicKey(config.plugins.updater.pubkey)
  const notes = `docs/releases/${version}.md`
  if (!existsSync(join(ROOT, notes))) fail(`${notes} is missing`)
  say(`${tag}: versions, update key and notes are there`)
}

function sign(dir) {
  for (const name of ['TAURI_SIGNING_PRIVATE_KEY', 'TAURI_SIGNING_PRIVATE_KEY_PASSWORD']) {
    if (!process.env[name]) fail(`the secret ${name} is missing in the environment "release"`)
  }
  const cli = join(ROOT, 'node_modules/@tauri-apps/cli/tauri.js')
  for (const end of Object.values(UPDATES)) {
    const file = join(dir, fileName(end))
    if (!existsSync(file)) fail(`${file} is missing`)
    try {
      execFileSync(process.execPath, [cli, 'signer', 'sign', '--app-version', version, file], {
        stdio: ['ignore', 'ignore', 'inherit'],
      })
    } catch {
      fail(`${file} could not be signed: is the password the right one for this key?`)
    }
    say(`signed ${fileName(end)}`)
  }
}

function files(dir, pubkey) {
  const key = publicKey(pubkey)
  const names = [...Object.values(UPDATES), ...OTHERS].map(fileName)
  const expected = new Set([...names, ...Object.values(UPDATES).map((end) => `${fileName(end)}.sig`)])
  const present = readdirSync(dir)
  const missing = [...expected].filter((name) => !present.includes(name))
  const unknown = present.filter((name) => !expected.has(name))
  if (missing.length) fail(`missing: ${missing.join(', ')}`)
  if (unknown.length) fail(`not part of a release: ${unknown.join(', ')}`)

  const platforms = {}
  for (const [platform, end] of Object.entries(UPDATES)) {
    const name = fileName(end)
    const signature = readFileSync(join(dir, `${name}.sig`), 'utf8').trim()
    checkSignature(name, readFileSync(join(dir, name)), signature, key)
    platforms[platform] = { url: `${REPO}/releases/download/v${version}/${name}`, signature }
  }
  const latest = { version, pub_date: new Date().toISOString(), platforms }
  writeFileSync(join(dir, 'latest.json'), `${JSON.stringify(latest, null, 2)}\n`)

  const sums = [...names, 'latest.json'].sort().map((name) => {
    const sum = createHash('sha256')
      .update(readFileSync(join(dir, name)))
      .digest('hex')
    return `${sum}  ${name}\n`
  })
  writeFileSync(join(dir, 'SHA256SUMS.txt'), sums.join(''))
  say(sums.join('').trimEnd())
}

const [command, target, option, value] = process.argv.slice(2)
if (command === 'check' && target) check(target)
else if (command === 'sign' && target) sign(target)
else if (command === 'files' && target)
  files(target, option === '--pubkey' ? readFileSync(value, 'utf8') : config.plugins.updater.pubkey)
else fail('use: check TAG | sign DIR | files DIR [--pubkey FILE]')
