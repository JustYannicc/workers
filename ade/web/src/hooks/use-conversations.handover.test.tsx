// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { PassedOn } from '@/hooks/lib/draft-handover'
import { uploadAttachments } from '@/lib/attachments/store'
import { beginChatSend } from '@/lib/chat-sends'
import { setChatWindowSessionForTests } from '@/lib/chat-window-identity'
import { getIiiClient } from '@/lib/iii-client'
import { liveDraftText } from '@/lib/live-drafts'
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
const file = {
  id: 'f1',
  attachmentId: 'f1',
  name: 'f1.txt',
  size: 5,
  type: 'text/plain',
}

/** One browser window's store. */
async function openWindow() {
  const view = {} as {
    api: ConversationsApi
    /** session-manager is not there for the moment. */
    away: () => Promise<void>
  }
  function Probe({ sessions }: { sessions: boolean }) {
    view.api = useConversations(undefined, false, sessions)
    return null
  }
  const root = createRoot(document.createElement('div'))
  roots.push(root)
  const show = (sessions: boolean) =>
    act(async () => root.render(<Probe sessions={sessions} />))
  view.away = () => show(false)
  await show(true)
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
  // Nothing of this test is saved during the next one.
  await saveNow()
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
    await act(async () => main.api.handOverDraft(ID))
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

  it('says on the chat’s row what it holds here, and nothing once it is gone', async () => {
    const main = await openWindow()
    await act(async () => main.api.setDraftText(ID, 'half a thought'))
    expect(liveDraftText(ID)).toBe('half a thought')
    await act(async () => main.api.handOverDraft(ID))
    expect(liveDraftText(ID)).toBeUndefined()
    const row = () => main.api.conversations.find((c) => c.id === ID)
    expect(row()?.draftText).toBeUndefined()
    await act(async () => main.api.takeBackDraft(ID))
    expect(row()?.draftText).toBe('half a thought')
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
    await act(async () => main.api.handOverDraft(ID))
    expect(await main.api.passOnDraft(ID)).toEqual({ changed: false })
    expect(setSessionDraft).not.toHaveBeenCalled()
  })

  it('brings the last words of a window that closed while saving', async () => {
    const main = await openWindow()
    const own = await openWindow()
    await act(async () => own.api.setDraftText(ID, 'last words'))
    // Its save is still waiting: this is all that is left of it.
    const unsaved = own.api.unsavedDraft(ID)
    expect(unsaved).toEqual({
      text: 'last words',
      bases: [{ text: '', attachmentIds: [] }],
    })
    await act(async () => main.api.takeBackDraft(ID, unsaved ?? undefined))
    expect(main.api.getDraftText(ID)).toBe('last words')
    expect(meta.draft).toBe('last words')
  })

  it('keeps what is being typed here', async () => {
    const own = await openWindow()
    meta = { ...meta, draft: 'from elsewhere' }
    await act(async () => own.api.setDraftText(ID, 'typed here'))
    await act(async () => own.api.takeBackDraft(ID))
    expect(own.api.getDraftText(ID)).toBe('from elsewhere\n\ntyped here')
  })

  it('is refused for a chat nobody has sent anything in', async () => {
    const main = await openWindow()
    const draft = main.api.conversations.find((c) => c.draft)
    await expect(main.api.handOverDraft(draft?.id ?? '')).rejects.toThrow(
      'Send a message first.',
    )
  })
})

/** What a chat does when it opens a draft with a stored file. */
async function opened(view: { api: ConversationsApi }) {
  const chips = view.api.getDraftAttachments(ID) ?? []
  await act(async () =>
    view.api.setDraftAttachments(
      ID,
      chips.map((c) => ({ ...c, file: new File(['hello'], c.name) })),
      { reason: 'hydrate' },
    ),
  )
}
const stored = (attachment_id: string) => ({
  attachment_id,
  name: `${attachment_id}.txt`,
  size: 5,
  mime: 'text/plain',
})
type Window = { api: ConversationsApi }
/** A chip the session has the bytes of. */
const chipOf = (id: string): Attachment => ({
  id,
  attachmentId: id,
  name: `${id}.txt`,
  size: 5,
  type: 'text/plain',
})
const withDraft = (draft: string, ...files: string[]) => {
  meta = {
    ...meta,
    draft,
    draft_attachments: files.map(stored),
  } as unknown as SessionMeta
}

