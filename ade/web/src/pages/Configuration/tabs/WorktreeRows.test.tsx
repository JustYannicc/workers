// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import {
  resetChatSettingsForTests,
  seedChatSettingsForTests,
} from '@/hooks/use-chat-settings'
import { setChatCapabilitiesForTests } from '@/lib/chat-capabilities'

const engine = vi.hoisted(() => ({
  set: vi.fn<(patch: unknown) => Promise<unknown>>(),
}))
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => ({
    browserId: 'tab',
    call: async (fn: string, payload?: { patch?: unknown }) => {
      if (fn === 'harness::chat-settings::set')
        return engine.set(payload?.patch)
      throw new Error('no engine in tests')
    },
    on: () => () => {},
    observe: () => () => {},
  }),
}))

const select = vi.hoisted(() => ({
  shown: null as null | {
    value: string
    items: { value: string; label: string }[]
    onValueChange: (value: string) => void
  },
}))
vi.mock('@/components/shadcn/select', () => ({
  Select: (props: NonNullable<typeof select.shown>) => {
    select.shown = props
    return null
  },
  SelectTrigger: () => null,
  SelectValue: () => null,
  SelectContent: () => null,
  SelectItem: () => null,
}))

import { WorktreeRows } from './WorktreeRows'

let root: Root
let host: HTMLDivElement
const seed = (worktrees?: unknown) =>
  seedChatSettingsForTests({
    descriptions: { agent_writes: true },
    ...(worktrees ? { worktrees } : {}),
  })
const toggle = (label: string) =>
  host.querySelector<HTMLElement>(`[role="switch"][aria-label="${label}"]`)
const NEW_CHATS = 'New chats in their own worktree'
const REMOTE = 'Start worktrees from the remote'

beforeEach(async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  setChatCapabilitiesForTests({ chatSettings: true, worktreeSweep: true })
  engine.set.mockReset()
  select.shown = null
  host = document.createElement('div')
  document.body.append(host)
  root = createRoot(host)
  await act(async () =>
    root.render(
      <TooltipProvider>
        <WorktreeRows />
      </TooltipProvider>,
    ),
  )
})
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
  resetChatSettingsForTests()
  setChatCapabilitiesForTests(null)
  vi.unstubAllGlobals()
})

it('shows nothing on a harness without the setting', async () => {
  await act(async () => seed())
  expect(host.textContent).toBe('')
})

it('turns worktrees on, and only then offers the remote', async () => {
  await act(async () => seed({ new_chats: false, from_remote: true }))
  expect(toggle(REMOTE)).toBeNull()
  engine.set.mockResolvedValue({
    settings: { worktrees: { new_chats: true, from_remote: true } },
  })
  await act(async () => toggle(NEW_CHATS)?.click())
  expect(engine.set).toHaveBeenCalledWith({ worktrees: { new_chats: true } })
  expect(toggle(NEW_CHATS)?.getAttribute('aria-checked')).toBe('true')
  expect(toggle(REMOTE)?.getAttribute('aria-checked')).toBe('true')
})

it('goes back and says why when it was not saved', async () => {
  await act(async () => seed({ new_chats: true, from_remote: true }))
  engine.set.mockRejectedValue(new Error('read only'))
  await act(async () => toggle(REMOTE)?.click())
  expect(toggle(REMOTE)?.getAttribute('aria-checked')).toBe('true')
  expect(host.querySelector('[role="alert"]')?.textContent).toBe(
    'Not saved: read only',
  )
})

it('shows what is stored when an earlier change fails after a later one', async () => {
  const stored = { new_chats: false, from_remote: true, tidy_after_days: null }
  setChatCapabilitiesForTests({ chatSettings: true, worktreeSweep: true })
  await act(async () => seed(stored))
  let fail = (_: Error) => {}
  engine.set.mockReturnValueOnce(
    new Promise((_, reject) => {
      fail = reject
    }),
  )
  engine.set.mockResolvedValueOnce({
    settings: { worktrees: { ...stored, tidy_after_days: 30 } },
  })
  await act(async () => select.shown?.onValueChange('7'))
  await act(async () => select.shown?.onValueChange('30'))
  await act(async () => fail(new Error('timed out')))
  expect(select.shown?.value).toBe('30')
})

it('offers the clean-up only where both workers have it, and saves the days', async () => {
  await act(async () => seed({ new_chats: false, from_remote: true }))
  expect(select.shown).toBeNull()
  const seeded = { new_chats: false, from_remote: true, tidy_after_days: 5 }
  setChatCapabilitiesForTests({ chatSettings: true })
  await act(async () => seed(seeded))
  expect(select.shown).toBeNull()
  await act(async () =>
    setChatCapabilitiesForTests({ chatSettings: true, worktreeSweep: true }),
  )
  expect(select.shown?.value).toBe('5')
  expect(select.shown?.items.map((item) => item.label)).toEqual([
    'Never',
    'After 5 days',
    'After 7 days',
    'After 14 days',
    'After 30 days',
    'After 90 days',
  ])
  engine.set.mockImplementation(async (patch) => ({
    settings: {
      worktrees: { ...seeded, ...(patch as { worktrees: object }).worktrees },
    },
  }))
  await act(async () => select.shown?.onValueChange('30'))
  expect(engine.set).toHaveBeenLastCalledWith({
    worktrees: { tidy_after_days: 30 },
  })
  expect(select.shown?.value).toBe('30')
  await act(async () => select.shown?.onValueChange('never'))
  expect(engine.set).toHaveBeenLastCalledWith({
    worktrees: { tidy_after_days: null },
  })
  expect(select.shown?.value).toBe('never')
})
