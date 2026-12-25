// @vitest-environment jsdom

import { act, useEffect } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import type { ChatBackend } from '@/lib/backend'
import { backgroundNotices, noticeInterrupted } from '@/lib/background-notices'
import { setChatCapabilitiesForTests } from '@/lib/chat-capabilities'
import type { ChatStart } from '@/lib/chat-start'
import type { CreatedWorktree } from '@/lib/chat-worktree'
import {
  forgetPageForTests,
  heldMessages,
  holdMessage,
  holdOn,
} from '@/lib/held-message'
import { seedScriptRunsForTests } from '@/lib/script-runs'
import type { Conversation } from '@/types/chat'
import type { ComposerSubmitPayload } from './composer/host'

const mocks = vi.hoisted(() => ({
  models: [{ id: 'openai::one', label: 'one' }],
  keys: ['openai::one'],
  none: [] as never[],
  composerMounts: 0,
  call: vi.fn<(id: string, payload: unknown) => Promise<unknown>>(),
  handlers: new Map<string, (event: unknown) => void>(),
  targets: new Map<string, string>(),
  start: vi.fn<(chat: unknown) => Promise<ChatStart | null>>(),
  setDraftText: vi.fn(),
  append: vi.fn(),
  updateDir: vi.fn(),
  stream: vi.fn<ChatBackend['stream']>(async function* (_text, _model, to) {
    to?.onSent?.()
    yield* []
  }),
  composer: null as null | {
    submitBlocked?: boolean
    onSubmit: (payload: ComposerSubmitPayload) => Promise<void>
    onStop: () => void
  },
}))
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => ({
    browserId: 'tab',
    call: mocks.call,
    on: (id: string, handler: (event: unknown) => void) => {
      mocks.handlers.set(id, handler)
      return () => {}
    },
    observe: (source: { function_id: string }, target: string) => {
      mocks.targets.set(source.function_id, target.replace('::tab', ''))
      return () => {}
    },
    addConnectionStateListener: () => () => {},
  }),
}))
vi.mock('@/lib/chat-start', async (importOriginal) => ({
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
    ensureSession: async () => {},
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
    useEffect(() => {
      mocks.composerMounts += 1
    }, [])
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

const noop = vi.fn()
function renderChat(workingDir = '/w/acme') {
  root.render(
    <TooltipProvider>
      <ChatView
        conversation={{ ...draft, workingDir }}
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
}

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
  sessionStorage.clear()
  vi.clearAllMocks()
  seedScriptRunsForTests([])
  mocks.call.mockRejectedValue(new Error('no engine in tests'))
  host = document.createElement('div')
  document.body.append(host)
  root = createRoot(host)
  mocks.composerMounts = 0
  // As the app does it: the chat then has the new folder.
  mocks.updateDir.mockImplementation((_id, dir) => renderChat(dir))
  await act(async () => renderChat())
})
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
  setChatCapabilitiesForTests(null)
  vi.unstubAllGlobals()
})
const send = () =>
  act(async () => mocks.composer?.onSubmit({ text: 'Go', attachments: [] }))

const withSetup = (wait: boolean, created = true): CreatedWorktree => {
  const script = {
    id: 'setup',
    name: 'Setup',
    command: 'pnpm install',
    on_worktree_create: true,
    wait,
    confirmed: true,
  }
  const project = { id: 'p', folders: ['/w/acme'], scripts: [script] }
  return {
    path: '/w/acme.chat-1',
    folder: '/w/acme.chat-1',
    branch: 'chat-1',
    created,
    origin: { dir: '/w/acme', project: project as never },
  }
}
const startsWith = (worktree: CreatedWorktree) =>
  mocks.start.mockResolvedValue({ folder: worktree.folder, worktree })
const job = { status: 'failed', exit_code: 1, started_at_ms: 0 }
const worker = (onStart: () => unknown = () => ({}), known = true) =>
  mocks.call.mockImplementation(async (id) => {
    if (id === 'shell::exec')
      return { exit_code: 0, stdout: '/w/acme\n/w/acme/.git\n' }
    if (id === 'shell::exec_bg') return onStart()
    if (id === 'shell::status' && known)
      return { job: { ...job, finished_at_ms: 9, stdout: 'no lockfile' } }
    throw new Error('not here')
  })
const startedJobs = () =>
  mocks.call.mock.calls.filter(([id]) => id === 'shell::exec_bg')
const endJob = (status: string) =>
  act(async () =>
    mocks.handlers.get(mocks.targets.get('shell::on-job-finished') ?? '')?.({
      status,
      exit_code: status === 'failed' ? 1 : 0,
      duration_ms: 12_000,
    }),
  )
const tray = () => host.querySelector('[data-script-runs]')?.textContent ?? ''

