// @vitest-environment jsdom
import { act, type ComponentProps } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import type { ApprovalStreamEvent, ChatBackend } from '@/lib/backend/types'
import type { Conversation, FunctionCallMessage } from '@/types/chat'
import type { PageCommand, PageCommandsApi } from '@/types/injectable-ui'

/** What a held call brings from the gate reaches the row that shows it. */

const mocks = vi.hoisted(() => ({
  ctx: null as Record<string, unknown> | null,
  list: '',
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
  MessageList: () => (
    // biome-ignore lint/security/noDangerouslySetInnerHtml: this file's own markup.
    <div dangerouslySetInnerHTML={{ __html: mocks.list }} />
  ),
}))

import { ChatView } from './ChatView'

let root: Root
beforeEach(() => {
  mocks.list = ''
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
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
    setDraftText: vi.fn(),
    getDraftAttachments: () => undefined,
    setDraftAttachments: vi.fn(),
  }
  root = createRoot(document.body.appendChild(document.createElement('div')))
})
afterEach(async () => {
  await act(async () => root.unmount())
  document.body.innerHTML = ''
  vi.unstubAllGlobals()
})

const noop = vi.fn()
const held: ApprovalStreamEvent = {
  kind: 'fcall-start',
  functionId: 'mail::send',
  input: {},
  pendingApproval: true,
  functionCallId: 'fc-1',
  sessionId: 's-1',
  needsHuman: 'It goes to a customer',
  described: { summary: 'send to all', account: 'Acme' },
  answerAt: { name: 'Desk', href: 'https://desk.example.com/' },
}
const brought = {
  needsHuman: held.needsHuman,
  described: held.described,
  answerAt: held.answerAt,
}
const row: FunctionCallMessage = {
  id: 'row-1',
  role: 'function-call',
  functionId: 'mail::send',
  input: {},
  running: true,
  functionCallId: 'fc-1',
  createdAt: 1,
}

async function show(
  backend: ChatBackend,
  messages: FunctionCallMessage[],
  props: Partial<ComponentProps<typeof ChatView>> = {},
) {
  const chat: Conversation = {
    id: 's-1',
    title: 'Chat',
    model: null,
    hydrated: true,
    started: true,
    status: 'idle',
    messages,
    createdAt: 1,
    updatedAt: 2,
  }
  await act(async () =>
    root.render(
      <TooltipProvider>
        <ChatView
          conversation={chat}
          backend={backend}
          modelOptions={[]}
          catalogLoading={false}
          onUpdateModel={noop}
          onUpdateThinkingLevel={noop}
          onUpdateWorkingDir={noop}
          onAppendMessage={noop}
          onPatchMessage={noop}
          onCompactConversation={noop}
          {...props}
        />
      </TooltipProvider>,
    ),
  )
}

it.each([
  ['a new row', []],
  ['the row the call has already', [row]],
])('puts it on %s', async (_what, messages) => {
  let send = (_event: ApprovalStreamEvent) => {}
  const onAppendMessage = vi.fn()
  const onPatchMessage = vi.fn()
  const backend = {
    id: 'real',
    watchApprovals: (_opts: unknown, onEvent: typeof send) => {
      send = onEvent
      return noop
    },
  } as unknown as ChatBackend
  await show(backend, messages, { onAppendMessage, onPatchMessage })
  await act(async () => send(held))
  if (messages.length > 0) {
    expect(onPatchMessage).toHaveBeenCalledWith(
      's-1',
      'row-1',
      expect.objectContaining(brought),
    )
  } else {
    expect(onAppendMessage).toHaveBeenCalledWith(
      's-1',
      expect.objectContaining(brought),
    )
  }
})

it('leaves another call alone when the focused one is answered elsewhere', async () => {
  mocks.list = `
    <div data-message-row="a"><div data-message-id="a" tabindex="0">
      <div data-answer-at><a href="https://desk.example.com/">Desk</a></div>
    </div></div>
    <div data-message-row="b"><div data-message-id="b" tabindex="0">
      <div data-approval-actions><button data-message-action="approve"></button></div>
    </div></div>`
  let registered: readonly PageCommand[] = []
  const commands: PageCommandsApi = {
    register: (rows) => {
      if (rows.some((row) => row.id === 'approve')) registered = rows
      return noop
    },
  }
  const backend = { id: 'real', watchApprovals: () => noop }
  await show(backend as unknown as ChatBackend, [], { commands })
  const approved = vi.fn()
  document
    .querySelector('button[data-message-action]')
    ?.addEventListener('click', approved)
  const approve = () => registered.find((row) => row.id === 'approve')?.run()
  const focus = (id: string) =>
    document.querySelector<HTMLElement>(`[data-message-id="${id}"]`)?.focus()
  approve()
  focus('a')
  approve()
  expect(approved).not.toHaveBeenCalled()
  focus('b')
  approve()
  expect(approved).toHaveBeenCalledOnce()
})

it('says where a call is answered when the gate tells it later', async () => {
  let send = (_event: ApprovalStreamEvent) => {}
  const backend = {
    id: 'real',
    watchApprovals: (_opts: unknown, onEvent: typeof send) => {
      send = onEvent
      return noop
    },
  }
  await show(backend as unknown as ChatBackend, [row])
  const text = () => document.body.textContent
  await act(async () => send({ ...held, answerAt: undefined }))
  expect(text()).toContain('Action required: approve or deny mail::send.')
  await act(async () => send(held))
  expect(text()).toContain('Action required: answer mail::send in Desk.')
})
