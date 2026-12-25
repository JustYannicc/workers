// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import type { ChatBackend, ChatStreamOptions } from '@/lib/backend'
import { chatSendsSettled } from '@/lib/chat-sends'
import { insertIntoComposer } from '@/lib/composer-insert'
import type { Attachment, Conversation } from '@/types/chat'

/**
 * A message counts as under way from the moment the composer is empty until
 * the harness has it or it is back in the draft: a chat that moves to another
 * window waits for exactly that (`lib/chat-sends.ts`).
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

import type { PageCommand, PageCommandsApi } from '@/types/injectable-ui'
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
let draft: { text?: string; attachments?: Attachment[] }

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  draft = {}
  mocks.ctx = {
    conversations: [],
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
    setDraftAttachments: (_id: string, attachments: Attachment[]) => {
      draft.attachments = attachments
    },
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
  vi.unstubAllGlobals()
})

const settle = () =>
  act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 20))
  })

let commands: PageCommand[]
const register: PageCommandsApi['register'] = (rows) => {
  commands.push(...rows)
  return () => {
    commands = commands.filter((command) => !rows.includes(command))
  }
}

async function open(conversation: Conversation, backend: Partial<ChatBackend>) {
  const noop = vi.fn()
  commands = []
  await act(async () =>
    root.render(
      <TooltipProvider>
        <ChatView
          conversation={conversation}
          backend={{ id: 'mock', ...backend } as unknown as ChatBackend}
          modelOptions={[{ id: MODEL, label: 'Astra' }]}
          catalogLoading={false}
          commands={{ register } as PageCommandsApi}
          onUpdateModel={noop}
          onUpdateThinkingLevel={noop}
          onUpdateWorkingDir={noop}
          onAppendMessage={noop}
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
async function send() {
  await act(async () =>
    host
      .querySelector<HTMLElement>(
        '[aria-label="send message"], [aria-label="queue message"]',
      )
      ?.click(),
  )
  await settle()
}
const underWay = async () => !(await chatSendsSettled('s-1', 5))
/** Escape: the button may send by now. */
const stop = async () => {
  await act(async () => {
    for (const command of commands) if (command.id === 'stop') command.run?.()
  })
  await settle()
}

it('is under way until the queue has it', async () => {
  let take = () => {}
  await open(
    { ...chat, status: 'working' },
    { queueMessage: () => new Promise((resolve) => (take = resolve)) },
  )
  expect(await underWay()).toBe(false)
  await write('And the plums')
  await send()
  expect(draft.text).toBe('')
  expect(await underWay()).toBe(true)
  await act(async () => take())
  expect(await underWay()).toBe(false)
})

it('is over once the words are back in the draft', async () => {
  let refuse: (error: Error) => void = () => {}
  await open(
    { ...chat, status: 'working' },
    {
      queueMessage: () =>
        new Promise((_resolve, reject) => {
          refuse = reject
        }),
    },
  )
  await write('And the plums')
  await send()
  let back: string | undefined
  const waited = chatSendsSettled('s-1', 5_000).then(() => {
    back = draft.text
  })
  await act(async () => {
    refuse(new Error('down'))
    await waited
  })
  expect(back).toBe('And the plums')
})

it('is over when the harness has it, not when the turn ends', async () => {
  let options: ChatStreamOptions | undefined
  await open(chat, {
    stream: async function* (_text, _model, opts) {
      options = opts
      await new Promise((resolve) =>
        opts?.signal?.addEventListener('abort', resolve),
      )
      yield* []
    },
  })
  await write('And the plums')
  await send()
  expect(await underWay()).toBe(true)
  await act(async () => options?.onSendAccepted?.())
  expect(await underWay()).toBe(false)
  await stop()
})

it('is still under way after a Stop, until it failed or arrived', async () => {
  let options: ChatStreamOptions | undefined
  await open(chat, {
    stream: async function* (_text, _model, opts) {
      options = opts
      await new Promise((resolve) =>
        opts?.signal?.addEventListener('abort', resolve),
      )
      yield* []
    },
  })
  await write('And the plums')
  await send()
  await stop()
  expect(await underWay()).toBe(true)
  await act(async () => options?.onSendFailed?.(new Error('down')))
  expect(await underWay()).toBe(false)
  expect(draft.text).toBe('And the plums')
})

it('a queued message is under way while Stop takes it back', async () => {
  let removed: (gone: boolean) => void = () => {}
  await open(
    { ...chat, status: 'working' },
    {
      queueMessage: async () => {},
      removeQueued: () =>
        new Promise<boolean>((resolve) => {
          removed = resolve
        }),
      abortRun: async () => {},
    },
  )
  await write('And the plums')
  await send()
  await stop()
  expect(await underWay()).toBe(true)
  await act(async () => removed(true))
  expect(await underWay()).toBe(false)
  expect(draft.text).toBe('And the plums')
})
