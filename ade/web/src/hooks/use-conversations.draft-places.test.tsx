// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { promptPieces } from '@/lib/attachments/placement'
import { getIiiClient } from '@/lib/iii-client'
import {
  fetchTranscriptTail,
  getSession,
  listSessions,
  setSessionDraft,
} from '@/lib/sessions/api'
import type { SessionMeta } from '@/lib/sessions/types'
import { type ConversationsApi, useConversations } from './use-conversations'

vi.mock('@/lib/iii-client', () => ({ getIiiClient: vi.fn() }))
vi.mock('@/lib/sessions/api', async (original) => ({
  ...(await original<object>()),
  listSessions: vi.fn(),
  getSession: vi.fn(),
  fetchTranscriptTail: vi.fn(),
  setSessionDraft: vi.fn(async () => ({})),
}))
vi.mock('@/lib/sessions/events', () => ({
  subscribeSessionDirectory: vi.fn(() => () => {}),
  subscribeSessionTranscript: () => () => {},
}))

let api: ConversationsApi
let root: Root
let connection: (state: string) => void
function Probe() {
  api = useConversations(undefined, false, true)
  return null
}

function serve(draft: string, offset: number) {
  const meta = {
    session_id: 's',
    title: 't',
    status: 'idle',
    metadata: {},
    created_at: 1,
    updated_at: 1,
    message_count: 1,
    draft,
    draft_attachments: [
      {
        attachment_id: 'a_1',
        session_id: 's',
        name: 'q',
        mime: 'text/plain',
        size: 1,
        sha256: '',
        created_at: 0,
      },
    ],
    draft_attachment_offsets: { a_1: offset },
  } as unknown as SessionMeta
  vi.mocked(listSessions).mockResolvedValue([meta])
  vi.mocked(getSession).mockResolvedValue(meta)
}
const draft = () => {
  const files = api.getDraftAttachments('s') ?? []
  return promptPieces(
    api.getDraftText('s') ?? '',
    files.map((a) => a.offset),
  )
    .map((p) => (p.kind === 'text' ? p.text : '[q]'))
    .join('')
}
const wait = (ms: number) =>
  act(async () => {
    await new Promise((resolve) => setTimeout(resolve, ms))
  })

beforeEach(async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.mocked(getIiiClient).mockResolvedValue({
    addConnectionStateListener: (listener: typeof connection) => {
      connection = listener
      listener('connected')
      return () => {}
    },
  } as never)
  vi.mocked(fetchTranscriptTail).mockResolvedValue({
    items: [],
    hasMore: false,
  } as never)
  vi.mocked(setSessionDraft).mockClear()
  serve('why is  slow', 7)
  root = createRoot(document.body.appendChild(document.createElement('div')))
  await act(async () => root.render(<Probe />))
})
afterEach(async () => {
  await act(async () => root.unmount())
  document.body.innerHTML = ''
  vi.unstubAllGlobals()
})

it.each([false, true])(
  'takes the places another tab saved with its text (opened here before: %s)',
  async (opened) => {
    expect(draft()).toBe('why is [q] slow')
    if (opened) {
      const chips = api.getDraftAttachments('s') ?? []
      await act(async () =>
        api.setDraftAttachments('s', chips, { reason: 'hydrate' }),
      )
    }
    serve('please tell me why is  slow', 22)
    for (const state of ['disconnected', 'reconnecting', 'connected']) {
      await act(async () => connection(state))
    }
    await wait(600)
    expect(draft()).toBe('please tell me why is [q] slow')
  },
)

it('keeps the places when text is added after a trimmed draft', async () => {
  await act(async () =>
    api.setDraftText('s', ' why is  slow ', new Map([['a_1', 8]])),
  )
  await act(async () => api.setDraftText('s', 'why is  slow\n\nfix it'))
  expect(draft()).toBe('why is [q] slow\n\nfix it')
  await wait(700)
  expect(vi.mocked(setSessionDraft).mock.lastCall).toEqual([
    's',
    'why is  slow\n\nfix it',
    undefined,
    { a_1: 7 },
  ])
})
