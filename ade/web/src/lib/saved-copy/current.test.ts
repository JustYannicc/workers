// @vitest-environment jsdom

import { beforeEach, expect, it, vi } from 'vitest'
import { memoryIndexedDb } from './memory-idb'

const connection = vi.hoisted(() => ({
  copyId: 'garden' as string | undefined,
}))
vi.mock('../iii-client', () => ({ getIiiClient: async () => ({ connection }) }))

import { currentSavedCopy } from './current'
import { setSavedCopyOn } from './setting'

const row = { session_id: 'a' }
let memory = memoryIndexedDb()

beforeEach(() => {
  localStorage.clear()
  memory = memoryIndexedDb()
  vi.stubGlobal('indexedDB', memory.factory)
  connection.copyId = crypto.randomUUID()
})

it('is on by default, and gone once it is turned off', async () => {
  const copy = await currentSavedCopy()
  await copy?.writeList([row], Date.now())
  expect((await copy?.readList())?.value).toEqual([row])

  await setSavedCopyOn(false)
  expect(memory.dump()).toEqual({})
  expect(await currentSavedCopy()).toBeNull()

  await setSavedCopyOn(true)
  expect(await (await currentSavedCopy())?.readList()).toBeNull()
})

it('keeps nothing when the server does not say which engine it is', async () => {
  connection.copyId = undefined
  expect(await currentSavedCopy()).toBeNull()
})
