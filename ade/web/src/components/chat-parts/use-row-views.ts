import { useMemo, useState } from 'react'
import { useMediaQuery } from '@/hooks/use-media-query'
import { useKnownChatCapabilities } from '@/lib/chat-capabilities'
import { useHarnessCatalog } from '@/lib/harnesses'
import { DEFAULT_SIDEBAR_ROW_LAYOUT } from '@/lib/sidebar-row-layout'
import type { Conversation } from '@/types/chat'
import { loadListView } from '../sidebar/ConversationSidebar'
import {
  type ConversationRowView,
  conversationRowViews,
  runningSubagentCounts,
  sidebarProviderEntries,
  usedHarnessIds,
} from '../sidebar/conversation-thread'
import type { ListProps } from './ChatListPart'

export interface RowViews {
  view: ConversationRowView
  /** In one line. */
  line: ConversationRowView
}

/** How the console draws each chat's row, as in its own list: the same object
 *  while nothing in it changed. */
export function useRowViews(
  {
    conversations,
    chatProjects,
    defaultFolder,
    modelOptions,
    narrow = false,
  }: ListProps,
  archived: ReadonlySet<string>,
): (conversation: Conversation) => RowViews {
  const [{ rows }] = useState(loadListView)
  const harnesses = useKnownChatCapabilities().harnesses
  const catalog = useHarnessCatalog(harnesses)
  const touch = useMediaQuery('(hover: none)') || narrow
  // One string: another chat on the same harnesses changes no row.
  const used = usedHarnessIds(conversations).join('\n')
  const providers = useMemo(
    () =>
      sidebarProviderEntries(harnesses ? catalog : undefined, used.split('\n')),
    [harnesses, catalog, used],
  )
  const [viewOf, lineOf] = useMemo(() => {
    const context = {
      layout: DEFAULT_SIDEBAR_ROW_LAYOUT,
      projects: chatProjects,
      defaultFolder,
      providers,
      models: modelOptions,
      touch,
    }
    return [
      conversationRowViews({ ...context, rows }),
      conversationRowViews({ ...context, rows: 'compact' }),
    ]
  }, [rows, chatProjects, defaultFolder, providers, modelOptions, touch])
  const running = useMemo(
    () => runningSubagentCounts(conversations),
    [conversations],
  )
  return (conversation) => {
    const place = {
      group: { archived: archived.has(conversation.id) },
      // The console can't know what a worker's heading says.
      underProject: false,
      depth: conversation.parentId ? 1 : 0,
      runningSubagentCount: running.get(conversation.id) ?? 0,
    }
    return {
      view: viewOf(conversation, place),
      line: lineOf(conversation, place),
    }
  }
}
