// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { setChatCapabilitiesForTests } from '@/lib/chat-capabilities'
import { beginChatStart } from '@/lib/chat-start'
import { getIiiClient } from '@/lib/iii-client'
import {
  ensureSession,
  fetchTranscriptTail,
  getSession,
  listSessions,
  setSessionDraft,
} from '@/lib/sessions/api'
import { deleteSessionTree } from '@/lib/sessions/delete-tree'
import { subscribeSessionDirectory } from '@/lib/sessions/events'
import { loadUnsentChat } from '@/lib/unsent-chats'
import type { Attachment, UserMessage } from '@/types/chat'
import { type ConversationsApi, useConversations } from './use-conversations'

vi.mock('@/lib/iii-client', () => ({ getIiiClient: vi.fn() }))
vi.mock('@/lib/sessions/api', async (original) => ({
  ...(await original<object>()),
  listSessions: vi.fn(async () => []),
  getSession: vi.fn(async () => null),
  fetchTranscriptTail: vi.fn(async () => ({ items: [], hasMore: false })),
  ensureSession: vi.fn(),
  setSessionDraft: vi.fn(async () => ({})),
}))
vi.mock('@/lib/sessions/delete-tree', async (original) => ({
  ...(await original<object>()),
  deleteSessionTree: vi.fn(async () => ({ deleted_session_ids: [] })),
}))
// The browser's file store: it takes everything.
vi.mock('@/lib/unsent-files', async (original) => {
  const real = await original<typeof import('@/lib/unsent-files')>()
  return {
    ...real,
    keepUnsentFiles: async (_chat: string, files: Attachment[]) => {
      real.markKept(files)
      return true
    },
    loadUnsentFiles: async () => new Map(),
  }
})
vi.mock('@/lib/sessions/events', () => ({
  subscribeSessionDirectory: vi.fn(() => () => {}),
  subscribeSessionTranscript: () => () => {},
}))

let api: ConversationsApi
let root: Root | null = null
function Probe() {
  api = useConversations(undefined, false, true)
  return null
}
/** A fresh mount of the store: what a reload does to it. */
async function boot() {
  if (root) await act(async () => root?.unmount())
  root = createRoot(document.body.appendChild(document.createElement('div')))
  await act(async () => root?.render(<Probe />))
}
const chat = (id: string) => api.conversations.find((c) => c.id === id)
const go: UserMessage = { id: 'm', role: 'user', content: 'Go', createdAt: 1 }
/** What the chat's first send does before the session is asked for. */
async function send(id: string) {
  api.setDraftText(id, 'Go')
  api.beginFirstSend?.(id)
  const begun = beginChatStart(id, go)
  await act(async () => {
    api.setDraftText(id, '')
    api.keepFirstMessage?.(id)
  })
  return begun
}

