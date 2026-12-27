import { useEffect, useRef, useState } from 'react'
import {
  currentSavedCopy,
  savedCopyMayHaveChanged,
  tidySavedCopy,
  writeSavedCopy,
} from '@/lib/saved-copy/current'
import {
  metaFromSavedRow,
  type SavedListRow,
  savedListRows,
} from '@/lib/saved-copy/list'
import type { Conversation } from '@/types/chat'
import { conversationFromMeta } from './use-conversations'

/** At most this often: a reply that streams changes its chat all the time. */
const SAVE_EVERY_MS = 2_000

export interface SavedChatList {
  conversations: Conversation[]
  savedAt: number
}

/**
 * The chat list from the last visit, for the sidebar alone, until the engine
 * has answered for the first time on this page. It never joins the
 * conversations themselves: what works on those (ending old side chats,
 * sending, deleting) must not act on a copy.
 *
 * Used once per page, beside the conversations, so that it is saved whatever
 * is on screen.
 */
export function useSavedChatList({
  enabled,
  connected,
  loading,
  failed,
  conversations,
}: {
  /** On an engine with a session-manager. */
  enabled: boolean
  connected: boolean
  loading: boolean
  /** The list could not be read: what is on screen is not the engine's list. */
  failed: boolean
  conversations: readonly Conversation[]
}): SavedChatList | null {
  const [saved, setSaved] = useState<SavedChatList | null>(null)
  const [answeredOnce, setAnsweredOnce] = useState(false)
  // "Not loading" is an answer only after a question: without a
  // session-manager nothing is ever loading.
  const [askedFor, setAskedFor] = useState(false)
  if (askedFor !== (enabled && (askedFor || loading)))
    setAskedFor(enabled && (askedFor || loading))
  const answered = askedFor && enabled && !loading && !failed
  if (answered && !answeredOnce) setAnsweredOnce(true)

  useEffect(() => {
    // Lost or back: read again who answers.
    void connected
    savedCopyMayHaveChanged()
  }, [connected])
  useEffect(() => tidySavedCopy(), [])

  const waiting = enabled && !answeredOnce
  useEffect(() => {
    if (!waiting) return
    let active = true
    currentSavedCopy()
      .then((copy) => copy?.readList<SavedListRow>())
      .then((list) => {
        if (!active || !list) return
        setSaved({
          conversations: list.value.map((row) =>
            conversationFromMeta(metaFromSavedRow(row)),
          ),
          savedAt: list.savedAt,
        })
      })
      // Rows another version of this page wrote: as if there were none.
      .catch(() => {})
    return () => {
      active = false
    }
  }, [waiting])

  const latest = useRef(conversations)
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null)
  const lastSave = useRef({ at: Number.NEGATIVE_INFINITY, rows: '' })
  useEffect(() => {
    latest.current = conversations
    if (!answered || timer.current) return
    const since = Date.now() - lastSave.current.at
    const wait = since >= 0 ? Math.max(0, SAVE_EVERY_MS - since) : 0
    timer.current = setTimeout(() => {
      timer.current = null
      const rows = savedListRows(latest.current)
      const text = JSON.stringify(rows)
      const now = Date.now()
      const unchanged = text === lastSave.current.rows
      lastSave.current = { at: now, rows: text }
      if (!unchanged) void writeSavedCopy((copy) => copy.writeList(rows, now))
    }, wait)
  }, [answered, conversations])
  useEffect(() => {
    // An answer that is taken back was somebody's who is gone.
    if (answered || !timer.current) return
    clearTimeout(timer.current)
    timer.current = null
  }, [answered])
  useEffect(
    () => () => {
      if (timer.current) clearTimeout(timer.current)
    },
    [],
  )

  return waiting && (loading || failed) ? saved : null
}
