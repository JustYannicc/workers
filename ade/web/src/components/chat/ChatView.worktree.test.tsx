// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import type { ChatBackend } from '@/lib/backend'
import { setChatCapabilitiesForTests } from '@/lib/chat-capabilities'
import type { ChatStart } from '@/lib/chat-worktree'
import { loadNewChatDraft } from '@/lib/storage'
import type { Conversation } from '@/types/chat'
import type { ComposerSubmitPayload } from './Composer'

const mocks = vi.hoisted(() => ({
  models: [{ id: 'openai::one', label: 'one' }],
  keys: ['openai::one'],
  none: [] as never[],
  order: [] as string[],
  start: vi.fn<(chat: unknown) => Promise<ChatStart | null>>(),
  session: vi.fn(),
  setDraftText: vi.fn(),
  append: vi.fn(),
  updateDir: vi.fn(),
  stream: vi.fn<ChatBackend['stream']>(async function* () {}),
  composer: null as null | {
    onSubmit: (payload: ComposerSubmitPayload) => Promise<void>
  },
}))
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => ({
    call: async () => Promise.reject(new Error('no engine in tests')),
  }),
}))
vi.mock('@/lib/chat-worktree', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  startNewChat: mocks.start,
}))
vi.mock('@/lib/working-dir', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  activateWorkingDir: async (path: string) => ({ status: 'valid', path }),
  fetchDefaultWorkingDir: async () => null,
  fetchNewChatWorkingDir: async () => null,
}))
vi.mock('@/lib/conversations-context', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  useConversationsCtxOptional: () => ({
    conversations: [],
    connectionState: 'connected',
    harnessStatus: {
      present: true,
      loading: false,
      installing: false,
      error: null,
    },
    ensureSession: async (...args: unknown[]) => {
      mocks.order.push('session')
      mocks.session(...args)
    },
    getDraftText: () => undefined,
    getDraftAttachments: () => undefined,
    setDraftText: mocks.setDraftText,
    setDraftAttachments: vi.fn(),
    saveDetails: vi.fn(),
    setHarness: vi.fn(),
    shellAvailable: true,
    worktreeAvailable: false,
    memoryAvailable: false,
    approvalGateAvailable: false,
  }),
}))
vi.mock('@/hooks/use-model-picker-source', () => ({
  useModelPickerSource: () => ({
    modelOptions: mocks.models,
    catalogKeys: mocks.keys,
    catalogLoading: false,
    presentProviders: mocks.none,
    listHarness: null,
    refresh: async () => {},
  }),
}))
vi.mock('./Composer', () => ({
  Composer: (props: NonNullable<typeof mocks.composer>) => {
    mocks.composer = props
    return <textarea />
  },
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

const backend = {
  id: 'real',
  stream: mocks.stream,
  contextUsage: async () => null,
} as unknown as ChatBackend
const draft: Conversation = {
  id: 'c-new',
  title: 'New chat',
  model: 'openai::one',
  status: 'idle',
  draft: true,
  hydrated: true,
  workingDir: '/w/acme',
  messages: [],
  createdAt: 1,
  updatedAt: 1,
} as Conversation

let root: Root
let host: HTMLDivElement
beforeEach(async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.stubGlobal('matchMedia', () => ({
    matches: false,
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
  }))
  setChatCapabilitiesForTests({ chatSettings: true, projects: true })
  localStorage.clear()
  vi.clearAllMocks()
  mocks.order = []
  host = document.createElement('div')
  document.body.append(host)
  root = createRoot(host)
  const noop = vi.fn()
  await act(async () => {
    root.render(
      <TooltipProvider>
        <ChatView
          conversation={draft}
          backend={backend}
          modelOptions={[]}
          catalogLoading={false}
          onUpdateModel={noop}
          onUpdateThinkingLevel={noop}
          onUpdateWorkingDir={mocks.updateDir}
          onAppendMessage={mocks.append}
          onPatchMessage={noop}
          onCompactConversation={noop}
        />
      </TooltipProvider>,
    )
  })
})
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
  setChatCapabilitiesForTests(null)
  vi.unstubAllGlobals()
})
const send = () =>
  act(async () => mocks.composer?.onSubmit({ text: 'Go', attachments: [] }))

it("sends a new chat's first message in its worktree, made before the session", async () => {
  let ready = (_: ChatStart) => {}
  mocks.start.mockImplementation(() => {
    mocks.order.push('worktree')
    return new Promise((resolve) => {
      ready = resolve
    })
  })
  let sent: Promise<void> | undefined
  await act(async () => {
    sent = mocks.composer?.onSubmit({ text: 'Go', attachments: [] })
  })
  // Still fetching: a reload now finds the text again.
  expect(loadNewChatDraft()).toBe('Go')
  expect(mocks.order).toEqual(['worktree'])
  await act(async () =>
    ready({
      worktree: {
        path: '/w/acme.chat-1',
        folder: '/w/acme.chat-1',
        branch: 'chat-1',
      },
      projectId: 'prj_a',
      notice: 'Fetching from origin failed.',
    }),
  )
  await act(async () => sent)
  expect(mocks.order).toEqual(['worktree', 'session'])
  expect(mocks.session).toHaveBeenCalledWith('c-new', 'Go', {
    workingDir: '/w/acme.chat-1',
    projectId: 'prj_a',
  })
  expect(mocks.stream).toHaveBeenCalledWith(
    'Go',
    'openai::one',
    expect.objectContaining({ workingDir: '/w/acme.chat-1' }),
  )
  expect(mocks.append).toHaveBeenCalledWith(
    'c-new',
    expect.objectContaining({ content: 'Fetching from origin failed.' }),
  )
  // Sent: it must not come back in the next new chat.
  expect(loadNewChatDraft()).toBe('')
})

it('sends nothing when the worktree cannot be made, and gives the text back', async () => {
  mocks.start.mockRejectedValue(new Error('disk full'))
  await send()
  expect(mocks.order).toEqual([])
  expect(mocks.stream).not.toHaveBeenCalled()
  expect(mocks.setDraftText).toHaveBeenCalledWith('c-new', 'Go')
  expect(mocks.append).toHaveBeenCalledWith(
    'c-new',
    expect.objectContaining({ content: expect.stringContaining('disk full') }),
  )
})

it('sends in the picked folder when the chat gets no worktree', async () => {
  mocks.start.mockResolvedValue({ worktree: null })
  await send()
  expect(mocks.session).toHaveBeenCalledWith('c-new', 'Go', undefined)
  expect(mocks.stream).toHaveBeenCalledWith(
    'Go',
    'openai::one',
    expect.objectContaining({ workingDir: '/w/acme' }),
  )
})
