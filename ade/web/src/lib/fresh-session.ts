import { useSyncExternalStore } from 'react'
import type { Message } from '@/types/chat'

/**
 * The chats whose next message starts a fresh session (`/clear`). Kept for
 * the page, not saved: until that message goes out nothing has happened, and
 * a reload forgets it.
 */
const armed = new Set<string>()
const listeners = new Set<() => void>()

function changed() {
  for (const listener of listeners) listener()
}

function subscribe(listener: () => void) {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

/** Whether the next message of the chat starts a fresh session. */
export function freshSessionArmed(conversationId: string): boolean {
  return armed.has(conversationId)
}

export function armFreshSession(conversationId: string): void {
  armed.add(conversationId)
  changed()
}

/** Takes it back, or uses it up. True when the chat was waiting for one. */
export function disarmFreshSession(conversationId: string): boolean {
  const was = armed.delete(conversationId)
  if (was) changed()
  return was
}

/** What the agent may know: the messages since the last fresh session. */
export function sinceFresh(messages: readonly Message[]): Message[] {
  const line = messages.findLastIndex(
    (message) => message.role === 'system' && message.cleared,
  )
  return messages.slice(line + 1)
}

/** Whether anything was said since then, or ever. */
export function saidSinceFresh(messages: readonly Message[]): boolean {
  return sinceFresh(messages).some(
    ({ role }) => role === 'user' || role === 'assistant',
  )
}

export function useFreshSessionArmed(conversationId: string): boolean {
  return useSyncExternalStore(
    subscribe,
    () => freshSessionArmed(conversationId),
    () => false,
  )
}
