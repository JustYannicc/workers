// @vitest-environment jsdom

import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { beforeEach, describe, expect, it, onTestFinished, vi } from 'vitest'
import { GATE_ANSWERS_MS, resetApprovalModesForTests } from '@/lib/approval-mode'
import { loadApprovalGateDefaults } from '@/lib/backend/approval-gate-config'
import {
  type ApprovalSettings,
  getApprovalSettings,
  setApprovalMode,
} from '@/lib/backend/approval-settings'
import { engineReturned, notConnectedError } from '@/lib/engine-return'
import { modeChanges, useApprovalSettings } from './use-approval-settings'

;(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true

const base: ApprovalSettings = {
  mode: 'manual',
  always_allow: [],
  approved_always: [],
  mode_set_at: 1,
}

vi.mock('@/lib/backend/approval-gate-config', () => ({
  loadApprovalGateDefaults: vi.fn(),
}))
vi.mock('@/lib/backend/approval-settings', async (orig) => ({
  ...(await orig<typeof import('@/lib/backend/approval-settings')>()),
  getApprovalSettings: vi.fn(async () => ({
    settings: base,
    lockedReason: null,
  })),
  // Never settles: the test observes the optimistic state.
  approveAlways: vi.fn(() => new Promise(() => {})),
  setApprovalMode: vi.fn(),
}))

type Hook = ReturnType<typeof useApprovalSettings>

async function mount(gate = true) {
  let hook: Hook | undefined
  function Probe({ gate }: { gate: boolean }) {
    hook = useApprovalSettings('s', gate)
    return null
  }
  const root = createRoot(document.createElement('div'))
  onTestFinished(() => {
    act(() => root.unmount())
  })
  const show = (gate: boolean) =>
    act(async () => root.render(<Probe gate={gate} />))
  await show(gate)
  return Object.assign(() => hook as Hook, { show })
}

beforeEach(() => resetApprovalModesForTests())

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

it('shows a mode changed elsewhere during a break', async () => {
  const get = await mount()
  expect(get().settings.mode).toBe('manual')
  vi.mocked(getApprovalSettings).mockResolvedValueOnce({
    settings: {
      ...base,
      mode: 'auto',
    },
    lockedReason: null,
  })
  await act(async () => engineReturned())
  expect(get().settings.mode).toBe('auto')
})

it.each(['answered', 'still under way'])(
  'keeps a mode chosen during the read on return, its save %s',
  async (save) => {
    const get = await mount()
    const chosen: ApprovalSettings = { ...base, mode: 'full', mode_set_at: 2 }
    let saved = () => {}
    vi.mocked(setApprovalMode).mockReturnValueOnce(
      new Promise((done) => {
        saved = () => done(chosen)
      }),
    )
    let read = () => {}
    vi.mocked(getApprovalSettings).mockReturnValueOnce(
      new Promise((done) => {
        read = () => done({ settings: base, lockedReason: null })
      }),
    )
    await act(async () => engineReturned())
    await act(async () => void get().setMode('full'))
    // The next read knows of it, and of a tool allowed elsewhere.
    vi.mocked(getApprovalSettings).mockResolvedValueOnce({
      settings: {
        ...chosen,
        always_allow: [
          { function_id: 'state::list', granted_at: 1, granted_by: 'user_click' },
        ],
      },
      lockedReason: null,
    })
    for (const step of save === 'answered' ? [saved, read] : [read, saved]) {
      await act(async () => step())
      expect(get().settings.mode).toBe('full')
    }
    expect(get().settings.always_allow).toHaveLength(1)
  },
)

it('does not seed a loaded session again on return', async () => {
  await mount()
  vi.mocked(getApprovalSettings).mockResolvedValueOnce({
    settings: {
      ...base,
      mode_set_at: 0,
      source: 'defaults',
    },
    lockedReason: null,
  })
  await act(async () => engineReturned())
  expect(loadApprovalGateDefaults).not.toHaveBeenCalled()
})

it('claims no mode without a connection, and reads it once that is back', async () => {
  vi.mocked(getApprovalSettings).mockRejectedValueOnce(notConnectedError())
  const get = await mount()
  expect(get().loaded).toBe(false)
  vi.mocked(getApprovalSettings).mockResolvedValueOnce({
    settings: {
      ...base,
      mode: 'auto',
    },
    lockedReason: null,
  })
  await act(async () => engineReturned())
  expect(get().loaded).toBe(true)
  expect(get().settings.mode).toBe('auto')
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
    expect(get().modeError).toContain('This caller may not decide.')

    vi.mocked(setApprovalMode).mockResolvedValueOnce({ ...base, mode: 'auto' })
    await act(async () => get().setMode('auto'))
    expect(get().settings.mode).toBe('auto')
    expect(get().modeError).toBeNull()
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
    expect(get().modeError).toBe('second')
    // The list was narrowed while the chat was open.
    expect(get().lockedReason).toBe('Not in the list.')
    await act(async () => get().dismissModeError())
    expect(get().modeError).toBeNull()
    quiet.mockRestore()
  })

  it('keeps the mode the gate last confirmed when it cannot be asked', async () => {
    const quiet = vi.spyOn(console, 'error').mockImplementation(() => {})
    vi.mocked(getApprovalSettings).mockResolvedValueOnce({
      settings: { ...base, mode: 'full' },
      lockedReason: null,
    })
    const get = await mount()
    vi.mocked(setApprovalMode).mockRejectedValueOnce(new Error('away'))
    vi.mocked(getApprovalSettings).mockRejectedValueOnce(new Error('away'))
    await act(async () => get().setMode('manual'))
    expect(get().settings.mode).toBe('full')
    expect(get().modeError).toBe('away')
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
    expect(get().modeError).toBe('second')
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

  it('keeps the order when the chat is left and opened again meanwhile', async () => {
    // As the gate does it: each change holds once its answer is made.
    let holds = base
    const hold = (mode: ApprovalSettings['mode']) => {
      holds = { ...base, mode }
      return holds
    }
    vi.mocked(getApprovalSettings).mockImplementation(async () => ({
      settings: holds,
      lockedReason: null,
    }))
    vi.mocked(setApprovalMode).mockClear()
    let answer = () => {}
    vi.mocked(setApprovalMode)
      .mockImplementationOnce(
        (_, mode) =>
          new Promise((resolve) => {
            answer = () => resolve(hold(mode))
          }),
      )
      .mockImplementation(async (_, mode) => hold(mode))
    const left = await mount()
    await act(async () => {
      void left().setMode('auto')
      void left().setMode('full')
    })
    const opened = await mount()
    let last: Promise<unknown> = Promise.resolve()
    await act(async () => {
      last = opened().setMode('manual')
    })
    expect(setApprovalMode).toHaveBeenCalledTimes(1)
    await act(async () => {
      answer()
      await last
      // The view that was left reads what holds now.
      await new Promise((resolve) => setTimeout(resolve))
    })
    // Full was given up before its turn came.
    expect(vi.mocked(setApprovalMode).mock.calls).toEqual([
      ['s', 'auto'],
      ['s', 'manual'],
    ])
    expect(holds.mode).toBe('manual')
    expect(opened().settings.mode).toBe('manual')
    expect(left().settings.mode).toBe('manual')
    vi.mocked(setApprovalMode).mockReset()
    vi.mocked(getApprovalSettings).mockImplementation(async () => ({
      settings: base,
      lockedReason: null,
    }))
  })

  it('tells a send when the mode holds, or that it was refused', async () => {
    const quiet = vi.spyOn(console, 'error').mockImplementation(() => {})
    const get = await mount()
    expect(modeChanges('s')).toBeNull()
    vi.mocked(setApprovalMode).mockResolvedValueOnce({ ...base, mode: 'auto' })
    await act(async () => {
      void get().setMode('auto')
      await expect(modeChanges('s')).resolves.toBeUndefined()
    })
    vi.mocked(setApprovalMode).mockRejectedValueOnce(new Error('no'))
    await act(async () => {
      void get().setMode('full')
      await expect(modeChanges('s')).rejects.toThrow('no')
    })
    expect(modeChanges('s')).toBeNull()
    quiet.mockRestore()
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
    expect(get().modeError).toBeNull()
    quiet.mockRestore()
  })
})

describe('a console that may not change the mode', () => {
  it('says why, and seeds no defaults it would be refused', async () => {
    vi.mocked(getApprovalSettings).mockResolvedValueOnce({
      settings: { ...base, mode: 'full', mode_set_at: 0, source: 'defaults' },
      lockedReason: 'Not in the list.',
    })
    vi.mocked(setApprovalMode).mockClear()
    const get = await mount()
    expect(get().settings.mode).toBe('full')
    expect(get().lockedReason).toBe('Not in the list.')
    expect(setApprovalMode).not.toHaveBeenCalled()
  })
})

describe('a message waiting for the first read', () => {
  it('retries a failed read and rejects if the gate still cannot answer', async () => {
    const quiet = vi.spyOn(console, 'error').mockImplementation(() => {})
    let fail = () => {}
    vi.mocked(getApprovalSettings)
      .mockReturnValueOnce(
        new Promise((_, reject) => {
          fail = () => reject(new Error('away'))
        }),
      )
      .mockRejectedValueOnce(new Error('still away'))
    const get = await mount()
    const refused = expect(get().settled()).rejects.toThrow('still away')
    await act(async () => fail())
    await refused
    expect(get().mode).toBeNull()
    let sent: Promise<void> | null = null
    await act(async () => {
      sent = get().settled()
    })
    await expect(sent).resolves.toBeUndefined()
    expect(get().mode).toBe('manual')
    quiet.mockRestore()
  })

  it('ends the wait for a silent gate', async () => {
    vi.useFakeTimers()
    try {
      vi.mocked(getApprovalSettings).mockReturnValueOnce(new Promise(() => {}))
      const get = await mount()
      const refused = expect(get().settled()).rejects.toThrow('does not answer')
      await vi.advanceTimersByTimeAsync(GATE_ANSWERS_MS)
      await refused
    } finally {
      vi.useRealTimers()
    }
  })
})

describe('an engine without the approval gate', () => {
  it('has no mode and nothing to wait for', async () => {
    vi.mocked(getApprovalSettings).mockClear()
    const get = await mount(false)
    expect(getApprovalSettings).not.toHaveBeenCalled()
    expect(get()).toMatchObject({ mode: null, loading: false })
    expect(get().settled()).toBeNull()
  })

  it('has a send that began before the gate was known wait as well', async () => {
    const get = await mount(false)
    const { settled } = get()
    await get.show(true)
    vi.mocked(getApprovalSettings).mockReturnValueOnce(new Promise(() => {}))
    await get.show(false)
    await get.show(true)
    const pending = settled()
    expect(pending).not.toBeNull()
    await get.show(false)
    await expect(pending).resolves.toBeUndefined()
  })

  it('lets a message go that waits when the gate goes away, and names no old mode when it is back', async () => {
    let answer = (_: ApprovalSettings) => {}
    vi.mocked(getApprovalSettings).mockReturnValueOnce(
      new Promise((resolve) => { answer = (settings) => resolve({ settings, lockedReason: null }) }),
    )
    const get = await mount()
    expect(get()).toMatchObject({ mode: null, loading: true })
    const sent = vi.fn()
    void get().settled()?.then(sent)
    await get.show(false)
    expect(sent).toHaveBeenCalledOnce()
    await act(async () => answer({ ...base, mode: 'full' }))
    let back = (_: ApprovalSettings) => {}
    vi.mocked(getApprovalSettings).mockReturnValueOnce(
      new Promise((resolve) => { back = (settings) => resolve({ settings, lockedReason: null }) }),
    )
    await get.show(true)
    expect(get().mode).toBeNull()
    await act(async () => back({ ...base, mode: 'auto' }))
    expect(get().mode).toBe('auto')
  })
})

// Prevents: a page that says it asks while the gate lets calls go ahead.
it('shows what the gate goes by while the defaults cannot be read, and sets them on return', async () => {
  const empty = {
    ...base,
    mode: 'auto' as const,
    mode_set_at: 0,
    source: 'defaults' as const,
  }
  vi.mocked(getApprovalSettings)
    .mockResolvedValueOnce({ settings: empty, lockedReason: null })
    .mockResolvedValueOnce({ settings: empty, lockedReason: null })
    .mockResolvedValueOnce({ settings: empty, lockedReason: null })
  vi.mocked(loadApprovalGateDefaults)
    .mockRejectedValueOnce(notConnectedError())
    .mockResolvedValueOnce({
      defaultMode: 'full',
      allowlist: [],
      functionPolicy: {},
    })
  vi.mocked(setApprovalMode)
    .mockClear()
    .mockResolvedValueOnce({ ...base, mode: 'full' })
  const get = await mount()
  expect(get().loaded).toBe(true)
  expect(get().settings.mode).toBe('auto')
  expect(setApprovalMode).not.toHaveBeenCalled()
  await act(async () => engineReturned())
  expect(get().settings.mode).toBe('full')
})

// Prevents: a page that says Manual while the gate goes by the default it took.
it('reads the mode again when setting the defaults fails', async () => {
  const empty = { ...base, mode_set_at: 0, source: 'defaults' as const }
  vi.mocked(getApprovalSettings)
    .mockResolvedValueOnce({ settings: empty, lockedReason: null })
    .mockResolvedValueOnce({ settings: empty, lockedReason: null })
    .mockResolvedValueOnce({
      settings: { ...base, mode: 'auto', mode_set_at: 2 },
      lockedReason: 'Other console only',
    })
  vi.mocked(loadApprovalGateDefaults).mockResolvedValueOnce({
    defaultMode: 'auto',
    allowlist: [],
    functionPolicy: {},
  })
  vi.mocked(setApprovalMode)
    .mockClear()
    .mockRejectedValueOnce({ code: 'TIMEOUT' })
  const get = await mount()
  expect(get().loaded).toBe(true)
  expect(get().settings.mode).toBe('auto')
  expect(get().lockedReason).toBe('Other console only')
  // Never set a second time: the first may have arrived.
  expect(setApprovalMode).toHaveBeenCalledOnce()
  vi.mocked(setApprovalMode).mockRejectedValueOnce(new Error('refused'))
  vi.mocked(getApprovalSettings).mockRejectedValueOnce(new Error('offline'))
  await act(async () => get().setMode('full'))
  expect(get().settings.mode).toBe('auto')
  expect(get().lockedReason).toBe('Other console only')
})

it('ends loading when somebody picks a mode while the defaults are written', async () => {
  const empty = { ...base, mode_set_at: 0, source: 'defaults' as const }
  vi.mocked(getApprovalSettings)
    .mockResolvedValueOnce({ settings: empty, lockedReason: null })
    .mockResolvedValueOnce({ settings: empty, lockedReason: null })
    .mockResolvedValueOnce({
      settings: { ...base, mode: 'manual', mode_set_at: 2 },
      lockedReason: null,
    })
  vi.mocked(loadApprovalGateDefaults).mockResolvedValueOnce({
    defaultMode: 'auto',
    allowlist: [],
    functionPolicy: {},
  })
  let written = () => {}
  vi.mocked(setApprovalMode)
    .mockReturnValueOnce(
      new Promise((resolve) => {
        written = () => resolve({ ...base, mode: 'auto' })
      }),
    )
    .mockResolvedValueOnce({ ...base, mode: 'manual', mode_set_at: 2 })
  vi.mocked(setApprovalMode).mockClear()
  const get = await mount()
  expect(get().loaded).toBe(false)
  expect(modeChanges('s')).not.toBeNull()
  await act(async () => {
    void get().setMode('full')
    void get().setMode('manual')
  })
  // Both at once, the gate could store the defaults last.
  expect(setApprovalMode).toHaveBeenCalledExactlyOnceWith('s', 'auto')
  expect(get().settings.mode).toBe('manual')
  await act(async () => written())
  expect(vi.mocked(setApprovalMode).mock.calls).toEqual([
    ['s', 'auto'],
    ['s', 'manual'],
  ])
  expect(modeChanges('s')).toBeNull()
  expect(get().loaded).toBe(true)
  expect(get().settings.mode).toBe('manual')
})

it('never seeds stored grants with a zero mode timestamp', async () => {
  vi.mocked(loadApprovalGateDefaults).mockClear()
  vi.mocked(getApprovalSettings).mockResolvedValueOnce({
    settings: { ...base, mode_set_at: 0, source: 'stored' },
    lockedReason: null,
  })
  await mount()
  expect(loadApprovalGateDefaults).not.toHaveBeenCalled()
})

it('keeps the gate answer when the second read says the chat is locked', async () => {
  const empty = { ...base, source: 'defaults' as const, mode_set_at: 0 }
  vi.mocked(getApprovalSettings)
    .mockResolvedValueOnce({ settings: empty, lockedReason: null })
    .mockResolvedValueOnce({
      settings: { ...empty, mode: 'auto' },
      lockedReason: 'Not in the list.',
    })
  vi.mocked(loadApprovalGateDefaults).mockResolvedValueOnce({
    defaultMode: 'full',
    allowlist: ['shell::ls'],
    functionPolicy: {},
  })
  vi.mocked(setApprovalMode).mockClear()
  const get = await mount()
  expect(get().lockedReason).toBe('Not in the list.')
  expect(get().mode).toBe('auto')
  expect(setApprovalMode).not.toHaveBeenCalled()
})

it('does not repeat a defaults write whose answer was lost', async () => {
  const empty = { ...base, source: 'defaults' as const, mode_set_at: 0 }
  const reply = { settings: empty, lockedReason: null }
  vi.mocked(getApprovalSettings)
    .mockResolvedValueOnce(reply)
    .mockResolvedValueOnce(reply)
    .mockResolvedValueOnce(reply)
  vi.mocked(loadApprovalGateDefaults).mockResolvedValueOnce({
    defaultMode: 'auto',
    allowlist: [],
    functionPolicy: {},
  })
  vi.mocked(setApprovalMode).mockClear().mockRejectedValueOnce(new Error('away'))
  const quiet = vi.spyOn(console, 'error').mockImplementation(() => {})
  try {
    await mount()
    await act(async () => engineReturned())
    expect(setApprovalMode).toHaveBeenCalledOnce()
  } finally {
    quiet.mockRestore()
  }
})