describe('a draft that was only looked at', () => {
  it('is not unsaved, and never written over a newer one', async () => {
    withDraft('hello', 'f1')
    const main = await openWindow()
    await opened(main)
    expect(main.api.unsavedDraft(ID)).toBeNull()

    withDraft('hello and more', 'f1')
    let passed = {}
    await act(async () => {
      passed = await main.api.passOnDraft(ID)
    })
    expect(passed).toEqual({ changed: false })
    expect(setSessionDraft).not.toHaveBeenCalled()
    await act(async () => main.api.takeBackDraft(ID))
    expect(main.api.getDraftText(ID)).toBe('hello and more')
  })

  it('does not bring back a message that was sent elsewhere', async () => {
    withDraft('hello', 'f1')
    const main = await openWindow()
    await opened(main)
    withDraft('')
    await act(async () => main.api.handOverDraft(ID))
    expect(meta.draft).toBe('')
    expect(setSessionDraft).not.toHaveBeenCalled()
  })

  it('is unsaved once something was typed in it', async () => {
    withDraft('hello', 'f1')
    const main = await openWindow()
    await opened(main)
    await act(async () => main.api.setDraftText(ID, 'hello you'))
    expect(main.api.unsavedDraft(ID)).toMatchObject({
      text: 'hello you',
      bases: expect.arrayContaining([{ text: 'hello', attachmentIds: ['f1'] }]),
    })
  })
})

describe('when two windows wrote something', () => {
  it('keeps both, the other window first, with the files of both', async () => {
    withDraft('')
    const main = await openWindow()
    await act(async () => {
      main.api.setDraftText(ID, 'written here')
      main.api.setDraftAttachments(ID, [chip()])
    })
    withDraft('saved by the window', 'f1')
    await act(async () =>
      main.api.takeBackDraft(ID, {
        text: 'saved by the window, and its last words',
        bases: [{ text: 'saved by the window' }],
      }),
    )
    const text = main.api.getDraftText(ID)
    expect(text).toBe('saved by the window, and its last words\n\nwritten here')
    const ids = main.api.getDraftAttachments(ID)?.map((a) => a.attachmentId)
    expect(ids?.sort()).toEqual(['f1', 'stored-chip-1'])
    // And the session has the same.
    expect(meta.draft).toBe(text)
  })

  it('never doubles the same words', async () => {
    const main = await openWindow()
    await act(async () => main.api.setDraftText(ID, 'the same'))
    withDraft('the same words')
    await act(async () =>
      main.api.takeBackDraft(ID, { text: 'the same', bases: [{ text: '' }] }),
    )
    expect(main.api.getDraftText(ID)).toBe('the same words')
  })

  it('takes the next version as it is, words and files taken out as well', async () => {
    withDraft('one two three', 'f1', 'f2')
    const main = await openWindow()
    await act(async () =>
      main.api.takeBackDraft(ID, {
        text: 'one',
        files: [
          { id: 'f2', attachmentId: 'f2', name: 'f2', size: 1, type: 'x' },
        ],
        bases: [{ text: 'one two three', attachmentIds: ['f1', 'f2'] }],
      }),
    )
    expect(main.api.getDraftText(ID)).toBe('one')
    expect(
      main.api.getDraftAttachments(ID)?.map((a) => a.attachmentId),
    ).toEqual(['f2'])
  })

  it('has the words of a window that closes in the middle of it', async () => {
    const own = await openWindow()
    let release = () => {}
    vi.mocked(setSessionDraft).mockImplementation(
      () => new Promise((resolve) => (release = () => resolve({} as never))),
    )
    let done: Promise<void> | undefined
    await act(async () => {
      done = own.api.takeBackDraft(ID, { text: 'passed on' })
      // As far as the save, which hangs.
      await new Promise((resolve) => setTimeout(resolve, 5))
    })
    expect(own.api.unsavedDraft(ID)?.text).toBe('passed on')
    await act(async () => {
      release()
      await done
    })
    expect(own.api.unsavedDraft(ID)).toBeNull()
  })
})

