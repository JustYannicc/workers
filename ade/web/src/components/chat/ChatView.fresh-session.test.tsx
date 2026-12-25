// @vitest-environment jsdom
import { act, type ComponentProps } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import type { ChatBackend, ChatStreamOptions } from '@/lib/backend'
import { setChatCapabilitiesForTests } from '@/lib/chat-capabilities'
import { insertIntoComposer } from '@/lib/composer-insert'
import {
  resetFreshSessionsForTests,
  takeFreshSession,
} from '@/lib/fresh-session'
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

const engine = vi.hoisted(() => vi.fn(async (): Promise<unknown> => null))
const mocks = vi.hoisted(() => ({
  ctx: null as Record<string, unknown> | null,
}))
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => ({ call: engine }),
}))
vi.mock('@/lib/conversations-context', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  useConversationsCtxOptional: () => mocks.ctx,
}))
const expand = vi.hoisted(() => vi.fn())
vi.mock('@/lib/slash-commands', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  expandSlashInvocations: expand,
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
        capabilities: { ...ALL_HARNESS_CAPABILITIES, clear, goal: true },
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
  expand.mockReset()
  expand.mockResolvedValue([])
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
    saveDraftNow: async () => true,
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
  resetFreshSessionsForTests()
  setChatCapabilitiesForTests(null)
  setHarnessCatalogForTests(null)
  vi.unstubAllGlobals()
})

const settle = () =>
  act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 20))
  })

