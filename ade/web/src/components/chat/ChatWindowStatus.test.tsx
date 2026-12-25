// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { CHAT_LIST_ARRANGEMENT_KEY } from '@/lib/chat-list-arrangement'
import type { Conversation } from '@/types/chat'
import { ChatWindowStatus } from './ChatWindowStatus'

const mocks = vi.hoisted(() => ({
  store: {} as Record<string, unknown>,
  become: vi.fn(),
}))
vi.mock('@/lib/chat-window-target', async (original) => ({
  ...(await original<object>()),
  becomeWindow: mocks.become,
}))
vi.mock('@/lib/conversations-context', () => ({
  useConversationsCtx: () => mocks.store,
}))

const chat = (over: Partial<Conversation> = {}): Conversation => ({
  id: 's_1',
  title: 'Fix the login page',
  model: null,
  messages: [],
  hydrated: true,
  createdAt: 1,
  updatedAt: 1,
  ...over,
})
let host: HTMLElement
let root: Root

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  localStorage.clear()
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

describe("in a chat's own window", () => {
  const store = (over: Record<string, unknown> = {}) => {
    mocks.store = {
      conversations: [chat()],
      conversationRecords: [chat()],
      activeId: 's_1',
      select: vi.fn(),
      missingConversationIds: new Set(),
      ...over,
    }
  }
  const status = async () => {
    await act(async () => root.render(<ChatWindowStatus sessionId="s_1" />))
    return host.querySelector('[data-chat-window-gone]')?.textContent
  }

  it("has the chat's name as its title, also after a rename", async () => {
    store()
    expect(await status()).toBeUndefined()
    expect(document.title).toBe('Fix the login page')
    store({ conversationRecords: [chat({ title: 'Login, done' })] })
    await status()
    expect(document.title).toBe('Login, done')
  })

  it('stays on its chat when a new one is started beside it', async () => {
    store({ activeId: 'console-new' })
    await status()
    expect(mocks.store.select).toHaveBeenCalledWith('s_1')
  })

  it('says that the chat was archived, on the engine or in the list', async () => {
    store({ conversations: [] })
    expect(await status()).toContain('This chat was archived.')
    store()
    localStorage.setItem(
      CHAT_LIST_ARRANGEMENT_KEY,
      JSON.stringify({ archivedChats: ['s_1'] }),
    )
    await act(async () => root.render(null))
    expect(await status()).toContain('This chat was archived.')
  })

  it('says that the chat was deleted, and leads to the main window', async () => {
    store()
    await status()
    store({
      conversations: [],
      conversationRecords: [],
      missingConversationIds: new Set(['s_1']),
    })
    expect(await status()).toContain('This chat was deleted.')

    await act(async () => host.querySelector('button')?.click())
    expect(mocks.become).toHaveBeenCalledWith('#/')
  })

  it('says that there is no chat at an address that never had one', async () => {
    store({
      conversations: [],
      conversationRecords: [],
      missingConversationIds: new Set(['s_1']),
    })
    expect(await status()).toContain('There is no chat at this address.')
  })
})
