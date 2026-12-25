import { requestChatShown } from '@/lib/chat-requests'
import { type Cite, citeAttachment } from '@/lib/cites/cite'
import { requestComposerFocus } from '@/lib/composer-insert'
import { useConversationsCtxOptional } from '@/lib/conversations-context'
import { useItemActions } from '../item-actions'

/**
 * Opens a new chat, with the settings every new chat has, and fills its box.
 * Nothing is sent. `null` where there are no chats.
 */
export function useOpenChat() {
  const { item } = useItemActions().answer
  const chats = useConversationsCtxOptional()
  if (!chats) return null
  return (text: string, material: readonly Cite[]) => {
    // Not the item's own title: others wrote that, and it would stand there as
    // if the person had named the chat so.
    const title = `${item.label} in ${item.scope}`
    const id = chats.createNew({ text, title })
    if (material.length > 0)
      chats.setDraftAttachments(
        id,
        material.map((cite) => citeAttachment(cite)),
      )
    requestChatShown(id)
    requestAnimationFrame(() => requestComposerFocus())
  }
}
