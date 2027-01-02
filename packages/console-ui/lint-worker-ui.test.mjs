import assert from 'node:assert/strict'
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'
import { lintWorkerUi } from './lint-worker-ui.mjs'

test('a selected weight still needs a fallback on the type scale', (t) => {
  const root = mkdtempSync(join(tmpdir(), 'worker-style-'))
  t.after(() => rmSync(root, { recursive: true }))
  writeFileSync(
    join(root, 'styles.css'),
    [
      '.title { font-weight: var(--font-weight-medium); }',
      '.selected { font-weight: var(--selected-weight, var(--font-weight-medium)); }',
      '.selected { font-weight: var(--selected-weight, inherit); }',
      '.selected { font-weight: var(--selected-weight, 800); }',
      '.selected { font-weight: var(--selected-weight); }',
      '.title { font-weight: bold; }',
    ].join('\n'),
  )
  const { errors } = lintWorkerUi({ root })
  assert.deepEqual(errors.map((error) => error.line), [4, 5, 6])
})

test('a line drawn as a shadow may fall back to another colour token', (t) => {
  const root = mkdtempSync(join(tmpdir(), 'worker-style-'))
  t.after(() => rmSync(root, { recursive: true }))
  writeFileSync(
    join(root, 'styles.css'),
    [
      '.card { box-shadow: 0 0 0 1px var(--color-card-frame, var(--color-edge)); }',
      '.row { box-shadow: inset 0 1px 0 var(--color-row-line, var(--color-edge)), var(--shadow-raised); }',
      '.card { box-shadow: 0 4px 12px var(--color-card-frame, var(--color-edge)); }',
      '.card { box-shadow: var(--shadow-raised), 0 4px 12px black; }',
    ].join('\n'),
  )
  const { errors } = lintWorkerUi({ root, strict: true })
  assert.deepEqual(errors.map((error) => [error.rule, error.line]), [
    ['shadow', 3],
    ['shadow', 4],
  ])
})
