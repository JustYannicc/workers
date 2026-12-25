/** The page check's rule about the console's own root (`packages/console-ui/root-rule.mjs`). */
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { lintWorkerUi } from '@iii-dev/console-ui/lint-worker-ui'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'

let root: string

beforeEach(() => {
  root = join(mkdtempSync(join(tmpdir(), 'page-root-')), 'shop', 'ui')
})
afterEach(() => rmSync(join(root, '../..'), { recursive: true }))

function script(code: string, file = 'src/page.tsx') {
  const path = join(root, file)
  mkdirSync(dirname(path), { recursive: true })
  writeFileSync(path, code)
  // Not strict: it fails a build everywhere.
  return lintWorkerUi({ root }).errors.map((finding) => finding.rule)
}

describe("a page that writes on the console's root", () => {
  it.each([
    `document.documentElement.style.setProperty('--color-ink', ink)`,
    `document.documentElement.dataset.theme = 'dark'`,
    `document.body.classList.add('wide')`,
    `document.body.style.background = tint`,
    `document.documentElement.setAttribute('data-theme-id', id)`,
  ])('fails: %s', (code) => {
    expect(script(code)).toEqual(['console-root'])
  })

  it.each([
    `const dark = document.documentElement.dataset.theme === 'dark'`,
    `getComputedStyle(document.documentElement).getPropertyValue('--color-ink')`,
    `document.body.append(menu)`,
    `document.body.style.cursor = 'grabbing'`,
    `row.style.setProperty('--row', '1')`,
  ])('may: %s', (code) => {
    expect(script(code)).toEqual([])
  })
})

it("leaves a page's fixtures alone, which stand on their own", () => {
  const code = `document.documentElement.dataset.theme = 'dark'`
  expect(script(code, 'fixtures/main.tsx')).toEqual([])
})
