import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { memoryIndexedDb } from './memory-idb'
import { openSavedCopy, type SavedCopy } from './store'

const page = vi.hoisted(() => ({
  copy: null as SavedCopy | null,
  asked: 0,
  isInDoubt: false,
  isOn: true,
  gone: new Set<() => void>(),
}))
vi.mock('./setting', () => ({
  isSavedCopyOn: () => page.isOn,
  onSavedCopyOff: () => () => {},
}))
vi.mock('./current', () => ({
  savedCopyToShow: async () => {
    page.asked += 1
    return page.copy
  },
  isSavedCopyInDoubt: () => page.isInDoubt,
  onSavedCopyInDoubt: (listener: () => void) => {
    page.gone.add(listener)
    return () => page.gone.delete(listener)
  },
  writeSavedCopy: async (write: (copy: SavedCopy) => Promise<boolean>) =>
    page.copy ? write(page.copy) : false,
}))

vi.mock('./mask', async (original) => {
  const mask = await original<typeof import('./mask')>()
  return { ...mask, maskedOrNothing: vi.fn(mask.maskedOrNothing) }
})

import { pageCopyOf, resetPageCopyForTests } from './page'

const NOW = 1_800_000_000_000
/** Hashes on their way: they take real time. */
const hashing = new Set<Promise<ArrayBuffer>>()
const { subtle } = globalThis.crypto
/** Everything that was begun is through. */
const done = async () => {
  while (hashing.size > 0) await Promise.all(hashing)
  await new Promise((resolve) => setImmediate(resolve))
}
/** What is in the browser once every write is through. */
const kept = async (key: string) => {
  await vi.advanceTimersByTimeAsync(1_000)
  await done()
  resetPageCopyForTests()
  return (await pageCopyOf('cron/page.js').read(key))?.value
}

beforeEach(() => {
  vi.useFakeTimers({
    now: NOW,
    toFake: ['Date', 'setTimeout', 'clearTimeout'],
  })
  const digest = subtle.digest.bind(subtle)
  vi.spyOn(subtle, 'digest').mockImplementation((...given) => {
    const hash = digest(...given)
    hashing.add(hash)
    void hash.finally(() => hashing.delete(hash))
    return hash
  })
  resetPageCopyForTests()
  page.asked = 0
  page.isInDoubt = false
  page.isOn = true
  page.copy = openSavedCopy('garden', memoryIndexedDb().factory)
})
afterEach(() => {
  vi.restoreAllMocks()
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
  copy.forget('list', NOW)
  expect(await kept('list')).toBeUndefined()
})

it('keeps what another tab was told later, whichever of them writes last', async () => {
  const [here, there] = [pageCopyOf('cron/page.js'), pageCopyOf('cron/page.js')]
  // Written here, refused there by a later read, and only then saved here.
  here.write('list', 'two jobs', NOW)
  await vi.advanceTimersByTimeAsync(1)
  there.forget('list', NOW + 1)
  // Before anything was ever saved in this browser.
  await done()
  expect(await kept('list')).toBeUndefined()
  // A read that began before the refusal ends after it.
  here.write('list', 'two jobs', NOW - 5)
  expect(await kept('list')).toBeUndefined()
  // Allowed again.
  here.write('list', 'three jobs', NOW + 2)
  expect(await kept('list')).toBe('three jobs')
  // An old refusal doesn't take it away.
  there.forget('list', NOW + 1)
  expect(await kept('list')).toBe('three jobs')
})

it('saves at least once a second while changes never stop', async () => {
  const copy = pageCopyOf('cron/page.js')
  const write = vi.spyOn(page.copy as SavedCopy, 'writePage')
  for (let n = 0; n < 30; n++) {
    copy.write('list', n, NOW + n)
    await vi.advanceTimersByTimeAsync(100)
  }
  await kept('list')
  expect(write.mock.calls.length).toBeGreaterThanOrEqual(3)
})

