import { useSyncExternalStore } from 'react'
import {
  isChatStarting,
  isMakingWorktree,
  onChatStarts,
  startingMessage,
} from '@/lib/chat-start'
import type { UserMessage } from '@/types/chat'

/** The chat's first message waits for its worktree, in whichever view. */
export function useChatStarting(chatId: string): boolean {
  const starting = () => isChatStarting(chatId)
  return useSyncExternalStore(onChatStarts, starting, starting)
}

/** The IDE worker makes the chat's worktree right now. */
export function useMakingWorktree(chatId: string): boolean {
  const making = () => isMakingWorktree(chatId)
  return useSyncExternalStore(onChatStarts, making, making)
}

/** The first message of a chat that starts, until its own row is there. */
export function useStartingMessage(chatId: string): UserMessage | undefined {
  const message = () => startingMessage(chatId)
  return useSyncExternalStore(onChatStarts, message, message)
}
