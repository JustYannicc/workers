import { useMemo } from 'react'
import {
  type ConversationRowContext,
  type ConversationRowView,
  conversationRowViews,
  runningSubagentCounts,
  sidebarProviderEntries,
  usedHarnessIds,
} from '@/components/sidebar/conversation-thread'
import { useMediaQuery } from '@/hooks/use-media-query'
import { hideSideChats } from '@/lib/chat-aside'
import { useKnownChatCapabilities } from '@/lib/chat-capabilities'
import { useHarnessCatalog } from '@/lib/harnesses'
import { DEFAULT_SIDEBAR_ROW_LAYOUT } from '@/lib/sidebar-row-layout'
import type { Conversation } from '@/types/chat'
import type { ListProps } from './ChatListPart'

export interface RowViews {
  card: ConversationRowView
  line: ConversationRowView
}

/** How each chat's row looks, as in the ADE's own list: as a card, and as one
 *  line for a list that asks for it. The same objects while nothing changed. */
export function useRowViews({
  conversations,
  chatProjects,
  defaultFolder,
  modelOptions,
  narrow = false,
}: ListProps): (conversation: Conversation, archived: boolean) => RowViews {
  const available = useKnownChatCapabilities().harnesses
  const catalog = useHarnessCatalog(available)
  const touch = useMediaQuery('(hover: none)') || narrow
  const started = useMemo(
    () => hideSideChats(conversations.filter((c) => !c.draft)),
    [conversations],
  )
  const used = usedHarnessIds(started).join('\n')
  const views = useMemo(() => {
    const context: Omit<ConversationRowContext, 'rows'> = {
      layout: DEFAULT_SIDEBAR_ROW_LAYOUT,
      projects: chatProjects,
      defaultFolder,
      providers: sidebarProviderEntries(
        available ? catalog : undefined,
        used.split('\n'),
      ),
      models: modelOptions,
      touch,
    }
    return {
      card: conversationRowViews({ ...context, rows: 'detailed' }),
      line: conversationRowViews({ ...context, rows: 'compact' }),
    }
  }, [
    available,
    catalog,
    used,
    chatProjects,
    defaultFolder,
    modelOptions,
    touch,
  ])
  const running = useMemo(() => runningSubagentCounts(started), [started])
  return (conversation, archived) => {
    const place = {
      group: { archived },
      underProject: false,
      depth: conversation.parentId ? 1 : 0,
      runningSubagentCount: running.get(conversation.id) ?? 0,
    }
    return {
      card: views.card(conversation, place),
      line: views.line(conversation, place),
    }
  }
}
