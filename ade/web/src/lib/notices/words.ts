import type { Notice } from './harness'

/** Never more than this and the chat's name: nothing from the chat itself. */
export function noticeTitle({ kind, chats }: Notice): string {
  switch (kind) {
    case 'needs-you':
      return 'A chat needs you'
    case 'failed':
      return 'A chat failed'
    case 'limit':
      return 'A chat has reached its limit'
    case 'done':
      return chats ? `${chats.length} chats are done` : 'A chat is done'
  }
}

/**
 * The chat's name for a notice, from this console's own list. The one place
 * that decides it: whatever hides names in the console hides them here.
 */
export function noticeName(
  { session_id, chats }: Notice,
  showNames: boolean,
  conversations: readonly { id: string; title: string }[],
): string | undefined {
  if (!showNames || chats) return undefined
  return conversations.find(({ id }) => id === session_id)?.title || undefined
}
