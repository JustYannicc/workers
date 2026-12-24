import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { test } from 'node:test'
import { buildWorkerUi } from './build-worker-ui.mjs'

const SHEET = '[data-iii-ui="demo"] .a { color: var(--color-ink) }'

/** A worker's `ui/` with these files, resolving `@iii-dev/console-ui` to this package. */
function project(t, files) {
  const root = realpathSync(mkdtempSync(join(tmpdir(), 'worker-ui-')))
  t.after(() => rmSync(root, { recursive: true, force: true }))
  mkdirSync(join(root, 'node_modules/@iii-dev'), { recursive: true })
  symlinkSync(import.meta.dirname, join(root, 'node_modules/@iii-dev/console-ui'))
  const write = (file, text) => {
    mkdirSync(dirname(join(root, file)), { recursive: true })
    writeFileSync(join(root, file), text)
  }
  for (const [file, text] of Object.entries(files)) write(file, text)
  return { root, write, read: (file) => readFileSync(join(root, 'dist', file), 'utf8') }
}

/** Runs the build in a process of its own, since a failed one exits. */
function run({ root }, options = {}, env = {}) {
  const driver = JSON.stringify(new URL('./build-worker-ui.mjs', import.meta.url).href)
  const script = `import { buildWorkerUi } from ${driver}
await buildWorkerUi({ scope: 'demo', lint: false, onBuilt: () => console.log('built'), ...${JSON.stringify(options)} })`
  const { status, stdout, stderr } = spawnSync(process.execPath, ['--input-type=module', '-e', script], { cwd: root, encoding: 'utf8', env: { ...process.env, ...env } })
  return { status, built: stdout.includes('built'), stderr }
}