beforeEach(async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.spyOn(console, 'warn').mockImplementation(() => {})
  vi.clearAllMocks()
  localStorage.clear()
  vi.mocked(getIiiClient).mockResolvedValue({
    addConnectionStateListener: (listener: (state: string) => void) => {
      listener('connected')
      return () => {}
    },
  } as never)
  vi.mocked(listSessions).mockResolvedValue([])
  vi.mocked(setSessionDraft).mockResolvedValue({} as never)
  vi.mocked(getSession).mockResolvedValue(null as never)
  vi.mocked(fetchTranscriptTail).mockResolvedValue({
    items: [],
    hasMore: false,
  } as never)
  // The engine keeps what the session is created with, as it is.
  vi.mocked(ensureSession).mockImplementation(
    async ({ session_id, title, metadata }) =>
      ({
        meta: {
          session_id,
          title,
          description: '',
          status: 'idle',
          metadata,
          created_at: 1,
          updated_at: 1,
          message_count: 0,
        },
      }) as never,
  )
  await boot()
})
afterEach(async () => {
  await act(async () => root?.unmount())
  root = null
  document.body.innerHTML = ''
  setChatCapabilitiesForTests(null)
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

it('stores a chat that starts in a worktree there, in its own project', async () => {
  setChatCapabilitiesForTests({ projects: true })
  const { id } = api.conversations[0]
  await act(async () => api.setWorkingDir(id, '/w/acme'))
  await act(async () =>
    api.ensureSession(id, 'go', {
      workingDir: '/w/acme.chat-1',
      projectId: 'prj_a',
      keepFolder: true,
    }),
  )
  const stored = vi.mocked(ensureSession).mock.calls[0][0].metadata
  expect(stored).toMatchObject({
    fs_scope: { root: '/w/acme.chat-1' },
    project_id: 'prj_a',
    keep_folder: true,
  })
  expect(chat(id)).toMatchObject({
    workingDir: '/w/acme.chat-1',
    projectId: 'prj_a',
    keepFolder: true,
  })
})

it('keeps a name picked while the chat was starting', async () => {
  const { id } = api.conversations[0]
  // The send holds on to what it had when it began.
  const { ensureSession: started } = api
  await act(async () => api.rename(id, 'Fix the parser'))
  await act(async () => started(id, 'go'))
  expect(vi.mocked(ensureSession).mock.calls[0][0].title).toBe('Fix the parser')
})

it('does not hand out a chat that is starting as the new one', async () => {
  const { id } = api.conversations[0]
  const begun = await send(id)
  let other = ''
  await act(async () => {
    other = api.createNew()
  })
  expect(other).not.toBe(id)
  begun?.end()
})

it('brings back the message of a chat that was starting, with its choices', async () => {
  const { id } = api.conversations[0]
  await act(async () => {
    api.setWorkingDir(id, '/w/acme')
    api.pickOwnWorktree(id, true)
  })
  const begun = await send(id)
  expect(loadUnsentChat(id)?.text).toBe('Go')
  // Written on meanwhile: neither is lost, also when that is emptied again.
  await act(async () => api.setDraftText(id, 'and then'))
  expect(loadUnsentChat(id)?.text).toBe('Go\n\nand then')
  await act(async () => api.setDraftText(id, ''))
  expect(loadUnsentChat(id)?.text).toBe('Go')
  // Nor by a change that has nothing to do with the words.
  await act(async () => api.setDraftText(id, 'and then'))
  await act(async () => api.setThinkingLevel(id, 'high'))
  expect(loadUnsentChat(id)?.text).toBe('Go\n\nand then')
  // A second message that comes back is behind the first, not in its place.
  api.endFirstSend?.(id)
  await act(async () => api.setDraftText(id, ''))
  expect(loadUnsentChat(id)?.text).toBe('Go')
  begun?.end()
  await boot()
  expect(chat(id)).toMatchObject({
    draftText: 'Go',
    workingDir: '/w/acme',
    ownWorktree: true,
  })
})

it('keeps the message once when it comes back to the composer', async () => {
  const { id } = api.conversations[0]
  const begun = await send(id)
  await act(async () => api.setDraftText(id, 'and then'))
  begun?.end()
  await act(async () => {
    api.endFirstSend?.(id)
    api.setDraftText(id, 'Go\n\nand then')
  })
  await act(async () => api.setThinkingLevel(id, 'high'))
  expect(loadUnsentChat(id)?.text).toBe('Go\n\nand then')
})

it('keeps a file attached meanwhile behind the message, and drops one taken away', async () => {
  const { id } = api.conversations[0]
  const begun = await send(id)
  const file = {
    id: 'f',
    name: 'a.txt',
    size: 1,
    type: 'text/plain',
    offset: 0,
  }
  const attached = [{ ...file, file: new File(['a'], 'a.txt') }]
  await act(async () => api.setDraftAttachments(id, attached))
  await vi.waitFor(() =>
    expect(loadUnsentChat(id)?.files).toMatchObject([{ id: 'f', offset: 4 }]),
  )
  expect(loadUnsentChat(id)?.text).toBe('Go')
  await act(async () => api.setDraftAttachments(id, []))
  await vi.waitFor(() => expect(loadUnsentChat(id)?.files).toBeUndefined())
  expect(loadUnsentChat(id)?.text).toBe('Go')
  begun?.end()
})

it('does not offer the message again once its session exists', async () => {
  const { id } = api.conversations[0]
  // The draft is still being saved when the page is reloaded.
  vi.mocked(setSessionDraft).mockReturnValue(new Promise(() => {}) as never)
  const begun = await send(id)
  await act(async () => api.setDraftText(id, 'and then'))
  await act(async () => api.ensureSession(id, 'Go'))
  begun?.end()
  expect(loadUnsentChat(id)?.text).toBe('and then')
})

it('makes no second session for a chat another window has started', async () => {
  const { id } = api.conversations[0]
  await act(async () => api.ensureSession(id, 'Go'))
  await expect(
    api.ensureSession(id, 'Go', { workingDir: '/w/acme.chat-2' }),
  ).rejects.toThrow('another window')
  expect(vi.mocked(ensureSession)).toHaveBeenCalledOnce()
})

it('keeps a message that never stood in the composer, ahead of the draft', async () => {
  const { id } = api.conversations[0]
  await act(async () => api.setDraftText(id, 'a draft'))
  api.beginFirstSend?.(id)
  const begun = beginChatStart(id, go)
  await act(async () => api.keepFirstMessage?.(id))
  expect(loadUnsentChat(id)?.text).toBe('Go\n\na draft')
  begun?.end()
})

/** What another window of this browser does to a chat's record. */
async function elsewhere(id: string, text: string | null) {
  const key = `iii-unsent-chat:${id}`
  if (text === null) localStorage.removeItem(key)
  else
    localStorage.setItem(key, JSON.stringify({ ...loadUnsentChat(id), text }))
  window.dispatchEvent(new StorageEvent('storage', { key }))
  // Longer than a window waits before it follows.
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 400))
  })
}
const kept = () =>
  Object.keys(localStorage)
    .filter((key) => key.startsWith('iii-unsent-chat:'))
    .map((key) => JSON.parse(localStorage.getItem(key) ?? '{}').text)

