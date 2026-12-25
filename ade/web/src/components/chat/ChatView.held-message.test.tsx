// @vitest-environment jsdom
import type { LexicalEditor } from 'lexical'
import { act, useState } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import type { ChatBackend } from '@/lib/backend'
import { setChatCapabilitiesForTests } from '@/lib/chat-capabilities'
import { insertIntoComposer } from '@/lib/composer-insert'
import {
  ALL_HARNESS_CAPABILITIES,
  BUILT_IN_HARNESS,
  type HarnessEntry,
  setHarnessCatalogForTests,
} from '@/lib/harnesses'
import type { StoredPick } from '@/lib/sessions/pending-handover'
import type { Attachment, Conversation } from '@/types/chat'

const mocks = vi.hoisted(() => ({
  ctx: null as Record<string, unknown> | null,
}))
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => {
    throw new Error('no engine in tests')
  },
}))
vi.mock('@/lib/conversations-context', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  useConversationsCtxOptional: () => mocks.ctx,
}))
vi.mock('./ChatAside', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  ChatAside: () => null,
}))

import { ChatView } from './ChatView'

const agent = (id: string, name: string): HarnessEntry => ({
  ...BUILT_IN_HARNESS,
  id,
  name,
  capabilities: {
    ...ALL_HARNESS_CAPABILITIES,
    switch_from: true,
    switch_to: true,
  },
})
const pick = (harness: string) => ({ harness, model: 'anthropic::opus' })
const TEXT = 'Fix the parser'
const FILE: Attachment = {
  id: 'f1',
  name: 'notes.txt',
  size: 1,
  type: 'text/plain',
}

let root: Root
let host: HTMLDivElement
let draft: { text: string; files: Attachment[] }
let pickElsewhere: (pick: StoredPick | null) => void
const stream = vi.fn()
const pickHarness = vi.fn()
const onAppendMessage = vi.fn()

