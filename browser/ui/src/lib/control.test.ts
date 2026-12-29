import type { ExtensionIii } from '@iii-dev/console-ui'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { clickBrowserAt, listBrowserSessions, takeBrowserScreenshot } from './browser'
import { controlRefusal, holderWord, noteTabs, resetControl, takeTab } from './control'

const tab = { session_id: 'b1', url: 'https://a.test/', headless: true, created_ms: 0, last_used_ms: 0, console_entries: 0 }

/** A worker that lists `sessions`, and what it was asked. */
function worker(sessions: object[]) {
  const asked: { id: string; payload: Record<string, unknown> }[] = []
  const call = vi.fn(async (id: string, payload: Record<string, unknown>) => {
    asked.push({ id, payload })
    if (id === 'browser::sessions::list') return { sessions }
    if (id === 'browser::sessions::hold') return { hold: { since_ms: 1, until_ms: 2, yours: false } }
    return { ok: true }
  })
  return { iii: { call } as unknown as ExtensionIii, asked }
}

describe('control of a tab', () => {
  beforeEach(resetControl)

  it('tells a worker that knows control who clicks, with one word per window', async () => {
    const { iii, asked } = worker([{ ...tab, agent_working: false }])
    await listBrowserSessions(iii)
    await clickBrowserAt(iii, 'b1', 1, 2)
    await takeBrowserScreenshot(iii, 'b1')
    expect(asked.map((a) => a.payload.holder)).toEqual([holderWord(), holderWord(), holderWord()])
  })

  it('keeps its word over a reload, and gives a duplicated window another', () => {
    const stored = new Map<string, string>()
    const heard = new Map<string, () => void>()
    vi.stubGlobal('sessionStorage', {
      getItem: (key: string) => stored.get(key) ?? null,
      setItem: (key: string, value: string) => void stored.set(key, value),
      removeItem: (key: string) => void stored.delete(key),
    })
    vi.stubGlobal('addEventListener', (name: string, listener: () => void) => void heard.set(name, listener))
    try {
      const word = holderWord()
      // Duplicated: the other window starts with a copy of the storage.
      expect([...stored.values()]).toEqual([])
      heard.get('pagehide')?.()
      resetControl()
      expect(holderWord()).toBe(word)
      expect([...stored.values()]).toEqual([])
      resetControl()
      expect(holderWord()).not.toBe(word)
    } finally {
      vi.unstubAllGlobals()
    }
  })

  it('says nothing to an older worker, whose calls stay as they were', async () => {
    const { iii, asked } = worker([tab])
    await listBrowserSessions(iii)
    await clickBrowserAt(iii, 'b1', 1, 2)
    expect(asked[1].payload).toEqual({ session_id: 'b1', action: 'click', x: 1, y: 2 })
  })

  it('knows a tab that stayed with somebody else', async () => {
    const { iii, asked } = worker([])
    expect(await takeTab(iii, 'b1', true)).toEqual({ yours: false, stillRunning: null })
    expect(asked[0].payload).toMatchObject({ seconds: 60, if_idle: true, holder: holderWord() })
  })

  it('tells the refusals the bar explains from errors', () => {
    expect(controlRefusal('busy: an agent is in the middle of a step in this tab.')).toBe('agent')
    expect(controlRefusal('busy: a person has control of this tab, and nobody')).toBe('somebody')
    expect(controlRefusal('busy: this tab is being closed, or the data of its browser')).toBe('closes')
    expect(controlRefusal("unknown key 'F13'")).toBeNull()
    noteTabs([])
  })
})
