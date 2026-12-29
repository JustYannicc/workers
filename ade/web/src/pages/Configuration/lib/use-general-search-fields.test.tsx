// @vitest-environment jsdom
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, expect, it, vi } from 'vitest'
import {
  resetChatSettingsForTests,
  seedChatSettingsForTests,
} from '@/hooks/use-chat-settings'
import { setChatCapabilitiesForTests } from '@/lib/chat-capabilities'

vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => ({
    browserId: 'tab',
    call: async () => Promise.reject(new Error('no engine in tests')),
    on: () => () => {},
    observe: () => () => {},
  }),
}))

import { useGeneralSearchFields } from './use-general-search-fields'

afterEach(() => {
  resetChatSettingsForTests()
  setChatCapabilitiesForTests(null)
  vi.unstubAllGlobals()
})

// Settings and the search window both show this list.
it('finds the worktree setting only where it is offered', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  let keys: string[] = []
  function Probe() {
    keys = useGeneralSearchFields(true).map((field) => field.key)
    return null
  }
  const root = createRoot(document.createElement('div'))
  const show = (createWorktrees: boolean, newChats: boolean) =>
    act(async () => {
      setChatCapabilitiesForTests({ chatSettings: true, createWorktrees })
      seedChatSettingsForTests({
        descriptions: { agent_writes: true },
        worktrees: { new_chats: newChats, from_remote: true },
      })
      root.render(<Probe />)
    })
  await show(true, false)
  expect(keys).toContain('worktrees')
  await show(false, false)
  expect(keys).not.toContain('worktrees')
  // On, it has to be found to be turned off.
  await show(false, true)
  expect(keys).toContain('worktrees')
  await act(async () => root.unmount())
})
