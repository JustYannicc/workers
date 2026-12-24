// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { uploadAttachments } from '@/lib/attachments/store'
import { setChatWindowSessionForTests } from '@/lib/chat-window-identity'
import { getIiiClient } from '@/lib/iii-client'
import {
  fetchTranscriptTail,
  getSession,
  listSessions,
  setSessionDraft,
} from '@/lib/sessions/api'
import type { SessionMeta } from '@/lib/sessions/types'
import { loadActiveId, saveActiveId } from '@/lib/storage'
import type { Attachment } from '@/types/chat'
import { type ConversationsApi, useConversations } from './use-conversations'

vi.mock('@/lib/iii-client', () => ({ getIiiClient: vi.fn() }))
vi.mock('@/lib/attachments/store', async (original) => ({
  ...(await original<typeof import('@/lib/attachments/store')>()),
  uploadAttachments: vi.fn(),
}))
vi.mock('@/lib/sessions/api', async (original) => ({
  ...(await original<typeof import('@/lib/sessions/api')>()),
  listSessions: vi.fn(),
  getSession: vi.fn(),
  fetchTranscriptTail: vi.fn(),
  setSessionDraft: vi.fn(),
}))
vi.mock('@/lib/sessions/events', () => ({
  subscribeSessionDirectory: vi.fn(() => () => {}),
  subscribeSessionTranscript: () => () => {},
}))

const ID = 's_1'
/** The one session, as the server has it. */
let meta: SessionMeta
const roots: Root[] = []

/** One browser window's store. */
async function openWindow(): Promise<{ api: ConversationsApi }> {
  const view = {} as { api: ConversationsApi }
  function Probe() {
    view.api = useConversations(undefined, false, true)
    return null
  }
  const root = createRoot(document.createElement('div'))
  roots.push(root)
  await act(async () => root.render(<Probe />))
  return view
}

const chip = (over: Partial<Attachment> = {}): Attachment => ({
  id: 'chip-1',
  name: 'notes.txt',
  size: 5,
  type: 'text/plain',
  file: new File(['hello'], 'notes.txt', { type: 'text/plain' }),
  ...over,
})

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.clearAllMocks()
  vi.spyOn(console, 'warn').mockImplementation(() => {})
  localStorage.clear()
  meta = {
    session_id: ID,
    title: 'A chat',
    description: '',
    status: 'idle',
    metadata: {},
    created_at: 1,
    updated_at: 1,
    message_count: 1,
  }
  vi.mocked(getIiiClient).mockResolvedValue({
    addConnectionStateListener: (listener: (state: string) => void) => {
      listener('connected')
      return () => {}
    },
  } as never)
  vi.mocked(listSessions).mockImplementation(async () => [{ ...meta }])
  vi.mocked(getSession).mockImplementation(async () => ({ ...meta }))
  vi.mocked(fetchTranscriptTail).mockResolvedValue({
    items: [],
    hasMore: false,
  })
  vi.mocked(uploadAttachments).mockImplementation(async (_id, files) => ({
    blocks: [],
    uploaded: files.map(({ id }) => ({ id, attachmentId: `stored-${id}` })),
    failures: [],
  }))
  vi.mocked(setSessionDraft).mockImplementation(async (_id, text, ids) => {
    meta = {
      ...meta,
      draft: text ?? undefined,
      ...(ids
        ? {
            draft_attachments: ids.map((attachment_id) => ({
              attachment_id,
              name: 'notes.txt',
              size: 5,
              mime: 'text/plain',
            })),
          }
        : {}),
    } as SessionMeta
    return {} as never
  })
})

afterEach(async () => {
  for (const root of roots.splice(0)) await act(async () => root.unmount())
  setChatWindowSessionForTests(null)
})

