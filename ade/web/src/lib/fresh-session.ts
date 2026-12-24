import { useSyncExternalStore } from 'react'
import type { Message } from '@/types/chat'

/**
 * Fresh sessions (`/clear`). The chat's next message starts one, and from
 * then on it belongs to that message: when the message comes back unsent, the
 * chat waits for the next one again. Kept for the page, not saved: until such
 * a message goes out nothing has happened, and a reload forgets it.
 */
interface Fresh {
  /** The next message starts one. */
  armed: boolean
  /** Armed again for this message, which may have arrived after all. */
  unsure?: string
  /** Messages that went out with one, until the chat shows it. */
  sent: ReadonlySet<string>
}

const NONE: Fresh = { armed: false, sent: new Set() }
const chats = new Map<string, Fresh>()
const listeners = new Set<() => void>()

function of(conversationId: string): Fresh {
  return chats.get(conversationId) ?? NONE
}

function put(conversationId: string, fresh: Fresh) {
  if (fresh.armed || fresh.sent.size > 0) chats.set(conversationId, fresh)
  else chats.delete(conversationId)
  for (const listener of listeners) listener()
}

function without(ids: ReadonlySet<string>, id: string | undefined) {
  return new Set([...ids].filter((other) => other !== id))
}

function subscribe(listener: () => void) {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

export function armFreshSession(conversationId: string): void {
  put(conversationId, { ...of(conversationId), armed: true, unsure: undefined })
}

/** One that was taken, to give back when nothing went out. */
export interface TakenFreshSession {
  unsure?: string
}

/** Uses it up, or takes it back. Null when the chat was not waiting for one. */
export function takeFreshSession(
  conversationId: string,
): TakenFreshSession | null {
  const { armed, unsure, sent } = of(conversationId)
  if (!armed) return null
  put(conversationId, { armed: false, sent })
  return { unsure }
}

/** Nothing went out with `taken`: the chat waits for the next message again. */
export function returnFreshSession(
  conversationId: string,
  taken: TakenFreshSession,
): void {
  const { armed, unsure, sent } = of(conversationId)
  // The message it was armed again for has arrived meanwhile.
  if (taken.unsure && !sent.has(taken.unsure)) return
  put(conversationId, {
    armed: true,
    unsure: armed ? unsure : taken.unsure,
    sent,
  })
}

/** The message `messageId` goes out and starts the one that was `taken`. */
export function freshSessionSent(
  conversationId: string,
  messageId: string,
  taken: TakenFreshSession = {},
): void {
  const fresh = of(conversationId)
  const sent = without(fresh.sent, taken.unsure)
  put(conversationId, { ...fresh, sent: sent.add(messageId) })
}

/**
 * The message `messageId` came back: if it was to start one, the next message
 * does, and the answer is true. `unsure`: it may have arrived all the same.
 */
export function freshSessionBack(
  conversationId: string,
  messageId: string,
  unsure = false,
): boolean {
  const { sent } = of(conversationId)
  if (!sent.has(messageId)) return false
  put(conversationId, {
    armed: true,
    unsure: unsure ? messageId : undefined,
    sent: unsure ? sent : without(sent, messageId),
  })
  return true
}

/** Whether a fresh session is on its way whose line the chat doesn't show. */
export function freshSessionOnItsWay(conversationId: string): boolean {
  return of(conversationId).sent.size > 0
}

/** Lets go of the messages that `messages` shows to have arrived. */
export function settleFreshSessions(
  conversationId: string,
  messages: readonly Message[],
): void {
  for (const id of of(conversationId).sent) {
    const at = messages.findIndex((message) => message.id === id)
    const arrived =
      // The harness draws the line under this id, right before the message.
      messages.some((message) => message.id === `${id}_fresh`) ||
      (at >= 0 && messages.slice(at).some(({ role }) => role === 'assistant'))
    if (!arrived) continue
    const { armed, unsure, sent } = of(conversationId)
    const itsOwn = unsure === id
    put(conversationId, {
      armed: armed && !itsOwn,
      unsure: itsOwn ? undefined : unsure,
      sent: without(sent, id),
    })
  }
}

export function resetFreshSessionsForTests(): void {
  chats.clear()
}

/** What the agent may know: the messages since the last fresh session. */
export function sinceFresh(messages: readonly Message[]): Message[] {
  let from = 0
  messages.forEach((message, at) => {
    if (message.role === 'system' && message.cleared) from = at + 1
  })
  return messages.slice(from)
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
    () => of(conversationId).armed,
    () => false,
  )
}
