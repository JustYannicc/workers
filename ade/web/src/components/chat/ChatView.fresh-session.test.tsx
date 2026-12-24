// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import type { ChatBackend, ChatStreamOptions } from '@/lib/backend'
import { setChatCapabilitiesForTests } from '@/lib/chat-capabilities'
import { insertIntoComposer } from '@/lib/composer-insert'
import { takeFreshSession } from '@/lib/fresh-session'
import {
  ALL_HARNESS_CAPABILITIES,
  BUILT_IN_HARNESS,
  setHarnessCatalogForTests,
} from '@/lib/harnesses'
import type { Conversation, Message } from '@/types/chat'

/**
 * After `/clear` the next message starts a fresh session, and only that one:
 * typed into the composer the chat really mounts, down to what is sent.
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

function canClear(clear: boolean) {
  setChatCapabilitiesForTests({ harnesses: true, sideChats: true })
  setHarnessCatalogForTests({
    default: 'iii',
    harnesses: [
      {
        ...BUILT_IN_HARNESS,
        capabilities: { ...ALL_HARNESS_CAPABILITIES, clear },
      },
    ],
  })
}

let root: Root
let host: HTMLDivElement
let draft: string | undefined
let said: Message[]

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  // The menu measures the caret and its frame; jsdom does neither.
  Object.defineProperty(Range.prototype, 'getBoundingClientRect', {
    configurable: true,
    value: () => new DOMRect(),
  })
  Element.prototype.scrollIntoView = () => {}
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  )
  draft = undefined
  canClear(true)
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
  takeFreshSession('s-1')
  setChatCapabilitiesForTests(null)
  setHarnessCatalogForTests(null)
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

async function press(label: string) {
  await act(async () =>
    host.querySelector<HTMLElement>(`[aria-label="${label}"]`)?.click(),
  )
  await settle()
}
const lastNotice = () =>
  said.flatMap((m) => (m.role === 'system' ? [m.content] : [])).at(-1)
const banner = () => host.querySelector('[data-fresh-session]')

/** Types `text` and presses the button. */
async function say(text: string) {
  await act(async () => insertIntoComposer(text))
  await settle()
  await press(
    host.querySelector('[aria-label="queue message"]')
      ? 'queue message'
      : 'send message',
  )
}
const editor = () => host.querySelector('[contenteditable="true"]')?.textContent
const working = { status: 'working' as const }
type Queue = NonNullable<ChatBackend['queueMessage']>
const flags = (queue: ReturnType<typeof vi.fn<Queue>>) =>
  queue.mock.calls.map(([text, , options]) => [
    text,
    options?.freshSession === true,
  ])

it('says so above the composer, and only the next message carries it', async () => {
  const queueMessage = vi.fn<Queue>(async () => {})
  await open({ queueMessage }, working)
  expect(banner()).toBeNull()
  await say('/clear')
  expect(queueMessage).not.toHaveBeenCalled()
  expect(banner()?.textContent).toContain('starts a fresh session')
  await say('What now?')
  expect(banner()).toBeNull()
  await say('And then?')
  expect(flags(queueMessage)).toEqual([
    ['What now?', true],
    ['And then?', false],
  ])
})

it('carries it in a quiet chat too', async () => {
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
  await say('/clear')
  await say('What now?')
  expect(sent).toEqual([true])
})

it('one press keeps the session', async () => {
  await open({})
  await say('/clear')
  await press('Keep the current session')
  expect(banner()).toBeNull()
  expect(takeFreshSession('s-1')).toBe(false)
})

// Prevents: a message that came back and is sent again into the old session.
it('a message that was refused starts it when it is sent again', async () => {
  const queueMessage = vi
    .fn<Queue>()
    .mockRejectedValueOnce(new Error('This chat waits for your answer.'))
    .mockResolvedValue(undefined)
  await open({ queueMessage }, working)
  await say('/clear')
  await say('What now?')
  expect(lastNotice()).toContain('This chat waits for your answer.')
  expect(banner()).not.toBeNull()
  await press('queue message')
  expect(flags(queueMessage)).toEqual([
    ['What now?', true],
    ['What now?', true],
  ])
  expect(banner()).toBeNull()
})

// Prevents: a waiting message that Stop gives back, or the person deletes, and
// that is then sent into the old session without a word.
it.each([
  ['Stop', 'stop generating'],
  ['deleting it', 'Remove from queue'],
])('%s gives it to the next message', async (_how, button) => {
  const queueMessage = vi.fn<Queue>(async () => {})
  await open(
    {
      queueMessage,
      removeQueued: vi.fn(async () => true),
      abortRun: vi.fn(async () => {}),
    },
    working,
  )
  await say('/clear')
  await say('What now?')
  expect(banner()).toBeNull()
  await press(button)
  expect(banner()).not.toBeNull()
})

// Prevents: a fresh session used up by the message that was sent before it.
it('a message still on its way does not take it', async () => {
  let upload = () => {}
  mocks.ctx = {
    ...mocks.ctx,
    ensureSession: () =>
      new Promise<void>((resolve) => {
        upload = resolve
      }),
  }
  const queueMessage = vi.fn<Queue>(async () => {})
  await open({ queueMessage }, working)
  await say('Read this.')
  expect(queueMessage).not.toHaveBeenCalled()
  await say('/clear')
  await act(async () => upload())
  await settle()
  expect(flags(queueMessage)).toEqual([['Read this.', false]])
  expect(banner()).not.toBeNull()
})

it('gives the message back when the chat cannot start one any more', async () => {
  const queueMessage = vi.fn<Queue>(async () => {})
  await open({ queueMessage }, working)
  await say('/clear')
  await act(async () => canClear(false))
  await say('What now?')
  expect(queueMessage).not.toHaveBeenCalled()
  expect(editor()).toContain('What now?')
  expect(lastNotice()).toContain('Nothing was sent')
  expect(banner()).toBeNull()
})

it('is never passed on to a harness that cannot', async () => {
  canClear(false)
  const queueMessage = vi.fn<Queue>(async () => {})
  await open({ queueMessage }, working)
  await say('/clear')
  expect(queueMessage).not.toHaveBeenCalled()
  expect(lastNotice()).toBe('Needs a newer harness worker.')
  expect(editor()).toContain('/clear')
})
