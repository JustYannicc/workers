import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { transform } from 'oxc-transform-react'
import { expect, it } from 'vitest'
import skips from '../../react-compiler-skips.json'

/** What the console's build compiles. Vite resolves traces-ui to its source. */
const TRACES = 'packages/traces-ui/src/'
const src = fileURLToPath(new URL('..', import.meta.url))
const traces = fileURLToPath(new URL(`../../../../${TRACES}`, import.meta.url))

const sourcesIn = (dir: string, prefix: string) =>
  readdirSync(dir, { recursive: true })
    .map((file) => String(file).replaceAll('\\', '/'))
    .filter((file) => /\.tsx?$/.test(file) && !file.endsWith('.d.ts'))
    .filter((file) => !/\.(test|stories)\.tsx?$/.test(file))
    .filter((file) => !/(^|\/)(demo|fixtures|stories|stress)\//.test(file))
    .map((file) => ({ name: prefix + file, path: join(dir, file) }))

/**
 * The React Compiler leaves out a component it cannot prove safe, and the
 * build says nothing: the component still works, but draws again with its
 * parent. `react-compiler-skips.json` counts the reasons in the files that
 * had some when the compiler was turned on. A count can go down, never up,
 * and a file that isn't listed has none.
 */
it('compiles every component that compiled before', async () => {
  const found: Record<string, number> = {}
  const reasons: string[] = []
  const known: Record<string, number> = skips
  const results = await Promise.all(
    [...sourcesIn(src, ''), ...sourcesIn(traces, TRACES)].map(
      async ({ name, path }) => {
        const { errors } = await transform(path, readFileSync(path, 'utf8'), {
          jsx: { runtime: 'automatic', development: false, refresh: false },
          reactCompiler: { reportDiagnostics: true },
        })
        return { name, errors }
      },
    ),
  )
  for (const { name, errors } of results) {
    if (errors.length > 0) found[name] = errors.length
    if (errors.length > (known[name] ?? 0)) {
      reasons.push(
        ...errors.map(
          (error) => `${name}: ${error.codeframe ?? error.message}`,
        ),
      )
    }
  }
  // The JSON reporter abbreviates assertion values, including the code frame.
  expect(reasons, reasons.join('\n')).toEqual([])
  // Fixed one? Lower its count in react-compiler-skips.json.
  expect(found).toEqual(known)
}, 120_000)

/**
 * The compiler knows a hook by its name, `useX`. It takes a method called just
 * `use` for a plain function and calls it once, so the next drawing is a hook
 * short and React stops the page. A plugin's `.use(plugin)` is none.
 */
it('calls no hook that is named just `use`', () => {
  const found = [...sourcesIn(src, ''), ...sourcesIn(traces, TRACES)].filter(
    ({ path }) =>
      /(?<!React)\.use(?:\(\)|\b(?!\())/.test(readFileSync(path, 'utf8')),
  )
  expect(found.map(({ name }) => name)).toEqual([])
})
