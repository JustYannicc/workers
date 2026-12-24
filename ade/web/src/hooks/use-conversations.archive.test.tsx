// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import {
  NO_CHAT_CAPABILITIES,
  setChatCapabilitiesForTests,
} from '@/lib/chat-capabilities'
import { getIiiClient } from '@/lib/iii-client'
import {
  fetchTranscriptTail,
  getSession,
  listArchivedSessions,
  listSessions,
  setSessionArchived,
} from '@/lib/sessions/api'
import { subscribeSessionDirectory } from '@/lib/sessions/events'
import type { SessionMeta } from '@/lib/sessions/types'
import { type ConversationsApi, useConversations } from './use-conversations'

vi.mock('@/lib/iii-client', () => ({ getIiiClient: vi.fn() }))
vi.mock('@/lib/sessions/api', async (original) => ({
  ...(await original<typeof import('@/lib/sessions/api')>()),
  listSessions: vi.fn(),
  listArchivedSessions: vi.fn(),
  setSessionArchived: vi.fn(),
  getSession: vi.fn(),
  fetchTranscriptTail: vi.fn(),
}))
vi.mock('@/lib/sessions/events', () => ({
  subscribeSessionDirectory: vi.fn(() => () => {}),
  subscribeSessionTranscript: () => () => {},
}))

let api: ConversationsApi
let root: Root

const session = (id: string, archived_at?: number): SessionMeta => ({
  session_id: id,
  title: id,
  description: '',
  status: 'done',
  metadata: archived_at === undefined ? {} : { archived_at },
  created_at: 1,
  updated_at: 1,
  message_count: 2,
})

function Probe() {
  api = useConversations(undefined, false, true)
  return null
}
async function boot(archive = true) {
  setChatCapabilitiesForTests({
    ...NO_CHAT_CAPABILITIES,
    loaded: true,
    archive,
  })
  root = createRoot(document.createElement('div'))
  await act(async () => root.render(<Probe />))
  await act(async () => {})
}

const listed = () => api.conversations.filter((c) => !c.draft).map((c) => c.id)
const archived = () => api.archivedConversations.chats.map((c) => c.id)
const set = (id: string, to: boolean) => api.archivedConversations.set(id, to)
/** What any device does to a chat's archive mark reaches this one as an event. */
const heard = (id: string, at: number | undefined, timestamp: number) =>
  act(async () =>
    vi
      .mocked(subscribeSessionDirectory)
      .mock.calls.at(-1)?.[1]
      .onMetaUpdated?.({
        session_id: id,
        title: id,
        description: '',
        metadata: at === undefined ? {} : { archived_at: at },
        timestamp,
      } as never),
  )

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.clearAllMocks()
  localStorage.clear()
  vi.mocked(getIiiClient).mockResolvedValue({
    addConnectionStateListener: (listener: (state: string) => void) => {
      listener('connected')
      return () => {}
    },
  } as never)
  vi.mocked(listSessions).mockResolvedValue([session('a'), session('b')])
  vi.mocked(listArchivedSessions).mockResolvedValue({ sessions: [], end: null })
  vi.mocked(setSessionArchived).mockResolvedValue()
  vi.mocked(getSession).mockImplementation(async (id) => session(id))
  vi.mocked(fetchTranscriptTail).mockResolvedValue({
    items: [],
    hasMore: false,
  })
})
afterEach(async () => {
  await act(async () => root.unmount())
  vi.unstubAllGlobals()
})