async function open(
  backend: Partial<ChatBackend>,
  over = {},
  side?: ComponentProps<typeof ChatView>['side'],
) {
  const noop = vi.fn()
  await act(async () =>
    root.render(
      <TooltipProvider>
        <ChatView
          conversation={{ ...chat, ...over }}
          backend={{ id: 'real', ...backend } as unknown as ChatBackend}
          modelOptions={[{ id: MODEL, label: 'Astra' }]}
          catalogLoading={false}
          side={side}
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
  expect(takeFreshSession('s-1')).toBeNull()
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

async function key(name: 'ArrowUp' | 'ArrowDown') {
  await act(async () =>
    host.querySelector('[contenteditable="true"]')?.dispatchEvent(
      new KeyboardEvent('keydown', {
        key: name,
        code: name,
        keyCode: name === 'ArrowUp' ? 38 : 40,
        bubbles: true,
        cancelable: true,
      }),
    ),
  )
  await settle()
}

// Prevents: the fresh session going to a message that was sent before it, only
// because the person looked at it.
it('stays for the next message while older ones are looked at', async () => {
  const queueMessage = vi.fn<Queue>(async () => {})
  await open({ queueMessage, removeQueued: vi.fn(async () => true) }, working)
  await say('Before.')
  await say('/clear')
  await key('ArrowUp')
  expect(editor()).toContain('Before.')
  await key('ArrowDown')
  expect(flags(queueMessage)).toEqual([
    ['Before.', false],
    ['Before.', false],
  ])
  expect(banner()).not.toBeNull()
})

it('goes back out with its own message when that is only looked at', async () => {
  const queueMessage = vi.fn<Queue>(async () => {})
  await open({ queueMessage, removeQueued: vi.fn(async () => true) }, working)
  await say('/clear')
  await say('After.')
  await key('ArrowUp')
  await key('ArrowDown')
  expect(flags(queueMessage)).toEqual([
    ['After.', true],
    ['After.', true],
  ])
  expect(banner()).toBeNull()
})

it('comes back when nobody can tell whether its message left the queue', async () => {
  await open(
    {
      queueMessage: vi.fn<Queue>(async () => {}),
      removeQueued: vi.fn(async () => {
        throw new Error('timed out')
      }),
      listQueued: async () => [],
    },
    working,
  )
  await say('/clear')
  await say('After.')
  await key('ArrowUp')
  expect(editor()).toContain('After.')
  expect(banner()).not.toBeNull()
})

it('is not held by /compact', async () => {
  const sendCompactCommand = vi.fn(() => new Promise<void>(() => {}))
  await open({ sendCompactCommand } as unknown as Partial<ChatBackend>)
  await say('/clear')
  await say('/compact')
  expect(sendCompactCommand).toHaveBeenCalledTimes(1)
  expect(banner()).not.toBeNull()
})

it('comes back when its message is turned away before it goes out', async () => {
  mocks.ctx = {
    ...mocks.ctx,
    ensureSession: async () => {
      throw new Error('no session')
    },
  }
  await open({ queueMessage: vi.fn<Queue>(async () => {}) }, working)
  await say('/clear')
  await say('What now?')
  expect(banner()).not.toBeNull()
  expect(editor()).toContain('What now?')
})

it('comes back when the chat had moved to another harness', async () => {
  const stream = async function* () {
    yield {
      kind: 'stop-reason',
      reason: 'error',
      code: 'harness_mismatch',
      message: 'moved',
    }
  }
  await open({ stream } as unknown as Partial<ChatBackend>)
  await say('/clear')
  await say('What now?')
  expect(banner()).not.toBeNull()
})

// Prevents: "already loaded" said to an agent that never saw the skill.
it('attaches a skill in full that only the old session had', async () => {
  const messages = [
    ...chat.messages,
    {
      id: 'u1',
      role: 'user' as const,
      content: '/skill:review',
      attachments: [
        { id: 'a', name: '/skill:review', size: 1, type: 'text/x-skill' },
      ],
      createdAt: 2,
    },
  ]
  const queueMessage = vi.fn<Queue>(async () => {})
  await open({ queueMessage }, { ...working, messages })
  const loaded = () => expand.mock.calls.at(-1)?.[1]
  await say('/skill:review one')
  expect(loaded()).toEqual(new Set(['review']))
  await say('/clear')
  await say('/skill:review two')
  expect(loaded()).toBeUndefined()
  // Also for the next one, while the line isn't in the chat yet.
  await say('/skill:review three')
  expect(loaded()).toBeUndefined()
})

describe('in a side chat', () => {
  const side = { since: 0, empty: null }
  const inOther = { harness: 'acp-codex' }
  /** The side chat's composer takes no inserts: its draft is what is typed. */
  async function send(text: string, over: Partial<typeof side> & object = {}) {
    draft = text
    const stream = vi.fn(async function* () {})
    await open({ stream } as unknown as Partial<ChatBackend>, inOther, {
      ...side,
      ...over,
    })
    await press('send message')
    return stream
  }
  const harnesses = (clear: boolean) =>
    setHarnessCatalogForTests({
      default: 'iii',
      harnesses: [
        {
          ...BUILT_IN_HARNESS,
          capabilities: { ...ALL_HARNESS_CAPABILITIES, clear: !clear },
        },
        {
          ...BUILT_IN_HARNESS,
          id: 'acp-codex',
          name: 'Codex',
          capabilities: { ...ALL_HARNESS_CAPABILITIES, clear },
        },
      ],
    })

  it('asks the harness it runs on', async () => {
    harnesses(true)
    await send('/clear')
    expect(banner()).not.toBeNull()
  })

  it('names that harness when it cannot', async () => {
    harnesses(false)
    await send('/clear')
    expect(banner()).toBeNull()
    expect(lastNotice()).toContain("Codex can't start a fresh session")
  })

  it('is a command beside a quote too, and both are shown', async () => {
    harnesses(true)
    const quote = { messageId: 'e1', text: 'Done.' }
    const stream = await send('/clear', { quote } as object)
    expect(stream).not.toHaveBeenCalled()
    expect(banner()).not.toBeNull()
    expect(host.textContent).toContain('Done.')
  })
})

/** A goal, in the same chat: what sets one is a message, the rest is not. */
describe('/goal', () => {
  const goal = {
    session_id: 's-1',
    objective: 'All tests pass',
    status: 'active',
    turn: 2,
    max_turns: 25,
    started_at: 1,
  }
  const line = () => host.querySelector('[data-goal]')

  it('goes out as it was written when it sets one', async () => {
    const queueMessage = vi.fn<Queue>(async () => {})
    await open({ queueMessage }, working)
    expect(line()).toBeNull()
    await say('/goal All tests pass')
    expect(queueMessage.mock.calls.map(([text]) => text)).toEqual([
      '/goal All tests pass',
    ])
  })

  it('is shown above the composer, and paused from there', async () => {
    const queueMessage = vi.fn<Queue>(async () => {})
    await open({ queueMessage }, { ...working, sessionMetadata: { goal } })
    expect(line()?.textContent).toContain('Pursuing goal · turn 2 of 25')
    engine.mockClear()
    await press('Pause the goal')
    expect(engine).toHaveBeenCalledWith(
      'harness::send',
      expect.objectContaining({ session_id: 's-1', message: '/goal pause' }),
    )
    // Nothing changed, so the harness tells the chat nothing.
    engine.mockResolvedValueOnce({ goal })
    await say('/goal resume')
    expect(lastNotice()).toMatch(/^Pursuing goal, turn 2 .*: All tests pass$/)
    engine.mockRejectedValueOnce(new Error('the engine is gone'))
    await say('/goal clear')
    expect(lastNotice()).toContain('the engine is gone')
    expect(queueMessage).not.toHaveBeenCalled()
  })

  it('of the chat a fork came from is not shown', async () => {
    const other = { ...goal, session_id: 'other' }
    await open({}, { sessionMetadata: { goal: other } })
    expect(line()).toBeNull()
  })
})
