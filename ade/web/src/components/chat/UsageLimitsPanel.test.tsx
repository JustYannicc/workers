// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import {
  resetUsageLimitsForTests,
  useUsageLimits,
} from '@/hooks/use-usage-limits'
import {
  NO_CHAT_CAPABILITIES,
  setChatCapabilitiesForTests,
} from '@/lib/chat-capabilities'
import { getIiiClient } from '@/lib/iii-client'
import { UsageLimitsPanel } from './UsageLimitsPanel'

vi.mock('@/lib/iii-client', () => ({ getIiiClient: vi.fn() }))

const HOUR = 3_600_000
const usage = (used: number, age = 0) => ({
  as_of_ms: Date.now() - age,
  windows: [
    { kind: 'five_hour', used_percent: used, resets_at_ms: Date.now() + HOUR },
  ],
})
const list = () => ({
  harnesses: [
    {
      id: 'codex',
      name: 'Codex',
      runs: ['acp-codex'],
      default: 'main',
      accounts: [
        { id: 'other', name: 'Other', usage: null },
        { id: 'main', name: 'Main', usage: usage(40, HOUR) },
      ],
    },
  ],
})
let fresh: () => Promise<unknown>
const call = vi.fn(async (fn: string) =>
  fn === 'harness::accounts::list' ? list() : fresh(),
)

let limits: ReturnType<typeof useUsageLimits>
function Chat({ on }: { on: string }) {
  limits = useUsageLimits(on)
  if (!limits.shown) return null
  return (
    <UsageLimitsPanel
      limits={limits.shown}
      current={null}
      onClose={limits.close}
    />
  )
}
let host: HTMLElement
let root: Root
const show = (on: string) =>
  act(async () =>
    root.render(
      <TooltipProvider>
        <Chat on={on} />
      </TooltipProvider>,
    ),
  )

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  setChatCapabilitiesForTests({
    ...NO_CHAT_CAPABILITIES,
    loaded: true,
    accounts: true,
  })
  vi.mocked(getIiiClient).mockResolvedValue({ call } as never)
  fresh = async () => ({
    harnesses: [{ id: 'codex', accounts: [{ id: 'main', usage: usage(100) }] }],
  })
  host = document.createElement('div')
  root = createRoot(host)
})
afterEach(async () => {
  await act(async () => root.unmount())
  resetUsageLimitsForTests()
  setChatCapabilitiesForTests(null)
  vi.clearAllMocks()
  vi.unstubAllGlobals()
})

describe('usage limits', () => {
  it('shows the last figures at once, with their age, and then new ones', async () => {
    let arrive = (_: unknown) => {}
    const read = fresh
    fresh = () =>
      new Promise((resolve) => {
        arrive = resolve
      })
    await show('acp-codex')
    expect(host.innerHTML).toBe('')
    await act(async () => limits.open?.())
    const accounts = () =>
      [...host.querySelectorAll('[data-usage-account]')].map(
        (el) => el.textContent ?? '',
      )
    // The chat's own first; one nobody has read is not 0 %.
    expect(accounts()[0]).toMatch(/^Main.*40%.*Read an hour ago\.$/)
    expect(accounts()[1]).toMatch(/^Other.*Unknown/)
    expect(accounts()[1]).not.toContain('%')
    expect(host.textContent).toContain('reading…')
    await act(async () => arrive(await read()))
    expect(accounts()[0]).toContain('100%')
    expect(accounts()[0]).not.toContain('Read')
    expect(host.textContent).not.toContain('reading…')
    expect(call).toHaveBeenCalledWith(
      'harness::accounts::usage::read',
      { harness: 'codex', refresh: true },
      expect.anything(),
    )
    await act(async () => host.querySelector('button')?.click())
    expect(host.innerHTML).toBe('')
  })

  it('keeps the figures of before when a reading fails', async () => {
    fresh = async () => Promise.reject(new Error('timeout'))
    await show('acp-codex')
    await act(async () => limits.open?.())
    expect(host.textContent).toContain('40%')
    expect(host.textContent).toContain('Read an hour ago.')
    expect(host.textContent).not.toContain('reading…')
  })

  it('is not offered for a chat nobody knows the limits of', async () => {
    await show('openai')
    expect(limits.open).toBeNull()
    await show('acp-codex')
    await act(async () => limits.open?.())
    expect(host.textContent).toContain('Codex')
    // Another model or harness: those limits are not this chat's.
    await show('openai')
    expect(host.innerHTML).toBe('')
  })

  it('asks nothing of an engine without it', async () => {
    setChatCapabilitiesForTests({ ...NO_CHAT_CAPABILITIES, loaded: true })
    await show('acp-codex')
    expect(call).not.toHaveBeenCalled()
    expect(limits.open).toBeNull()
  })
})
