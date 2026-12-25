#!/usr/bin/env node
// Lists every open-source package that ends up in the app, with its licence.
//
//   npm run licences     needs `cargo-about` 0.9.3 and fetched packages
//
// Writes THIRD-PARTY.md (names) and src/assets/third-party.json (names and
// full texts, shown in Preferences › About). Fails when a package has a licence
// that isn't on the list below or in about.toml (ADR 0030). CI runs it and
// fails when the two files are not up to date.
import { execFileSync } from 'node:child_process'
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { build } from 'vite'

const ROOT = fileURLToPath(new URL('../..', import.meta.url))
const JSON_FILE = join(ROOT, 'src/assets/third-party.json')
const LIST_FILE = join(ROOT, 'THIRD-PARTY.md')
/** Texts from the projects' own pages, for packages that ship without one. */
const OWN_TEXTS = join(ROOT, 'tools/licences/texts')

/** Licences allowed in npm packages, with the same rule as in about.toml. */
const ACCEPTED = new Set(['MIT', 'ISC', 'BSD-2-Clause', 'BSD-3-Clause', 'Apache-2.0', '0BSD', 'OFL-1.1'])

/** Used through CSS, where the bundler doesn't name them. */
const FROM_CSS = ['tailwindcss', '@fontsource-variable/inter']
/** Shipped as one finished file that has its own dependencies inside. */
const PREBUILT = ['maplibre-gl']

const byText = (a, b) => (a < b ? -1 : a > b ? 1 : 0)
const readJson = (file) => JSON.parse(readFileSync(file, 'utf8'))
const tidy = (text) =>
  text
    .replace(/\r\n?/g, '\n')
    .replace(/[ \t]+$/gm, '')
    .trim()

function fail(message) {
  console.error(`licences: ${message}`)
  process.exit(1)
}

function rustPackages() {
  const dir = mkdtempSync(join(tmpdir(), 'licences-'))
  const out = join(dir, 'about.json')
  try {
    execFileSync(
      'cargo',
      [
        'about',
        'generate',
        '--fail',
        '--locked',
        '--offline',
        '-c',
        'about.toml',
        '-m',
        'src-tauri/Cargo.toml',
        '--format',
        'json',
        '-o',
        out,
      ],
      { cwd: ROOT, stdio: ['ignore', 'ignore', 'inherit'] },
    )
    return readJson(out).licenses.flatMap((licence) =>
      licence.used_by.map(({ crate }) => ({
        name: crate.name,
        version: crate.version,
        licence: licence.id,
        text: tidy(licence.text),
      })),
    )
  } catch {
    return fail('cargo-about refused a package or could not run; see above')
  } finally {
    rmSync(dir, { recursive: true })
  }
}

/** The folder of the package a file belongs to, or null for our own files. */
function packageDir(id) {
  const match = /^(.*[\\/]node_modules[\\/](?:@[^\\/]+[\\/])?[^\\/]+)/.exec(
    id.replace(/^\0/, '').split('?')[0],
  )
  return match && existsSync(join(match[1], 'package.json')) ? match[1] : null
}

/** Finds a package the way Node does, from the folder that needs it. */
function resolveFrom(dir, name) {
  for (let at = dir; ; at = dirname(at)) {
    const found = join(at, 'node_modules', name)
    if (existsSync(join(found, 'package.json'))) return found
    if (at === dirname(at)) return fail(`${name}, needed by ${dir}, is not installed`)
  }
}

async function npmPackages() {
  const dirs = new Set(FROM_CSS.map((name) => resolveFrom(ROOT, name)))
  await build({
    root: ROOT,
    logLevel: 'error',
    build: { write: false },
    plugins: [
      {
        name: 'collect-packages',
        generateBundle(_options, bundle) {
          for (const chunk of Object.values(bundle)) {
            for (const id of chunk.type === 'chunk' ? Object.keys(chunk.modules) : []) {
              const dir = packageDir(id)
              if (dir) dirs.add(dir)
            }
          }
        },
      },
    ],
  })
  const inside = PREBUILT.map((name) => resolveFrom(ROOT, name))
  for (const dir of inside) {
    dirs.add(dir)
    for (const name of Object.keys(readJson(join(dir, 'package.json')).dependencies ?? {})) {
      // Type declarations leave no code in the app.
      if (name.startsWith('@types/')) continue
      const next = resolveFrom(dir, name)
      if (!inside.includes(next)) inside.push(next)
    }
  }
  return [...dirs].map((dir) => {
    const { name, version, license } = readJson(join(dir, 'package.json'))
    const choices = String(license).replace(/[()]/g, '').split(' OR ')
    const licence = choices.find((id) => ACCEPTED.has(id))
    if (!licence) fail(`${name} ${version} has the licence "${license}", which is not accepted`)
    const files = readdirSync(dir)
      .filter((file) => /^(licen[sc]e|copying|notice)/i.test(file))
      .sort(byText)
      .map((file) => join(dir, file))
    const own = join(OWN_TEXTS, `${name.replace('/', '__')}.txt`)
    if (!files.length && existsSync(own)) files.push(own)
    if (!files.length) fail(`${name} ${version} has no licence text; add it as ${own}`)
    const text = files.map((file) => tidy(readFileSync(file, 'utf8'))).join('\n\n')
    return { name, version, licence, text }
  })
}

const packages = [...rustPackages(), ...(await npmPackages())]

// The same text is stored once; packages point to it by its place in `texts`.
const texts = [...new Set(packages.map((p) => p.text))].sort(byText)
const rows = [
  ...new Set(packages.map((p) => JSON.stringify([p.name, p.version, p.licence, texts.indexOf(p.text)]))),
]
  .map((row) => JSON.parse(row))
  .sort((a, b) => byText(a[0].toLowerCase(), b[0].toLowerCase()) || byText(a[1], b[1]) || byText(a[2], b[2]))

writeFileSync(JSON_FILE, `${JSON.stringify({ packages: rows, texts }, null, 1)}\n`)
writeFileSync(
  LIST_FILE,
  `# Third-party software

DroneSail GCS contains the packages below. The app shows the full licence texts under Settings → Preferences → About; they are in [\`src/assets/third-party.json\`](src/assets/third-party.json).

Generated by \`npm run licences\`. Don't edit it by hand.

| Package | Version | Licence |
|---|---|---|
${rows.map(([name, version, licence]) => `| ${name} | ${version} | ${licence} |`).join('\n')}
`,
)
console.warn(`licences: ${rows.length} entries, ${texts.length} texts`)
