import { useEffect, useRef } from 'react'
import type { PublishStatus } from '@/lib/backend/publish'
import { linkItem } from '@/lib/linked-items'
import { dismissedJobs, rememberDismissed } from '@/lib/script-jobs'

/**
 * Links the pull request a run opened to the chat it was for, once, also when
 * the page was closed while it ran. `onOpened` is told of any pull request a
 * run ended with.
 */
export function useLinkOpened(
  run: PublishStatus | null,
  /** The chat, where links can be written. */
  sessionId: string | null,
  onOpened: () => void,
): void {
  const url = run?.open === 'created' ? run.pull_request?.url : undefined
  const mark = run && `linked:${run.id}`
  const own = run?.session_id === sessionId
  const tell = useRef(onOpened)
  tell.current = onOpened
  useEffect(() => {
    if (!url || !mark) return
    tell.current()
    // Once: whoever unlinks it later must not get it back.
    if (!sessionId || !own || dismissedJobs().includes(mark)) return
    rememberDismissed(mark)
    // The pull request is there without it, and "Link" can still be used.
    linkItem(sessionId, url, 'created').catch(() => {})
  }, [url, mark, own, sessionId])
}