test('leaves what the import map serves to it and bundles the rest', async (t) => {
  const ui = project(t, {
    'page.tsx': `import { useState } from 'react'
import { StatusPanel } from '@iii-dev/console-ui'
import { formatBytes } from '@iii-dev/console-ui/format'
import { label } from './src/label'
export default function setup() { return <StatusPanel headline={label(formatBytes(useState(1)[0]))} /> }`,
    'src/label.ts': 'export const label = (size: string): string => `about ${size}`',
    'styles.css': "@import './src/more.css';",
    'src/more.css': SHEET,
  })
  assert.deepEqual(run(ui), { status: 0, built: true, stderr: '' })
  assert.deepEqual(readdirSync(join(ui.root, 'dist')).sort(), ['page.js', 'styles.css'])
  const page = ui.read('page.js')
  const imported = [...page.matchAll(/from\s*"([^"]+)"/g)].map((match) => match[1])
  assert.deepEqual(imported.sort(), ['@iii-dev/console-ui', 'react', 'react/jsx-runtime'])
  assert.match(page, /about /)
  assert.match(page, /as default/)
  assert.match(ui.read('styles.css'), /^\[data-iii-ui="?demo"?\] \.a\{/)
})

test('two scripts that share code each carry their own copy', (t) => {
  const ui = project(t, {
    'page.ts': "import { shared } from './shared'; export default () => shared",
    'lazy.ts': "import { shared } from './shared'; export const lazy = [shared]",
    'shared.ts': "export const shared = { words: 'in both' }",
  })
  assert.equal(run(ui, { entryPoints: ['page.ts', 'lazy.ts'] }).status, 0)
  assert.deepEqual(readdirSync(join(ui.root, 'dist')).sort(), ['lazy.js', 'page.js'])
  for (const file of ['page.js', 'lazy.js']) assert.match(ui.read(file), /in both/)
})

test('keeps licence notices, nested rules and the prefixes Safari needs', (t) => {
  const ui = project(t, {
    'page.ts': "/*! (c) somebody */\n/* a note */ export default () => 'page'",
    'styles.css': '[data-iii-ui="demo"] .a { -webkit-user-select: none; user-select: none; > .b, .c:has(.d) { &:not(:has(.e)) { color: red } } }',
  })
  assert.equal(run(ui, { entryPoints: ['page.ts', 'styles.css'] }).status, 0)
  assert.match(ui.read('page.js'), /\(c\) somebody/)
  assert.doesNotMatch(ui.read('page.js'), /a note/)
  assert.match(ui.read('styles.css'), /-webkit-user-select:none/)
  assert.match(ui.read('styles.css'), /\{&:not\(:has\(\.e\)\)\{color:red\}\}/)
})

test('NODE_ENV follows minify, not the shell', (t) => {
  const ui = project(t, { 'page.ts': 'export default () => process.env.NODE_ENV' })
  for (const [minify, baked] of [[true, 'production'], [false, 'development']]) {
    assert.equal(run(ui, { entryPoints: ['page.ts'], minify }, { NODE_ENV: 'test' }).status, 0)
    assert.match(ui.read('page.js'), new RegExp(`["'\`]${baked}["'\`]`))
  }
})

test('two entries of one name are refused', async () => {
  await assert.rejects(buildWorkerUi({ scope: 'demo', entryPoints: ['a/page.ts', 'b/page.tsx'] }), /both be written to page\.js/)
})

for (const [what, files, says] of [
  ['an import nothing resolves', { 'page.tsx': "import './gone'" }, /gone/],
  ['a package that is not installed', { 'page.tsx': "import 'not-installed'" }, /not-installed/],
  ['a sheet outside the scope', { 'styles.css': '.a { color: red }' }, /selector not scoped: \.a/],
  ['an unknown token', { 'styles.css': SHEET.replace('ink', 'nope') }, /--color-nope/],
  ['a file no observer serves', { 'styles.css': SHEET.replace('}', '; mask: url(./a.svg) }'), 'a.svg': '<svg xmlns="http://www.w3.org/2000/svg"/>' }, /also emits a\.svg/],
]) {
  test(`${what} fails the build`, (t) => {
    const result = run(project(t, { 'page.tsx': 'export default () => 1', 'styles.css': SHEET, ...files }))
    assert.equal(result.status, 1)
    assert.equal(result.built, false)
    assert.match(result.stderr, says)
  })
}

const WAIT = { timeout: 30_000 }

test('a watch checks its first build however late an entry comes', WAIT, async (t) => {
  const ui = project(t, { 'page.tsx': 'export default () => 1', 'styles.css': SHEET })
  t.mock.method(console, 'info', () => {})
  const built = Promise.withResolvers()
  // Vite waits for `config` hooks: the sheet's build starts long after the script's has ended.
  const late = {
    name: 'late',
    config: ({ build }) => (String(build.rolldownOptions.input).endsWith('.css') ? new Promise((done) => setTimeout(done, 500)) : undefined),
  }
  t.after(await buildWorkerUi({ scope: 'demo', root: ui.root, watch: true, plugins: [late], onBuilt: built.resolve }))
  await built.promise
})

test('a watch builds again on a save and goes on after a failed check', WAIT, async (t) => {
  const ui = project(t, { 'page.tsx': "import { a } from './a'; export default () => a", 'a.ts': "export const a = 'one'", 'styles.css': SHEET })
  const reported = t.mock.method(console, 'error', () => {})
  t.mock.method(console, 'info', () => {})
  let next = Promise.withResolvers()
  const stop = await buildWorkerUi({ scope: 'demo', root: ui.root, watch: true, onBuilt: () => next.resolve() })
  t.after(stop)
  await next.promise
  assert.match(ui.read('page.js'), /one/)

  next = Promise.withResolvers()
  ui.write('a.ts', "export const a = 'two'")
  await next.promise
  assert.match(ui.read('page.js'), /two/)

  const failed = Promise.withResolvers()
  reported.mock.mockImplementation((text) => failed.resolve(text))
  next = Promise.withResolvers()
  ui.write('styles.css', '.a { color: red }')
  assert.match(await failed.promise, /selector not scoped/)
  ui.write('styles.css', SHEET.replace('ink', 'accent'))
  await next.promise
  assert.match(ui.read('styles.css'), /--color-accent/)
})
