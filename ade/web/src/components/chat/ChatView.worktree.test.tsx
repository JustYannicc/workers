// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import type { ChatBackend } from '@/lib/backend'
import { setChatCapabilitiesForTests } from '@/lib/chat-capabilities'
import { type ChatStart, isChatStarting, stopChatStart } from '@/lib/chat-start'
import type { Conversation, Message } from '@/types/chat'
import type { ComposerSubmitPayload } from './composer/host'

const mocks = vi.hoisted(() => ({
  /** Whether the message's row found its spot as it was first drawn. */
  formed: undefined as boolean | undefined,
  list: null as null | {
    messages: Message[]
    isThinking?: boolean
    thinkingDetail?: string
  },
  models: [{ id: 'openai::one', label: 'one' }],
  keys: ['openai::one'],
  none: [] as never[],
  order: [] as string[],
  start: vi.fn<(chat: unknown) => Promise<ChatStart | null>>(),
  /** What a Stop could not take back. */
  left: vi.fn<(id: string) => Promise<string | null>>(async () => null),
  session: vi.fn(),
  setDraftText: vi.fn(),
  setDraftAttachments: vi.fn(),
  append: vi.fn(),
  updateDir: vi.fn(),
  gone: false,
  /** The look at the folder gets no answer. */
  hangs: false,
  stream: vi.fn<ChatBackend['stream']>(async function* () {
    yield* []
  }),
  newChatHere: undefined as undefined | (() => void),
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
  whatStopLeft: mocks.left,
}))
vi.mock('@/lib/working-dir', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  activateWorkingDir: async (path: string) =>
    mocks.hangs
      ? new Promise(() => {})
      : mocks.gone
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
  ChatAside: (props: { onNewChatHere?: () => void }) => {
    mocks.newChatHere = props.onNewChatHere
    return null
  },
}))
vi.mock('./MessageList', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  MessageList: (props: NonNullable<typeof mocks.list>) => {
    mocks.list = props
    const row = props.messages.at(-1)
    if (row?.role === 'user') mocks.formed ??= hasComposerHandoff(row.id)
    return null
  },
}))

import { ChatView } from './ChatView'
import {
  hasComposerHandoff,
  resetComposerHandoff,
  stageComposerHandoff,
} from './composer-handoff'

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
  mocks.hangs = false
  mocks.formed = undefined
  host = document.createElement('div')
  document.body.append(host)
  root = createRoot(host)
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
const file = {
  id: 'f',
  name: 'a.txt',
  size: 1,
  type: 'text/plain',
  attachmentId: 'a_1',
}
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
  expect(mocks.append).toHaveBeenCalledWith(
    'c-new',
    expect.objectContaining({
      content: expect.stringContaining('Stopped before this chat started'),
    }),
  )
  // Free again: the next send asks for the worktree, which is still made.
  expect(mocks.composer?.submitBlocked).toBe(false)
  mocks.start.mockResolvedValue(inWorktree)
  await send()
  expect(mocks.stream).toHaveBeenCalledOnce()
})

it('says it when a Stop leaves something of the worktree', async () => {
  mocks.left.mockResolvedValueOnce('S226: /w/x could not be removed')
  const wait = await sendAndWait()
  await act(async () => mocks.composer?.onStop())
  await wait.sent()
  expect(mocks.append).toHaveBeenCalledWith(
    'c-new',
    expect.objectContaining({
      content: expect.stringContaining('/w/x could not be removed'),
    }),
  )
})

it('gives the message back when Stop comes while the session is made', async () => {
  mocks.start.mockResolvedValue(inWorktree)
  mocks.session.mockImplementationOnce(() => mocks.composer?.onStop())
  await send()
  expect(mocks.session).toHaveBeenCalledOnce()
  expect(mocks.stream).not.toHaveBeenCalled()
  expect(mocks.setDraftText).toHaveBeenCalledWith('c-new', 'Go')
})

