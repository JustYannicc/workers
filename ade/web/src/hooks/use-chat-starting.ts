import { useSyncExternalStore } from 'react'
import { isChatStarting, onChatStarts } from '@/lib/chat-start'

/** The chat's first message waits for its worktree, in whichever view. */
export function useChatStarting(chatId: string): boolean {
  const starting = () => isChatStarting(chatId)
  return useSyncExternalStore(onChatStarts, starting, starting)
}