it('sends its message while another window writes in the chat, and loses neither', async () => {
  const { id } = api.conversations[0]
  const begun = await send(id)
  await act(async () => api.setDraftText(id, 'and then'))
  for (const text of ['Go fur', 'Go further', 'something else']) {
    await elsewhere(id, text)
    // Not answered: the other window would answer again.
    expect(kept()).toEqual([text])
    expect(api.getDraftText(id)).toBe('and then')
  }
  await act(async () => api.ensureSession(id, 'Go'))
  begun?.end()
  await vi.waitFor(() =>
    expect(vi.mocked(setSessionDraft).mock.calls.at(-1)?.slice(0, 2)).toEqual([
      id,
      'and then',
    ]),
  )
  // Theirs is one chat of its own.
  await vi.waitFor(() => expect(kept()).toEqual(['something else']))
  expect(loadUnsentChat(id)).toBeNull()
})

it.each([
  ['words of its own', 'something else', ['something else']],
  // It only picked another model there, say.
  ['nothing but the message', 'Go', []],
])(
  'keeps what another window has when nothing was typed here: %s',
  async (_, theirs, left) => {
    const { id } = api.conversations[0]
    const begun = await send(id)
    await elsewhere(id, theirs)
    await act(async () => api.ensureSession(id, 'Go'))
    begun?.end()
    await vi.waitFor(() => expect(kept()).toEqual(left))
    expect(loadUnsentChat(id)).toBeNull()
    expect(vi.mocked(setSessionDraft)).not.toHaveBeenCalled()
  },
)

it('does not set its own message aside when another window wrote it once more', async () => {
  const { id } = api.conversations[0]
  const begun = await send(id)
  await act(async () => api.setDraftText(id, 'and then'))
  await elsewhere(id, 'Go\n\nand then ')
  await act(async () => api.ensureSession(id, 'Go'))
  begun?.end()
  await vi.waitFor(() => expect(kept()).toEqual([]))
  expect(api.getDraftText(id)).toBe('and then')
})

it('leaves nothing of a deleted chat, whatever another window changed in it', async () => {
  const { id } = api.conversations[0]
  const begun = await send(id)
  await act(async () => api.setDraftText(id, 'and then'))
  await elsewhere(id, 'Go\n\nand then')
  await act(async () => api.remove(id))
  begun?.end()
  expect(kept()).toEqual([])
})

it('still knows its message after a second one that was refused', async () => {
  const { id } = api.conversations[0]
  const begun = await send(id)
  api.beginFirstSend?.(id)
  api.endFirstSend?.(id)
  await act(async () => api.setDraftText(id, 'more'))
  await elsewhere(id, 'Go\n\nmore ')
  await act(async () => api.ensureSession(id, 'Go'))
  begun?.end()
  await vi.waitFor(() => expect(kept()).toEqual([]))
  expect(api.getDraftText(id)).toBe('more')
})

it('never makes a message sent past the composer a draft, also when the news comes first', async () => {
  const { id } = api.conversations[0]
  api.beginFirstSend?.(id)
  const begun = beginChatStart(id, go)
  await act(async () => api.keepFirstMessage?.(id))
  expect(loadUnsentChat(id)?.text).toBe('Go')
  const events = vi.mocked(subscribeSessionDirectory).mock.calls.at(-1)?.[1]
  const answer = vi.mocked(ensureSession).getMockImplementation()
  vi.mocked(ensureSession).mockImplementation(async (input) => {
    await act(async () =>
      events?.onCreated?.({ session_id: id, created_at: 1 } as never),
    )
    return answer?.(input) as never
  })
  await act(async () => api.ensureSession(id, 'Go'))
  begun?.end()
  await vi.waitFor(() => expect(loadUnsentChat(id)).toBeNull())
  expect(api.getDraftText(id) ?? '').toBe('')
  expect(vi.mocked(setSessionDraft)).not.toHaveBeenCalled()
})

