// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import type { ChatBackend } from '@/lib/backend'
import { setChatCapabilitiesForTests } from '@/lib/chat-capabilities'
import { type ChatStart, isChatStarting } from '@/lib/chat-start'
import { heldMessages } from '@/lib/held-message'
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
  setDraftAttachments: vi.fn(),
  append: vi.fn(),
  updateDir: vi.fn(),
  gone: false,
  stream: vi.fn<ChatBackend['stream']>(async function* () {}),
  newChatHere: undefined as undefined | (() => void),
  newChatWith: undefined as undefined | ((text: string) => void),
  open: vi.fn(),
  composer: null as null | {
    onSubmit: (payload: ComposerSubmitPayload) => Promise<void>
    onStop: () => void
    isStreaming?: boolean
    submitBlocked?: boolean
    workingDirPending?: boolean
    onWorkingDirChange?: (dir: string) => void
  },
}))
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => ({
    call: async () => Promise.reject(new Error('no engine in tests')),
  }),
}))
vi.mock('@/lib/chat-start', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  startNewChat: mocks.start,
}))
vi.mock('@/lib/working-dir', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  activateWorkingDir: async (path: string) =>
    mocks.gone
      ? { status: 'recovered', path: '/w/default' }
      : { status: 'valid', path },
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
    setDraftAttachments: mocks.setDraftAttachments,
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
  ChatAside: (props: {
    onNewChatHere?: () => void
    onNewChatWith?: (text: string) => void
  }) => {
    mocks.newChatHere = props.onNewChatHere
    mocks.newChatWith = props.onNewChatWith
    return null
  },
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
  mocks.gone = false
  host = document.createElement('div')
  document.body.append(host)
  root = createRoot(host)
  sessionStorage.clear()
  await show(draft)
})

/** A mount of its own each time: what leaving the chat and coming back does. */
let mounts = 0
async function show(conversation: Conversation) {
  const noop = vi.fn()
  await act(async () => {
    root.render(
      <TooltipProvider>
        <ChatView
          key={++mounts}
          conversation={conversation}
          backend={backend}
          modelOptions={[]}
          catalogLoading={false}
          onUpdateModel={noop}
          onUpdateThinkingLevel={noop}
          onUpdateWorkingDir={mocks.updateDir}
          onOpenNewChat={mocks.open}
          onAppendMessage={mocks.append}
          onPatchMessage={noop}
          onCompactConversation={noop}
        />
      </TooltipProvider>,
    )
  })
}
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
  setChatCapabilitiesForTests(null)
  vi.unstubAllGlobals()
})
const file = { id: 'f', name: 'a.txt', size: 1, type: 'text/plain' }
const send = () =>
  act(async () => mocks.composer?.onSubmit({ text: 'Go', attachments: [] }))
const inWorktree: ChatStart = {
  folder: '/w/acme.chat-1',
  worktree: {
    path: '/w/acme.chat-1',
    folder: '/w/acme.chat-1',
    branch: 'chat-1',
  },
  projectId: 'prj_a',
  notice: 'Fetching from origin failed.',
}
/** Send, and stay in the wait for the worktree until `ready`. */
async function sendAndWait() {
  let ready = (_: ChatStart) => {}
  mocks.start.mockImplementation(() => {
    mocks.order.push('worktree')
    return new Promise((resolve) => {
      ready = resolve
    })
  })
  let sent: Promise<void> | undefined
  await act(async () => {
    sent = mocks.composer?.onSubmit({ text: 'Go', attachments: [file] })
  })
  return {
    finish: async (start = inWorktree) => {
      await act(async () => ready(start))
      await act(async () => sent)
    },
    sent: () => act(async () => sent),
  }
}