beforeEach(() => {
  // The whole chat with its editor is drawn here, which a busy machine does slowly.
  vi.setConfig({ testTimeout: 20_000 })
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.stubGlobal('matchMedia', (query: string) => ({
    matches: query.includes('min-width'),
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
  }))
  vi.clearAllMocks()
  stream.mockImplementation(async function* () {
    yield { kind: 'assistant-end' }
  })
  setChatCapabilitiesForTests({ harnesses: true })
  setHarnessCatalogForTests(null)
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(async () => {
  await act(async () => root.unmount())
  document.body.innerHTML = ''
  setChatCapabilitiesForTests(null)
  setHarnessCatalogForTests(null)
  vi.unstubAllGlobals()
})

const agentsRead = () =>
  act(async () =>
    setHarnessCatalogForTests({
      default: 'iii',
      harnesses: [
        BUILT_IN_HARNESS,
        agent('codex', 'Codex'),
        agent('claude-code', 'Claude Code'),
        agent('opencode', 'OpenCode'),
      ],
      switchesWithNextMessage: true,
    }),
  )

/** A chat with a half-written message and a file, opened with this pick. */
async function open(picked: string | null) {
  draft = { text: TEXT, files: [FILE] }
  function Host() {
    const [conversation, set] = useState<Conversation>({
      id: 's-1',
      title: 'Chat',
      model: 'openai::gpt',
      harness: 'codex',
      started: true,
      hydrated: true,
      status: 'idle',
      messages: [
        { id: 'e1', role: 'assistant', content: 'Done.', createdAt: 1 },
      ],
      createdAt: 1,
      updatedAt: 2,
      sessionMetadata: picked ? { pending_handover: pick(picked) } : {},
    })
    pickElsewhere = (next) =>
      set((c) => ({
        ...c,
        sessionMetadata: next ? { pending_handover: next } : {},
      }))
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
      getDraftAttachments: () => draft.files,
      setDraftText: (_id: string, text: string) => {
        draft.text = text
      },
      setDraftAttachments: (_id: string, files: Attachment[]) => {
        draft.files = files
      },
      settleUnsentMessage: vi.fn(),
      newChatModel: () => null,
      setHarness: vi.fn(),
      setPendingHandover: (_id: string, next: StoredPick | null) =>
        pickElsewhere(next),
    }
    return (
      <TooltipProvider>
        <ChatView
          conversation={conversation}
          backend={
            { id: 'mock', stream, pickHarness } as unknown as ChatBackend
          }
          modelOptions={[{ id: 'openai::gpt', label: 'GPT-6 Astra' }]}
          catalogLoading={false}
          onUpdateModel={vi.fn()}
          onUpdateThinkingLevel={vi.fn()}
          onUpdateWorkingDir={vi.fn()}
          onAppendMessage={onAppendMessage}
          onPatchMessage={vi.fn()}
          onCompactConversation={vi.fn()}
        />
      </TooltipProvider>
    )
  }
  await act(async () => root.render(<Host />))
}

const editor = () => {
  const found = host.querySelector<
    HTMLElement & { __lexicalEditor: LexicalEditor }
  >('[contenteditable="true"]')
  if (!found) throw new Error('no editor')
  return found
}
const pressEnter = () =>
  act(async () => {
    editor().dispatchEvent(
      new KeyboardEvent('keydown', {
        key: 'Enter',
        code: 'Enter',
        keyCode: 13,
        bubbles: true,
        cancelable: true,
      }),
    )
  })
const line = () => host.querySelector('[data-handover="pending"]')
const notices = () =>
  onAppendMessage.mock.calls
    .map(([, message]) => message)
    .filter(({ role }) => role === 'system')
    .map(({ content, tone }) => [tone, content])
const AGAIN = (name: string) => [
  'info',
  `This chat goes to ${name} with your next message. Send it again to hand the chat over.`,
]

it('stays in the composer when a pick turns up that the page had not shown', async () => {
  await open('claude-code')
  const before = editor()
  before.focus()
  await pressEnter()
  expect(line()).toBeNull()
  await agentsRead()
  expect(line()).not.toBeNull()
  expect(stream).not.toHaveBeenCalled()
  // The same composer, with its words, its file and the caret.
  expect(editor()).toBe(before)
  expect(document.activeElement).toBe(before)
  expect(before.textContent).toContain(TEXT)
  expect(draft.files).toEqual([FILE])
  expect(notices()).toEqual([AGAIN('Claude Code')])
  await pressEnter()
  expect(stream).toHaveBeenCalledOnce()
  expect(stream.mock.calls[0][2]).toMatchObject({ harness: 'claude-code' })
})

it('goes out by itself when there turns out to be no pick', async () => {
  await open('claude-code')
  await pressEnter()
  await act(async () => {
    pickElsewhere(null)
  })
  await agentsRead()
  expect(stream).toHaveBeenCalledOnce()
  expect(notices()).toEqual([])
})

/** A chat with a pick that is being taken back, and an answer that waits for it.
 *  Answers what the harness then says is picked. */
async function answerWhileTakenBack() {
  let settle = (_pending: StoredPick | null) => {}
  pickHarness.mockReturnValue(
    new Promise((resolve) => {
      settle = (pending) => resolve({ status: 'picked', pending })
    }),
  )
  await agentsRead()
  await open('claude-code')
  const stay = [...host.querySelectorAll('button')].find(
    (button) => button.textContent === 'Stay with Codex',
  )
  await act(async () => stay?.click())
  await act(async () => {
    insertIntoComposer('An answer', { submit: true })
  })
  expect(stream).not.toHaveBeenCalled()
  return (pending: StoredPick | null) => act(async () => settle(pending))
}

it('goes to the agent that was shown when it was given', async () => {
  const settle = await answerWhileTakenBack()
  await settle(null)
  expect(stream).toHaveBeenCalledOnce()
  expect(stream.mock.calls[0][0]).toBe('An answer')
  expect(stream.mock.calls[0][2]).toMatchObject({ harness: 'codex' })
  expect(notices()).toEqual([])
})

it('stays when another agent was picked while it waited', async () => {
  const settle = await answerWhileTakenBack()
  const before = draft.text
  expect(before).toContain(TEXT)
  await settle(pick('opencode'))
  expect(stream).not.toHaveBeenCalled()
  expect(draft.text).toBe(`${before.trim()}\n\nAn answer`)
  expect(draft.files).toEqual([FILE])
  expect(editor().textContent).toContain('An answer')
  expect(notices()).toEqual([AGAIN('OpenCode')])
})