it('goes on when another window discards the chat that starts here', async () => {
  const { id } = api.conversations[0]
  const begun = await send(id)
  await elsewhere(id, null)
  expect(chat(id)).toBeDefined()
  await act(async () => api.ensureSession(id, 'Go'))
  begun?.end()
  expect(vi.mocked(ensureSession)).toHaveBeenCalledOnce()
  expect(kept()).toEqual([])
})

it('gives the same words typed again to the session too', async () => {
  const { id } = api.conversations[0]
  const begun = await send(id)
  await act(async () => api.setDraftText(id, 'Go'))
  await act(async () => api.ensureSession(id, 'Go'))
  begun?.end()
  await vi.waitFor(() =>
    expect(vi.mocked(setSessionDraft).mock.calls.at(-1)?.slice(0, 2)).toEqual([
      id,
      'Go',
    ]),
  )
})

it('gives what was typed while it started to the session, without the message', async () => {
  const { id } = api.conversations[0]
  const begun = await send(id)
  await act(async () => api.setDraftText(id, 'and then'))
  await act(async () => api.ensureSession(id, 'Go'))
  begun?.end()
  await vi.waitFor(() =>
    expect(vi.mocked(setSessionDraft).mock.calls.at(-1)?.slice(0, 2)).toEqual([
      id,
      'and then',
    ]),
  )
  expect(api.getDraftText(id)).toBe('and then')
  await vi.waitFor(() => expect(loadUnsentChat(id)).toBeNull())
})

it('stops a chat that is deleted while it starts, and makes no session', async () => {
  const { id } = api.conversations[0]
  const begun = await send(id)
  await act(async () => api.remove(id))
  await expect(begun?.stopped).resolves.toBe('stopped')
  begun?.end()
  await expect(api.ensureSession(id, 'Go')).rejects.toThrow('deleted')
  expect(vi.mocked(ensureSession)).not.toHaveBeenCalled()
  expect(loadUnsentChat(id)).toBeNull()
})

it('takes away the session of a chat deleted while the engine made it', async () => {
  const { id } = api.conversations[0]
  let made = (_: unknown) => {}
  vi.mocked(ensureSession).mockReturnValue(
    new Promise((resolve) => {
      made = resolve
    }) as never,
  )
  const events = vi.mocked(subscribeSessionDirectory).mock.calls.at(-1)?.[1]
  const ensured = api.ensureSession(id, 'Go')
  await act(async () => api.remove(id))
  // The engine tells everybody before it answers.
  await act(async () =>
    events?.onCreated?.({ session_id: id, created_at: 1 } as never),
  )
  made({ meta: { session_id: id, metadata: {} } })
  await expect(ensured).rejects.toThrow('deleted')
  expect(vi.mocked(deleteSessionTree)).toHaveBeenCalledWith(id)
  expect(chat(id)).toBeUndefined()
})

it("opens a chat in another chat's folder and project, set in one go", async () => {
  let id = ''
  await act(async () => {
    id = api.createNew({ text: '' })
    api.setWorkingDir(id, '/w/acme.chat-1', { keep: true, remember: false })
    void api.moveToProject(id, 'prj_a')
  })
  expect(chat(id)).toMatchObject({
    workingDir: '/w/acme.chat-1',
    keepFolder: true,
    projectId: 'prj_a',
  })
  // Handed back later as a plain new chat, it starts in its own folder.
  await act(async () => api.select('somewhere-else'))
  let again = ''
  await act(async () => {
    again = api.createNew()
  })
  expect(chat(again)?.workingDir).toBeNull()
  expect(chat(again)?.keepFolder).toBeUndefined()
  expect(chat(again)?.sessionMetadata?.project_id).toBeUndefined()
})

it('lets go of a kept folder when a place is picked', async () => {
  const { id } = api.conversations[0]
  const goOn = () => api.setWorkingDir(id, '/w/acme.chat-1', { keep: true })
  await act(async () => goOn())
  expect(chat(id)?.keepFolder).toBe(true)
  await act(async () => api.setWorkingDir(id, '/w/acme.chat-1'))
  expect(chat(id)?.keepFolder).toBeUndefined()
  await act(async () => goOn())
  await act(async () => api.chooseNoProject(id))
  expect(chat(id)?.keepFolder).toBeUndefined()
})
