import { useCallback, useEffect, useMemo, useRef } from 'react'
import { forkChat } from '@/lib/backend/fork-chat'
import { errText } from '@/lib/errors'
import { openMentionSession } from '@/lib/mentions/open-session'
import type { Conversation } from '@/types/chat'
import { copiesOf, type ForkLinks, originalOf } from './fork-links'

export interface ForkChat {
  links: ForkLinks
  /**
   * Forks from the last finished reply. `words` wait in the copy's composer,
   * unsent. False when there is no copy: `onFailed` said why.
   */
  forkFromHere: (words: string) => Promise<boolean>
}

/**
 * Forking for one chat view: the action, and where its originals and copies
 * stand in the transcript. `canFork` is false where a copy can't go on; the
 * links show all the same.
 */
export function useForkChat({
  conversation,
  known,
  canFork,
  onDraft,
  onFailed,
}: {
  conversation: Conversation
  known: readonly Conversation[] | undefined
  canFork: boolean
  /** The copy's composer takes `words` before the copy is open. */
  onDraft: ((copy: string, words: string) => void) | undefined
  onFailed: (why: string) => void
}): ForkChat {
  const { id } = conversation
  // The person went elsewhere while the copy was made: they stay there.
  const shown = useRef<string | null>(null)
  useEffect(() => {
    shown.current = id
    return () => {
      shown.current = null
    }
  }, [id])
  const heard = useRef({ onDraft, onFailed })
  heard.current = { onDraft, onFailed }

  const run = useCallback(
    async (entryId?: string, words?: string) => {
      try {
        const copy = await forkChat(id, { entryId, draft: words })
        if (words) heard.current.onDraft?.(copy, words)
        if (shown.current === id) openMentionSession(copy)
        return true
      } catch (error) {
        heard.current.onFailed(errText(error))
        return false
      }
    },
    [id],
  )

  // Keyed on what they say, so no reply is drawn again while one streams.
  const originalKey = JSON.stringify(originalOf(conversation, known ?? []))
  const copiesKey = JSON.stringify(copiesOf(conversation, known ?? []))
  const links = useMemo<ForkLinks>(
    () => ({
      ...(canFork
        ? {
            fork: async (entryId: string) => {
              await run(entryId)
            },
          }
        : {}),
      original: JSON.parse(originalKey) as ForkLinks['original'],
      copies: new Map(JSON.parse(copiesKey) as [string, string[]][]),
    }),
    [canFork, run, originalKey, copiesKey],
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