it("sends a new chat's first message in its worktree, made before the session", async () => {
  const wait = await sendAndWait()
  expect(mocks.order).toEqual(['worktree'])
  // A reload now finds the message again, whatever is typed meanwhile.
  expect(heldMessages()).toEqual([
    {
      chatId: 'c-new',
      text: 'Go',
      choices: expect.objectContaining({ workingDir: '/w/acme' }),
    },
  ])
  await wait.finish()
  expect(mocks.order).toEqual(['worktree', 'session'])
  expect(mocks.session).toHaveBeenCalledWith('c-new', 'Go', {
    workingDir: '/w/acme.chat-1',
    projectId: 'prj_a',
    keepFolder: true,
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
  // Sent: it must not come back after the next reload.
  expect(heldMessages()).toEqual([])
  expect(isChatStarting('c-new')).toBe(false)
})

it('is blocked in every view of the chat while it starts, and goes out once', async () => {
  const wait = await sendAndWait()
  await show(draft)
  expect(mocks.composer).toMatchObject({
    submitBlocked: true,
    isStreaming: true,
    workingDirPending: true,
  })
  await send()
  // Its worktree is made of the folder it had: that one stays.
  await act(async () => mocks.composer?.onWorkingDirChange?.('/w/other'))
  expect(mocks.updateDir).not.toHaveBeenCalled()
  await wait.finish()
  expect(mocks.start).toHaveBeenCalledOnce()
  expect(mocks.session).toHaveBeenCalledOnce()
  expect(mocks.stream).toHaveBeenCalledOnce()
  expect(mocks.composer?.submitBlocked).toBe(false)
})

it('gives the message and its files back when it is stopped, from any view', async () => {
  const wait = await sendAndWait()
  await show(draft)
  await act(async () => mocks.composer?.onStop())
  await wait.sent()
  expect(mocks.order).toEqual(['worktree'])
  expect(mocks.stream).not.toHaveBeenCalled()
  expect(mocks.setDraftText).toHaveBeenCalledWith('c-new', 'Go')
  expect(mocks.setDraftAttachments).toHaveBeenCalledWith('c-new', [file])
  expect(heldMessages()).toEqual([])
  // Free again: the next send asks for the worktree, which is still made.
  expect(mocks.composer?.submitBlocked).toBe(false)
  mocks.start.mockResolvedValue(inWorktree)
  await send()
  expect(mocks.stream).toHaveBeenCalledOnce()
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
  expect(isChatStarting('c-new')).toBe(false)
})

it('sends in the picked folder when the chat gets no worktree', async () => {
  mocks.start.mockResolvedValue({ folder: '/w/acme', worktree: null })
  await send()
  expect(mocks.stream).toHaveBeenCalledWith(
    'Go',
    'openai::one',
    expect.objectContaining({ workingDir: '/w/acme' }),
  )
})

it("tells the start what the chat's folder is for", async () => {
  mocks.start.mockResolvedValue(null)
  await show({ ...draft, keepFolder: true, projectId: 'prj_a' })
  await send()
  expect(mocks.start).toHaveBeenCalledWith(
    expect.objectContaining({
      keepFolder: true,
      projectId: 'prj_a',
      workingDir: '/w/acme',
    }),
  )
})

it('opens another chat in this folder as it is, in the same project', async () => {
  await show({ ...draft, draft: undefined, started: true, projectId: 'prj_a' })
  await act(async () => mocks.newChatHere?.())
  expect(mocks.open).toHaveBeenCalledWith(
    expect.objectContaining({
      workingDir: '/w/acme',
      keepFolder: true,
      projectId: 'prj_a',
      text: '',
    }),
  )
})

it('writes a task into a new chat that gets a worktree of its own', async () => {
  await show({ ...draft, draft: undefined, projectId: 'prj_a' })
  await act(async () => mocks.newChatWith?.('Fix it'))
  const opened = mocks.open.mock.calls.at(-1)?.[0]
  expect(opened).toMatchObject({
    text: 'Fix it',
    workingDir: '/w/acme',
    projectId: 'prj_a',
    ownWorktree: true,
  })
  expect(opened).not.toHaveProperty('keepFolder')
  expect(mocks.stream).not.toHaveBeenCalled()
})

it('stays where it was when its worktree is gone, and says so at the next message', async () => {
  mocks.gone = true
  const chat = { ...draft, draft: undefined, started: true }
  await show({ ...chat, keepFolder: true })
  await send()
  expect(mocks.updateDir).not.toHaveBeenCalled()
  expect(mocks.stream).not.toHaveBeenCalled()
  expect(mocks.append).toHaveBeenCalledWith(
    'c-new',
    expect.objectContaining({
      content: expect.stringContaining('no longer exists (/w/acme)'),
    }),
  )
  // Any other chat goes on in the default folder, as before.
  await show(chat)
  expect(mocks.updateDir).toHaveBeenCalledWith('c-new', '/w/default')
})
