/**
 * Chats that are starting, as the sidebar lists them. One without a session
 * is a local draft, which the list leaves out: started in the background, it
 * would be nowhere to be seen until its worktree is made.
 */
import { AWAITING_ANSWER_REASON } from '@/lib/chat-activity'
import { isChatStarting } from '@/lib/chat-start'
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
    .filter((c) => isChatStarting(c.id))
    .map((c) => `${c.id}${waitsForPerson(c.id) ? '?' : ''}`)
    .join(' ')
}

/** Every chat but the unsent ones; a starting one works, or waits for a yes. */
export function listedRows(
  conversations: readonly Conversation[],
): Conversation[] {
  return conversations.flatMap((c) => {
    if (!isChatStarting(c.id)) return c.draft ? [] : [c]
    return waitsForPerson(c.id)
      ? [{ ...c, status: 'idle', statusReason: AWAITING_ANSWER_REASON }]
      : [{ ...c, status: 'working' }]
  })
}
