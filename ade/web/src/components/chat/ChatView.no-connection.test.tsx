// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import type { ChatBackend } from '@/lib/backend'
import { insertIntoComposer } from '@/lib/composer-insert'
import {
  engineReturned,
  notConnectedError,
  setConnectionGone,
} from '@/lib/engine-return'
import { resetWaitingSendsForTests } from '@/lib/waiting-sends'
import type { Attachment, Conversation, Message } from '@/types/chat'

/** A message sent without a connection: it waits in the queue and goes out on return. */

const mocks = vi.hoisted(() => ({
  ctx: null as Record<string, unknown> | null,
  went: 'no',
  asked: null as Promise<string> | null,
  working: false,
}))
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => ({
    call: async (id: string) =>
      id === 'harness::status' && mocks.working
        ? { status: 'running', turn_id: 't' }
        : null,
  }),
}))
vi.mock('@/lib/chat-went-on', () => ({
  chatWentOn: async () => (await mocks.asked) ?? mocks.went,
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
  MessageList: ({ queue }: { queue?: React.ReactNode }) => (
    <div data-list="">{queue}</div>
  ),
}))

import { ChatView } from './ChatView'
import { testClock } from './test-clock'

const MODEL = 'openai::gpt-6-astra'
const chat: Conversation = {
  id: 's-1',
  title: 'Chat',
  model: MODEL,
  started: true,
  hydrated: true,
  status: 'idle',
  messages: [{ id: 'e_1', role: 'assistant', content: 'Done.', createdAt: 1 }],
  createdAt: 1,
  updatedAt: 2,
}

let root: Root
let host: HTMLDivElement
let draft: { text?: string; attachments?: Attachment[] }
let said: Message[]
const clock = testClock()

