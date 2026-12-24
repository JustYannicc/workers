// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import {
  NO_CHAT_CAPABILITIES,
  setChatCapabilitiesForTests,
} from '@/lib/chat-capabilities'
import type { ChatGroup } from '@/lib/chat-groups'
import { getIiiClient } from '@/lib/iii-client'
import {
  assignChatGroup,
  deleteChatGroup,
  getSession,
  listChatGroups,
  listGroupedSessions,
  listSessions,
  saveChatGroup,
} from '@/lib/sessions/api'
import { subscribeSessionDirectory } from '@/lib/sessions/events'
import type { SessionMeta } from '@/lib/sessions/types'
import { type ConversationsApi, useConversations } from './use-conversations'

vi.mock('@/lib/iii-client', () => ({ getIiiClient: vi.fn() }))
vi.mock('@/lib/sessions/api', async (original) => ({
  ...(await original<typeof import('@/lib/sessions/api')>()),
  listSessions: vi.fn(),
  listGroupedSessions: vi.fn(),
  listChatGroups: vi.fn(),
  saveChatGroup: vi.fn(),
  assignChatGroup: vi.fn(),
  deleteChatGroup: vi.fn(),
  getSession: vi.fn(),
  fetchTranscriptTail: vi.fn(async () => ({ items: [], hasMore: false })),
}))
vi.mock('@/lib/sessions/events', () => ({
  subscribeSessionDirectory: vi.fn(() => () => {}),
  subscribeSessionTranscript: () => () => {},
}))

const red: ChatGroup = { id: 'g1', name: 'Red', position: 0, revision: 1 }
let api: ConversationsApi
let root: Root

const session = (id: string, chat_group?: ChatGroup): SessionMeta => ({
  session_id: id,
  title: id,
  description: '',
  status: 'done',
  metadata: chat_group ? { chat_group } : {},
  created_at: 1,
  updated_at: 1,
  message_count: 2,
})
function Probe() {
  api = useConversations(undefined, false, true)
  return null
}
async function boot(chatGroups = true) {
  setChatCapabilitiesForTests({
    ...NO_CHAT_CAPABILITIES,
    loaded: true,
    chatGroups,
  })
  root = createRoot(document.createElement('div'))
  await act(async () => root.render(<Probe />))
  await act(async () => {})
}
const groupOf = (id: string) =>
  api.conversations.find((c) => c.id === id)?.chatGroup
const directory = () =>
  vi.mocked(subscribeSessionDirectory).mock.calls.at(-1)?.[1]
const heard = (id: string, group: ChatGroup | undefined, timestamp: number) =>
  act(async () =>
    directory()?.onMetaUpdated?.({
      session_id: id,
      title: id,
      description: '',
      metadata: group ? { chat_group: group } : {},
      timestamp,
    }),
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
  vi.mocked(listSessions).mockResolvedValue([
    session('a', red),
    session('b', red),
    session('c'),
  ])
  vi.mocked(listGroupedSessions).mockResolvedValue({
    sessions: [session('a', red), session('b', red), session('far', red)],
    complete: true,
  })
  vi.mocked(listChatGroups).mockResolvedValue([
    { ...red, session_ids: ['a', 'b', 'far'] },
  ])
  vi.mocked(getSession).mockImplementation(async (id) => session(id))
  vi.mocked(assignChatGroup).mockResolvedValue({ moved: [], missing: [] })
})
afterEach(async () => {
  await act(async () => root.unmount())
  setChatCapabilitiesForTests(null)
  vi.unstubAllGlobals()
})

