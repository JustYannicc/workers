// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { getIiiClient } from '@/lib/iii-client'
import { NEW_CHAT_MODEL_FN } from '@/lib/new-chats'
import { loadLastModel, saveLastModel } from '@/lib/storage'
import type { Conversation } from '@/types/chat'
import { type ConversationsApi, useConversations } from './use-conversations'
import {
  resetNewChatStartForTests,
  useNewChatStart,
} from './use-new-chat-start'

vi.mock('@/lib/iii-client', () => ({ getIiiClient: vi.fn() }))

const LAST = 'here::last'
const OPUS = 'claude-code::opus'
const DEFAULT = {
  harness: 'acp-claude',
  model: OPUS,
  options: [
    { id: 'effort', value: 'persistent' },
    { id: 'ultracode', value: true },
  ],
}

let api: ConversationsApi
let root: Root
const call = vi.fn()

function Probe(props: { settings: string }) {
  api = useConversations([LAST, 'here::two'], true, false)
  const chat = api.conversations.find((c) => c.draft)
  useNewChatStart({
    chat:
      chat && chat.seatedBy !== 'picked'
        ? { id: chat.id, projectId: 'prj_1' }
        : null,
    settings: props.settings,
    seat: api.seatNewChat,
  })
  return null
}
const show = async (settings = 'a') => {
  await act(async () => root.render(<Probe settings={settings} />))
  await act(async () => {
    for (let i = 0; i < 4; i++) await new Promise((done) => setTimeout(done, 0))
  })
}
const draft = () => api.conversations.find((c) => c.draft) as Conversation

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  localStorage.clear()
  resetNewChatStartForTests()
  saveLastModel(LAST)
  call.mockReset().mockResolvedValue({ selection: DEFAULT, source: 'global' })
  vi.mocked(getIiiClient).mockResolvedValue({ call } as never)
  root = createRoot(document.createElement('div'))
})
afterEach(async () => {
  await act(async () => root.unmount())
  vi.unstubAllGlobals()
})

it('starts on the default in its harness, and does not make it the last model', async () => {
  await show()
  expect(call).toHaveBeenCalledWith(NEW_CHAT_MODEL_FN, { project_id: 'prj_1' })
  expect(draft()).toMatchObject({
    harness: 'acp-claude',
    model: OPUS,
    thinkingLevel: 'persistent',
    modelOptions: [{ id: 'ultracode', value: true }],
    seatedBy: 'default',
  })
  expect(loadLastModel()).toBe(LAST)
})

it('leaves a chat alone whose model the person chose', async () => {
  await show()
  await act(async () => api.setModel(draft().id, 'here::two'))
  await show('b')
  expect(draft()).toMatchObject({ model: 'here::two', seatedBy: 'picked' })
})

it('goes back to the last model when the default is taken away', async () => {
  await show()
  call.mockResolvedValue({ selection: null, source: null, skipped: [] })
  await show('b')
  expect(draft()).toMatchObject({
    harness: 'iii',
    model: LAST,
    thinkingLevel: 'default',
  })
  expect(draft().modelOptions).toBeUndefined()
})

it('keeps the agent profile’s own effort', async () => {
  await show()
  await act(async () =>
    api.setAgentProfile(draft().id, {
      id: 'p',
      name: 'P',
      reasoningEffort: 'low',
    }),
  )
  await show('b')
  expect(draft()).toMatchObject({ model: OPUS, thinkingLevel: 'low' })
})

it('stays on the last model when the harness does not answer', async () => {
  call.mockRejectedValue(new Error('gone'))
  await show()
  expect(draft()).toMatchObject({ model: LAST })
  expect(draft().seatedBy).toBeUndefined()
})

it('says why a chat starts on the fallback, and goes back to the default on request', async () => {
  const out_of_usage = {
    selection: DEFAULT,
    source: 'global',
    name: 'Opus 5.6',
    using: 'GPT-6 Astra',
    provider: 'Claude Code',
    resets_at_ms: 9,
  }
  call.mockResolvedValue({
    selection: { harness: 'acp-codex', model: 'openai-codex::astra' },
    source: 'fallback',
    out_of_usage,
  })
  await show()
  expect(draft()).toMatchObject({
    harness: 'acp-codex',
    outOfUsage: { using: 'GPT-6 Astra', resetsAt: 9 },
  })
  const { selection } = draft().outOfUsage ?? { selection: DEFAULT }
  await act(async () => api.seatNewChat(draft().id, { selection }, true))
  await show('b')
  expect(draft()).toMatchObject({ model: OPUS, seatedBy: 'picked' })
  expect(draft().outOfUsage).toBeUndefined()
})

it('forgets the fallback once an agent profile brings its own model', async () => {
  call.mockResolvedValue({
    selection: { harness: 'acp-codex', model: 'openai-codex::astra' },
    source: 'fallback',
    out_of_usage: { selection: DEFAULT, using: 'Astra', provider: 'P' },
  })
  await show()
  expect(draft().outOfUsage).toBeDefined()
  await act(async () =>
    api.setAgentProfile(draft().id, { id: 'p', name: 'P', model: LAST }),
  )
  expect(draft()).toMatchObject({ model: LAST })
  expect(draft().outOfUsage).toBeUndefined()
})
