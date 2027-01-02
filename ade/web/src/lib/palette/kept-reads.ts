/**
 * Reads of conversations for the palette: each once while it is open, however
 * many hits and queries ask for it, and a few at a time.
 */

import type { SessionMeta } from '@/lib/sessions/types'

const READS_AT_ONCE = 8
/** The client ends a slow call before its place is reused. */
const PLACE_MS = 2_000

type Read = (
  sessionId: string,
  timeoutMs: number,
) => Promise<SessionMeta | null>

/** Rejects without a read when `over` says that nobody waits any more. */
export type KeptRead = (
  sessionId: string,
  over: () => boolean,
) => Promise<SessionMeta | null>

export function keptReads(read: Read): KeptRead {
  const kept = new Map<string, Promise<SessionMeta | null>>()
  const queue: Array<() => void> = []
  let running = 0

  const start = (sessionId: string) => {
    running += 1
    const leave = () => {
      running -= 1
      queue.shift()?.()
    }
    const answer = read(sessionId, PLACE_MS)
    kept.set(sessionId, answer)
    answer.then(leave, () => {
      // Whoever asks next tries it again.
      kept.delete(sessionId)
      leave()
    })
    return answer
  }

  return async (sessionId, over) => {
    while (!kept.has(sessionId) && running >= READS_AT_ONCE)
      await new Promise<void>((go) => queue.push(go))
    const answer = kept.get(sessionId)
    if (!answer && !over()) return start(sessionId)
    // It takes no place, so one that still waits for one may have it.
    if (running < READS_AT_ONCE) queue.shift()?.()
    if (!answer) throw new Error(`nobody waits for ${sessionId} any more`)
    return answer
  }
}
