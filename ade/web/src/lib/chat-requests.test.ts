import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import {
  onChatMoveRequest,
  requestChatMove,
  onFindRequest,
  requestFindInChat,
  takeFindRequest,
} from './chat-requests'

const hit = { entryId: 'e1', words: 'a lantern', word: 'lantern' }

// Prevents: a search bar that opens in another chat, twice, or long afterwards.
it('keeps a hit for its chat, once, until a chat is opened without one', () => {
  const heard = vi.fn()
  const stop = onFindRequest(heard)
  requestFindInChat('a', hit)
  expect(heard).toHaveBeenCalledTimes(1)
  expect(takeFindRequest('b')).toBeNull()
  expect(takeFindRequest('a')).toEqual(hit)
  expect(takeFindRequest('a')).toBeNull()

  requestFindInChat('a', hit)
  requestFindInChat('b', null)
  expect(takeFindRequest('a')).toBeNull()
  stop()
  requestFindInChat('a', hit)
  expect(heard).toHaveBeenCalledTimes(2)

  // It never showed; opened from the sidebar later it opens as always.
  vi.useFakeTimers({ now: Date.now() + 60_000 })
  expect(takeFindRequest('a')).toBeNull()
  vi.useRealTimers()
  requestFindInChat('a', null)
})

beforeEach(() => vi.useFakeTimers())
afterEach(() => vi.useRealTimers())

it('keeps a key pressed before its pane is there, but not for long', () => {
  const moved = vi.fn()
  requestChatMove({ step: 1 })
  vi.advanceTimersByTime(1_000)
  onChatMoveRequest(moved)()
  expect(moved).toHaveBeenCalledExactlyOnceWith({ step: 1 })

  requestChatMove({ step: -1 })
  vi.advanceTimersByTime(60_000)
  onChatMoveRequest(moved)()
  // Nor does it wait for the next pane.
  onChatMoveRequest(moved)()
  expect(moved).toHaveBeenCalledOnce()
})
