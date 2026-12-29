import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { memoryIndexedDb } from './memory-idb'
import { openSavedCopy, type SavedCopy } from './store'

const page = vi.hoisted(() => ({ copy: null as SavedCopy | null, asked: 0 }))
vi.mock('./current', () => ({
  savedCopyToShow: async () => {
    page.asked += 1
    return page.copy
  },
  writeSavedCopy: async (write: (copy: SavedCopy) => Promise<boolean>) =>
    page.copy ? write(page.copy) : false,
}))

import { pageCopyOf, resetPageCopyForTests } from './page'

const NOW = 1_800_000_000_000
/** What is in the browser once every write is through. */
const kept = async (key: string) => {
  await vi.advanceTimersByTimeAsync(1_000)
  resetPageCopyForTests()
  return (await pageCopyOf('cron/page.js').read(key))?.value
}

beforeEach(() => {
  vi.useFakeTimers({ now: NOW })
  resetPageCopyForTests()
  page.asked = 0
  page.copy = openSavedCopy('garden', memoryIndexedDb().factory)
})
afterEach(() => {
  vi.useRealTimers()
})

it('keeps an answer for its own page', async () => {
  pageCopyOf('cron/page.js').write('list', [{ id: 'daily' }], NOW)
  expect(await kept('list')).toEqual([{ id: 'daily' }])
  expect(await pageCopyOf('kanban/page.js').read('list')).toBeNull()
})

it('writes once for many changes, the last one', async () => {
  const write = vi.spyOn(page.copy as SavedCopy, 'writePage')
  const copy = pageCopyOf('cron/page.js')
  for (let n = 0; n < 20; n++) copy.write('list', n, NOW + n)
  expect(await kept('list')).toBe(19)
  expect(write).toHaveBeenCalledOnce()
})

it('writes nothing back once it was refused', async () => {
  const copy = pageCopyOf('cron/page.js')
  copy.write('list', 'two jobs', NOW)
  copy.forget('list')
  expect(await kept('list')).toBeUndefined()
})

it('masks secrets, by their shape and by the name of their field', async () => {
  const token = `ghp_${'a1B2'.repeat(9)}`
  pageCopyOf('cron/page.js').write(
    'list',
    [
      { id: 'daily', note: `runs with ${token}`, count: 3, off: null },
      { id: 'weekly', api_key: 'q8Zr2LmW0xVt7KpY4nBs' },
    ],
    NOW,
  )
  const list = await kept('list')
  expect(JSON.stringify(list)).not.toContain(token)
  expect(JSON.stringify(list)).not.toContain('q8Zr2LmW0xVt7KpY4nBs')
  expect(list).toMatchObject([
    { id: 'daily', count: 3, off: null },
    { id: 'weekly' },
  ])
})

it('asks once whose copy it is for the lists of one page', async () => {
  const copy = pageCopyOf('cron/page.js')
  await Promise.all([copy.read('list'), copy.read('runs')])
  expect(page.asked).toBe(1)
})
