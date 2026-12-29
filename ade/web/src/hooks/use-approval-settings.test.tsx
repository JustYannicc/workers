// @vitest-environment jsdom

import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { resetApprovalModesForTests } from '@/lib/approval-mode'
import {
  type ApprovalSettings,
  type ApprovalSettingsRead,
  getApprovalSettings,
  setApprovalMode,
} from '@/lib/backend/approval-settings'
import { useApprovalSettings } from './use-approval-settings'

;(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true

const base: ApprovalSettings = {
  mode: 'manual',
  always_allow: [],
  approved_always: [],
  mode_set_at: 1,
}
const read = (settings: ApprovalSettings): ApprovalSettingsRead => ({
  settings,
  lockedReason: null,
})

vi.mock('@/lib/backend/approval-gate-config', () => ({
  loadApprovalGateDefaults: vi.fn(),
}))
vi.mock('@/lib/backend/approval-settings', async (orig) => ({
  ...(await orig<typeof import('@/lib/backend/approval-settings')>()),
  getApprovalSettings: vi.fn(async () => ({
    settings: base,
    lockedReason: null,
  })),
  setApprovalMode: vi.fn(async () => base),
  // Never settles: the test observes the optimistic state.
  approveAlways: vi.fn(() => new Promise(() => {})),
  onApprovalSettingsChanged: (_: string, onChanged: () => void) => {
    told.add(onChanged)
    return () => told.delete(onChanged)
  },
}))

/** What the gate calls when the settings of an open chat changed. */
const told = new Set<() => void>()

type Hook = ReturnType<typeof useApprovalSettings>

let mounted: Root | undefined
async function mount(gate = true) {
  let hook: Hook | undefined
  function Probe({ gate }: { gate: boolean }) {
    hook = useApprovalSettings('s', gate)
    return null
  }
  const root = createRoot(document.createElement('div'))
  mounted = root
  const show = (gate: boolean) =>
    act(async () => root.render(<Probe gate={gate} />))
  await show(gate)
  return Object.assign(() => hook as Hook, { show })
}

beforeEach(() => resetApprovalModesForTests())
afterEach(async () => {
  await act(async () => mounted?.unmount())
  told.clear()
})

describe('approveAlways optimistic entry', () => {
  it('carries the namespace and dedups on (namespace, function_id)', async () => {
    const get = await mount()
    await act(async () => {
      void get().approveAlways('state::list', 'laptop')
      void get().approveAlways('state::list', 'other')
      void get().approveAlways('state::list', 'laptop')
      void get().approveAlways('state::list')
      void get().approveAlways('state::list')
    })
    expect(
      get().settings.approved_always.map((e) => [e.namespace, e.function_id]),
    ).toEqual([
      ['laptop', 'state::list'],
      ['other', 'state::list'],
      [undefined, 'state::list'],
    ])
    expect(get().settings.approved_always[2]).not.toHaveProperty('namespace')
  })
})

describe('an engine without the approval gate', () => {
  it('has no mode and nothing to wait for', async () => {
    vi.mocked(getApprovalSettings).mockClear()
    const get = await mount(false)
    expect(getApprovalSettings).not.toHaveBeenCalled()
    expect(get()).toMatchObject({ mode: undefined, loading: false })
    expect(get().settled()).toBeNull()
  })

  it('has a send that began before the gate was known wait as well', async () => {
    const get = await mount(false)
    const { settled } = get()
    await get.show(true)
    vi.mocked(getApprovalSettings).mockReturnValueOnce(new Promise(() => {}))
    await get.show(false)
    await get.show(true)
    expect(settled()).not.toBeNull()
  })

  it('lets a message go that waits when the gate goes away, and names no old mode when it is back', async () => {
    let answer = (_: ApprovalSettingsRead) => {}
    vi.mocked(getApprovalSettings).mockReturnValueOnce(
      new Promise((resolve) => (answer = resolve)),
    )
    const get = await mount()
    expect(get()).toMatchObject({ mode: undefined, loading: true })
    const sent = vi.fn()
    void get().settled()?.then(sent)
    await get.show(false)
    expect(sent).toHaveBeenCalledOnce()
    await act(async () => answer(read({ ...base, mode: 'full' })))
    let back = (_: ApprovalSettingsRead) => {}
    vi.mocked(getApprovalSettings).mockReturnValueOnce(
      new Promise((resolve) => (back = resolve)),
    )
    await get.show(true)
    expect(get().mode).toBeUndefined()
    await act(async () => back(read({ ...base, mode: 'auto' })))
    expect(get().mode).toBe('auto')
  })
})

describe('a refused change of the mode', () => {
  it('puts the mode back and says why, until another change is tried', async () => {
    const quiet = vi.spyOn(console, 'error').mockImplementation(() => {})
    const get = await mount()
    vi.mocked(setApprovalMode).mockRejectedValueOnce({
      code: 'approval/not_a_decider',
      message: 'This caller may not decide.',
    })
    await act(async () => get().setMode('full'))
    expect(get().settings.mode).toBe('manual')
    expect(get().modeNotice).toEqual({
      kind: 'refused',
      reason: expect.stringContaining('This caller may not decide.'),
    })

    vi.mocked(setApprovalMode).mockResolvedValueOnce({ ...base, mode: 'auto' })
    await act(async () => get().setMode('auto'))
    expect(get().settings.mode).toBe('auto')
    expect(get().modeNotice).toBeNull()
    quiet.mockRestore()
  })

  it('shows what the gate holds after two quick changes it refused', async () => {
    const quiet = vi.spyOn(console, 'error').mockImplementation(() => {})
    const get = await mount()
    vi.mocked(setApprovalMode)
      .mockRejectedValueOnce(new Error('first'))
      .mockRejectedValueOnce(new Error('second'))
    vi.mocked(getApprovalSettings).mockResolvedValueOnce({
      settings: base,
      lockedReason: 'Not in the list.',
    })
    await act(async () => {
      const first = get().setMode('full')
      await Promise.all([first, get().setMode('auto')])
    })
    expect(get().settings.mode).toBe('manual')
    expect(get().modeNotice).toEqual({ kind: 'refused', reason: 'second' })
    // The list was narrowed while the chat was open.
    expect(get().lockedReason).toBe('Not in the list.')
    await act(async () => get().dismissModeNotice())
    expect(get().modeNotice).toBeNull()
    quiet.mockRestore()
  })

  it('names no mode when the gate cannot be asked which one it holds', async () => {
    const quiet = vi.spyOn(console, 'error').mockImplementation(() => {})
    vi.mocked(getApprovalSettings).mockResolvedValueOnce({
      settings: { ...base, mode: 'full' },
      lockedReason: null,
    })
    const get = await mount()
    vi.mocked(setApprovalMode).mockRejectedValueOnce(new Error('away'))
    vi.mocked(getApprovalSettings).mockRejectedValueOnce(new Error('away'))
    await act(async () => get().setMode('manual'))
    expect(get().mode).toBeUndefined()
    expect(get().modeNotice).toEqual({ kind: 'refused', reason: 'away' })
    quiet.mockRestore()
  })

  it('shows the mode of a slow change when a later one is refused', async () => {
    const quiet = vi.spyOn(console, 'error').mockImplementation(() => {})
    const get = await mount()
    // As the gate does it: what it holds changes when the slow answer comes.
    let holds = base
    let answer = () => {}
    vi.mocked(setApprovalMode)
      .mockImplementationOnce(
        () =>
          new Promise((resolve) => {
            answer = () => {
              holds = { ...base, mode: 'full' }
              resolve(holds)
            }
          }),
      )
      .mockRejectedValueOnce(new Error('second'))
    vi.mocked(getApprovalSettings).mockImplementationOnce(async () => ({
      settings: holds,
      lockedReason: null,
    }))
    let changes: Promise<unknown> = Promise.resolve()
    await act(async () => {
      changes = Promise.all([get().setMode('full'), get().setMode('auto')])
    })
    await act(async () => {
      answer()
      await changes
    })
    expect(get().settings.mode).toBe('full')
    expect(get().modeNotice).toEqual({ kind: 'refused', reason: 'second' })
    quiet.mockRestore()
  })

  it('sends quick changes in the order they were made', async () => {
    const get = await mount()
    vi.mocked(setApprovalMode).mockClear()
    let answer = () => {}
    vi.mocked(setApprovalMode)
      .mockImplementationOnce(
        () =>
          new Promise((resolve) => {
            answer = () => resolve({ ...base, mode: 'full' })
          }),
      )
      .mockResolvedValueOnce(base)
    let changes: Promise<unknown> = Promise.resolve()
    await act(async () => {
      changes = Promise.all([get().setMode('full'), get().setMode('manual')])
    })
    // The picker shows the last pick at once; the gate gets it second.
    expect(get().settings.mode).toBe('manual')
    expect(setApprovalMode).toHaveBeenCalledTimes(1)
    await act(async () => {
      answer()
      await changes
    })
    expect(vi.mocked(setApprovalMode).mock.calls).toEqual([
      ['s', 'full'],
      ['s', 'manual'],
    ])
    expect(get().settings.mode).toBe('manual')
  })

  it('says nothing of a refused change once a later one was made', async () => {
    const quiet = vi.spyOn(console, 'error').mockImplementation(() => {})
    const get = await mount()
    vi.mocked(setApprovalMode)
      .mockRejectedValueOnce(new Error('first'))
      .mockResolvedValueOnce({ ...base, mode: 'auto' })
    await act(async () => {
      const first = get().setMode('full')
      await Promise.all([first, get().setMode('auto')])
    })
    expect(get().settings.mode).toBe('auto')
    expect(get().modeNotice).toBeNull()
    quiet.mockRestore()
  })
})

describe('a console that may not change the mode', () => {
  it('says why, and seeds no defaults it would be refused', async () => {
    vi.mocked(getApprovalSettings).mockResolvedValueOnce({
      settings: { ...base, mode: 'full', mode_set_at: 0 },
      lockedReason: 'Not in the list.',
    })
    vi.mocked(setApprovalMode).mockClear()
    const get = await mount()
    expect(get().settings.mode).toBe('full')
    expect(get().lockedReason).toBe('Not in the list.')
    expect(setApprovalMode).not.toHaveBeenCalled()
  })
})

describe('the mode that shows is the one the gate says', () => {
  const asks = vi.mocked(getApprovalSettings)
  const set = vi.mocked(setApprovalMode)
  const manual = read(base)
  const full = read({ ...base, mode: 'full' })
  const changed = () =>
    act(async () => {
      for (const tell of told) tell()
      await vi.advanceTimersByTimeAsync(0)
    })
  const later = (ms: number) =>
    act(async () => void (await vi.advanceTimersByTimeAsync(ms)))
  beforeEach(() => {
    vi.useFakeTimers()
    vi.spyOn(console, 'error').mockImplementation(() => {})
    asks.mockReset().mockResolvedValue(full)
    set.mockReset()
  })
  afterEach(async () => {
    await act(async () => mounted?.unmount())
    told.clear()
    vi.useRealTimers()
    vi.mocked(console.error).mockRestore()
    asks.mockReset().mockResolvedValue(manual)
    set.mockReset().mockResolvedValue(base)
  })

  it('shows none after a first read that failed, and the right one after the next', async () => {
    asks.mockRejectedValueOnce(new Error('function not found'))
    const get = await mount()
    await later(0)
    expect(get().mode).toBeUndefined()
    await later(1_000)
    expect(get().mode).toBe('full')
    expect(get().modeNotice).toBeNull()
  })

  it('shows none for as long as the gate is away', async () => {
    asks.mockRejectedValue(new Error('function not found'))
    const get = await mount()
    for (let s = 0; s < 60; s += 5) {
      await later(5_000)
      expect(get().mode).toBeUndefined()
    }
    asks.mockResolvedValue(full)
    await later(10_000)
    expect(get().mode).toBe('full')
  })

  it('asks only once more after a change, never on a timer', async () => {
    const get = await mount()
    set.mockResolvedValueOnce(base)
    asks.mockResolvedValue(manual)
    await act(async () => get().setMode('manual'))
    const asked = asks.mock.calls.length
    await changed()
    expect(asks.mock.calls.length).toBe(asked + 1)
    expect(get().modeNotice).toBeNull()
    await later(600_000)
    expect(asks.mock.calls.length).toBe(asked + 1)
  })

  it('shows a mode that was picked in another window', async () => {
    const get = await mount()
    asks.mockResolvedValue(manual)
    await changed()
    expect(get().mode).toBe('manual')
    expect(get().modeNotice).toEqual({ kind: 'late', mode: 'manual' })
  })

  it('shows none while what changed cannot be read', async () => {
    const get = await mount()
    asks.mockRejectedValueOnce(new Error('away'))
    await changed()
    expect(get().mode).toBeUndefined()
    await later(1_000)
    expect(get().mode).toBe('full')
  })

  it('reads again after the first read when it changed meanwhile', async () => {
    let answer: (settings: ApprovalSettingsRead) => void = () => {}
    asks.mockReturnValueOnce(
      new Promise((resolve) => {
        answer = resolve
      }),
    )
    const get = await mount()
    await changed()
    expect(asks.mock.calls.length).toBe(1)
    await act(async () => answer(manual))
    await later(0)
    expect(asks.mock.calls.length).toBe(2)
    expect(get().mode).toBe('full')
  })

  it('hears nothing any more in a chat that is closed', async () => {
    await mount()
    expect(told.size).toBe(1)
    await act(async () => mounted?.unmount())
    expect(told.size).toBe(0)
  })

  it('says why a pick was refused and shows what holds', async () => {
    const get = await mount()
    set.mockRejectedValueOnce(new Error('state is unavailable'))
    await act(async () => get().setMode('manual'))
    await later(0)
    expect(get().mode).toBe('full')
    expect(get().modeNotice).toEqual({
      kind: 'refused',
      reason: 'state is unavailable',
    })
    await act(async () => get().dismissModeNotice())
    expect(get().modeNotice).toBeNull()
  })

  describe('a pick without an answer', () => {
    const noAnswer = { code: 'TIMEOUT', message: 'no answer' }
    async function pickFull() {
      asks.mockResolvedValue(manual)
      const get = await mount()
      set.mockRejectedValueOnce(noAnswer)
      await act(async () => get().setMode('full'))
      await later(0)
      expect(get().mode).toBe('manual')
      expect(get().modeNotice).toEqual({ kind: 'unanswered', asked: 'full' })
      return get
    }

    it('shows the mode as soon as a slow gate has stored it', async () => {
      const get = await pickFull()
      asks.mockResolvedValue(full)
      await changed()
      expect(get().mode).toBe('full')
      expect(get().modeNotice).toEqual({ kind: 'late', mode: 'full' })
    })

    it('keeps its line when something else changed', async () => {
      const get = await pickFull()
      await changed()
      expect(get().modeNotice).toEqual({ kind: 'unanswered', asked: 'full' })
    })

    it('loses its line when the gate was away', async () => {
      const get = await pickFull()
      await get.show(false)
      await get.show(true)
      await later(0)
      expect(get().mode).toBe('manual')
      expect(get().modeNotice).toBeNull()
    })
  })
})
