/**
 * The one Vite driver every worker's injected console UI runs:
 *
 *   page.tsx   → dist/page.js    (observed as a `ade::ui::asset` with `{ kind: 'script', path }`)
 *   styles.css → dist/styles.css (observed as a `ade::ui::asset` with `{ kind: 'style', path }`)
 *
 * The six shared specifiers stay EXTERNAL — they resolve at runtime through
 * the console's import map (a bundled React copy surfaces as a cryptic
 * "Invalid hook call"). Everything else, including this package's own
 * `/format` and `/hooks` subpaths, is bundled in. After every build the
 * output is checked: each sheet must be scoped to the worker, no asset may
 * pass the console's 8 MiB cap, and an unknown design token fails the build.
 * A non-watch build then lints the SOURCE against the design rules
 * (lint-worker-ui.mjs): errors fail, warnings print.
 * `--watch` pairs with the worker's III_<NAME>_UI_WATCH poller.
 */

import { basename, extname, resolve } from 'node:path'
import { build } from 'vite'
import { formatLint, lintWorkerUi } from './lint-worker-ui.mjs'
import { tokenNames } from './token-names.mjs'

const ASSET_CAP = 8 * 1024 * 1024
const TOKEN_PREFIX = /^--(color|shadow|radius|motion|font|spacing|ease)-/

// The first browsers that know nested rules, so a sheet is not rewritten for
// older ones. With no browser named, the prefixes Safari still needs
// (`-webkit-user-select`) would be dropped.
const CSS_TARGET = ['chrome120', 'edge120', 'firefox121', 'safari17.2']

/** Served by the console's import map; never bundled into a worker asset. */
export const workerUiExternals = Object.freeze([
  'react',
  'react-dom',
  'react-dom/client',
  'react/jsx-runtime',
  '@iii-dev/console-ui',
  '@iii-workers/icons',
])

// Split a selector list on top-level commas only (`:is(.a, .b)` stays whole).
function splitSelectors(head) {
  const out = []
  let depth = 0
  let cur = ''
  for (const ch of head) {
    if (ch === '(') depth++
    else if (ch === ')') depth--
    if (ch === ',' && depth === 0) {
      out.push(cur.trim())
      cur = ''
    } else cur += ch
  }
  out.push(cur.trim())
  return out.filter(Boolean)
}

/**
 * Throw unless every rule in `css` could only ever match inside this
 * worker's subtree. The console mounts every worker's UI into one document,
 * so a single unscoped selector restyles the whole app. Top-level selectors
 * must start with `[data-iii-ui="<scope>"]` (nested rules inherit it),
 * `@keyframes` names — global even inside the scope — must carry one of
 * `keyframePrefixes`, and `@font-face` is refused. `allowUnscopedSelectors`
 * lists selector prefixes that are deliberately global (portal roots).
 */
