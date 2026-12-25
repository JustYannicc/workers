// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { UnsavedDraft } from '@/hooks/lib/draft-handover'
import { uploadAttachments } from '@/lib/attachments/store'
import { beginChatSend } from '@/lib/chat-sends'
import { getIiiClient } from '@/lib/iii-client'
import {
  fetchTranscriptTail,
  getSession,
  listSessions,
  setSessionDraft,
} from '@/lib/sessions/api'
import type { SessionMeta } from '@/lib/sessions/types'
import type { Attachment } from '@/types/chat'
import { type ConversationsApi, useConversations } from './use-conversations'

/** A draft that moves between windows while a read or a save fails. */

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
  subscribeSessionDirectory: () => () => {},
  subscribeSessionTranscript: () => () => {},
}))

const ID = 's_1'
/** The one session, as the server has it. */
let meta: SessionMeta
const roots: Root[] = []

type Window = { api: ConversationsApi }
async function openWindow() {
  const view = {} as Window
  function Probe() {
    view.api = useConversations(undefined, false, true)
    return null
  }
  const root = createRoot(document.createElement('div'))
  roots.push(root)
  await act(async () => root.render(<Probe />))
  return view
}

/** A chip the session has the bytes of. */
const chip = (id: string): Attachment => ({
  id,
  attachmentId: id,
  name: `${id}.txt`,
  size: 5,
  type: 'text/plain',
})
const land = (text: string | null, ids?: string[]) => {
  meta = {
    ...meta,
    draft: text ?? undefined,
    ...(ids
      ? {
          draft_attachments: ids.map((attachment_id) => ({
            attachment_id,
            name: `${attachment_id}.txt`,
            size: 5,
            mime: 'text/plain',
          })),
        }
      : {}),
  } as unknown as SessionMeta
}
/** What a chat does when it opens a draft with a stored file. */
const opened = (view: Window) =>
  act(async () =>
    view.api.setDraftAttachments(
      ID,
      (view.api.getDraftAttachments(ID) ?? []).map((c) => ({
        ...c,
        file: new File(['hello'], c.name),
      })),
      { reason: 'hydrate' },
    ),
  )
const type = (view: Window, text: string) =>
  act(async () => view.api.setDraftText(ID, text))
const attach = (view: Window, ...ids: string[]) =>
  act(async () => view.api.setDraftAttachments(ID, ids.map(chip)))
/** A hidden tab saves at once. */
const saveNow = () =>
  act(async () => {
    const hidden = vi
      .spyOn(document, 'visibilityState', 'get')
      .mockReturnValue('hidden')
    document.dispatchEvent(new Event('visibilitychange'))
    hidden.mockRestore()
  })
const tick = () => new Promise((resolve) => setTimeout(resolve, 5))

const inComposer = (view: Window) => ({
  words: view.api.getDraftText(ID) ?? '',
  files: (view.api.getDraftAttachments(ID) ?? [])
    .map((a) => a.attachmentId)
    .sort(),
})
const inSession = () => ({
  words: meta.draft ?? '',
  files: (meta.draft_attachments ?? []).map((a) => a.attachment_id).sort(),
})
const failReads = (times: number) => {
  for (let i = 0; i < times; i += 1)
    vi.mocked(getSession).mockRejectedValueOnce(new Error('timed out'))
}
const failSave = () =>
  vi.mocked(setSessionDraft).mockRejectedValueOnce(new Error('timed out'))
const passOn = async (view: Window) => {
  let unsaved: UnsavedDraft | undefined
  await act(async () => {
    unsaved = (await view.api.passOnDraft(ID)).unsaved
  })
  return unsaved
}
const takeBack = (view: Window, unsaved?: UnsavedDraft) =>
  act(async () => view.api.takeBackDraft(ID, unsaved))

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.resetAllMocks()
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
    uploaded: files.map(({ id }) => ({ id, attachmentId: id })),
    failures: [],
  }))
  vi.mocked(setSessionDraft).mockImplementation(async (_id, text, ids) => {
    land(text, ids)
    return {} as never
  })
})

afterEach(async () => {
  // Nothing of this test is saved during the next one.
  await saveNow()
  for (const root of roots.splice(0)) await act(async () => root.unmount())
})

