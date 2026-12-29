// @vitest-environment jsdom

import { useWorkerLive, type WorkerLive } from '@iii-dev/console-ui/hooks'
import { Activity, act, StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { ExtensionIii, PageCopy } from '@/types/injectable-ui'

;(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true

const START = Date.parse('2026-01-05T09:00:00Z')
const HOUR = 60 * 60 * 1000

/** This browser's copy, which outlives the tab. */
function browserCopy(saved: Record<string, string> = {}) {
  const values = new Map(Object.entries(saved))
  const gone = new Set<() => void>()
  return {
    values,
    /** Another engine is connected, or the person turned it off. */
    end: () => act(async () => gone.forEach((listener) => void listener())),
    onGone: (listener: () => void) => {
      gone.add(listener)
      return () => gone.delete(listener)
    },
    read: async (key: string) =>
      values.has(key)
        ? { value: values.get(key), savedAt: START - HOUR }
        : null,
    write: (key: string, value: unknown) => {
      values.set(key, String(value))
    },
    forget: (key: string) => {
      values.delete(key)
    },
  }
}

type Asked = {
  resolve: (value: string) => void
  reject: (err: unknown) => void
}
const closing: Array<() => void> = []

/** One tab: an engine client, and pages that open and close on it. */
function tab() {
  const iii = {
    browserId: 'console-1',
    on: () => () => {},
    observe: () => () => {},
  } as unknown as ExtensionIii

  async function open(
    remember: readonly unknown[] | null = ['orders::list'],
    { strict = false, keep }: { strict?: boolean; keep?: PageCopy } = {},
  ) {
    const asked: Asked[] = []
    const seen: WorkerLive<string>[] = []
    const fetch = () =>
      new Promise<string>((resolve, reject) => asked.push({ resolve, reject }))
    function Page({ remember }: { remember?: readonly unknown[] }) {
      const live = useWorkerLive<string>({
        iii,
        sources: ['orders::on-changed'],
        handlerId: 'iii::orders-ui::events',
        fetch,
        remember: remember as never,
        keep,
      })
      seen.push(live)
      return null
    }
    const root = createRoot(document.createElement('div'))
    let mode: 'visible' | 'hidden' = 'visible'
    let shownKey = remember ?? undefined
    const render = (key?: readonly unknown[]) => {
      shownKey = key
      const page = (
        <Activity mode={mode}>
          <Page remember={key} />
        </Activity>
      )
      root.render(strict ? <StrictMode>{page}</StrictMode> : page)
    }
    let closed = false
    const close = () => {
      if (!closed) act(() => root.unmount())
      closed = true
    }
    closing.push(close)
    const page = {
      seen,
      asked,
      close,
      get now() {
        return seen[seen.length - 1] as WorkerLive<string>
      },
      async ask(key?: readonly unknown[]) {
        await act(async () => render(key))
      },
      /** Hidden, React keeps the page's state and stops its effects. */
      async turn(next: 'visible' | 'hidden') {
        mode = next
        await act(async () => render(shownKey))
      },
      async refresh() {
        await act(async () => page.now.refresh())
      },
      async answer(value: string, read = asked.length - 1) {
        await act(async () => asked[read]?.resolve(value))
      },
      async fail(err: unknown, read = asked.length - 1) {
        await act(async () => asked[read]?.reject(err))
      },
    }
    await act(async () => render(remember ?? undefined))
    return page
  }
  return { open }
}

beforeEach(() => {
  vi.useFakeTimers({ now: START })
})
afterEach(() => {
  for (const close of closing.splice(0)) close()
  vi.useRealTimers()
})

describe('useWorkerLive with keep', () => {
  const key = JSON.stringify(['orders::list'])
  const open = (keep: PageCopy, remember?: readonly unknown[] | null) =>
    tab().open(remember, { keep })

  it('shows what the browser kept after a reload, dated and not fresh, then the answer', async () => {
    const keep = browserCopy()
    const before = await open(keep)
    await before.answer('two orders')
    expect(keep.values.get(key)).toBe('two orders')

    const after = await open(keep)
    expect(after.now).toMatchObject({
      data: 'two orders',
      fresh: false,
      readAt: START - HOUR,
    })
    await after.answer('three orders')
    expect(after.now).toMatchObject({ data: 'three orders', fresh: true })
    expect(keep.values.get(key)).toBe('three orders')
  })

  it('never puts the copy over an answer that was quicker', async () => {
    let give = () => {}
    const keep = {
      ...browserCopy(),
      read: () =>
        new Promise<{ value: unknown; savedAt: number }>((resolve) => {
          give = () => resolve({ value: 'old orders', savedAt: START - HOUR })
        }),
    }
    const page = await open(keep)
    await page.answer('new orders')
    await act(async () => give())
    expect(page.now).toMatchObject({ data: 'new orders', fresh: true })
  })

  it('drops the copy, and what is shown of it, when the read is refused', async () => {
    const keep = browserCopy({ [key]: 'two orders' })
    const page = await open(keep)
    expect(page.now.data).toBe('two orders')
    await page.fail({ code: 'forbidden', message: 'not yours' })
    expect(page.now.data).toBeNull()
    expect(keep.values.size).toBe(0)
  })

  it('shows no copy that arrives after the read was refused', async () => {
    let give = () => {}
    const keep = {
      ...browserCopy(),
      read: () =>
        new Promise<{ value: unknown; savedAt: number }>((resolve) => {
          give = () => resolve({ value: 'old orders', savedAt: START - HOUR })
        }),
    }
    const page = await open(keep)
    await page.fail({ code: 'forbidden', message: 'not yours' })
    await act(async () => give())
    expect(page.now.data).toBeNull()
    page.close()
    expect((await open(browserCopy())).now.data).toBeNull()
  })

  it('hides the copy when it may be another engine\u2019s, and nothing else', async () => {
    const keep = browserCopy({ [key]: 'two orders' })
    const page = await open(keep)
    expect(page.now.data).toBe('two orders')
    await keep.end()
    expect(page.now.data).toBeNull()
    await page.answer('three orders')
    await keep.end()
    expect(page.now).toMatchObject({ data: 'three orders', fresh: true })
  })

  it('does not bring the copy back after a refusal, or when it ended out of sight', async () => {
    const keep = browserCopy({ [key]: 'two orders' })
    const page = await open(keep)
    await page.fail({ code: 'forbidden', message: 'not yours' })
    // As if the deletion were still on its way.
    keep.values.set(key, 'two orders')
    await page.turn('hidden')
    await page.turn('visible')
    expect(page.now.data).toBeNull()

    const other = browserCopy({ [key]: 'two orders' })
    const second = await open(other)
    expect(second.now.data).toBe('two orders')
    await second.turn('hidden')
    other.values.clear()
    await second.turn('visible')
    expect(second.now.data).toBeNull()
  })

  it('writes and deletes only what is newer than another pane was told', async () => {
    const keep = browserCopy()
    const one = tab()
    const first = await one.open(undefined, { keep })
    const second = await one.open(undefined, { keep })
    await second.answer('new orders')
    await first.answer('old orders')
    expect(keep.values.get(key)).toBe('new orders')

    await first.refresh()
    await second.refresh()
    await second.answer('newest orders')
    await first.fail({ code: 'forbidden', message: 'not yours' })
    expect(keep.values.get(key)).toBe('newest orders')
  })

  it('leaves the copy on screen when nobody answers', async () => {
    const keep = browserCopy({ [key]: 'two orders' })
    const page = await open(keep)
    await page.fail({ code: 'TIMEOUT', message: 'too slow' })
    expect(page.now).toMatchObject({ data: 'two orders', fresh: false })
    expect(keep.values.size).toBe(1)
  })

  it('keeps nothing for a read that is not to be remembered', async () => {
    const keep = browserCopy()
    const page = await open(keep, null)
    await page.answer('two orders')
    expect(keep.values.size).toBe(0)
  })
})

describe('useWorkerLive with remember', () => {
  it('shows the last answer on the first render of the next visit, dated and not fresh, then the new one', async () => {
    const { open } = tab()
    const first = await open()
    expect(first.now).toMatchObject({ data: null, fresh: false, readAt: null })
    await first.answer('two orders')
    expect(first.now).toMatchObject({
      data: 'two orders',
      fresh: true,
      readAt: START,
      loading: false,
    })
    first.close()

    vi.advanceTimersByTime(5 * 60_000)
    const second = await open()
    expect(second.seen[0]).toMatchObject({
      data: 'two orders',
      fresh: false,
      readAt: START,
      loading: true,
      error: null,
    })
    await second.answer('three orders')
    expect(second.now).toMatchObject({
      data: 'three orders',
      fresh: true,
      readAt: START + 5 * 60_000,
      loading: false,
    })
  })

  it('never shows one read, input or engine client the answer of another', async () => {
    const { open } = tab()
    const first = await open(['orders::list', { shop: 'north' }])
    await first.answer('north orders')
    first.close()

    expect(
      (await open(['orders::list', { shop: 'south' }])).now.data,
    ).toBeNull()
    expect(
      (await open(['returns::list', { shop: 'north' }])).now.data,
    ).toBeNull()
    expect(
      (await tab().open(['orders::list', { shop: 'north' }])).now.data,
    ).toBeNull()
  })

  it('reads again when the key changes, and never shows the old key’s data under the new one', async () => {
    const { open } = tab()
    const page = await open(['orders::list', 'north'])
    await page.answer('north orders')
    const before = page.seen.length
    await page.ask(['orders::list', 'south'])
    expect(page.asked).toHaveLength(2)
    for (const live of page.seen.slice(before))
      expect(live).toMatchObject({ data: null, fresh: false, loading: true })
    await page.answer('south orders')
    expect(page.now).toMatchObject({ data: 'south orders', fresh: true })

    await page.ask(['orders::list', 'north'])
    expect(page.now).toMatchObject({ data: 'north orders', fresh: false })
  })

  it('files a slow answer under the key it was asked for', async () => {
    const { open } = tab()
    const page = await open(['orders::list', 'north'])
    await page.ask(['orders::list', 'south'])
    await page.answer('south orders', 1)
    await page.answer('north orders', 0)
    expect(page.now.data).toBe('south orders')
    page.close()
    expect((await open(['orders::list', 'north'])).now.data).toBe(
      'north orders',
    )
    expect((await open(['orders::list', 'south'])).now.data).toBe(
      'south orders',
    )
  })

  it.each([
    ['a refusal', { code: 'FORBIDDEN', message: 'not allowed' }],
    ['a failure it cannot place', new Error('boom')],
    [
      'a handler that failed',
      { code: 'invocation_failed', message: 'handler error: denied' },
    ],
  ])('%s clears the data, now and on the next visit', async (_, refusal) => {
    const { open } = tab()
    const first = await open()
    await first.answer('two orders')
    first.close()

    const second = await open()
    expect(second.now.data).toBe('two orders')
    await second.fail(refusal)
    expect(second.now).toMatchObject({ data: null, fresh: false, readAt: null })
    expect(second.now.error).not.toBeNull()
    // A later timeout does not bring back what the refusal cleared.
    await second.refresh()
    await second.fail({ code: 'TIMEOUT', message: 'late' })
    expect(second.now.data).toBeNull()
    second.close()
    expect((await open()).now.data).toBeNull()
  })

  it('clears this visit’s own answer when a later read is refused', async () => {
    const { open } = tab()
    const page = await open()
    await page.answer('two orders')
    await page.refresh()
    await page.fail({ code: 'FORBIDDEN', message: 'not allowed' })
    expect(page.now).toMatchObject({ data: null, fresh: false })
  })

  it.each([
    'TIMEOUT',
    'channel_send_failed',
    'function_not_found',
    'invocation_stopped',
    'invocation_error',
  ])(
    'keeps the old data with its age when no answer came (%s)',
    async (code) => {
      const { open } = tab()
      const first = await open()
      await first.answer('two orders')
      first.close()
      vi.advanceTimersByTime(60_000)
      const second = await open()
      await second.fail({ code, message: 'nobody there' })
      expect(second.now).toMatchObject({
        data: 'two orders',
        fresh: false,
        readAt: START,
        loading: false,
      })
      expect(second.now.error).toContain('nobody there')
      second.close()
      expect((await open()).now.data).toBe('two orders')
    },
  )

  it('does not let a slow answer of an earlier visit replace a newer one', async () => {
    const { open } = tab()
    const first = await open()
    first.close()
    const second = await open()
    await second.answer('new')
    await first.answer('old')
    expect(second.now.data).toBe('new')
    second.close()
    expect((await open()).now.data).toBe('new')
  })

  it('does not let a slow answer bring back what a newer refusal cleared', async () => {
    const { open } = tab()
    const first = await open()
    first.close()
    const second = await open()
    await second.fail({ code: 'FORBIDDEN', message: 'not allowed' })
    await first.answer('old')
    second.close()
    expect((await open()).now.data).toBeNull()
  })

  it('shows data from before a write only as not fresh', async () => {
    const { open } = tab()
    const first = await open()
    await first.answer('before the write')
    await first.refresh()
    first.close() // the read that would have seen the write never answered
    const second = await open()
    expect(second.now).toMatchObject({
      data: 'before the write',
      fresh: false,
      loading: true,
    })
    await second.answer('after the write')
    expect(second.now).toMatchObject({ data: 'after the write', fresh: true })
  })

  it('keeps this page’s own answer fresh when a later read reaches nobody', async () => {
    const { open } = tab()
    const page = await open()
    await act(async () => page.asked[0].resolve('one'))
    await act(async () => page.now.refresh())
    await act(async () => page.asked[1].reject({ code: 'TIMEOUT' }))
    expect(page.now).toMatchObject({ data: 'one', fresh: true, loading: false })
    expect(page.now.error).not.toBeNull()
  })

  it('clears what was refused, also when a newer read has begun and reaches nobody', async () => {
    const { open } = tab()
    const page = await open()
    await act(async () => page.asked[0].resolve('one'))
    await act(async () => page.now.refresh())
    await act(async () => page.now.refresh())
    await act(async () => page.asked[1].reject({ code: 'FORBIDDEN' }))
    expect(page.now).toMatchObject({ data: null, fresh: false })
    await act(async () => page.asked[2].reject({ code: 'TIMEOUT' }))
    expect(page.now).toMatchObject({ data: null, fresh: false })
  })

  it('clears a changed key’s last answer when its first read is refused late', async () => {
    const { open } = tab()
    const earlier = await open(['b'])
    await earlier.answer('kept')
    earlier.close()
    const page = await open(['a'])
    await page.answer('one')
    await page.ask(['b'])
    expect(page.now).toMatchObject({ data: 'kept', fresh: false })
    await page.refresh()
    await page.fail({ code: 'FORBIDDEN' }, 1)
    expect(page.now).toMatchObject({ data: null, fresh: false })
    await page.fail({ code: 'TIMEOUT' }, 2)
    expect(page.now).toMatchObject({ data: null, loading: false })
  })

  it('does not hear a late refusal of a key it no longer asks for', async () => {
    const { open } = tab()
    const page = await open(['a'])
    await page.ask(undefined)
    await page.answer('without a key')
    await page.fail({ code: 'FORBIDDEN' }, 0)
    expect(page.now).toMatchObject({
      data: 'without a key',
      loading: false,
      error: null,
    })
  })

  it('does not bring back what was refused while another key was shown', async () => {
    const { open } = tab()
    const page = await open(['a'])
    await page.answer('one')
    await page.refresh()
    await page.ask(['b'])
    await page.fail({ code: 'FORBIDDEN' }, 1)
    await page.ask(['a'])
    expect(page.now).toMatchObject({ data: null, fresh: false })
  })

  it('shows a key’s newest answer on going back to it, not as fresh', async () => {
    const { open } = tab()
    const page = await open(['a'])
    await page.answer('one')
    await page.refresh()
    await page.ask(['b'])
    await page.answer('two', 1)
    await page.ask(['a'])
    expect(page.now).toMatchObject({ data: 'two', fresh: false })
  })

  it('lets a newer answer stand when an older read is refused after it', async () => {
    const { open } = tab()
    const page = await open()
    await act(async () => page.now.refresh())
    await act(async () => page.asked[1].resolve('two'))
    await act(async () => page.asked[0].reject({ code: 'FORBIDDEN' }))
    expect(page.now).toMatchObject({ data: 'two', fresh: true, error: null })
  })

  it('does not bring back, when shown again, what was refused while it was hidden', async () => {
    const { open } = tab()
    const earlier = await open()
    await earlier.answer('two orders')
    earlier.close()
    const page = await open()
    expect(page.now.data).toBe('two orders')
    await page.answer('two orders')
    await page.turn('hidden')

    const other = await open()
    await other.fail({ code: 'FORBIDDEN' })
    const renders = page.seen.length
    await page.turn('visible')
    expect(page.now).toMatchObject({ data: null, fresh: false, readAt: null })
    await page.fail({ code: 'TIMEOUT' })
    expect(page.now).toMatchObject({ data: null, fresh: false })
    expect(page.seen.length).toBeGreaterThan(renders)
  })

  it('shows an answer that came while it was hidden as not fresh, and reads again', async () => {
    const { open } = tab()
    const page = await open()
    await page.turn('hidden')
    await page.answer('two orders')
    vi.advanceTimersByTime(5 * 60_000)
    const reads = page.asked.length
    await page.turn('visible')
    expect(page.now).toMatchObject({
      data: 'two orders',
      fresh: false,
      readAt: START,
      loading: true,
    })
    expect(page.asked.length).toBe(reads + 1)
    await page.answer('three orders')
    expect(page.now).toMatchObject({ data: 'three orders', fresh: true })
  })

  it('without remember, shown again it is fresh only once it was read again', async () => {
    const { open } = tab()
    const page = await open(null)
    await page.answer('two orders')
    expect(page.now.fresh).toBe(true)
    await page.turn('hidden')
    await page.turn('visible')
    expect(page.now).toMatchObject({ data: 'two orders', fresh: false })
    await page.fail({ code: 'TIMEOUT' })
    expect(page.now).toMatchObject({ data: 'two orders', fresh: false })
    await page.refresh()
    await page.answer('three orders')
    expect(page.now).toMatchObject({ data: 'three orders', fresh: true })
  })

  it('works under StrictMode’s double mount', async () => {
    const { open } = tab()
    const first = await open(['orders::list'], { strict: true })
    await first.answer('two orders')
    expect(first.now).toMatchObject({ data: 'two orders', fresh: true })
    first.close()
    const second = await open(['orders::list'], { strict: true })
    expect(second.now).toMatchObject({ data: 'two orders', fresh: false })
    await second.answer('three orders')
    expect(second.now).toMatchObject({ data: 'three orders', fresh: true })
    second.close()
    vi.advanceTimersByTime(HOUR)
    expect(vi.getTimerCount()).toBe(0)
  })

  it('lets two open panes of one page each show their own answer', async () => {
    const { open } = tab()
    const left = await open()
    const right = await open()
    await right.answer('newer')
    await left.answer('older')
    expect(left.now).toMatchObject({ data: 'older', fresh: true })
    expect(right.now).toMatchObject({ data: 'newer', fresh: true })
    left.close()
    expect(vi.getTimerCount()).toBe(0) // the other pane is still open
    right.close()
    expect((await open()).now.data).toBe('newer')
  })

  it('forgets an hour after the last page closed and leaves no timer', async () => {
    const { open } = tab()
    const first = await open()
    await first.answer('two orders')
    first.close()
    vi.advanceTimersByTime(HOUR - 1)
    const second = await open()
    expect(second.now.data).toBe('two orders')
    vi.advanceTimersByTime(3 * HOUR) // open, so nothing expires
    second.close()
    vi.advanceTimersByTime(HOUR)
    expect(vi.getTimerCount()).toBe(0)
    // An answer that comes after that is not kept either.
    await second.answer('too late')
    expect((await open()).now.data).toBeNull()
  })

  it('forgets after a night asleep, when the timer did not run', async () => {
    const { open } = tab()
    const first = await open()
    await first.answer('two orders')
    first.close()
    vi.setSystemTime(START + 8 * HOUR)
    expect((await open()).now.data).toBeNull()
  })

  it('keeps at most 200 answers, the most recent ones', async () => {
    const { open } = tab()
    const page = await open(['order', 0])
    await page.answer('order 0')
    for (let n = 1; n <= 200; n++) {
      await page.ask(['order', n])
      await page.answer(`order ${n}`)
    }
    page.close()
    expect((await open(['order', 0])).now.data).toBeNull()
    expect((await open(['order', 1])).now.data).toBe('order 1')
    expect((await open(['order', 200])).now.data).toBe('order 200')
  })
})

describe('useWorkerLive without remember', () => {
  it('starts empty on every visit', async () => {
    const { open } = tab()
    const first = await open(null)
    await first.answer('two orders')
    expect(first.now).toMatchObject({ data: 'two orders', fresh: true })
    first.close()
    expect(vi.getTimerCount()).toBe(0)
    expect((await open(null)).seen[0]).toMatchObject({
      data: null,
      fresh: false,
      readAt: null,
      loading: true,
    })
  })

  it('keeps its data through any failed re-read, as before', async () => {
    const { open } = tab()
    const page = await open(null)
    await page.answer('two orders')
    await page.refresh()
    await page.fail({ code: 'FORBIDDEN', message: 'not allowed' })
    expect(page.now).toMatchObject({
      data: 'two orders',
      error: 'FORBIDDEN: not allowed',
      loading: false,
    })
  })
})