/** The next save of a draft is on its way until the test lets it land. */
function slowSave() {
  let answer = { land: () => {}, lose: () => {} }
  const land = (text: string | null, ids?: string[]) => {
    meta = {
      ...meta,
      draft: text ?? undefined,
      ...(ids ? { draft_attachments: ids.map(stored) } : {}),
    } as unknown as SessionMeta
  }
  vi.mocked(setSessionDraft).mockImplementationOnce(
    (_id, text, ids) =>
      new Promise((resolve, reject) => {
        answer = {
          land: () => {
            land(text, ids)
            resolve({} as never)
          },
          lose: () => {
            land(text, ids)
            reject(new Error('timed out'))
          },
        }
      }),
  )
  return { land: () => answer.land(), lose: () => answer.lose() }
}
/** A hidden tab saves at once. */
const saveNow = () =>
  act(async () => {
    const hidden = vi
      .spyOn(document, 'visibilityState', 'get')
      .mockReturnValue('hidden')
    document.dispatchEvent(new Event('visibilitychange'))
    hidden.mockRestore()
  })

describe('a window closed while a save is running', () => {
  it.each([
    ['more typed since', '', 'A wor', 'A world'],
    ['words deleted since', 'one', 'one two three', 'one two'],
  ])(
    'leaves its last words, once and as they were: %s',
    async (_what, before, saving, last) => {
      withDraft(before)
      const own = await openWindow()
      const main = await openWindow()
      const save = slowSave()
      await act(async () => own.api.setDraftText(ID, saving))
      await saveNow()
      await act(async () => own.api.setDraftText(ID, last))
      const unsaved = own.api.unsavedDraft(ID) ?? undefined
      // The running one lands before the main window reads the session.
      await act(async () => save.land())
      await act(async () => main.api.takeBackDraft(ID, unsaved))
      expect(main.api.getDraftText(ID)).toBe(last)
      expect(meta.draft).toBe(last)
    },
  )

  it('counts a save whose answer got lost the same way', async () => {
    withDraft('one')
    const own = await openWindow()
    const main = await openWindow()
    const save = slowSave()
    await act(async () => own.api.setDraftText(ID, 'one two three'))
    await saveNow()
    await act(async () => save.lose())
    await act(async () => own.api.setDraftText(ID, 'one two'))
    const unsaved = own.api.unsavedDraft(ID) ?? undefined
    await act(async () => main.api.takeBackDraft(ID, unsaved))
    expect(main.api.getDraftText(ID)).toBe('one two')
  })
})

describe('a save of the hand-over whose answer got lost', () => {
  it('counts as unknown: the draft is emptied by the next send', async () => {
    const main = await openWindow()
    // Sent before: what was saved last is an empty draft.
    await act(async () => main.api.setDraftText(ID, 'first'))
    await saveNow()
    await act(async () => main.api.setDraftText(ID, ''))
    await saveNow()
    const save = slowSave()
    let failed = ''
    await act(async () => {
      main.api.takeBackDraft(ID, { text: 'second' }).catch((e: Error) => {
        failed = e.message
      })
      await new Promise((resolve) => setTimeout(resolve, 5))
      save.lose()
    })
    expect(failed).toBe('')
    expect(meta.draft).toBe('second')
    expect(main.api.getDraftText(ID)).toBe('second')
    await act(async () => main.api.setDraftText(ID, ''))
    await saveNow()
    expect(meta.draft).toBeUndefined()
  })
})

it('loading the bytes of a file does not make a lost save a known one', async () => {
  withDraft('', 'f1')
  const main = await openWindow()
  const save = slowSave()
  await act(async () => main.api.setDraftText(ID, 'second'))
  await saveNow()
  await act(async () => save.lose())
  await opened(main)
  await act(async () => main.api.setDraftText(ID, ''))
  await saveNow()
  expect(meta.draft).toBeUndefined()
})