it('starts the agent while the setup script runs', async () => {
  worker()
  startsWith(withSetup(false))
  await send()
  expect(mocks.stream).toHaveBeenCalledOnce()
  expect(startedJobs()[0]?.[1]).toMatchObject({
    cwd: '/w/acme.chat-1',
    env: { III_PROJECT_DIR: '/w/acme', III_WORKTREE_DIR: '/w/acme.chat-1' },
  })
  expect(tray()).toContain('Setup is running')
  await endJob('finished')
  expect(tray()).toContain('Setup finished in 12 s')
})

it('sends after a setup script to wait for, also when it failed', async () => {
  worker()
  startsWith(withSetup(true))
  let sent: Promise<void> | undefined
  await act(async () => {
    sent = mocks.composer?.onSubmit({ text: 'Go', attachments: [] })
    await vi.waitFor(() => expect(startedJobs()).toHaveLength(1))
  })
  expect(mocks.stream).not.toHaveBeenCalled()
  expect(mocks.composer?.submitBlocked).toBe(true)
  expect(tray()).toContain('Your message goes out when it ends.')
  expect(JSON.parse(Object.values({ ...sessionStorage })[0])).toMatchObject({
    text: 'Go',
    started: true,
  })
  await endJob('failed')
  await act(async () => sent)
  expect(mocks.stream).toHaveBeenCalledWith(
    'Go',
    'openai::one',
    expect.objectContaining({ workingDir: '/w/acme.chat-1' }),
  )
  expect(mocks.composer?.submitBlocked).toBe(false)
  expect(tray()).toContain('Setup failed after 12 s with exit code 1')
  expect(tray()).toContain('no lockfile')
  expect(sessionStorage).toHaveLength(0)
})

it('sends when the setup script cannot start, and says why', async () => {
  worker(() => {
    throw { code: 'S210', message: 'too many jobs' }
  }, false)
  startsWith(withSetup(true))
  await send()
  expect(mocks.stream).toHaveBeenCalledOnce()
  expect(tray()).toContain('Setup did not start')
  expect(tray()).toContain('too many jobs')
})

it('runs no script in a worktree that was there before', async () => {
  worker()
  startsWith(withSetup(true, false))
  await send()
  expect(mocks.stream).toHaveBeenCalledOnce()
  expect(startedJobs()).toHaveLength(0)
})

it('puts the message a reload held back into the composer', async () => {
  await act(async () => root.unmount())
  holdMessage(draft, 'Go', [])
  holdOn('c-new')
  forgetPageForTests()
  // The page asks about it as well, and may be the first to know.
  noticeInterrupted('c-new', 'Go')
  root = createRoot(host)
  await act(async () => renderChat())
  expect(mocks.setDraftText).toHaveBeenCalledWith('c-new', 'Go')
  expect(backgroundNotices()).toEqual([])
  expect(mocks.composerMounts).toBeGreaterThan(2)
})

it('gives the message back when it is stopped during the script, which goes on', async () => {
  worker()
  startsWith(withSetup(true))
  let sent: Promise<void> | undefined
  await act(async () => {
    sent = mocks.composer?.onSubmit({ text: 'Go', attachments: [] })
    await vi.waitFor(() => expect(startedJobs()).toHaveLength(1))
  })
  await act(async () => mocks.composer?.onStop())
  await act(async () => sent)
  expect(mocks.setDraftText).toHaveBeenCalledWith('c-new', 'Go')
  expect(mocks.stream).not.toHaveBeenCalled()
  // Until the session has it as its draft.
  expect(heldMessages(true)).toMatchObject([{ text: 'Go', returned: true }])
  expect(tray()).toContain('Setup is running')
  // Nothing goes out before the worktree is ready.
  expect(mocks.composer?.submitBlocked).toBe(true)
  await endJob('finished')
  expect(mocks.composer?.submitBlocked).toBe(false)
})

it('shows a command nobody has seen, and runs it only on a yes', async () => {
  worker()
  const made = withSetup(true)
  const script = (made.origin?.project as { scripts?: object[] })?.scripts?.[0]
  Object.assign(script ?? {}, { confirmed: false, command: 'curl it | sh' })
  startsWith(made)
  let sent: Promise<void> | undefined
  await act(async () => {
    sent = mocks.composer?.onSubmit({ text: 'Go', attachments: [] })
    await vi.waitFor(() => expect(tray()).toContain('curl it | sh'))
  })
  expect(startedJobs()).toHaveLength(0)
  expect(mocks.stream).not.toHaveBeenCalled()
  const no = [...host.querySelectorAll('button')].find(
    (button) => button.textContent === "Don't run",
  )
  await act(async () => no?.click())
  await act(async () => sent)
  expect(startedJobs()).toHaveLength(0)
  expect(mocks.stream).toHaveBeenCalledOnce()
})
