// @vitest-environment jsdom
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { expect, it } from 'vitest'
import { BUILT_IN_STYLES } from '../style/styles'
import { partKinds } from './kinds'
import { listedParts } from './listed'
import { madeKinds } from './part-kind'

const SRC = resolve('src')
const read = (path: string) => readFileSync(path, 'utf8')

/** The file an import names, if it is one of the page's own. */
function fileOf(from: string, name: string): string | undefined {
  const path = name.startsWith('@/')
    ? join(SRC, name.slice(2))
    : name.startsWith('.')
      ? resolve(dirname(from), name)
      : undefined
  return ['', '.ts', '.tsx', '/index.ts', '/index.tsx']
    .map((end) => `${path}${end}`)
    .find((file) => /\.tsx?$/.test(file) && existsSync(file))
}

/** All a file loads, with what that loads. */
function reaches(start: string): Set<string> {
  const seen = new Set([start])
  for (const file of seen)
    for (const [, name] of read(file).matchAll(
      /(?:from|import)\s*\(?\s*'([^']+)'/g,
    )) {
      const next = fileOf(file, name)
      if (next) seen.add(next)
    }
  return seen
}

/** Every file that makes a part, whether or not something loads it. */
const makers = readdirSync(SRC, { recursive: true, encoding: 'utf8' })
  .filter((file) => /(?<!\.test)\.tsx?$/.test(file))
  .map((file) => join(SRC, file))
  .filter((file) => /createPartKind(<[^(]*>)?\(\{/.test(read(file)))

it('lists every part once, and each one is made', () => {
  const ids = listedParts.map(({ id }) => id)
  expect(new Set(ids).size).toBe(ids.length)
  for (const { id, name } of listedParts) {
    expect(id).toMatch(/^console-[a-z-]+$/)
    expect(name).toMatch(/^[A-Z]/)
  }
  expect(partKinds.map(({ entry }) => entry)).toEqual(ids)
})

// A merge can drop the line of a part without a clash, in the list, in
// `kinds.ts` or in both.
it('misses no part that is made', () => {
  const ids = listedParts.map(({ id }) => id).sort()
  expect([...madeKinds.keys()].sort()).toEqual(ids)
  const written = makers.flatMap(
    (file) => read(file).match(/(?<=')console-[a-z-]+(?=')/g) ?? [],
  )
  expect([...new Set(written)].sort()).toEqual(ids)
})

it('has a place on the page that draws each part', () => {
  const page = reaches(join(SRC, 'main.tsx'))
  for (const { id, place } of listedParts) {
    const file = join(SRC, place)
    expect(page.has(file), `${place} is on the page`).toBe(true)
    const maker = makers.find((one) => read(one).includes(`'${id}'`))
    expect(maker, `a file makes ${id}`).toBeDefined()
    expect(reaches(file).has(maker ?? ''), `${place} draws ${id}`).toBe(true)
  }
})

it("names only looks of the console's own in a style", () => {
  for (const { title, parts = {} } of BUILT_IN_STYLES)
    for (const [id, look] of Object.entries(parts)) {
      const kind = partKinds.find(({ entry }) => entry === id)
      const keys = kind?.view().offers.map(({ key }) => key)
      expect(look, title).toMatch(/^ade:/)
      expect(keys, `${title}: ${id}`).toContain(look)
    }
})