describe('passing a chat on to a window that may have read the draft before', () => {
  const passOn = async (view: { api: ConversationsApi }) => {
    let passed: PassedOn = { changed: false }
    await act(async () => {
      passed = await view.api.passOnDraft(ID)
    })
    return passed
  }

  /** The window with the chat has saved `mine` and stopped; `main` starts. */
  const stopped = async (mine: string, ...files: string[]) => {
    const own = await openWindow()
    await act(async () => {
      own.api.setDraftText(ID, mine)
      own.api.setDraftAttachments(ID, files.map(chipOf))
    })
    await saveNow()
    return { own, main: await openWindow() }
  }
  const wakes = async (own: Window, main: Window) => {
    const { changed, unsaved } = await passOn(main)
    expect(changed).toBe(true)
    await act(async () => own.api.takeBackDraft(ID, unsaved))
  }
  const names = (view: Window) =>
    view.api.getDraftAttachments(ID)?.map((a) => a.attachmentId) ?? []

  it('carries words that are saved already, and what they were written over', async () => {
    withDraft('old')
    const main = await openWindow()
    await act(async () => main.api.setDraftText(ID, 'mine'))
    await saveNow()
    expect(main.api.unsavedDraft(ID)).toBeNull()
    const { changed, unsaved } = await passOn(main)
    expect(changed).toBe(true)
    expect(unsaved).toMatchObject({ text: 'mine', saved: true })
    expect(unsaved?.bases?.map((base) => base.text)).toContain('old')
  })

  it('an edited draft is there once, not beside its old version', async () => {
    const { own, main } = await stopped('one two three', 'f1', 'f2')
    await act(async () => {
      main.api.setDraftText(ID, 'one 2 three')
      main.api.setDraftAttachments(ID, [chipOf('f2')], { reason: 'edit' })
    })
    await saveNow()
    await wakes(own, main)
    expect(own.api.getDraftText(ID)).toBe('one 2 three')
    expect(names(own)).toEqual(['f2'])
    expect(meta).toMatchObject({
      draft: 'one 2 three',
      draft_attachments: [{ attachment_id: 'f2' }],
    })
  })

  it('also when it was saved on the way, and typed in since', async () => {
    const { own, main } = await stopped('one two three')
    await act(async () => main.api.setDraftText(ID, 'one 2 three'))
    await saveNow()
    await act(async () => main.api.setDraftText(ID, 'one 2 three four'))
    await wakes(own, main)
    expect(own.api.getDraftText(ID)).toBe('one 2 three four')
  })

  it('a message sent from here stays sent, with its files', async () => {
    const { own, main } = await stopped('one two three', 'f1')
    await act(async () => {
      main.api.setDraftText(ID, '')
      main.api.setDraftAttachments(ID, [], { reason: 'submit' })
    })
    await saveNow()
    await wakes(own, main)
    expect(own.api.getDraftText(ID)).toBeUndefined()
    expect(names(own)).toEqual([])
    expect(meta.draft).toBeUndefined()
  })

  it('files alone follow the same rule: taken out stays out', async () => {
    const { own, main } = await stopped('', 'f1', 'f2')
    await act(async () =>
      main.api.setDraftAttachments(ID, [chipOf('f1')], { reason: 'edit' }),
    )
    await saveNow()
    await wakes(own, main)
    expect(names(own)).toEqual(['f1'])
  })

  it('a message sent from a third window since does not come back', async () => {
    withDraft('')
    const main = await openWindow()
    await act(async () => {
      main.api.setDraftText(ID, 'hello')
      main.api.setDraftAttachments(ID, [chipOf('f1')])
    })
    await saveNow()
    // Sent there: the session's draft is empty, and this window doesn't know.
    withDraft('')
    const own = await openWindow()
    await wakes(own, main)
    expect(own.api.getDraftText(ID)).toBeUndefined()
    expect(names(own)).toEqual([])
    expect(meta.draft).toBe('')
  })

  it('words the other window saved over without knowing are both kept', async () => {
    withDraft('old')
    const own = await openWindow()
    const main = await openWindow()
    await act(async () => {
      main.api.setDraftText(ID, 'from here')
      main.api.setDraftAttachments(ID, [chipOf('f1')])
    })
    await saveNow()
    await act(async () => {
      own.api.setDraftText(ID, 'from there')
      own.api.setDraftAttachments(ID, [chipOf('f2')])
    })
    await saveNow()
    await wakes(own, main)
    expect(own.api.getDraftText(ID)).toBe('from here\n\nfrom there')
    expect(names(own).sort()).toEqual(['f1', 'f2'])
  })

  it('files touched without a word do not bring old words along', async () => {
    withDraft('hello')
    const main = await openWindow()
    await act(async () => main.api.setDraftAttachments(ID, [chipOf('f1')]))
    // Not saved yet, and the words were sent elsewhere.
    withDraft('')
    const own = await openWindow()
    await wakes(own, main)
    expect(own.api.getDraftText(ID)).toBeUndefined()
    expect(names(own)).toEqual(['f1'])
  })

  it('files without a word are carried as well', async () => {
    const main = await openWindow()
    await act(async () => main.api.setDraftAttachments(ID, [chip()]))
    await saveNow()
    expect(meta).toMatchObject({
      draft_attachments: [{ attachment_id: 'stored-chip-1' }],
    })
    expect(main.api.unsavedDraft(ID)).toBeNull()
    const { changed, unsaved } = await passOn(main)
    expect(changed).toBe(true)
    expect(unsaved).toMatchObject({
      files: [{ attachmentId: 'stored-chip-1' }],
      saved: true,
    })
  })
})