describe('a read that fails', () => {
  it('leaves the files alone that nobody touched', async () => {
    land('hello', ['f1'])
    const own = await openWindow()
    await opened(own)
    await type(own, 'hello you')
    const unsaved = own.api.unsavedDraft(ID) ?? undefined
    const main = await openWindow()
    await act(async () => main.api.handOverDraft(ID))

    failReads(2)
    await takeBack(main, unsaved)
    expect(inComposer(main)).toEqual({ words: 'hello you', files: ['f1'] })
    // And the next move takes nothing out of the session.
    await act(async () => main.api.handOverDraft(ID))
    expect(inSession()).toEqual({ words: 'hello you', files: ['f1'] })
  })

  it('and the words, when only a file was added', async () => {
    land('hello', [])
    const own = await openWindow()
    await attach(own, 'f1')
    const unsaved = own.api.unsavedDraft(ID) ?? undefined
    const main = await openWindow()
    await act(async () => main.api.handOverDraft(ID))

    failReads(2)
    await takeBack(main, unsaved)
    expect(inComposer(main)).toEqual({ words: 'hello', files: ['f1'] })
    await act(async () => main.api.handOverDraft(ID))
    expect(inSession()).toEqual({ words: 'hello', files: ['f1'] })
  })

  it('does so when words of two windows are on the way at once', async () => {
    land('hello', ['f1'])
    const own = await openWindow()
    await opened(own)
    await type(own, 'hello you')
    const first = own.api.unsavedDraft(ID) ?? undefined
    // The next window closes while it still takes them over.
    const next = await openWindow()
    let answer = () => {}
    vi.mocked(getSession).mockImplementationOnce(
      () => new Promise((resolve) => (answer = () => resolve({ ...meta }))),
    )
    let done: Promise<void> | undefined
    await act(async () => {
      next.api.setDraftText(ID, 'and this')
      done = next.api.takeBackDraft(ID, first)
      await tick()
    })
    const unsaved = next.api.unsavedDraft(ID) ?? undefined
    const main = await openWindow()
    await act(async () => main.api.handOverDraft(ID))
    failReads(2)
    await takeBack(main, unsaved)
    expect(inComposer(main).files).toEqual(['f1'])
    expect(inComposer(main).words).toContain('hello you')
    expect(inComposer(main).words).toContain('and this')
    await act(async () => {
      answer()
      await done
    })
  })

  it('does not bring the old version back beside the new one', async () => {
    land('hello')
    const own = await openWindow()
    await type(own, 'goodbye')
    const unsaved = own.api.unsavedDraft(ID) ?? undefined
    const main = await openWindow()
    await act(async () => main.api.handOverDraft(ID))
    failReads(2)
    await takeBack(main, unsaved)
    expect(inComposer(main).words).toBe('goodbye')
    await takeBack(main)
    expect(inComposer(main).words).toBe('goodbye')
    expect(inSession().words).toBe('goodbye')
  })

  it('is no reason to join old and new either when this window closes meanwhile', async () => {
    land('hello')
    const own = await openWindow()
    await type(own, 'goodbye')
    const first = own.api.unsavedDraft(ID) ?? undefined
    // Its list doesn't have the chat, so it goes on looking for a while.
    vi.mocked(listSessions).mockResolvedValue([])
    const next = await openWindow()
    failReads(2)
    vi.useFakeTimers()
    let unsaved: UnsavedDraft | undefined
    try {
      await act(async () => {
        const done = next.api.takeBackDraft(ID, first)
        await vi.advanceTimersByTimeAsync(1_000)
        unsaved = next.api.unsavedDraft(ID) ?? undefined
        await vi.advanceTimersByTimeAsync(5_000)
        await done
      })
    } finally {
      vi.useRealTimers()
    }
    expect(unsaved?.text).toBe('goodbye')
    expect(unsaved?.bases?.map((base) => base.text)).toContain('hello')
  })

  it('leaves the composer as it was when there is nothing else to show', async () => {
    land('hello', ['f1'])
    const main = await openWindow()
    await opened(main)
    failReads(2)
    await act(async () => {
      await expect(main.api.takeBackDraft(ID)).rejects.toThrow('timed out')
    })
    expect(inComposer(main)).toEqual({ words: 'hello', files: ['f1'] })
    // Only looked at: it is still nobody's to write.
    expect(main.api.unsavedDraft(ID)).toBeNull()
  })
})

describe('a file added to a draft without a word', () => {
  const added = async () => {
    land('hello', ['f1'])
    const view = await openWindow()
    await opened(view)
    await attach(view, 'f1', 'f2')
    return view
  }

  it('goes along to the window that has the chat', async () => {
    const main = await added()
    const own = await openWindow()
    await takeBack(own, await passOn(main))
    expect(inComposer(own)).toEqual({ words: 'hello', files: ['f1', 'f2'] })
    expect(inSession()).toEqual({ words: 'hello', files: ['f1', 'f2'] })
  })

  it('stays when the draft is read again', async () => {
    const view = await added()
    await takeBack(view)
    expect(inComposer(view)).toEqual({ words: 'hello', files: ['f1', 'f2'] })
  })

  it('is mentioned by a window that closes', async () => {
    const view = await added()
    expect(view.api.unsavedDraft(ID)?.files).toHaveLength(2)
  })

  it('and stays here while it is not stored', async () => {
    land('hello', ['f1'])
    vi.mocked(uploadAttachments).mockResolvedValue({
      blocks: [],
      uploaded: [],
      failures: [],
    })
    const view = await openWindow()
    await opened(view)
    const file = new File(['x'], 'new.txt')
    await act(async () =>
      view.api.setDraftAttachments(ID, [
        ...(view.api.getDraftAttachments(ID) ?? []),
        { id: 'new', name: 'new.txt', size: 1, type: 'text/plain', file },
      ]),
    )
    await takeBack(view)
    const names = view.api.getDraftAttachments(ID)?.map((a) => a.name)
    expect(names).toEqual(['f1.txt', 'new.txt'])
  })
})