it('gives nothing once the copy may be another engine\u2019s, or is off', async () => {
  const copy = pageCopyOf('cron/page.js')
  copy.write('list', 'two jobs', NOW)
  expect(await kept('list')).toBe('two jobs')
  const read = copy.read('list')
  page.isInDoubt = true
  expect(await read).toBeNull()
  page.isInDoubt = false
  page.isOn = false
  expect(await copy.read('list')).toBeNull()
  const gone = vi.fn()
  copy.onGone(gone)
  for (const listener of page.gone) listener()
  expect(gone).toHaveBeenCalledOnce()
})

it('keeps nothing that would come back as something else', async () => {
  const copy = pageCopyOf('cron/page.js')
  for (const value of [new Map([['a', 1]]), [new Date(NOW)], () => 1]) {
    copy.write('list', value, NOW)
    expect(await kept('list')).toBeUndefined()
  }
})

it('starts anew with another version of the script', async () => {
  pageCopyOf('cron/page.js@1').write('list', ['daily'], NOW)
  await kept('list')
  expect(await pageCopyOf('cron/page.js@2').read('list')).toBeNull()
  expect((await pageCopyOf('cron/page.js@1').read('list'))?.value).toEqual([
    'daily',
  ])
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

it('keeps no short secret in a field that is named after one', async () => {
  const copy = pageCopyOf('cron/page.js')
  copy.write('text', [{ id: 'door', pin: '4711', code: '123456' }], NOW)
  expect(await kept('text')).toEqual([
    { id: 'door', pin: '[masked]', code: '[masked]' },
  ])
  for (const field of [{ pin: 4711 }, { code: 123456 }, { accessToken: 7 }]) {
    copy.write('number', [{ id: 'door', ...field }], NOW)
    expect(await kept('number')).toBeUndefined()
  }
  // Counts and statuses are none.
  const usage = { total_tokens: 4711, exit_code: 1234, code: 404 }
  copy.write('usage', usage, NOW)
  expect(await kept('usage')).toEqual(usage)
})

it('keeps nothing of a list whose names are secrets', async () => {
  const key = `sk-${'a1B2'.repeat(12)}`
  pageCopyOf('cron/page.js').write('list', { [key]: { used: 3 } }, NOW)
  expect(await kept('list')).toBeUndefined()
})

it('takes a field called __proto__ for a field', async () => {
  const list = JSON.parse('{"__proto__": {"id": "daily"}}')
  pageCopyOf('cron/page.js').write('list', list, NOW)
  const saved = await kept('list')
  expect(Object.getPrototypeOf(saved)).toBe(Object.prototype)
  expect(JSON.stringify(saved)).toBe(JSON.stringify(list))
})

it('does not even search a list that is too long', async () => {
  const write = vi.spyOn(page.copy as SavedCopy, 'writePage')
  const copy = pageCopyOf('cron/page.js')
  copy.write('list', 'short', NOW - 1)
  expect(await kept('list')).toBe('short')
  write.mockClear()
  const { maskedOrNothing } = await import('./mask')
  vi.mocked(maskedOrNothing).mockClear()
  copy.write('list', 'x '.repeat(5_000_000), NOW)
  expect(await kept('list')).toBeUndefined()
  expect(maskedOrNothing).not.toHaveBeenCalled()
  expect(write).not.toHaveBeenCalled()
})

it('stores nothing of what an answer depends on, only its hash', async () => {
  const read = vi.spyOn(page.copy as SavedCopy, 'writePage')
  pageCopyOf('cron/page.js').write('["list","my search"]', 1, NOW)
  expect(await kept('["list","my search"]')).toBe(1)
  expect(read.mock.calls[0]?.[0]).toMatch(/^[0-9a-f]{64}$/)
})

it('keeps nothing where the browser makes no hash', async () => {
  vi.stubGlobal('crypto', {})
  pageCopyOf('cron/page.js').write('list', 1, NOW)
  expect(await kept('list')).toBeUndefined()
  vi.unstubAllGlobals()
})

it('asks once whose copy it is for the lists of one page', async () => {
  const copy = pageCopyOf('cron/page.js')
  await Promise.all([copy.read('list'), copy.read('runs')])
  expect(page.asked).toBe(1)
})
