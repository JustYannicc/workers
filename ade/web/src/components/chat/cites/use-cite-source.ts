import { type RefObject, useCallback, useEffect, useRef } from 'react'
import type { Cite } from '@/lib/cites/cite'
import {
  clearCiteReveal,
  requestCiteReveal,
  useCiteReveal,
} from '@/lib/cites/reveal'
import { findSource, TRANSCRIPT } from '@/lib/cites/selection'
import { openMentionSession } from '@/lib/mentions/open-session'
import { getChatMessageFocus, requestChatMessageFocus } from '@/lib/trace-links'
import { showSource } from './source-highlight'

/** Also the time the list has to scroll to the message by itself. */
const LOOK_EVERY_MS = 250
/** Its row is drawn a moment after the request for it was met. */
const MISSES = 4
const GIVE_UP_AFTER = 80
const FOLDED =
  'The quoted text is folded away there, or has changed. Your quote is as you took it.'
const GONE =
  'The source is no longer there. Your message keeps the quoted text.'

/**
 * The way back from a cite. `open` goes to its message, in this chat or its
 * own; the chat that has it then marks the words, or says what became of them.
 */
export function useCiteSource({
  rootRef,
  sessionId,
  say,
  exists,
}: {
  rootRef: RefObject<HTMLElement | null>
  sessionId: string
  say: (text: string) => void
  /** Whether another chat is still there. */
  exists: (sessionId: string) => Promise<boolean>
}): (cite: Cite) => void {
  const reveal = useCiteReveal(sessionId)
  const sayRef = useRef(say)
  useEffect(() => {
    sayRef.current = say
  })

  useEffect(() => {
    if (!reveal) return
    const from = reveal.cite.source as { session_id: string; said_by?: string }
    let looks = 0
    let misses = 0
    const timer = window.setInterval(() => {
      const root = rootRef.current
      if (!root) return
      looks += 1
      const waits =
        reveal.focusId !== null && getChatMessageFocus()?.id === reveal.focusId
      if (waits && looks < GIVE_UP_AFTER) return
      const found = showSource(root, reveal.cite, from.session_id !== sessionId)
      if (!found && ++misses < MISSES && !waits) return
      window.clearInterval(timer)
      if (!found) sayRef.current(GONE)
      if (found === 'changed') {
        sayRef.current(
          from.said_by === 'function'
            ? FOLDED
            : 'The quoted text has changed. Your quote is as you took it.',
        )
      }
      clearCiteReveal(reveal.id)
    }, LOOK_EVERY_MS)
    return () => window.clearInterval(timer)
  }, [reveal, rootRef, sessionId])

  return useCallback(
    (cite) => {
      if (cite.source.kind !== 'reply') return
      const { session_id, entry_id } = cite.source as {
        session_id: string
        entry_id: string
      }
      const viewport =
        rootRef.current?.querySelector<HTMLElement>(TRANSCRIPT) ?? null
      // A fork has the message under another id: its own copy comes first.
      const isFork = session_id !== sessionId
      if (viewport && findSource(viewport, cite, isFork)?.range) {
        requestCiteReveal({ sessionId, cite, focusId: null })
        return
      }
      const go = () => {
        const focus = requestChatMessageFocus({
          sessionId: session_id,
          entryId: entry_id,
        })
        requestCiteReveal({ sessionId: session_id, cite, focusId: focus.id })
      }
      if (!isFork) {
        go()
        return
      }
      void exists(session_id).then((there) => {
        if (there && openMentionSession(session_id)) go()
        else sayRef.current(GONE)
      })
    },
    [rootRef, sessionId, exists],
  )
}
