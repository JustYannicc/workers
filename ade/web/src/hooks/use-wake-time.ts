import { useEffect, useState } from 'react'
import type { Conversation } from '@/types/chat'

/** A timer holds 24 days at most; this one looks again long before. */
const LOOK_AGAIN_MS = 6 * 3_600_000

/**
 * The time as far as snoozes go: it moves on when the next of these chats is
 * due, so its row moves then, and not with a clock. A computer that slept
 * through it looks as soon as the page is seen again.
 */
export function useWakeTime(
  conversations: readonly Pick<Conversation, 'snoozed'>[],
): number {
  const [now, setNow] = useState(() => Date.now())
  let next: number | undefined
  for (const { snoozed } of conversations) {
    const until = snoozed?.until
    if (until !== undefined && until > now && (next ?? until) >= until)
      next = until
  }
  useEffect(() => {
    if (next === undefined) return
    let timer: ReturnType<typeof setTimeout> | undefined
    const look = () => {
      clearTimeout(timer)
      const at = Date.now()
      // Past everything that was due meanwhile, in one step.
      if (at >= next) setNow(at)
      else timer = setTimeout(look, Math.min(next - at, LOOK_AGAIN_MS))
    }
    look()
    document.addEventListener('visibilitychange', look)
    window.addEventListener('focus', look)
    return () => {
      clearTimeout(timer)
      document.removeEventListener('visibilitychange', look)
      window.removeEventListener('focus', look)
    }
  }, [next])
  return now
}