describe('a window that gets its chat back while its own words are being saved', () => {
  const settled = () =>
    act(async () => new Promise((resolve) => setTimeout(resolve, 600)))

  it('keeps the joined draft: the timer of its last key is off', async () => {
    const main = await openWindow()
    await act(async () => {
      main.api.setDraftText(ID, 'typed here')
      main.api.setDraftAttachments(ID, [chipOf('f1')])
    })
    await act(async () =>
      main.api.takeBackDraft(ID, {
        text: 'from the other window',
        files: [{ ...file, id: 'f2', attachmentId: 'f2' }],
        bases: [{ text: '' }],
      }),
    )
    await settled()
    const joined = 'from the other window\n\ntyped here'
    expect(main.api.getDraftText(ID)).toBe(joined)
    expect(meta.draft).toBe(joined)
    const ids = meta.draft_attachments?.map((a) => a.attachment_id)
    expect(ids?.sort()).toEqual(['f1', 'f2'])
  })

  it('and no save that was still waiting for another one comes after it', async () => {
    const main = await openWindow()
    const slow = slowSave()
    await act(async () => main.api.setDraftText(ID, 'typed'))
    await saveNow()
    await act(async () => main.api.setDraftText(ID, 'typed here'))
    await saveNow()
    let done: Promise<void> | undefined
    await act(async () => {
      done = main.api.takeBackDraft(ID, {
        text: 'from the other window',
        bases: [{ text: '' }],
      })
      await new Promise((resolve) => setTimeout(resolve, 5))
      slow.land()
      await done
    })
    await settled()
    expect(meta.draft).toBe('from the other window\n\ntyped here')
  })
})

describe('words that reach the draft while another window hands its own over', () => {
  /** The session is read, and answers when the test says so. */
  const slowRead = () => {
    let answer = () => {}
    vi.mocked(getSession).mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          answer = () => resolve({ ...meta })
        }),
    )
    return () => answer()
  }
  const tick = () => new Promise((resolve) => setTimeout(resolve, 5))
  const theirs = { text: 'from the other window', bases: [{ text: '' }] }
  const both = 'from the other window\n\nnot sent after all'

  it('a message that fails in that moment is kept', async () => {
    const main = await openWindow()
    const sent = beginChatSend(ID)
    const read = slowRead()
    await act(async () => {
      const done = main.api.takeBackDraft(ID, theirs)
      await tick()
      main.api.setDraftText(ID, 'not sent after all')
      sent()
      await tick()
      read()
      await done
    })
    expect(main.api.getDraftText(ID)).toBe(both)
    expect(meta.draft).toBe(both)
  })

  it('and an answer that waited in the composer that goes', async () => {
    const main = await openWindow()
    await act(async () => {
      const done = main.api.takeBackDraft(ID, theirs)
      // The composer is taken off the page a moment later.
      await Promise.resolve()
      await Promise.resolve()
      queueMicrotask(() => main.api.setDraftText(ID, 'not sent after all'))
      await done
    })
    expect(main.api.getDraftText(ID)).toBe(both)
  })

  it('a file stored in that moment is in the draft, and saves nothing over it', async () => {
    const main = await openWindow()
    let store = () => {}
    vi.mocked(uploadAttachments).mockImplementationOnce(
      (_id, files) =>
        new Promise((resolve) => {
          store = () =>
            resolve({
              blocks: [],
              uploaded: files.map(({ id }) => ({ id, attachmentId: 'late' })),
              failures: [],
            })
        }),
    )
    await act(async () => {
      main.api.setDraftText(ID, 'typed here')
      main.api.setDraftAttachments(ID, [chip()])
    })
    const read = slowRead()
    await act(async () => {
      const done = main.api.takeBackDraft(ID, theirs)
      await tick()
      store()
      await tick()
      read()
      await done
      await new Promise((resolve) => setTimeout(resolve, 600))
    })
    expect(meta).toMatchObject({
      draft: 'from the other window\n\ntyped here',
      draft_attachments: [{ attachment_id: 'late' }],
    })
  })
})

