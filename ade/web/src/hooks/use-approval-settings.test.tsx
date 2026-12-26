// @vitest-environment jsdom

import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { describe, expect, it, vi } from 'vitest'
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

async function mount() {
  let hook: ReturnType<typeof useApprovalSettings> | undefined
  function Probe() {
    hook = useApprovalSettings('s')
    return null
  }
  const root = createRoot(document.createElement('div'))
  await act(async () => root.render(<Probe />))
  return () => hook as ReturnType<typeof useApprovalSettings>
}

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
    const narrowed = { settings: base, lockedReason: 'Not in the list.' }
    // Asked once, for the last of them.
    vi.mocked(getApprovalSettings).mockResolvedValueOnce(narrowed)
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

  it('shows the mode that holds at once, however long the gate takes to say so', async () => {
    const quiet = vi.spyOn(console, 'error').mockImplementation(() => {})
    vi.mocked(getApprovalSettings).mockResolvedValueOnce({
      settings: { ...base, mode: 'full' },
      lockedReason: null,
    })
    const get = await mount()
    vi.mocked(setApprovalMode).mockRejectedValueOnce(new Error('refused'))
    vi.mocked(getApprovalSettings).mockReturnValueOnce(new Promise(() => {}))
    await act(async () => void get().setMode('manual'))
    expect(get().settings.mode).toBe('full')
    expect(get().modeError).toBe('refused')
    quiet.mockRestore()
  })

  it.each([
    ['made', 'TIMEOUT', 'auto', null],
    ['not made', 'TIMEOUT', 'manual', 'no answer'],
    ['made by a gate that is gone', 'invocation_stopped', 'auto', null],
  ] as const)(
    'a change without an answer that was %s',
    async (_, code, held, error) => {
      const quiet = vi.spyOn(console, 'error').mockImplementation(() => {})
      const get = await mount()
      vi.mocked(setApprovalMode).mockRejectedValueOnce({
        code,
        message: 'no answer',
      })
      let answer: (read: ApprovalSettingsRead) => void = () => {}
      vi.mocked(getApprovalSettings).mockReturnValueOnce(
        new Promise((resolve) => {
          answer = resolve
        }),
      )
      await act(async () => void get().setMode('auto'))
      // Nobody knows yet: the mode of before, and no word that it failed.
      expect(get().settings.mode).toBe('manual')
      expect(get().modeError).toBeNull()
      await act(async () =>
        answer({ settings: { ...base, mode: held }, lockedReason: null }),
      )
      expect(get().settings.mode).toBe(held)
      if (error) expect(get().modeError).toContain(error)
      else expect(get().modeError).toBeNull()
      quiet.mockRestore()
    },
  )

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
  it('goes by the newest answer when an older one comes later', async () => {
    const locked = { settings: base, lockedReason: 'Not in the list.' }
    vi.mocked(getApprovalSettings).mockResolvedValueOnce(locked)
    const get = await mount()
    let late: (read: ApprovalSettingsRead) => void = () => {}
    vi.mocked(getApprovalSettings)
      .mockReturnValueOnce(
        new Promise((resolve) => {
          late = resolve
        }),
      )
      .mockResolvedValueOnce({ settings: base, lockedReason: null })
    await act(async () => {
      void get().readAgain()
      await get().readAgain()
    })
    expect(get().lockedReason).toBeNull()
    await act(async () => late(locked))
    expect(get().lockedReason).toBeNull()
  })

  it('may again once the gate says so, without opening the chat anew', async () => {
    vi.mocked(getApprovalSettings).mockResolvedValueOnce({
      settings: base,
      lockedReason: 'Not in the list.',
    })
    const get = await mount()
    expect(get().lockedReason).toBe('Not in the list.')
    // A read that fails changes nothing.
    vi.mocked(getApprovalSettings).mockRejectedValueOnce(new Error('away'))
    await act(async () => get().readAgain())
    expect(get().lockedReason).toBe('Not in the list.')
    vi.mocked(getApprovalSettings).mockResolvedValueOnce({
      settings: { ...base, mode: 'auto' },
      lockedReason: null,
    })
    await act(async () => get().readAgain())
    expect(get().lockedReason).toBeNull()
    expect(get().settings.mode).toBe('auto')
  })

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
