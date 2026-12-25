/**
 * Chats that are starting, or could not, as the sidebar lists them. One
 * without a session is a local draft, which the list leaves out: started in
 * the background, it would be nowhere to be seen with its message.
 */

import { deriveTitle, UNTITLED_CHAT } from '@/hooks/use-conversations'
import { AWAITING_ANSWER_REASON } from '@/lib/chat-activity'
import { isChatStarting } from '@/lib/chat-start'
import { heldText, isMessageHeld } from '@/lib/held-message'
import { scriptRunsOf } from '@/lib/script-runs'
import type { Conversation } from '@/types/chat'

/** A script nobody has said yes to holds the chat's first message. */
function waitsForPerson(chatId: string): boolean {
  return scriptRunsOf(chatId).some(
    (run) => run.holds === true && run.state === 'asking',
  )
}

/** Changes when a row of `listedRows` would. */
export function startingKey(conversations: readonly Conversation[]): string {
  return conversations
    .filter((c) => isChatStarting(c.id) || (c.draft && isMessageHeld(c.id)))
    .map((c) =>
      isChatStarting(c.id)
        ? `${c.id}${waitsForPerson(c.id) ? '?' : ''}`
        : `${c.id}!`,
    )
    .join(' ')
}

/** An unsent chat has no name of its own yet: its message says which it is. */
function named(chat: Conversation): Conversation {
  const text = chat.title === UNTITLED_CHAT ? heldText(chat.id) : undefined
  return text?.trim() ? { ...chat, title: deriveTitle(text) } : chat
}

/** Every chat but the unsent ones that hold no message; a starting one works,
    or waits for a yes. */
export function listedRows(
  conversations: readonly Conversation[],
): Conversation[] {
  return conversations.flatMap((chat) => {
    const c = chat.draft ? named(chat) : chat
    if (!isChatStarting(c.id)) return c.draft && !isMessageHeld(c.id) ? [] : [c]
    return waitsForPerson(c.id)
      ? [{ ...c, status: 'idle', statusReason: AWAITING_ANSWER_REASON }]
      : [{ ...c, status: 'working' }]
  })
}
