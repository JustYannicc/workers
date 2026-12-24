import { renderToStaticMarkup } from 'react-dom/server'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import { realBackend } from '@/lib/backend/real'
import { setChatCapabilitiesForTests } from '@/lib/chat-capabilities'
import {
  ALL_HARNESS_CAPABILITIES,
  BUILT_IN_HARNESS,
  setHarnessCatalogForTests,
} from '@/lib/harnesses'
import type { Conversation } from '@/types/chat'
import type { ComposerSubmitPayload } from './Composer'

const call = vi.hoisted(() => vi.fn())
const draft = vi.hoisted(() => ({
  text: '',
  files: [] as { name: string }[],
}))
vi.mock('@/lib/iii-client', () => ({ getIiiClient: async () => ({ call }) }))
vi.mock('./ChatAside', () => ({
  CONTEXT_PANE_SHORTCUT: 'Mod+Alt+0',
  ChatAside: () => null,
  QuoteChip: () => null,
  SelectionToolbar: () => <div data-ask-in-side-chat="" />,
}))
vi.mock('@/lib/conversations-context', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  useConversationsCtxOptional: () => ({
    conversations: [],
    connectionState: 'connected',
    harnessStatus: { kind: 'ready' },
    getDraftText: () => draft.text,
    getDraftAttachments: () => draft.files,
    setDraftText: (id: string, text: string) => {
      if (id === 's_1') draft.text = text
    },
    setDraftAttachments: (_id: string, files: typeof draft.files) => {
      draft.files = files
    },
    shellAvailable: false,
    worktreeAvailable: false,
    approvalGateAvailable: false,
  }),
}))
const composer = vi.hoisted(() => ({
  props: null as null | {
    canFork?: boolean
    onSubmit: (payload: ComposerSubmitPayload) => Promise<void>
  },
}))
vi.mock('./Composer', () => ({
  Composer: (props: NonNullable<typeof composer.props>) => {
    composer.props = props
    return <textarea />
  },
}))

import { ChatView } from './ChatView'

const onAppendMessage = vi.fn()
const chat = (over: Partial<Conversation> = {}): Conversation => ({
  id: 's_1',
  title: 'Webhook retries',
  model: null,
  harness: 'iii',
  started: true,
  hydrated: true,
  messages: [
    { id: 'e1', role: 'user', content: 'Why?', createdAt: 1 },
    { id: 'e2', role: 'assistant', content: 'Five attempts.', createdAt: 2 },
  ],
  createdAt: 1,
  updatedAt: 2,
  ...over,
})

function render(conversation = chat()): string {
  const mutate = vi.fn()
  return renderToStaticMarkup(
    <TooltipProvider>
      <ChatView
        conversation={conversation}
        backend={realBackend}
        modelOptions={[]}
        catalogLoading={false}
        onUpdateModel={mutate}
        onUpdateThinkingLevel={mutate}
        onUpdateWorkingDir={mutate}
        onAppendMessage={onAppendMessage}
        onPatchMessage={mutate}
        onCompactConversation={mutate}
      />
    </TooltipProvider>,
  )
}

beforeEach(() => {
  setChatCapabilitiesForTests({
    loaded: true,
    harnesses: true,
    sideChats: true,
    fork: true,
  })
  const row = (id: string, fork: boolean) => ({
    ...BUILT_IN_HARNESS,
    id,
    name: id,
    worker: id,
    capabilities: { ...ALL_HARNESS_CAPABILITIES, fork },
  })
  setHarnessCatalogForTests({
    default: 'iii',
    harnesses: [
      // An older harness names no `fork` for its own loop either.
      BUILT_IN_HARNESS,
      row('acp-codex', true),
      row('claude-code', false),
    ],
  })
})
afterEach(() => {
  setChatCapabilitiesForTests(null)
  setHarnessCatalogForTests(null)
  composer.props = null
  draft.text = ''
  draft.files = []
  call.mockReset()
  onAppendMessage.mockReset()
})

const FORK = 'data-message-action="fork"'
const SIDE_CHAT = 'data-message-action="side-chat"'

