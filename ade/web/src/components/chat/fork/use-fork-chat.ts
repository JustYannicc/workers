import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { forkChat, keepWords } from '@/lib/backend/fork-chat'
import { errText } from '@/lib/errors'
import { openMentionSession } from '@/lib/mentions/open-session'
import { entryIdOfMessage } from '@/lib/sessions/entry-mapper'
import type { Conversation } from '@/types/chat'
import {
  answeringSince,
  copiesOf,
  type ForkLinks,
  originalOf,
  rowOf,
} from './fork-links'

export interface ForkChat {
  links: ForkLinks
  /**
   * Forks from the last finished reply. `words` wait in the copy's composer,
   * unsent. False when there is no copy: `onFailed` said why.
   */
  forkFromHere: (words: string) => Promise<boolean>
}

const NONE: ReadonlyMap<string, string | null> = new Map()

/**
 * Forking for one chat view: the action, and where its originals and copies
 * stand in the transcript. `canFork` is false where a copy can't go on; the
 * links show all the same.
 */
export function useForkChat({
  conversation,
  known,
  canFork,
  working,
  onDraft,
  onFailed,
}: {
  conversation: Conversation
  known: readonly Conversation[] | undefined
  canFork: boolean
  /** A turn runs: what it wrote so far can't be forked. */
  working: boolean
  /** The copy's composer takes `words` before the copy is open. */
  onDraft: ((copy: string, words: string) => void) | undefined
  onFailed: (why: string) => void
}): ForkChat {
  const { id, messages } = conversation
  // The person went elsewhere while the copy was made: they stay there.
  const shown = useRef<string | null>(null)
  useEffect(() => {
    shown.current = id
    return () => {
      shown.current = null
    }
  }, [id])
  const heard = useRef({ onDraft, onFailed, messages })
  heard.current = { onDraft, onFailed, messages }

  // A phone's menu goes away with the click, so its item can't remember one.
  const running = useRef(new Map<string, Promise<boolean>>())
  const [forking, setForking] = useState(NONE)
  const run = useCallback(
    (entryId?: string, words = ''): Promise<boolean> => {
      const key = `${id} ${entryId ?? ''} ${words}`
      const same = running.current.get(key)
      if (same) return same
      const { messages } = heard.current
      const last = [...messages].reverse().find((m) => m.role === 'assistant')
      const reply = entryId ?? (last ? entryIdOfMessage(last.id) : '')
      const fork = async () => {
        try {
          const copy = await forkChat(id, entryId)
          if (words) heard.current.onDraft?.(copy, words)
          if (shown.current === id) openMentionSession(copy)
          if (words) void keepWords(copy, words)
          return true
        } catch (error) {
          heard.current.onFailed(errText(error))
          return false
        } finally {
          running.current.delete(key)
          setForking((now) => {
            const next = new Map(now)
            next.delete(reply)
            return next
          })
        }
      }
      const made = fork()
      running.current.set(key, made)
      setForking((now) =>
        new Map(now).set(reply, rowOf(messages, reply, Infinity)),
      )
      return made
    },
    [id],
  )

  // Keyed on what they say, so no reply is drawn again while one streams.
  const originalKey = JSON.stringify(originalOf(conversation))
  const copiesKey = JSON.stringify(copiesOf(conversation, known ?? []))
  const since = answeringSince(messages, working)
  const links = useMemo<ForkLinks>(
    () => ({
      ...(canFork ? { fork: (entryId: string) => run(entryId) } : {}),
      forking,
      answeringSince: since,
      original: JSON.parse(originalKey) as ForkLinks['original'],
      copies: new Map(JSON.parse(copiesKey) as [string, string[]][]),
    }),
    [canFork, run, forking, since, originalKey, copiesKey],
  )
  const forkFromHere = useCallback(
    async (words: string) => {
      if (canFork) return run(undefined, words)
      heard.current.onFailed('There is no reply to fork from yet.')
      return false
    },
    [canFork, run],
  )
  return { links, forkFromHere }
}
