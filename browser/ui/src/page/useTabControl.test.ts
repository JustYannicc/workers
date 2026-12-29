import type { Host } from '@iii-dev/console-ui'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { BrowserSessionInfo } from '../lib/browser'
import { holdWhileSeen, useTabControl } from './useTabControl'

/** As much of React as a hook needs: what one component keeps between renders. */
const react = vi.hoisted(() => {
  type Effect = { deps?: readonly unknown[]; clean?: () => void }
  const kept: unknown[] = []
  let at = 0
  let due: (() => void)[] = []
  const same = (a?: readonly unknown[], b?: readonly unknown[]) =>
    !!a && !!b && a.length === b.length && a.every((value, i) => Object.is(value, b[i]))
  const slot = <T>(first: () => T): T => {
    const i = at++
    if (!(i in kept)) kept[i] = first()
    return kept[i] as T
  }
  return {
    render<T>(hook: () => T): T {
      at = 0
      const out = hook()
      const run = due
      due = []
      for (const effect of run) effect()
      return out
    },
    unmount() {
      for (const one of kept) (one as Effect | null)?.clean?.()
      kept.length = 0
    },
    useRef: <T>(value: T) => slot(() => ({ current: value })),
    useState: <T>(value: T) => {
      const cell = slot(() => ({ value }))
      return [
        cell.value,
        (next: T) => {
          cell.value = next
        },
      ]
    },
    useCallback: <T>(fn: T, deps: readonly unknown[]) => {
      const cell = slot(() => ({ fn, deps }))
      if (!same(cell.deps, deps)) Object.assign(cell, { fn, deps })
      return cell.fn
    },
    useEffect: (run: () => undefined | (() => void), deps?: readonly unknown[]) => {
      const cell = slot<Effect>(() => ({}))
      if (same(cell.deps, deps)) return
      cell.deps = deps
      due.push(() => {
        cell.clean?.()
        cell.clean = run()
      })
    },
  }
})
vi.mock('react', () => react)

let hidden = false
const listeners = new Set<() => void>()
function look(away: boolean) {
  hidden = away
  for (const listener of [...listeners]) listener()
}

beforeEach(() => {
  hidden = false
  listeners.clear()
  vi.useFakeTimers()
  vi.stubGlobal('window', globalThis)
  vi.stubGlobal('document', {
    get hidden() {
      return hidden
    },
    addEventListener: (_: string, listener: () => void) => listeners.add(listener),
    removeEventListener: (_: string, listener: () => void) => listeners.delete(listener),
  })
})
afterEach(() => {
  react.unmount()
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

describe('going on with a hold', () => {
  it('happens while the page can be seen, and once as it goes out of sight', () => {
    const renew = vi.fn()
    const ends = holdWhileSeen(renew)
    vi.advanceTimersByTime(45_000)
    expect(renew).toHaveBeenCalledTimes(3)
    look(true)
    expect(renew).toHaveBeenCalledTimes(4)
    vi.advanceTimersByTime(600_000)
    expect(renew).toHaveBeenCalledTimes(4)
    look(false)
    vi.advanceTimersByTime(20_000)
    expect(renew).toHaveBeenCalledTimes(6)
    ends()
    vi.advanceTimersByTime(600_000)
    expect(renew).toHaveBeenCalledTimes(6)
    expect(listeners.size).toBe(0)
  })
})

describe('the control of one tab', () => {
  const tab = (yours: boolean | null): BrowserSessionInfo => ({
    session_id: 'b1',
    url: 'https://a.test/',
    headless: true,
    created_ms: 0,
    last_used_ms: 0,
    console_entries: 0,
    agent_working: false,
    ...(yours === null ? {} : { hold: { since_ms: 1, until_ms: 2, yours } }),
  })

  it('is renewed by the clock, however often the list hands out a new refresh', async () => {
    const asked: Record<string, unknown>[] = []
    const call = async (_: string, payload: Record<string, unknown>) => {
      asked.push(payload)
      return {}
    }
    const host = { iii: { call } } as unknown as Host
    const refreshed: number[] = []
    for (let n = 0; n < 50; n++) {
      react.render(() => useTabControl(host, tab(true), true, () => refreshed.push(n)))
    }
    expect(asked).toHaveLength(1)
    expect(asked[0]).toMatchObject({ session_id: 'b1', renew: true })
    // It was over: the newest one is asked for the list, once.
    await vi.advanceTimersByTimeAsync(0)
    expect(refreshed).toEqual([49])
    await vi.advanceTimersByTimeAsync(20_000)
    expect(asked).toHaveLength(2)
    look(true)
    await vi.advanceTimersByTimeAsync(600_000)
    expect(asked).toHaveLength(3)
  })

  it('says that a tab went back by itself, and not that the person gave it back', async () => {
    const host = { iii: { call: async () => ({}) } } as unknown as Host
    const render = (yours: boolean | null) =>
      react.render(() => useTabControl(host, tab(yours), true, () => {}))
    render(true)
    render(null)
    expect(render(null).away).toBe(true)
    render(true)
    expect(render(true).away).toBe(false)
    await render(true).giveBack()
    render(null)
    expect(render(null).away).toBe(false)
  })

  it('tells a click why the tab cannot be taken, and not that an agent is at work', async () => {
    const why = new Error('busy: this tab is being closed, or the data of its browser profile')
    const host = { iii: { call: () => Promise.reject(why) } } as unknown as Host
    const { takeByHand } = react.render(() => useTabControl(host, tab(null), true, () => {}))
    await expect(takeByHand()).rejects.toBe(why)
  })
})
