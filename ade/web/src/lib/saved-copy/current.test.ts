// @vitest-environment jsdom

import { beforeEach, expect, it, vi } from 'vitest'
import { memoryIndexedDb } from './memory-idb'

const connection = vi.hoisted(() => ({
  copyId: 'garden' as string | undefined,
}))
const getIiiClient = vi.hoisted(() => vi.fn())
vi.mock('../iii-client', () => ({ getIiiClient }))

import { currentSavedCopy, forgetSavedChats } from './current'
import { setSavedCopyOn } from './setting'

const row = { session_id: 'a' }
let memory = memoryIndexedDb()

beforeEach(() => {
  localStorage.clear()
  memory = memoryIndexedDb()
  vi.stubGlobal('indexedDB', memory.factory)
  connection.copyId = crypto.randomUUID()
  getIiiClient.mockReset().mockResolvedValue({ connection })
})

it('is on by default, and gone once it is turned off', async () => {
  const copy = await currentSavedCopy()
  await copy?.writeList([row], Date.now())
  expect((await copy?.readList())?.value).toEqual([row])

  await setSavedCopyOn(false)
  expect(memory.dump()).toEqual({})
  expect(await currentSavedCopy()).toBeNull()

  await setSavedCopyOn(true)
  const again = await currentSavedCopy()
  expect(await again?.readList()).toBeNull()
  // The first save after that counts, too.
  await again?.writeList([row], Date.now())
  expect((await again?.readList())?.value).toEqual([row])
})

it('keeps nothing when the server does not say which engine it is', async () => {
  connection.copyId = undefined
  expect(await currentSavedCopy()).toBeNull()
})

it('is just not there while nobody can be asked', async () => {
  getIiiClient.mockRejectedValue(new Error('no server'))
  expect(await currentSavedCopy()).toBeNull()
  getIiiClient.mockResolvedValue({})
  expect(await currentSavedCopy()).toBeNull()
  // Would reach the test run as an unhandled rejection.
  forgetSavedChats(['a'])
})