describe('a draft passed between windows', () => {
  it('goes along with its words and files, and comes back', async () => {
    const main = await openWindow()
    const own = await openWindow()
    await act(async () => {
      main.api.setDraftText(ID, 'half a thought')
      main.api.setDraftAttachments(ID, [chip()])
    })
    let had = false
    await act(async () => {
      had = await main.api.handOverDraft(ID)
    })
    expect(had).toBe(true)
    // Nobody holds the same draft twice.
    expect(main.api.getDraftText(ID)).toBeUndefined()
    expect(main.api.getDraftAttachments(ID)).toBeUndefined()

    await act(async () => own.api.takeBackDraft(ID))
    expect(own.api.getDraftText(ID)).toBe('half a thought')
    expect(own.api.getDraftAttachments(ID)).toMatchObject([
      { attachmentId: 'stored-chip-1', name: 'notes.txt' },
    ])

    await act(async () => {
      own.api.setDraftText(ID, 'a whole thought')
      own.api.setDraftAttachments(ID, [], { reason: 'submit' })
    })
    await act(async () => own.api.handOverDraft(ID))
    await act(async () => main.api.takeBackDraft(ID))
    expect(main.api.getDraftText(ID)).toBe('a whole thought')
    expect(main.api.getDraftAttachments(ID)).toBeUndefined()
  })

  it('stays, and says why, when it could not be saved', async () => {
    const main = await openWindow()
    vi.mocked(setSessionDraft).mockRejectedValue(new Error('disk full'))
    await act(async () => main.api.setDraftText(ID, 'keep me'))
    await act(async () => {
      await expect(main.api.handOverDraft(ID)).rejects.toThrow('disk full')
    })
    expect(main.api.getDraftText(ID)).toBe('keep me')
  })

  it('stays when one of its files could not be stored', async () => {
    const main = await openWindow()
    vi.mocked(uploadAttachments).mockResolvedValue({
      blocks: [],
      uploaded: [],
      failures: [],
    })
    await act(async () => main.api.setDraftAttachments(ID, [chip()]))
    await act(async () => {
      await expect(main.api.handOverDraft(ID)).rejects.toThrow(
        'could not be stored',
      )
    })
    expect(main.api.getDraftAttachments(ID)).toHaveLength(1)
  })

  it('has nothing to pass on when nothing was typed here', async () => {
    const main = await openWindow()
    let had = true
    await act(async () => {
      had = await main.api.handOverDraft(ID)
    })
    expect(had).toBe(false)
    expect(setSessionDraft).not.toHaveBeenCalled()
  })

  it('brings the last words of a window that closed while saving', async () => {
    const main = await openWindow()
    const own = await openWindow()
    await act(async () => own.api.setDraftText(ID, 'last words'))
    // Its save is still waiting: this is all that is left of it.
    const unsaved = own.api.unsavedDraft(ID)
    expect(unsaved).toEqual({ text: 'last words' })
    await act(async () => main.api.takeBackDraft(ID, unsaved ?? undefined))
    expect(main.api.getDraftText(ID)).toBe('last words')
    expect(meta.draft).toBe('last words')
  })

  it('leaves what is being typed here alone', async () => {
    const own = await openWindow()
    meta = { ...meta, draft: 'from elsewhere' }
    await act(async () => own.api.setDraftText(ID, 'typed here'))
    await act(async () => own.api.takeBackDraft(ID))
    expect(own.api.getDraftText(ID)).toBe('typed here')
  })

  it('is refused for a chat nobody has sent anything in', async () => {
    const main = await openWindow()
    const draft = main.api.conversations.find((c) => c.draft)
    await expect(main.api.handOverDraft(draft?.id ?? '')).rejects.toThrow(
      'Send a message first.',
    )
  })
})

it("a chat's own window is on that chat, and the main window's choice stays", async () => {
  saveActiveId('another')
  setChatWindowSessionForTests(ID)
  const own = await openWindow()
  expect(own.api.activeId).toBe(ID)
  expect(loadActiveId()).toBe('another')
})