describe('the groups the engine keeps', () => {
  it('hold chats past the end of the list, and follow every device', async () => {
    await boot()
    expect(groupOf('far')).toEqual(red)
    expect(groupOf('c')).toBeUndefined()
    await heard('c', red, 10)
    expect(groupOf('c')).toEqual(red)
    await heard('c', undefined, 20)
    expect(groupOf('c')).toBeUndefined()
  })

  it('change for all members in one call, on what the person saw', async () => {
    await boot()
    let answer = (_: { group: ChatGroup; missing: string[] }) => {}
    vi.mocked(saveChatGroup).mockReturnValue(
      new Promise((resolve) => {
        answer = resolve
      }),
    )
    const next = { ...red, name: 'Ruby', color: 'rose' }
    await act(async () => void api.grouping.save(next, [], red))
    expect(['a', 'b', 'far'].map((id) => groupOf(id)?.name)).toEqual([
      'Ruby',
      'Ruby',
      'Ruby',
    ])
    const saved = { ...next, revision: 2 }
    await act(async () => answer({ group: saved, missing: [] }))
    expect(vi.mocked(saveChatGroup).mock.calls).toEqual([
      [
        {
          group_id: 'g1',
          name: 'Ruby',
          color: 'rose',
          position: 0,
          revision: 1,
          session_ids: [],
        },
      ],
    ])
    expect(groupOf('far')).toEqual(saved)
  })

  it('show what is there when another device was first', async () => {
    await boot()
    const conflict = { code: 'session/conflict', message: 'read it again' }
    vi.mocked(saveChatGroup).mockRejectedValue(conflict)
    const theirs = { ...red, name: 'Theirs', revision: 2 }
    vi.mocked(listChatGroups).mockResolvedValue([
      { ...theirs, session_ids: ['a', 'b', 'far'] },
    ])
    let result: unknown
    await act(async () => {
      result = await api.grouping.save({ ...red, name: 'Mine' }, [], red)
    })
    expect(result).toEqual({ error: conflict })
    expect(groupOf('a')).toEqual(theirs)
    expect(groupOf('far')).toEqual(theirs)
    // One read says it of all of them.
    expect(getSession).not.toHaveBeenCalled()
  })

  it('go back when a move is refused', async () => {
    await boot()
    vi.mocked(assignChatGroup).mockRejectedValue(new Error('offline'))
    let result: { error?: unknown } = {}
    await act(async () => {
      result = await api.grouping.assign(['c'], red)
    })
    expect(result.error).toBeInstanceOf(Error)
    expect(groupOf('c')).toBeUndefined()
  })

  it('end for every member, also those this page never saw', async () => {
    await boot()
    vi.mocked(deleteChatGroup).mockResolvedValue({
      group: red,
      session_ids: ['a', 'b', 'far', 'archived'],
    })
    let members: string[] = []
    await act(async () => {
      members = (await api.grouping.remove(red)).members
    })
    expect(members).toEqual(['a', 'b', 'far', 'archived'])
    expect(groupOf('a')).toBeUndefined()
  })

  it('are nowhere on an engine without them', async () => {
    await boot(false)
    expect(listGroupedSessions).not.toHaveBeenCalled()
    expect(api.grouping.available).toBe(false)
    expect(api.conversations.every((c) => !('chatGroup' in c))).toBe(true)
  })
})

describe('a new chat in a group', () => {
  const sent = (id: string) =>
    act(async () =>
      directory()?.onCreated?.({
        session_id: id,
        title: id,
        status: 'idle',
        created_at: 5,
      } as never),
    )

  it('joins once its session is there, and only once', async () => {
    await boot()
    let id = ''
    await act(async () => {
      id = api.createNew()
      api.draftGroups.set(id, red)
    })
    expect(assignChatGroup).not.toHaveBeenCalled()
    expect(api.draftGroups.of.get(id)).toEqual(red)
    await sent(id)
    expect(assignChatGroup).toHaveBeenCalledExactlyOnceWith([id], 'g1')
    expect(groupOf(id)).toEqual(red)
    expect(api.draftGroups.of.size).toBe(0)
  })

  it('is a chat without one when "New chat" takes the blank one', async () => {
    await boot()
    let id = ''
    await act(async () => {
      id = api.createNew()
      api.draftGroups.set(id, red)
    })
    await act(async () => {
      expect(api.createNew()).toBe(id)
    })
    await sent(id)
    expect(assignChatGroup).not.toHaveBeenCalled()
  })
})
