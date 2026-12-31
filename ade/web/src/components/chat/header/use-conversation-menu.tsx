import type { ComponentProps } from 'react'
import type { ConversationMenuItems } from '@/components/sidebar/ConversationMenuItems'
import { useUndoableList } from '@/components/sidebar/use-undoable-list'
import { useChatProjects } from '@/hooks/use-chat-projects'
import { useChatListArrangement } from '@/lib/chat-list-arrangement'
import { useConversationsCtxOptional } from '@/lib/conversations-context'
import { usePinnedConversations } from '@/lib/pinned-conversations'
import type { Conversation } from '@/types/chat'
import { type ChatTitleActions, titleActionItems } from './title-actions'

/**
 * The chat list's menu for one chat, outside its row. Without Move up / down:
 * those step through the list on screen.
 */
export function useConversationMenu(
  conversation: Conversation | undefined,
  {
    onOpenDetails,
    onRemove,
    actions,
  }: {
    onOpenDetails: () => void
    onRemove?: (id: string) => void
    actions?: ChatTitleActions
  },
): ComponentProps<typeof ConversationMenuItems> | null {
  const ctx = useConversationsCtxOptional()
  const { available, loaded, projects } = useChatProjects(
    ctx?.backend?.id === 'real',
  )
  const pins = usePinnedConversations(ctx?.pinning)
  const filing = useChatListArrangement()
  const undoable = useUndoableList(pins, filing)
  if (!ctx || !conversation || conversation.draft) return null
  const { id } = conversation
  // A sub-agent's project and place in the list are its parent's.
  const root = !conversation.parentId
  const archived = root && filing.archivedChats.has(id)
  return {
    projectId: conversation.projectId,
    onOpenDetails,
    projects: root && available && loaded ? projects : undefined,
    onMoveToProject: (projectId) => ctx.moveToProject(id, projectId),
    pinned: pins.pinned.has(id),
    onTogglePin: archived ? undefined : () => undoable.pin(id),
    archived,
    onToggleArchive: root ? () => undoable.archive(id) : undefined,
    onRemove: onRemove ? () => onRemove(id) : undefined,
    ...(actions ? titleActionItems(id, actions) : {}),
  }
}
