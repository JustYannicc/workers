// @vitest-environment jsdom
import type { LexicalEditor } from 'lexical'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import type { ChatBackend } from '@/lib/backend'
import type { Attachment, Conversation, Message } from '@/types/chat'

/**
 * Whoever presses Enter and walks away finds the message sent, or reads why
 * it was not. Driven through the composer the chat really mounts.
 */

const mocks = vi.hoisted(() => ({
  activateWorkingDir: vi.fn(),
  getTurnStatus: vi.fn(),
  draft: { text: undefined, attachments: undefined } as {
    text?: string
    attachments?: unknown[]
  },
  switching: false,
  stayed: () => {},
}))
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => ({ call: async () => null }),
}))
vi.mock('@/lib/backend/harness-send', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  getTurnStatus: mocks.getTurnStatus,
}))
// Shell present, so the chat checks its folder whenever a turn has ended.
vi.mock('@/lib/conversations-context', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  useConversationsCtxOptional: () => ctx,
}))
vi.mock('@/lib/working-dir', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  activateWorkingDir: mocks.activateWorkingDir,
}))
vi.mock('./use-model-switch', () => ({
  useModelSwitch: (options: { onStayed: () => void }) => {
    mocks.stayed = options.onStayed
    return { pending: mocks.switching, error: null, notice: null, dialog: null }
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
import { loadEditorText } from './LexicalShell'

const ctx = {
  conversations: [],
  connectionState: 'connected',
  harnessStatus: {
    present: true,
    loading: false,
    installing: false,
    error: null,
  },
  getDraftText: () => mocks.draft.text,
  setDraftText: (_id: string, text: string) => {
    mocks.draft.text = text
  },
  getDraftAttachments: () => mocks.draft.attachments,
  setDraftAttachments: (_id: string, attachments: Attachment[]) => {
    mocks.draft.attachments = attachments
  },
  saveDraftNow: async () => true,
  shellAvailable: true,
  worktreeAvailable: false,
  memoryAvailable: false,
  approvalGateAvailable: false,
}

const FOLDER = '/work/project'
const valid = { status: 'valid', path: FOLDER }
const MODEL = 'anthropic::claude'
const working: Conversation = {
  id: 'root',
  title: 'Fix the parser',
  model: MODEL,
  workingDir: FOLDER,
  status: 'working',
  hydrated: true,
  started: true,
  messages: [{ id: 'e1', role: 'assistant', content: 'Done.', createdAt: 1 }],
  createdAt: 1,
  updatedAt: 2,
}
const done: Conversation = { ...working, status: 'done' }
const plan: Attachment = {
  id: 'a1',
  name: 'plan.txt',
  size: 4,
  type: 'text/plain',
  file: new File(['plan'], 'plan.txt', { type: 'text/plain' }),
}

let root: Root
let host: HTMLDivElement
let said: Message[]
const stream = vi.fn<ChatBackend['stream']>(async function* () {})

async function show(conversation: Conversation) {
  const noop = vi.fn()
  await act(async () =>
    root.render(
      <TooltipProvider>
        <ChatView
          key={conversation.id}
          conversation={conversation}
          backend={{ id: 'real', stream } as unknown as ChatBackend}
          modelOptions={[{ id: MODEL, label: 'Claude' }]}
          catalogLoading={false}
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
const settle = () =>
  act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 0))
  })

const editor = () => {
  const element = host.querySelector<HTMLElement>('[contenteditable="true"]')
  if (!element) throw new Error('the chat shows no editor')
  return element
}
const pressEnter = async () => {
  await act(async () => {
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
  await settle()
}
const sent = () => stream.mock.calls.map(([text]) => text)
const notices = () =>
  said.filter((m) => m.role === 'system').map((m) => m.content)

/** A turn has just ended, and the chat looks whether its folder is there. */
async function turnEnds() {
  let found = () => {}
  await show(working)
  mocks.activateWorkingDir.mockReturnValueOnce(
    new Promise((resolve) => {
      found = () => resolve(valid)
    }),
  )
  await show(done)
  return async () => {
    await act(async () => found())
    await settle()
  }
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  mocks.activateWorkingDir.mockReset().mockResolvedValue(valid)
  mocks.getTurnStatus.mockReset().mockResolvedValue({ turn_id: 't1' })
  mocks.draft = {}
  mocks.switching = false
  said = []
  stream.mockClear()
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})

afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
  vi.unstubAllGlobals()
})

it('an Enter just as a turn ends goes out once the folder is checked', async () => {
  mocks.draft.text = 'And the plums'
  const checked = await turnEnds()
  await pressEnter()
  expect(sent()).toEqual([])
  expect(editor().textContent).toContain('And the plums')
  await checked()
  expect(sent()).toEqual(['And the plums'])
  expect(editor().textContent).not.toContain('And the plums')
})

it('so does a click on the send button', async () => {
  mocks.draft.text = 'And the plums'
  const checked = await turnEnds()
  await act(async () =>
    host.querySelector<HTMLElement>('[aria-label="send message"]')?.click(),
  )
  await checked()
  expect(sent()).toEqual(['And the plums'])
})

it('and a message that is only a file', async () => {
  mocks.draft.attachments = [plan]
  const checked = await turnEnds()
  await pressEnter()
  expect(sent()).toEqual([])
  await checked()
  expect(stream).toHaveBeenCalledOnce()
  expect(JSON.stringify(stream.mock.calls[0])).toContain('plan.txt')
})

it('words changed meanwhile are theirs to send', async () => {
  mocks.draft.text = 'And the plums'
  const checked = await turnEnds()
  await pressEnter()
  const { __lexicalEditor } = editor() as unknown as {
    __lexicalEditor: LexicalEditor
  }
  await act(async () => loadEditorText(__lexicalEditor, 'And the plums, or'))
  await settle()
  await checked()
  expect(sent()).toEqual([])
})

it('an Enter while an imported chat is looked up goes out after it', async () => {
  let answer = (_status: object) => {}
  mocks.getTurnStatus.mockReturnValueOnce(
    new Promise((resolve) => {
      answer = resolve
    }),
  )
  mocks.draft.text = 'And the plums'
  await show({ ...done, sessionMetadata: { external_source: 'made-up' } })
  await pressEnter()
  expect(sent()).toEqual([])
  await act(async () => answer({ turn_id: 't1' }))
  await settle()
  expect(sent()).toEqual(['And the plums'])
})

it('an Enter while the model changes goes out once it has', async () => {
  mocks.draft.text = 'And the plums'
  mocks.switching = true
  await show(done)
  await pressEnter()
  expect(sent()).toEqual([])
  mocks.switching = false
  await show({ ...done })
  expect(sent()).toEqual(['And the plums'])
})

it('it does not go to the old model when the change fails, and says so', async () => {
  mocks.draft.text = 'And the plums'
  mocks.switching = true
  await show(done)
  await pressEnter()
  mocks.switching = false
  mocks.stayed()
  await show({ ...done })
  expect(sent()).toEqual([])
  expect(editor().textContent).toContain('And the plums')
  expect(notices().join()).toContain('was not sent')
  // The next one is their own decision.
  await pressEnter()
  expect(sent()).toEqual(['And the plums'])
})
