import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, it } from 'vitest'
import { added, linters } from './check-new.mjs'

const found = (file, rule, times = 1) => Array(times).fill({ file, rule })
const names = (more) =>
  more.map(({ findings: [{ file, rule }], before }) => [file, rule, before])

it('names what there is more of, per file and rule', () => {
  const before = [...found('a.ts', 'x', 2), ...found('b.ts', 'x')]
  expect(added(before, before)).toEqual([])
  expect(added(before, found('a.ts', 'x'))).toEqual([])
  expect(names(added(before, found('a.ts', 'x', 3)))).toEqual([
    ['a.ts', 'x', 2],
  ])
  // One less somewhere else doesn't make up for it.
  expect(names(added(before, found('b.ts', 'x', 2)))).toEqual([
    ['b.ts', 'x', 1],
  ])
  expect(names(added(before, found('a.ts', 'y')))).toEqual([['a.ts', 'y', 0]])
})

it('follows a file that moved', () => {
  const before = found('old.ts', 'x', 2)
  const after = found('new.ts', 'x', 2)
  expect(added(before, after)).toHaveLength(1)
  expect(added(before, after, new Map([['old.ts', 'new.ts']]))).toEqual([])
})

/* Biome calls its JSON report unstable: an update that changes it must not
   turn the check into one that finds nothing. */
it('reads the report of the Biome that is installed', () => {
  const dir = mkdtempSync(join(tmpdir(), 'biome-'))
  try {
    writeFileSync(join(dir, 'a.js'), 'debugger;\n')
    expect(linters.biome(dir)).toMatchObject([
      { file: 'a.js', line: 1, rule: 'lint/suspicious/noDebugger' },
    ])
  } finally {
    rmSync(dir, { recursive: true })
  }
})
