import { useMemo } from 'react'
import { type LinkedItem, linkedItems, linkHolder } from '@/lib/linked-items'
import type { Conversation } from '@/types/chat'

/**
 * A chat's linked items for its row, read again only when its metadata
 * changes: a chat can have a hundred, and its row draws with every message.
 * The links are kept on the root of a chat's tree; with `conversations`, a
 * sub-agent's or a side chat's row reads them there.
 */
export function useLinkedItems(
  conversation: Pick<Conversation, 'id' | 'parentId' | 'sessionMetadata'>,
  conversations?: readonly Conversation[],
): LinkedItem[] {
  const { sessionMetadata } = conversations
    ? linkHolder(conversation, conversations)
    : conversation
  return useMemo(() => linkedItems({ sessionMetadata }), [sessionMetadata])
}