describe('Fork and Side chat', () => {
  // Prevents: a button that can only answer with an error.
  it('are there exactly where a copy can go on', () => {
    for (const [harness, there] of [
      ['iii', true],
      ['acp-codex', true],
      ['claude-code', false],
    ] as const) {
      const html = render(chat({ harness }))
      expect(html.includes(FORK), harness).toBe(there)
      expect(html.includes(SIDE_CHAT), harness).toBe(there)
      expect(html.includes('data-ask-in-side-chat'), harness).toBe(there)
      expect(composer.props?.canFork, harness).toBe(there)
    }
  })

  // The harness says which agent is missing; a hidden button says nothing.
  it('shows Fork while the worker of the agent is away', () => {
    expect(render(chat({ harness: 'acp-opencode' }))).toContain(FORK)
  })

  it('leaves Fork out in a read-only chat and with an older harness', () => {
    expect(
      render(chat({ sessionMetadata: { read_only: true } })),
    ).not.toContain(FORK)
    setChatCapabilitiesForTests({
      loaded: true,
      harnesses: true,
      sideChats: true,
    })
    const html = render()
    expect(html).not.toContain(FORK)
    expect(html).toContain(SIDE_CHAT)
  })
})

describe('/fork', () => {
  it('forks and never reaches the agent as a message', async () => {
    call.mockImplementation(async (id: string) =>
      id === 'harness::fork' ? { session_id: 'copy' } : {},
    )
    render()
    await composer.props?.onSubmit({ text: '/fork with it', attachments: [] })
    await vi.waitFor(() =>
      expect(call.mock.calls.map(([id]) => id)).toEqual([
        'harness::fork',
        'session::set-draft',
      ]),
    )
    expect(onAppendMessage).not.toHaveBeenCalled()
    expect(draft.text).toBe('')
  })

  // Prevents: words that exist nowhere for as long as a large chat is copied.
  it('keeps the words in the draft until the copy has them', async () => {
    let answer = (_: unknown) => {}
    call.mockImplementation((id: string) =>
      id === 'harness::fork'
        ? new Promise((resolve) => (answer = resolve))
        : Promise.resolve({}),
    )
    render()
    const sent = composer.props?.onSubmit({ text: '/fork it', attachments: [] })
    await vi.waitFor(() => expect(call).toHaveBeenCalled())
    expect(draft.text).toBe('/fork it')
    // What is typed meanwhile is the person's, and stays.
    draft.text = 'something else'
    answer({ session_id: 'copy' })
    await sent
    expect(draft.text).toBe('something else')
  })

  it('leaves the files here, and brings the words back without a copy', async () => {
    const files = [{ id: 'a1', name: 'plan.pdf', type: 'file' }]
    const attachments = files as unknown as ComposerSubmitPayload['attachments']
    call.mockImplementation(async (id: string) => {
      if (id === 'harness::fork') return { session_id: 'copy' }
      return {}
    })
    render()
    await composer.props?.onSubmit({ text: '/fork it', attachments })
    expect(draft.text).toBe('')
    expect(draft.files).toMatchObject([{ name: 'plan.pdf' }])

    call.mockRejectedValue(
      new Error(JSON.stringify({ code: 'question_waits', message: 'Answer.' })),
    )
    draft.files = []
    await composer.props?.onSubmit({ text: '/fork it', attachments })
    expect(draft.text).toBe('/fork it')
    expect(draft.files).toMatchObject([{ name: 'plan.pdf' }])
    expect(onAppendMessage).toHaveBeenCalledWith(
      's_1',
      expect.objectContaining({ content: 'Answer.' }),
    )
  })

  it('waits for the engine to say what it can, right after a load', async () => {
    setChatCapabilitiesForTests({ loaded: false })
    render()
    await composer.props?.onSubmit({ text: '/fork it', attachments: [] })
    expect(call).not.toHaveBeenCalled()
    expect(draft.text).toBe('/fork it')
  })

  it('says so in a chat with nothing to fork yet', async () => {
    render(chat({ draft: true, started: false, messages: [] }))
    await composer.props?.onSubmit({ text: '/fork', attachments: [] })
    expect(call).not.toHaveBeenCalled()
    expect(onAppendMessage).toHaveBeenCalledWith(
      's_1',
      expect.objectContaining({
        tone: 'error',
        content: 'There is no reply to fork from yet.',
      }),
    )
  })
})