describe('a window closed while the draft of a message it sent is being saved', () => {
  it('says that the draft is empty, words and files', async () => {
    const own = await openWindow()
    // Sent before: what was saved last is an empty draft.
    await act(async () => {
      own.api.setDraftText(ID, 'first')
      own.api.setDraftAttachments(ID, [])
    })
    await saveNow()
    await act(async () => own.api.setDraftText(ID, ''))
    await saveNow()
    const slow = slowSave()
    await act(async () => {
      own.api.setDraftText(ID, 'second')
      own.api.setDraftAttachments(ID, [chipOf('f1')])
    })
    await saveNow()
    await act(async () => {
      own.api.setDraftText(ID, '')
      own.api.setDraftAttachments(ID, [], { reason: 'submit' })
    })
    const unsaved = own.api.unsavedDraft(ID) ?? undefined
    const main = await openWindow()
    await act(async () => slow.land())
    await act(async () => main.api.takeBackDraft(ID, unsaved))
    expect(main.api.getDraftText(ID)).toBeUndefined()
    expect(main.api.getDraftAttachments(ID)).toBeUndefined()
    expect(meta.draft).toBeUndefined()
  })
})

it('keeps the last words of a window while the sessions are away', async () => {
  withDraft('hello', 'f1')
  const main = await openWindow()
  await main.away()
  await act(async () =>
    main.api.takeBackDraft(ID, {
      text: 'hello and more',
      files: [file, { ...file, id: 'f2', attachmentId: 'f2' }],
      bases: [{ text: 'hello', attachmentIds: ['f1'] }],
    }),
  )
  expect(main.api.getDraftText(ID)).toBe('hello and more')
  const ids = main.api.getDraftAttachments(ID)?.map((a) => a.attachmentId)
  expect(ids).toEqual(['f1', 'f2'])
  // Whoever has the chat next gets them.
  expect(main.api.unsavedDraft(ID)?.text).toBe('hello and more')
})

