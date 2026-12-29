import { useEffect, useRef, useState } from 'react'
import { readOpenAtYourMessage } from '@/lib/open-at-your-message'
import { entryIdOfMessage } from '@/lib/sessions/entry-mapper'
import type { Message } from '@/types/chat'
import { CHECKLIST_SUFFIX } from './checklist/checklist'
import { isYourMessage, readReadingPlace } from './reading-place'

/** A chat doesn't stay hidden for longer than this for its place's sake. */
const LONGEST_WAIT_MS = 3000
/** Nor for more pages than this on the way to the person's last message: in a
 *  chat that a schedule writes in there may be none for a long way. */
const MOST_PAGES = 4

/**
 * A chat left in older history opens with its newest page only. This loads the
 * pages back to the place it was left at, once, or page by page back to the
 * person's last message, if chats open there: a long answer alone can fill the
 * newest one. True while they are on their way: the chat shows after that, or
 * it would open somewhere else and jump.
 */
export function useLoadReadingPlace({
  chat,
  messages,
  hydrated,
  hasMore,
  outranked,
  byAgent,
  loadBackTo,
}: {
  chat: string
  messages: readonly Message[]
  hydrated: boolean
  hasMore: boolean
  /** Something else says where this chat opens. */
  outranked: boolean
  /** A sub-agent's: nobody wrote in it, so there is nothing to look for. */
  byAgent: boolean
  /** Without an entry: one page. */
  loadBackTo: ((entryId?: string) => Promise<void>) | undefined
}): boolean {
  const [place] = useState(() => readReadingPlace(chat))
  const [yours] = useState(() => !place && !byAgent && readOpenAtYourMessage())
  const [settled, setSettled] = useState(place === null && !yours)
  const waiting =
    !settled &&
    hydrated &&
    hasMore &&
    !outranked &&
    loadBackTo !== undefined &&
    !messages.some(
      (message) =>
        (yours && isYourMessage(message)) ||
        `${message.id}${CHECKLIST_SUFFIX}` === place?.entry ||
        message.id === place?.entry ||
        // It says where the chat opens, too.
        (message.role === 'function-call' && message.pendingApproval),
    )
  const asked = useRef(false)
  const since = useRef(0)
  // One more with each page on the way to the person's message.
  const [pages, setPages] = useState(0)
  const count = messages.length
  const counted = useRef(-1)
  useEffect(() => {
    if (settled || !hydrated) return
    if (!waiting || !loadBackTo) {
      // Decided once, when the chat opens: not when a page lands later.
      setSettled(true)
      return
    }
    if (since.current === 0) since.current = Date.now()
    const timer = setTimeout(
      () => setSettled(true),
      since.current + LONGEST_WAIT_MS - Date.now(),
    )
    if (!asked.current) {
      // Far enough, or the page before brought nothing: it failed, or somebody
      // else asked.
      if (counted.current === count || pages >= MOST_PAGES) {
        clearTimeout(timer)
        setSettled(true)
        return
      }
      counted.current = count
      asked.current = true
      void loadBackTo(place ? entryIdOfMessage(place.entry) : undefined)
        .catch(() => {})
        .then(() => {
          if (place) return setSettled(true)
          asked.current = false
          setPages((n) => n + 1)
        })
    }
    return () => clearTimeout(timer)
  }, [settled, hydrated, waiting, place, loadBackTo, pages, count])
  return waiting
}