describe('a message that fails after the draft was read', () => {
  const hanging = async (reads: number) => {
    land('hello')
    const main = await openWindow()
    await type(main, 'typed here')
    await saveNow()
    const settled = beginChatSend(ID)
    vi.useFakeTimers()
    try {
      let fail = () => {}
      const late = () =>
        new Promise<void>((resolve) => {
          fail = () => {
            // Back in the draft, ahead of what is there (`ChatView`).
            const typed = main.api.getDraftText(ID)
            main.api.setDraftText(
              ID,
              ['not sent after all', ...(typed ? [typed] : [])].join('\n\n'),
            )
            main.api.setDraftAttachments(ID, [chip('f9')])
            settled()
            resolve()
          }
        })
      for (let i = 0; i < reads; i += 1)
        vi.mocked(getSession).mockRejectedValueOnce(new Error('timed out'))
      vi.mocked(getSession).mockImplementationOnce(async () => {
        await late()
        if (reads > 0) throw new Error('timed out')
        return { ...meta }
      })
      await act(async () => {
        const done = main.api.takeBackDraft(ID, {
          text: 'from the other window',
          bases: [{ text: 'hello' }],
        })
        // The send hangs longer than anybody waits for it.
        await vi.advanceTimersByTimeAsync(31_000)
        fail()
        await vi.advanceTimersByTimeAsync(6_000)
        await done
      })
    } finally {
      settled()
      vi.useRealTimers()
    }
    return main
  }

  it.each([
    ['read', 0],
    ['could not be read', 1],
  ])(
    'is back in the composer, once: the session was %s',
    async (_what, reads) => {
      const main = await hanging(reads)
      const { words, files } = inComposer(main)
      for (const part of [
        'from the other window',
        'typed here',
        'not sent after all',
      ])
        expect(words.split(part)).toHaveLength(2)
      expect(files).toEqual(['f9'])
      // The next move has it all as well.
      await act(async () => main.api.handOverDraft(ID))
      expect(inSession()).toEqual({ words, files })
    },
  )
})

/** Every way a draft goes from `from` to `to`. */
const WAYS = {
  'is saved and handed over': async (from: Window, to: Window) => {
    // A save that fails leaves it where it was; the person tries again.
    await act(async () =>
      from.api.handOverDraft(ID).catch(() => from.api.handOverDraft(ID)),
    )
    await act(async () =>
      to.api.takeBackDraft(ID).catch(() => to.api.takeBackDraft(ID)),
    )
  },
  'is passed on to the window that has the chat': async (
    from: Window,
    to: Window,
  ) => takeBack(to, await passOn(from)),
  'is what a closing window leaves': async (from: Window, to: Window) =>
    takeBack(to, from.api.unsavedDraft(ID) ?? undefined),
}
const FAILURES = {
  'one read': () => failReads(1),
  'two reads': () => failReads(2),
  'one save': failSave,
}
const CONTENTS = {
  words: async (view: Window) => type(view, 'goodbye'),
  files: async (view: Window) => attach(view, 'f1', 'f2'),
  both: async (view: Window) => {
    await type(view, 'goodbye')
    await attach(view, 'f1', 'f2')
  },
}
const table = Object.keys(WAYS).flatMap((way) =>
  Object.keys(FAILURES).flatMap((failure) =>
    Object.keys(CONTENTS).map((content) => [way, failure, content] as const),
  ),
)
it.each(table)(
  'a draft that %s, while %s fails, keeps %s',
  async (way, failure, content) => {
    land('hello', ['f1'])
    const from = await openWindow()
    await opened(from)
    await CONTENTS[content as keyof typeof CONTENTS](from)
    const to = await openWindow()
    await act(async () => to.api.handOverDraft(ID))
    FAILURES[failure as keyof typeof FAILURES]()
    await WAYS[way as keyof typeof WAYS](from, to)
    const whole = {
      words: content === 'files' ? 'hello' : 'goodbye',
      files: content === 'words' ? ['f1'] : ['f1', 'f2'],
    }
    expect(inComposer(to)).toEqual(whole)
    // Whatever failed before: the next move leaves all of it in the session.
    await act(async () => to.api.handOverDraft(ID))
    expect(inSession()).toEqual(whole)
  },
)