it('gives the message back when Stop comes while its folder is looked at', async () => {
  mocks.start.mockResolvedValue({ folder: '/w/acme', worktree: null })
  mocks.hangs = true
  let sent: Promise<void> | undefined
  await act(async () => {
    sent = mocks.composer?.onSubmit({ text: 'Go', attachments: [] })
  })
  expect(isChatStarting('c-new')).toBe(true)
  await act(async () => mocks.composer?.onStop())
  await act(async () => sent)
  expect(isChatStarting('c-new')).toBe(false)
  expect(mocks.stream).not.toHaveBeenCalled()
  expect(mocks.setDraftText).toHaveBeenCalledWith('c-new', 'Go')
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

it('goes on in no other folder when the one it was opened in is gone', async () => {
  mocks.gone = true
  mocks.start.mockResolvedValue(null)
  await show({ ...draft, keepFolder: true })
  await send()
  expect(mocks.updateDir).not.toHaveBeenCalled()
  expect(mocks.stream).not.toHaveBeenCalled()
  expect(mocks.setDraftText).toHaveBeenCalledWith('c-new', 'Go')
  expect(mocks.append).toHaveBeenCalledWith(
    'c-new',
    expect.objectContaining({
      content: expect.stringContaining("isn't there any more (/w/acme)"),
    }),
  )
  // Any other new chat starts in the default folder, as before.
  await show(draft)
  await send()
  expect(mocks.updateDir).toHaveBeenCalledWith('c-new', '/w/default')
})

const rows = () =>
  mocks.list?.messages.filter((message) => message.role === 'user') ?? []

it('shows the message from the first moment, in every view, until its own row is there', async () => {
  const wait = await sendAndWait()
  expect(rows()).toMatchObject([{ content: 'Go', attachments: [file] }])
  expect(mocks.list?.isThinking).toBe(true)
  expect(host.querySelector('[data-welcome]')).toBeNull()
  const [shown] = rows()
  await show(draft)
  expect(rows()).toEqual([shown])
  await wait.finish()
  // The one that is sent has the same id, so it takes its place.
  const sent = mocks.append.mock.calls
    .map(([, message]) => message)
    .find((message) => message.role === 'user')
  expect(sent).toMatchObject({ id: shown.id, createdAt: shown.createdAt })
  await show({ ...draft, draft: undefined, messages: [sent] })
  expect(rows()).toEqual([sent])
})

it('takes the shown message away as its text comes back', async () => {
  const wait = await sendAndWait()
  await act(async () => mocks.composer?.onStop())
  await wait.sent()
  expect(rows()).toEqual([])
  mocks.start.mockRejectedValue(new Error('disk full'))
  await send()
  expect(rows()).toEqual([])
})

it('takes one of two sends in the same tick, and gives the other back', async () => {
  let ready = (_: ChatStart) => {}
  mocks.start.mockImplementation(
    () =>
      new Promise((resolve) => {
        ready = resolve
      }),
  )
  let both: Promise<unknown> | undefined
  await act(async () => {
    const { onSubmit } = mocks.composer ?? {}
    both = Promise.all([
      onSubmit?.({ text: 'Go', attachments: [] }),
      onSubmit?.({ text: 'And this', attachments: [] }),
    ])
  })
  expect(mocks.setDraftText).toHaveBeenCalledWith('c-new', 'And this')
  await act(async () => ready(inWorktree))
  await act(async () => both)
  expect(mocks.start).toHaveBeenCalledOnce()
  expect(mocks.stream).toHaveBeenCalledOnce()
  expect(mocks.stream.mock.calls[0][0]).toBe('Go')
})

it('sends nothing for a chat that is deleted while it starts', async () => {
  const wait = await sendAndWait()
  // What deleting a chat does.
  await act(async () => void stopChatStart('c-new'))
  await wait.sent()
  expect(mocks.session).not.toHaveBeenCalled()
  expect(mocks.stream).not.toHaveBeenCalled()
  expect(isChatStarting('c-new')).toBe(false)
  expect(rows()).toEqual([])
})

it('lets the message form out of the composer, as its row is first drawn', async () => {
  stageComposerHandoff({ left: 1, top: 2, width: 3, height: 4 })
  const wait = await sendAndWait()
  expect(mocks.formed).toBe(true)
  await wait.finish()
  resetComposerHandoff()
})
