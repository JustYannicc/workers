import { useMemo, useSyncExternalStore } from 'react'
import { onChatStarts } from '@/lib/chat-start'
import { onHeldMessages } from '@/lib/held-message'
import { subscribeScriptRuns } from '@/lib/script-runs'
import { listedRows, startingKey } from '@/lib/starting-rows'
import type { Conversation } from '@/types/chat'

function subscribe(listener: () => void): () => void {
  const off = [
    onChatStarts(listener),
    onHeldMessages(listener),
    subscribeScriptRuns(listener),
  ]
  return () => {
    for (const stop of off) stop()
  }
}

/** The chats the sidebar lists, with those that are starting or could not. */
export function useListedRows(
  conversations: readonly Conversation[],
): Conversation[] {
  const read = () => startingKey(conversations)
  const key = useSyncExternalStore(subscribe, read, read)
  // biome-ignore lint/correctness/useExhaustiveDependencies: `key` says when a start changed.
  return useMemo(() => listedRows(conversations), [conversations, key])
}
