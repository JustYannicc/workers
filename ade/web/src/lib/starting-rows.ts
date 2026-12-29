/**
 * Chats that are starting, as the sidebar lists them. One has no session yet
 * and is still a local draft, which the list leaves out: started and left, it
 * would be nowhere to be seen.
 */

import { deriveTitle } from '@/hooks/use-conversations'
import { isChatStarting, startingMessage } from '@/lib/chat-start'
import type { Conversation } from '@/types/chat'

/** Changes when a row of `listedRows` would. */
export function startingKey(conversations: readonly Conversation[]): string {
  return conversations
    .filter((c) => isChatStarting(c.id))
    .map((c) => c.id)
    .join(' ')
}

/** Every chat but the unsent ones; one that starts works, under its message. */
export function listedRows(
  conversations: readonly Conversation[],
): Conversation[] {
  return conversations.flatMap((chat) => {
    const message = startingMessage(chat.id)
    if (!message) return chat.draft ? [] : [chat]
    const unnamed = chat.draft && !chat.titleManual && message.content.trim()
    return [
      {
        ...chat,
        ...(unnamed ? { title: deriveTitle(message.content) } : {}),
        status: 'working',
      },
    ]
  })
}
