import type { Conversation } from '@/types/chat'

/** The chat, as long as nothing in it is sent or on its way. */
export function unsentChat(
  chats: readonly Conversation[],
  id: string,
): Conversation | undefined {
  return chats.find(
    (chat) =>
      chat.id === id &&
      chat.draft === true &&
      !chat.messages.some((message) => message.role === 'user'),
  )
}
