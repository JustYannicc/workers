// @vitest-environment jsdom

import { beforeEach, expect, it, vi } from 'vitest'

const engine = vi.hoisted(() => ({ id: 'home', override: '' }))
vi.mock('../engine-storage', () => ({ bootEngineId: () => engine.id }))
vi.mock('../iii-client', () => ({ engineWsOverride: () => engine.override }))

import {
  currentSavedCopy,
  forgetSavedChats,
  resetSavedCopyForTests,
  savedCopyMayHaveChanged,
  writeSavedCopy,
} from './current'
import { memoryIndexedDb } from './memory-idb'
import { setSavedCopyOn } from './setting'

const row = { session_id: 'a' }
const other = { session_id: 'b' }
const list = async () =>
  (await (await currentSavedCopy())?.readList())?.value ?? null
let memory = memoryIndexedDb()
let server: () => Promise<Response>
const says =
  (body: unknown, status = 200) =>
  async () =>
    new Response(JSON.stringify(body), { status })

beforeEach(async () => {
  localStorage.clear()
  await setSavedCopyOn(true)
  resetSavedCopyForTests()
  memory = memoryIndexedDb()
  vi.stubGlobal('indexedDB', memory.factory)
  vi.stubGlobal('fetch', () => server())
  engine.id = 'home'
  engine.override = ''
  server = says({ id: 'garden' })
})

it('is on by default, and gone once it is turned off', async () => {
  await writeSavedCopy((copy) => copy.writeList([row], Date.now()))
  expect(await list()).toEqual([row])

  await setSavedCopyOn(false)
  expect(memory.dump()).toEqual({})
  expect(await currentSavedCopy()).toBeNull()

  await setSavedCopyOn(true)
  expect(await list()).toBeNull()
  // The first save after that counts, too.
  await writeSavedCopy((copy) => copy.writeList([row], Date.now()))
  expect(await list()).toEqual([row])
})

it('leaves nothing of a write during which it was turned off', async () => {
  await writeSavedCopy(async (copy) => {
    await setSavedCopyOn(false)
    await copy.writeList([row], Date.now())
  })
  expect(memory.dump()).toEqual({})
})

it('keeps nothing when nobody says which engine it is', async () => {
  for (const answer of [
    says({ id: null }),
    says({}),
    says('not found', 404),
    async () => {
      throw new Error('no server')
    },
  ]) {
    server = answer
    expect(await currentSavedCopy()).toBeNull()
  }
  // The worker is up now.
  server = says({ id: 'garden' })
  expect(await currentSavedCopy()).not.toBeNull()
})

it('is for the engine of this ADE worker alone', async () => {
  engine.id = 'engine-1'
  expect(await currentSavedCopy()).toBeNull()
  resetSavedCopyForTests()
  engine.id = 'home'
  engine.override = 'ws://elsewhere'
  expect(await currentSavedCopy()).toBeNull()
})

it('saves nothing under the old name once another project answers', async () => {
  await writeSavedCopy((copy) => copy.writeList([row], Date.now() - 1))

  server = says({ id: 'kitchen' })
  savedCopyMayHaveChanged()
  await writeSavedCopy((copy) => copy.writeList([row, other], Date.now()))
  expect(await currentSavedCopy()).toBeNull()

  // The first project again, on a new page.
  resetSavedCopyForTests()
  server = says({ id: 'garden' })
  expect(await list()).toEqual([row])
})

it('forgets a deleted chat', async () => {
  await writeSavedCopy((copy) => copy.writeList([row, other], Date.now()))
  forgetSavedChats(['a'])
  await vi.waitFor(async () => expect(await list()).toEqual([other]))
})
