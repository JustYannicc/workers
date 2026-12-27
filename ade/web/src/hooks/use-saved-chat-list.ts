import { useEffect, useRef, useState } from 'react'
import { currentSavedCopy } from '@/lib/saved-copy/current'
import {
  metaFromSavedRow,
  type SavedListRow,
  savedListRows,
} from '@/lib/saved-copy/list'
import type { Conversation } from '@/types/chat'
import { conversationFromMeta } from './use-conversations'

/** Changes come in bursts; the list is saved once after them. */
const SAVE_AFTER_MS = 1_000

export interface SavedChatList {
  conversations: Conversation[]
  savedAt: number
}

/**
 * The chat list from the last visit, for the sidebar alone, until the engine
 * has answered. It never joins the conversations themselves: what works on
 * those (ending old side chats, sending, deleting) must not act on a copy.
 */
export function useSavedChatList({
  enabled,
  loading,
  failed,
  conversations,
}: {
  /** On a real engine. */
  enabled: boolean
  loading: boolean
  /** The list could not be read: what is on screen is not the engine's list. */
  failed: boolean
  conversations: readonly Conversation[]
}): SavedChatList | null {
  const [saved, setSaved] = useState<SavedChatList | null>(null)
  const answered = !loading && !failed
  const answeredRef = useRef(answered)
  answeredRef.current = answered

  useEffect(() => {
    if (!enabled) return
    let active = true
    void currentSavedCopy()
      .then((copy) => copy?.readList<SavedListRow>())
      .then((list) => {
        if (!active || !list || answeredRef.current) return
        setSaved({
          conversations: list.value.map((row) =>
            conversationFromMeta(metaFromSavedRow(row)),
          ),
          savedAt: list.savedAt,
        })
      })
    return () => {
      active = false
    }
  }, [enabled])

  useEffect(() => {
    if (!enabled || !answered) return
    setSaved(null)
    const timer = setTimeout(() => {
      void currentSavedCopy().then((copy) =>
        copy?.writeList(savedListRows(conversations), Date.now()),
      )
    }, SAVE_AFTER_MS)
    return () => clearTimeout(timer)
  }, [enabled, answered, conversations])

  return answered ? null : saved
}
