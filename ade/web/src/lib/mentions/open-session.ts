/**
 * How a `{ session }` mention opens its chat. The conversations provider
 * registers its opener here, so pills rendered anywhere (markdown included)
 * can open a session without importing the conversations context — which
 * would close an import cycle through the injectable-UI loader.
 */

type SessionOpener = (sessionId: string) => void

let opener: SessionOpener | null = null
const listeners = new Set<() => void>()

export function subscribeMentionOpener(listener: () => void) {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

export function setMentionSessionOpener(next: SessionOpener): () => void {
  opener = next
  for (const listener of listeners) listener()
  return () => {
    if (opener !== next) return
    opener = null
    for (const listener of listeners) listener()
  }
}

/** Whether a chat can be opened from here at all. */
export function canOpenMentionSession(): boolean {
  return opener !== null
}

/** Opens the chat; false when no conversations surface is mounted. */
export function openMentionSession(sessionId: string): boolean {
  if (!opener || !sessionId) return false
  opener(sessionId)
  return true
}
