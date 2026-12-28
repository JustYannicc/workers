import { useMemo, useSyncExternalStore } from 'react'
import { onChatStarts } from '@/lib/chat-start'
import { listedRows, startingKey } from '@/lib/starting-rows'
import type { Conversation } from '@/types/chat'

/** The chats the sidebar lists, with those that are starting. */
export function useListedRows(
  conversations: readonly Conversation[],
): Conversation[] {
  const read = () => startingKey(conversations)
  const key = useSyncExternalStore(onChatStarts, read, read)
  return useMemo(() => {
    // It says when a start changed.
    void key
    return listedRows(conversations)
  }, [conversations, key])
}