describe('archiving a chat', () => {
  it('moves it at the click, and asks the engine without a date', async () => {
    await boot()
    let answer = () => {}
    vi.mocked(setSessionArchived).mockReturnValue(
      new Promise((resolve) => {
        answer = resolve
      }),
    )
    let done: ReturnType<typeof set> | undefined
    await act(async () => {
      done = set('b', true)
    })
    expect(setSessionArchived).toHaveBeenCalledExactlyOnceWith('b', true)
    expect([listed(), archived()]).toEqual([['a'], ['b']])
    await act(async () => answer())
    expect(await done).toEqual({ archived: true })
    expect([listed(), archived()]).toEqual([['a'], ['b']])
  })

  it('puts it back when the engine refuses, and hands on why', async () => {
    await boot()
    const refused = { code: 'session/invalid_request', message: 'a sub-agent' }
    vi.mocked(setSessionArchived).mockRejectedValue(refused)
    let result: unknown
    await act(async () => {
      result = await set('b', true)
    })
    expect(result).toEqual({ archived: false, error: refused })
    expect([listed().sort(), archived()]).toEqual([['a', 'b'], []])
  })

  it('keeps the open chat open, and lets go of one archived elsewhere', async () => {
    await boot()
    await act(async () => api.select('b'))
    await act(async () => void (await set('b', true)))
    expect(api.active?.id).toBe('b')
    await act(async () => api.select('a'))
    expect(api.active?.id).toBe('a')
    await act(async () => void (await set('b', false)))
    await act(async () => api.select('b'))
    await act(async () => api.select('a'))
    await heard('a', 50, 50)
    expect(api.active?.id).not.toBe('a')
  })

  it('does not jump when the archive is heard of after it was undone', async () => {
    await boot()
    const answers: (() => void)[] = []
    vi.mocked(setSessionArchived).mockImplementation(
      () => new Promise((resolve) => answers.push(resolve)),
    )
    await act(async () => void set('b', true))
    await act(async () => void set('b', false))
    await heard('b', 100, 100)
    expect(archived()).toEqual([])
    await act(async () => answers.shift()?.())
    await act(async () => answers.shift()?.())
    await heard('b', undefined, 101)
    expect([listed().sort(), archived()]).toEqual([['a', 'b'], []])
    expect(vi.mocked(setSessionArchived).mock.calls).toEqual([
      ['b', true],
      ['b', false],
    ])
  })
})

describe('the archive', () => {
  it('lists what any device archived, the last one first, page by page', async () => {
    vi.mocked(listArchivedSessions)
      .mockResolvedValueOnce({
        sessions: [session('new', 30), session('mid', 20)],
        end: 'next',
      })
      .mockResolvedValueOnce({ sessions: [session('old', 10)], end: null })
    await boot()
    expect([listed(), archived()]).toEqual([
      ['a', 'b'],
      ['new', 'mid'],
    ])
    expect(api.archivedConversations.hasMore).toBe(true)
    await act(async () => api.archivedConversations.load())
    expect(listArchivedSessions).toHaveBeenLastCalledWith('next')
    expect(archived()).toEqual(['new', 'mid', 'old'])
    expect(api.archivedConversations.hasMore).toBe(false)
    // Another device files one more, and takes one out.
    vi.mocked(listSessions).mockResolvedValue([session('b'), session('mid')])
    await heard('a', 40, 40)
    await heard('mid', undefined, 41)
    expect(archived()).toEqual(['a', 'new', 'old'])
    expect(listed()).toContain('mid')
  })

  it('opens an archived chat where the others open', async () => {
    vi.mocked(listArchivedSessions).mockResolvedValue({
      sessions: [session('old', 10)],
      end: null,
    })
    await boot()
    await act(async () => api.select('old'))
    expect(api.active?.id).toBe('old')
    expect(listed()).toEqual(['a', 'b'])
  })

  it('says so when it cannot be read, and reads it again when asked', async () => {
    vi.mocked(listArchivedSessions).mockRejectedValueOnce(new Error('offline'))
    await boot()
    expect(api.archivedConversations.failed).toBe(true)
    expect(listed()).toEqual(['a', 'b'])
    vi.mocked(listArchivedSessions).mockResolvedValue({
      sessions: [session('old', 10)],
      end: null,
    })
    await act(async () => api.archivedConversations.load())
    expect(api.archivedConversations.failed).toBe(false)
    expect(archived()).toEqual(['old'])
  })

  it('asks an engine without one for nothing', async () => {
    await boot(false)
    let result: unknown
    await act(async () => {
      result = await set('b', true)
    })
    expect(result).toBeNull()
    expect(api.archivedConversations.available).toBe(false)
    expect(listArchivedSessions).not.toHaveBeenCalled()
    expect(setSessionArchived).not.toHaveBeenCalled()
    expect(listed()).toEqual(['a', 'b'])
  })
})