export function assertScoped(css, { scope, keyframePrefixes = [scope, `${scope}-ui`], allowUnscopedSelectors = [], file = 'styles.css' }) {
  // Minification strips the quotes from an attribute selector, so match both.
  const scopeRe = new RegExp(`^\\[data-iii-ui=("${scope}"|'${scope}'|${scope})\\]`)
  // Strip comments, then strings, so a brace or selector inside either can't
  // desynchronise the scan — except the scope string itself, which the
  // selector check needs intact in unminified output.
  const src = css
    .replace(/\/\*[\s\S]*?\*\//g, '')
    .replace(/"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'/g, (m) => (m.slice(1, -1) === scope ? m : '""'))
  const problems = []
  const stack = [] // one entry per open block: 'rule' | 'keyframes' | 'at'
  let buf = ''
  for (const ch of src) {
    if (ch === '{') {
      const head = buf.trim()
      buf = ''
      if (head.startsWith('@')) {
        const name = head.split(/[\s(]/)[0]
        if (name === '@keyframes') {
          const kf = head.slice('@keyframes'.length).trim()
          if (!keyframePrefixes.some((p) => kf.startsWith(p))) problems.push(`@keyframes ${kf} is not prefixed ${keyframePrefixes.join(' or ')}`)
        } else if (name === '@font-face') problems.push('@font-face is not allowed in an injected sheet')
        stack.push(name === '@keyframes' ? 'keyframes' : 'at')
        continue
      }
      // Inside @keyframes the "selectors" are 0%/from/to; inside a rule they
      // are nested and already carry the parent's scope.
      if (head && !stack.includes('keyframes') && !stack.includes('rule')) {
        for (const s of splitSelectors(head)) {
          if (!scopeRe.test(s) && !allowUnscopedSelectors.some((p) => s.startsWith(p))) problems.push(`selector not scoped: ${s}`)
        }
      }
      stack.push('rule')
    } else if (ch === '}') {
      stack.pop()
      buf = ''
    } else if (ch === ';') buf = '' // declarations and statement at-rules (@import) never open a block
    else buf += ch
  }
  if (problems.length) {
    const list = [...new Set(problems)].map((p) => `  ${p}`).join('\n')
    throw new Error(`${problems.length} unscoped rule(s) in ${file}:\n${list}\nEvery rule must start with [data-iii-ui="${scope}"].`)
  }
}

/**
 * Report `var(--color-…)`-style references (the seven design-token
 * families) that are neither in the console's public inventory nor declared
 * in the worker's own CSS. `files` is `[[name, text], …]` of the built
 * assets. Returns `[{ name, uses }]`; `strict` throws when any are found.
 */
export function checkTokens(files, { strict = false, known = tokenNames } = {}) {
  const declared = new Set(known)
  const uses = new Map()
  for (const [file, text] of files) {
    if (file.endsWith('.css')) for (const m of text.matchAll(/(--[\w-]+)\s*:/g)) declared.add(m[1])
    for (const m of text.matchAll(/var\(\s*(--[\w-]+)/g)) {
      if (TOKEN_PREFIX.test(m[1])) uses.set(m[1], (uses.get(m[1]) ?? 0) + 1)
    }
  }
  const unknown = [...uses].filter(([name]) => !declared.has(name)).map(([name, n]) => ({ name, uses: n }))
  for (const { name, uses: n } of unknown) console.warn(`[worker-ui] unknown token ${name} (${n} use${n === 1 ? '' : 's'})`)
  if (strict && unknown.length) throw new Error(`[worker-ui] ${unknown.length} unknown design token(s) referenced`)
  return unknown
}

const nameOf = (entry) => basename(entry, extname(entry))

/** A failed check says what is wrong in its message; anything else needs its stack. */
const report = (err) => console.error(`\n${/^\[worker-ui\]|^\d+ unscoped rule/.test(err.message) || err.errors ? err.message : err.stack}\n`)

/** The built files of one entry, as `[name, text]`; refuses what the console could not serve. */
function assets(entry, output) {
  const name = nameOf(entry)
  return output.map((file) => {
    if (file.fileName !== `${name}.js` && file.fileName !== `${name}.css`)
      throw new Error(`[worker-ui] ${entry} also emits ${file.fileName}, which no asset observer serves; inline it or drop the import`)
    const text = file.type === 'chunk' ? file.code : String(file.source)
    if (Buffer.byteLength(text) >= ASSET_CAP) throw new Error(`[worker-ui] ${file.fileName} exceeds the console's 8 MiB asset cap`)
    return [file.fileName, text]
  })
}

/**
 * Build (or `--watch`) a worker UI. `scope` is the `data-iii-ui` value the
 * console wraps the worker's render in — the first asset path segment,
 * normally the worker name. Paths resolve against `root` (default
 * `process.cwd()`, the `ui/` dir `pnpm build` runs in; pass
 * `import.meta.dirname` when the script is invoked from elsewhere). Every
 * entry is a build of its own, so no code lands in a chunk shared between two
 * of them, which nothing would serve. `onBuilt` runs after each build that
 * passed the checks. A failed build or check exits 1 (a watch just reports
 * and keeps going); a watch returns a function that stops it.
 */
export async function buildWorkerUi({
  scope,
  entryPoints = ['page.tsx', 'styles.css'],
  outdir = 'dist',
  root = process.cwd(),
  watch = process.argv.includes('--watch'),
  // The bundle is embedded in the worker binary and the injectable-UI
  // protocol rejects an asset over 8 MiB, so ship it minified; a watch keeps
  // readable stack traces.
  minify = !watch,
  keyframePrefixes,
  allowUnscopedSelectors,
  strictTokens = true,
  // `false` skips the design-rule lint; `{ strict, disable, allow }` tunes it.
  lint = {},
  plugins = [],
  extraExternal = [],
  define,
  onBuilt,
} = {}) {
  if (!scope) throw new Error('[worker-ui] `scope` is required: the data-iii-ui value, normally the worker name')

  const names = entryPoints.map((entry) => `${nameOf(entry)}${extname(entry) === '.css' ? '.css' : '.js'}`)
  const twice = names.find((name, i) => names.indexOf(name) !== i)
  if (twice) throw new Error(`[worker-ui] two entries would both be written to ${twice}`)

  const built = new Map()
  const check = async () => {
    const files = [...built.values()].flat()
    for (const [file, text] of files) {
      if (file.endsWith('.css')) assertScoped(text, { scope, keyframePrefixes, allowUnscopedSelectors, file })
    }
    checkTokens(files, { strict: strictTokens })
    if (!watch && lint !== false) {
      const result = lintWorkerUi({ root, scope, ...lint })
      console.warn(formatLint(result, { strict: lint.strict }))
      if (result.errors.length) throw new Error(`[worker-ui] ${result.errors.length} design-rule error(s), listed above`)
    }
    for (const [file, text] of files) console.info(`[worker-ui] ${file} ${(Buffer.byteLength(text) / 1000).toFixed(1)} kB`)
    await onBuilt?.()
  }

  // What each entry's last build wrote, until it is checked.
  const written = new Map()
  const output = (entry) => ({ name: 'worker-ui-output', writeBundle: (_options, bundle) => void written.set(entry, Object.values(bundle)) })
  const take = (entry) => {
    const files = written.get(entry)
    written.delete(entry)
    if (files) built.set(entry, assets(entry, files))
    return files !== undefined
  }

  const config = (entry) => ({
    root,
    // The worker's own vite.config, .env, public/ and postcss.config are not this build's.
    configFile: false,
    envDir: false,
    publicDir: false,
    css: { postcss: {} },
    mode: minify ? 'production' : 'development',
    logLevel: 'warn',
    // By `minify` alone, whatever NODE_ENV the shell has.
    define: { 'process.env.NODE_ENV': JSON.stringify(minify ? 'production' : 'development'), ...define },
    plugins: [...plugins, output(entry)],
    // The import map has no `react/jsx-dev-runtime`.
    oxc: { jsx: { runtime: 'automatic', development: false } },
    build: {
      outDir: outdir,
      emptyOutDir: false,
      target: 'esnext',
      cssTarget: CSS_TARGET,
      minify,
      cssMinify: minify,
      assetsInlineLimit: 0,
      modulePreload: false,
      reportCompressedSize: false,
      // The console's own cap is what counts, checked in `assets`.
      chunkSizeWarningLimit: ASSET_CAP / 1024,
      watch: watch ? {} : null,
      rolldownOptions: {
        input: resolve(root, entry),
        // Strings match exactly, so `@iii-dev/console-ui/format` and `/hooks`,
        // which the import map cannot serve, are bundled.
        external: [...workerUiExternals, ...extraExternal],
        // An entry's `setup` export is what the console calls.
        preserveEntrySignatures: 'strict',
        output: {
          comments: { legal: true, annotation: false, jsdoc: false },
          format: 'es',
          codeSplitting: false,
          entryFileNames: '[name].js',
          assetFileNames: '[name][extname]',
        },
      },
    },
  })

  if (watch) {
    // One after another: `onBuilt` may write a file of its own.
    let checking = Promise.resolve()
    const checkNext = (entry) => {
      checking = checking
        .then(async () => {
          // Checks wait until every entry has been built once.
          if (take(entry) && built.size === entryPoints.length) await check()
        })
        .catch(report)
    }
    const watchers = await Promise.all(
      entryPoints.map(async (entry) => {
        const watcher = await build(config(entry))
        // Vite prints a build that failed.
        watcher.on('event', (event) => event.code === 'BUNDLE_END' && checkNext(entry))
        // One that ended before anybody listened.
        checkNext(entry)
        return watcher
      }),
    )
    return () => Promise.all(watchers.map((watcher) => watcher.close()))
  }
  try {
    await Promise.all(entryPoints.map((entry) => build(config(entry))))
    entryPoints.forEach(take)
    await check()
  } catch (err) {
    report(err)
    process.exit(1)
  }
}
