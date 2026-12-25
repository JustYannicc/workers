// @vitest-environment jsdom
import { act, useState } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import {
  appendFromView,
  mergeHydratedTranscript,
} from '@/hooks/use-conversations'
import type { ChatBackend } from '@/lib/backend'
import type { ApprovalStreamEvent } from '@/lib/backend/types'
import { applyEntryUpsert } from '@/lib/sessions/entry-mapper'
import type { TranscriptItem } from '@/lib/sessions/types'
import type { Conversation, FunctionCallMessage, Message } from '@/types/chat'

/** A held call is one row, however its entry and its approval arrive. */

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

const entry: TranscriptItem = {
  entry_id: 'e_1',
  message: {
    role: 'assistant',
    content: [
      {
        type: 'function_call',
        id: 'call_1',
        function_id: 'agent_call',
        arguments: {
          function: 'shell::exec',
          description: 'Look at the clock',
          payload: { command: 'date' },
        },
      },
    ],
    stop_reason: 'function_call',
    model: 'm',
    provider: 'p',
    timestamp: 1,
  },
}
const approval: ApprovalStreamEvent = {
  kind: 'fcall-start',
  functionId: 'shell::exec',
  input: { command: 'date' },
  pendingApproval: true,
  functionCallId: 'call_1',
  sessionId: 's-1',
}

let root: Root
let listeners: Array<(event: ApprovalStreamEvent) => void>
let update: (patch: (c: Conversation) => Conversation) => void
let messages: Message[]

function Chat({ views }: { views: number }) {
  const [conversation, setConversation] = useState<Conversation>({
    id: 's-1',
    title: 'Chat',
    model: null,
    hydrated: true,
    started: true,
    status: 'working',
    messages: [],
    createdAt: 1,
    updatedAt: 2,
  })
  update = setConversation
  messages = conversation.messages
  return Array.from({ length: views }, (_, view) => (
    <ChatView
      // biome-ignore lint/suspicious/noArrayIndexKey: views of one chat never reorder
      key={view}
      conversation={conversation}
      backend={
        {
          id: 'real',
          watchApprovals: (_: unknown, on: (typeof listeners)[number]) => {
            listeners.push(on)
            return () => {
              listeners = listeners.filter((listener) => listener !== on)
            }
          },
        } as unknown as ChatBackend
      }
      modelOptions={[]}
      catalogLoading={false}
      onUpdateModel={noop}
      onUpdateThinkingLevel={noop}
      onUpdateWorkingDir={noop}
      onAppendMessage={(_id, message) =>
        setConversation((c) => appendFromView(c, message))
      }
      onPatchMessage={(_id, messageId, patch) =>
        setConversation((c) => ({
          ...c,
          messages: c.messages.map((m) =>
            m.id === messageId ? ({ ...m, ...patch } as Message) : m,
          ),
        }))
      }
      onCompactConversation={noop}
    />
  ))
}
const noop = vi.fn()

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  listeners = []
  mocks.ctx = {
    conversations: [],
    connectionState: 'connected',
    approvalGateAvailable: true,
    harnessStatus: {
      present: true,
      loading: false,
      installing: false,
      error: null,
    },
    getDraftText: () => '',
    setDraftText: noop,
    getDraftAttachments: () => undefined,
    setDraftAttachments: noop,
  }
  root = createRoot(document.body.appendChild(document.createElement('div')))
})
afterEach(async () => {
  await act(async () => root.unmount())
  document.body.innerHTML = ''
  vi.unstubAllGlobals()
})

const show = (views = 1) =>
  act(async () =>
    root.render(
      <TooltipProvider>
        <Chat views={views} />
      </TooltipProvider>,
    ),
  )
const arrive = () =>
  update((c) => ({
    ...c,
    messages: applyEntryUpsert(c.messages, entry, {
      sessionId: 's-1',
      working: true,
    }),
  }))
const ask = (event = approval) => {
  for (const listener of listeners) listener(event)
}
const rows = () =>
  messages.map((m) => {
    const { id, pendingApproval, running } = m as FunctionCallMessage
    return [id === 'e_1:0' ? 'entry' : 'local', !!pendingApproval, !!running]
  })
const held = [['entry', true, false]]

describe('a held call', () => {
  it.each([
    ['the entry, then the approval', [arrive, ask]],
    ['the approval, then the entry', [ask, arrive]],
  ])('is one row when they come at once: %s', async (_, steps) => {
    await show()
    expect(listeners).toHaveLength(1)
    await act(async () => {
      for (const step of steps) step()
    })
    expect(rows()).toEqual(held)
  })

  it.each([
    ['the entry, then the approval', [arrive, ask]],
    ['the approval, then the entry', [ask, arrive]],
  ])('is one row when they come apart: %s', async (_, steps) => {
    await show()
    for (const step of steps) await act(async () => step())
    expect(rows()).toEqual(held)
  })

  it('is one row in a chat that two views show', async () => {
    await show(2)
    await act(async () => ask())
    expect(rows()).toEqual([['local', true, false]])
    await act(async () => arrive())
    expect(rows()).toEqual(held)
  })

  it('does not wait again when its result is there', async () => {
    await show()
    await act(async () => {
      arrive()
      update((c) => ({
        ...c,
        messages: applyEntryUpsert(c.messages, {
          entry_id: 'e_2',
          message: {
            role: 'function_result',
            function_call_id: 'call_1',
            function_id: 'shell::exec',
            content: [],
            details: null,
            is_error: false,
            timestamp: 2,
          },
        }),
      }))
      ask()
    })
    expect(rows()).toEqual([['entry', false, false]])
  })

  it('can wait in a chat that only reads, which takes no new row', async () => {
    await show()
    await act(async () => {
      update((c) => ({ ...c, sessionMetadata: { read_only: true } }))
      ask()
    })
    expect(rows()).toEqual([])
    await act(async () => {
      arrive()
      ask()
    })
    expect(rows()).toEqual(held)
  })

  it('has a row of its own when a sub-agent made it', async () => {
    await show()
    await act(async () => {
      arrive()
      ask({ ...approval, functionCallId: 'call_2', sessionId: 's-child' })
    })
    expect(rows()).toEqual([
      ['entry', false, true],
      ['local', true, false],
    ])
  })

  it('still waits after a read of the transcript', async () => {
    await show()
    for (const step of [arrive, ask]) await act(async () => step())
    const page = applyEntryUpsert([], entry, {
      sessionId: 's-1',
      working: true,
    })
    const opts = { sessionId: 's-1', working: true }
    messages = mergeHydratedTranscript(page, messages, [], opts)
    expect(rows()).toEqual(held)
  })

  it('is one row when a read of the transcript brings the entry', () => {
    const page = applyEntryUpsert([], entry, {
      sessionId: 's-1',
      working: true,
    })
    const { kind: _, ...held } = approval
    const local: Message = {
      ...held,
      id: 'u1',
      role: 'function-call',
      createdAt: 1,
    }
    messages = mergeHydratedTranscript(page, [local], [], {
      sessionId: 's-1',
      working: true,
    })
    expect(rows()).toEqual([['entry', true, false]])
  })
})