beforeEach(() => {
  clock.later(60_000)
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] })
  draft = {}
  said = []
  mocks.went = 'no'
  mocks.asked = null
  mocks.working = false
  mocks.ctx = {
    conversations: [],
    conversationRecords: [],
    connectionState: 'connected',
    harnessStatus: {
      present: true,
      loading: false,
      installing: false,
      error: null,
    },
    getDraftText: () => draft.text,
    setDraftText: (_id: string, text: string) => {
      draft.text = text
    },
    getDraftAttachments: () => draft.attachments,
    saveDraftNow: async () => true,
    setDraftAttachments: (_id: string, attachments: Attachment[]) => {
      draft.attachments = attachments
    },
    settleUnsentMessage: (_id: string, messageId: string) => {
      said = said.filter((m) => m.id !== messageId)
    },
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
  resetWaitingSendsForTests()
  setConnectionGone(false)
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

const settle = () =>
  act(async () => {
    await vi.advanceTimersByTimeAsync(50)
  })
async function open(backend: Partial<ChatBackend>, conversation = chat) {
  const noop = vi.fn()
  await act(async () =>
    root.render(
      <TooltipProvider>
        <ChatView
          conversation={conversation}
          backend={{ id: 'real', ...backend } as unknown as ChatBackend}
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
async function write(text: string) {
  await act(async () => insertIntoComposer(text))
  await settle()
}
async function press(label: string) {
  clock.later(500)
  const button = [...host.querySelectorAll('button')].find(
    (element) =>
      element.getAttribute('aria-label') === label ||
      element.textContent === label,
  )
  if (!button) throw new Error(`no button "${label}"`)
  await act(async () => button.click())
  await settle()
}
async function lose() {
  await act(async () => setConnectionGone(true))
}
async function comeBack() {
  await act(async () => {
    setConnectionGone(false)
    engineReturned()
  })
  await settle()
}
const queue = () => host.querySelector('[data-list]')?.textContent ?? ''
const box = () =>
  host.querySelector('[contenteditable="true"]')?.textContent ?? ''
const answers = () =>
  vi.fn(async function* (_text: string) {
    yield { kind: 'turn-status', phase: 'waiting' } as const
  })

it('waits in the queue, and goes out once the connection is back', async () => {
  const stream = answers()
  await open({ stream } as never)
  await lose()
  await write('And the plums')
  await press('send message')
  expect(stream).not.toHaveBeenCalled()
  expect(box()).toBe('')
  expect(queue()).toContain('And the plums')
  expect(queue()).toContain('Goes out once the connection is back')
  await comeBack()
  expect(stream).toHaveBeenCalledOnce()
  expect(stream.mock.calls[0][0]).toBe('And the plums')
  expect(queue()).not.toContain('Goes out')
  await comeBack()
  expect(stream).toHaveBeenCalledOnce()
})

it('goes into the running turn when the agent works by then', async () => {
  const stream = answers()
  const queueMessage = vi.fn(async (_text: string) => {})
  await open({ stream, queueMessage } as never)
  await lose()
  await write('And the plums')
  await press('send message')
  mocks.working = true
  await comeBack()
  expect(stream).not.toHaveBeenCalled()
  expect(queueMessage).toHaveBeenCalledOnce()
})

it('goes out although its chat is not on screen any more', async () => {
  const stream = answers()
  await open({ stream } as never)
  await lose()
  await write('And the plums')
  await press('send message')
  await act(async () => root.render(null))
  await comeBack()
  expect(stream).toHaveBeenCalledOnce()
})

it('stays where somebody else has written, and goes when the person says so', async () => {
  const stream = answers()
  mocks.went = 'yes'
  await open({ stream } as never)
  await lose()
  await write('And the plums')
  await press('send message')
  await comeBack()
  expect(stream).not.toHaveBeenCalled()
  expect(queue()).toContain('Somebody wrote here since')
  await press('Send')
  expect(stream).toHaveBeenCalledOnce()
})

it('is changed in the message box while it waits, in its place', async () => {
  const stream = answers()
  await open({ stream, removeQueued: vi.fn() } as never)
  await lose()
  await write('And the plums')
  await press('send message')
  await press('Edit')
  expect(box()).toBe('And the plums')
  // What is inserted stands on a line of its own.
  await write('Two of them')
  await press('send message')
  expect(queue()).toMatch(/And the plums\s+Two of them/)
  await comeBack()
  expect(stream.mock.calls.map(([text]) => text)).toEqual([
    expect.stringMatching(/^And the plums\s+Two of them$/),
  ])
})

it('one that never left the page waits, instead of failing', async () => {
  const stream = vi.fn(async function* (_text: string) {
    if (stream.mock.calls.length === 1) {
      setConnectionGone(true)
      yield {
        kind: 'stop-reason',
        reason: 'error',
        message: `harness::send failed — ${notConnectedError().message}`,
        code: 'NOT_CONNECTED',
      } as const
      return
    }
    yield { kind: 'turn-status', phase: 'waiting' } as const
  })
  await open({ stream, hasMessage: async () => false } as never)
  await write('And the plums')
  await press('send message')
  expect(queue()).toContain('And the plums')
  expect(said).toEqual([])
  expect(box()).toBe('')
  await comeBack()
  expect(stream).toHaveBeenCalledTimes(2)
})

it('one written right after the return goes behind the one that waited', async () => {
  let answer: (went: string) => void = () => {}
  const stream = answers()
  await open({ stream } as never)
  await lose()
  await write('And the plums')
  await press('send message')
  mocks.asked = new Promise((resolve) => {
    answer = resolve
  })
  await comeBack()
  await write('And the pears')
  await press('send message')
  expect(stream).not.toHaveBeenCalled()
  await act(async () => answer('no'))
  await settle()
  expect(stream.mock.calls.map(([text]) => text)).toEqual([
    'And the plums',
    'And the pears',
  ])
})

it('goes with the model and effort it was written with', async () => {
  const stream = vi.fn(async function* (
    _text: string,
    _model: string,
    _options: object,
  ) {
    yield { kind: 'turn-status', phase: 'waiting' } as const
  })
  const before = { ...chat, thinkingLevel: 'high' as const }
  await open({ stream } as never, before)
  await lose()
  await write('And the plums')
  await press('send message')
  mocks.went = 'yes'
  await comeBack()
  // Another one is picked while it stays.
  await open({ stream } as never, {
    ...before,
    model: 'openai::gpt-6-luna',
    thinkingLevel: 'low',
  })
  await press('Send')
  expect(stream.mock.calls[0][1]).toBe(MODEL)
  expect(stream.mock.calls[0][2]).toMatchObject({ thinkingLevel: 'high' })
})

// Prevents: a chat back in a mode that asks less than the person has set by then, because
// the message was written before.
it('says nothing of what the agent may do: what the chat has by then counts', async () => {
  const stream = vi.fn(async function* (
    _text: string,
    _model: string,
    _options: object,
  ) {
    yield { kind: 'turn-status', phase: 'waiting' } as const
  })
  await open({ stream } as never)
  await lose()
  await write('And the plums')
  await press('send message')
  await comeBack()
  const said = Object.keys(stream.mock.calls[0][2])
  expect(said).toContain('messageId')
  expect(said.filter((key) => /permission|mode$|yolo/i.test(key))).toEqual([])
})
