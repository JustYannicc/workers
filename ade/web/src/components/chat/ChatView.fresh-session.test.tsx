// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import type { ChatBackend, ChatStreamOptions } from '@/lib/backend'
import { armFreshSession, disarmFreshSession } from '@/lib/fresh-session'
import type { Conversation, Message } from '@/types/chat'

/**
 * After `/clear` the next message starts a fresh session, and only that one:
 * through the composer the chat really mounts.
 */

const mocks = vi.hoisted(() => ({
  ctx: null as Record<string, unknown> | null,
}))
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => ({ call: async () => null }),
}))
vi.mock('@/lib/conversations-context', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  useConversationsCtxOptional: () => mocks.ctx,
}))
vi.mock('./ChatAside', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  ChatAside: () => null,
}))
vi.mock('./MessageList', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  MessageList: () => null,
}))

import { ChatView } from './ChatView'

const MODEL = 'openai::gpt-6-astra'
const chat: Conversation = {
  id: 's-1',
  title: 'Chat',
  model: MODEL,
  started: true,
  hydrated: true,
  status: 'idle',
  messages: [{ id: 'e1', role: 'assistant', content: 'Done.', createdAt: 1 }],
  createdAt: 1,
  updatedAt: 2,
}

let root: Root
let host: HTMLDivElement
let draft: string | undefined
let said: Message[]

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  draft = 'What now?'
  said = []
  mocks.ctx = {
    conversations: [],
    connectionState: 'connected',
    harnessStatus: {
      present: true,
      loading: false,
      installing: false,
      error: null,
    },
    getDraftText: () => draft,
    setDraftText: (_id: string, text: string) => {
      draft = text
    },
    getDraftAttachments: () => undefined,
    setDraftAttachments: () => {},
    settleUnsentMessage: () => {},
    shellAvailable: false,
    worktreeAvailable: false,
    memoryAvailable: false,
    approvalGateAvailable: false,
  }
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})

afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
  disarmFreshSession('s-1')
  vi.unstubAllGlobals()
})

const settle = () =>
  act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 20))
  })

async function open(backend: Partial<ChatBackend>, over = {}) {
  const noop = vi.fn()
  await act(async () =>
    root.render(
      <TooltipProvider>
        <ChatView
          conversation={{ ...chat, ...over }}
          backend={{ id: 'mock', ...backend } as unknown as ChatBackend}
          modelOptions={[{ id: MODEL, label: 'Astra' }]}
          catalogLoading={false}
          onUpdateModel={noop}
          onUpdateThinkingLevel={noop}
          onUpdateWorkingDir={noop}
          onAppendMessage={(_id, message) => said.push(message)}
          onPatchMessage={noop}
          onCompactConversation={noop}
        />
      </TooltipProvider>,
    ),
  )
  await settle()
}

async function press(label: string) {
  await act(async () =>
    host.querySelector<HTMLElement>(`[aria-label="${label}"]`)?.click(),
  )
  await settle()
}
const banner = () => host.querySelector('[data-fresh-session]')

it('says so above the composer, and the next message carries it', async () => {
  const sent: (boolean | undefined)[] = []
  const nothing = async function* () {}
  const stream = (
    _prompt: string,
    _model: string,
    options?: ChatStreamOptions,
  ) => {
    sent.push(options?.freshSession)
    return nothing()
  }
  await open({ stream } as unknown as Partial<ChatBackend>)
  expect(banner()).toBeNull()
  await act(async () => armFreshSession('s-1'))
  expect(banner()?.textContent).toContain('starts a fresh session')
  await press('send message')
  expect(sent).toEqual([true])
  expect(banner()).toBeNull()
})

it('one press keeps the session', async () => {
  await open({})
  await act(async () => armFreshSession('s-1'))
  await press('Keep the current session')
  expect(banner()).toBeNull()
  expect(disarmFreshSession('s-1')).toBe(false)
})

// Prevents: a message that came back and is sent again into the old session.
it('a message that was refused starts it when it is sent again', async () => {
  const queueMessage = vi
    .fn<NonNullable<ChatBackend['queueMessage']>>()
    .mockRejectedValueOnce(new Error('This chat waits for your answer.'))
    .mockResolvedValue(undefined)
  await open({ queueMessage }, { status: 'working' })
  await act(async () => armFreshSession('s-1'))
  await press('queue message')
  expect(said.at(-1)?.content).toContain('This chat waits for your answer.')
  expect(banner()).not.toBeNull()
  await press('queue message')
  expect(queueMessage.mock.calls.map(([, , o]) => o?.freshSession)).toEqual([
    true,
    true,
  ])
  expect(banner()).toBeNull()
})
