// @vitest-environment jsdom

import { act, renderHook } from '@testing-library/react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { memoryIndexedDb } from '@/lib/saved-copy/memory-idb'
import { openSavedCopy, type SavedCopy } from '@/lib/saved-copy/store'
import type { Conversation } from '@/types/chat'

const current = vi.hoisted(() => ({ copy: null as unknown }))
vi.mock('@/lib/saved-copy/current', () => ({
  currentSavedCopy: async () => current.copy,
  forgetSavedChats: () => {},
}))

import { useSavedChatList } from './use-saved-chat-list'

const chat = (id: string, extra: Partial<Conversation> = {}) =>
  ({
    id,
    title: `Chat ${id}`,
    status: 'idle',
    messages: [],
    createdAt: 1,
    updatedAt: 2,
    ...extra,
  }) as unknown as Conversation

const loading = { enabled: true, loading: true, failed: false }
const answered = { enabled: true, loading: false, failed: false }
const settle = (ms = 0) => act(() => vi.advanceTimersByTimeAsync(ms))
let copy: SavedCopy

beforeEach(async () => {
  vi.useFakeTimers()
  copy = openSavedCopy('garden', memoryIndexedDb().factory)
  current.copy = copy
})
afterEach(() => {
  vi.useRealTimers()
})

const save = async (conversations: Conversation[]) => {
  const first = renderHook(() =>
    useSavedChatList({ ...answered, conversations }),
  )
  await settle(1_500)
  first.unmount()
}

it('shows the last list until the engine has answered, and then never again', async () => {
  await save([chat('a', { status: 'working' }), chat('b')])
  const { result, rerender } = renderHook(
    (props) => useSavedChatList({ ...props, conversations: [] }),
    { initialProps: loading },
  )
  await settle()
  expect(result.current?.conversations.map((each) => each.id)).toEqual([
    'a',
    'b',
  ])
  expect(result.current?.conversations[0]?.status).toBe('idle')

  rerender(answered)
  expect(result.current).toBeNull()
  rerender(loading)
  expect(result.current).toBeNull()
})

it('keeps the copy, on screen and saved, when the list cannot be read', async () => {
  await save([chat('a')])
  const failed = { enabled: true, loading: false, failed: true }
  const { result } = renderHook(() =>
    useSavedChatList({ ...failed, conversations: [] }),
  )
  await settle(5_000)
  expect(result.current?.conversations).toHaveLength(1)
  expect((await copy.readList())?.value).toHaveLength(1)
})

it('shows nothing that comes after the answer', async () => {
  await save([chat('a')])
  let give: (copy: SavedCopy) => void = () => {}
  current.copy = new Promise<SavedCopy>((resolve) => {
    give = resolve
  })
  const { result, rerender } = renderHook(
    (props) => useSavedChatList({ ...props, conversations: [] }),
    { initialProps: loading },
  )
  rerender(answered)
  give(copy)
  await settle()
  expect(result.current).toBeNull()
})

it('is not there without a copy', async () => {
  current.copy = null
  const { result } = renderHook(() =>
    useSavedChatList({ ...loading, conversations: [] }),
  )
  await settle(5_000)
  expect(result.current).toBeNull()
})