describe('when the server is slow or gone', () => {
  it('saves the last words before it looks for the chat in its list', async () => {
    vi.mocked(listSessions).mockResolvedValue([])
    const main = await openWindow()
    vi.useFakeTimers()
    try {
      let done: Promise<void> | undefined
      await act(async () => {
        done = main.api.takeBackDraft(ID, { text: 'last words' })
        await vi.advanceTimersByTimeAsync(0)
      })
      expect(meta.draft).toBe('last words')
      await act(async () => {
        await vi.advanceTimersByTimeAsync(5_000)
        await done
      })
    } finally {
      vi.useRealTimers()
    }
  })

  it('shows the words of the other window when they could not be saved', async () => {
    const main = await openWindow()
    vi.mocked(setSessionDraft).mockRejectedValue(new Error('disk full'))
    await act(async () =>
      main.api.takeBackDraft(ID, { text: 'last words', files: [file] }),
    )
    expect(main.api.getDraftText(ID)).toBe('last words')
    expect(main.api.getDraftAttachments(ID)).toMatchObject([file])
    // Still to be saved: whoever has the chat next gets them.
    expect(main.api.unsavedDraft(ID)?.text).toBe('last words')
  })

  it('keeps them for a chat its list does not have either', async () => {
    vi.mocked(listSessions).mockResolvedValue([])
    const main = await openWindow()
    vi.mocked(setSessionDraft).mockRejectedValue(new Error('disk full'))
    vi.useFakeTimers()
    try {
      await act(async () => {
        const done = main.api.takeBackDraft(ID, { text: 'last words' })
        await vi.advanceTimersByTimeAsync(5_100)
        await done
      })
    } finally {
      vi.useRealTimers()
    }
    expect(main.api.getDraftText(ID)).toBe('last words')
  })

  it('waits for a file that is being stored', async () => {
    const main = await openWindow()
    let store = () => {}
    vi.mocked(uploadAttachments).mockImplementation(
      (_id, files) =>
        new Promise((resolve) => {
          store = () =>
            resolve({
              blocks: [],
              uploaded: files.map(({ id }) => ({ id, attachmentId: 'late' })),
              failures: [],
            })
        }),
    )
    await act(async () => main.api.setDraftAttachments(ID, [chip()]))
    const over = vi.fn()
    let done: Promise<void> | undefined
    await act(async () => {
      done = main.api.handOverDraft(ID).then(over)
      await new Promise((resolve) => setTimeout(resolve, 5))
    })
    expect(over).not.toHaveBeenCalled()
    await act(async () => {
      store()
      await done
    })
    expect(meta).toMatchObject({
      draft_attachments: [{ attachment_id: 'late' }],
    })
  })

  it('waits for a save that is running, and passes on what came after it', async () => {
    const main = await openWindow()
    await act(async () => main.api.setDraftText(ID, 'first'))
    let release = () => {}
    vi.mocked(setSessionDraft).mockImplementationOnce(
      () => new Promise((resolve) => (release = () => resolve({} as never))),
    )
    // A hidden tab saves at once.
    await act(async () => {
      vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden')
      document.dispatchEvent(new Event('visibilitychange'))
    })
    await act(async () => main.api.setDraftText(ID, 'first and second'))
    const passed = vi.fn()
    let done: Promise<void> | undefined
    await act(async () => {
      done = main.api.passOnDraft(ID).then(passed)
      await new Promise((resolve) => setTimeout(resolve, 5))
    })
    expect(passed).not.toHaveBeenCalled()
    await act(async () => {
      release()
      await done
    })
    expect(passed).toHaveBeenCalledWith({
      changed: true,
      unsaved: {
        text: 'first and second',
        // As it was read first, and as it was saved last.
        bases: [{ text: '', attachmentIds: [] }, { text: 'first' }],
      },
    })
    // The window with the chat writes it: this one's timer is off.
    await act(async () => new Promise((resolve) => setTimeout(resolve, 600)))
    // (Others may still fire: they are earlier tests' windows.)
    const saved = vi.mocked(setSessionDraft).mock.calls.map((c) => c[1])
    expect(saved).not.toContain('first and second')
    vi.restoreAllMocks()
  })

  it('keeps a file that could not be stored for when the chat is back', async () => {
    const main = await openWindow()
    vi.mocked(uploadAttachments).mockResolvedValue({
      blocks: [],
      uploaded: [],
      failures: [],
    })
    await act(async () => {
      main.api.setDraftText(ID, 'look at')
      main.api.setDraftAttachments(ID, [chip()])
    })
    await act(async () => {
      expect(await main.api.passOnDraft(ID)).toMatchObject({
        unsaved: { text: 'look at' },
      })
    })
    withDraft('look at this')
    await act(async () => main.api.takeBackDraft(ID))
    expect(main.api.getDraftText(ID)).toBe('look at this')
    expect(main.api.getDraftAttachments(ID)).toMatchObject([
      { name: 'notes.txt' },
    ])
  })
})

it("a chat's own window is on that chat, and the main window's choice stays", async () => {
  saveActiveId('another')
  setChatWindowSessionForTests(ID)
  const own = await openWindow()
  expect(own.api.activeId).toBe(ID)
  expect(loadActiveId()).toBe('another')
})
