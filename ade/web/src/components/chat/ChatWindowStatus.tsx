import { useEffect, useState } from 'react'
import { Button } from '@/components/ui/Button'
import { useChatListArrangement } from '@/lib/chat-list-arrangement'
import { becomeWindow } from '@/lib/chat-window-target'
import { useConversationsCtx } from '@/lib/conversations-context'

/**
 * What one chat's own window is besides its panes: the window's title, and a
 * line when the chat was put away elsewhere.
 */
export function ChatWindowStatus({ sessionId }: { sessionId: string }) {
  const {
    conversations,
    conversationRecords,
    activeId,
    select,
    missingConversationIds,
  } = useConversationsCtx()
  const { archivedChats } = useChatListArrangement()
  const record = conversationRecords.find((c) => c.id === sessionId)
  const listed = conversations.some((c) => c.id === sessionId)
  const title = record?.title || 'Chat'

  useEffect(() => {
    document.title = title
  }, [title])
  // The panels beside the chat (its files, its terminal) follow the active
  // chat, which in this window is always this one.
  useEffect(() => {
    if (listed && activeId !== sessionId) select(sessionId)
  }, [listed, activeId, sessionId, select])
  const [seen, setSeen] = useState(false)
  useEffect(() => {
    if (record) setSeen(true)
  }, [record])

  const gone = missingConversationIds.has(sessionId)
    ? seen
      ? 'This chat was deleted.'
      : 'There is no chat at this address.'
    : record && (!listed || archivedChats.has(sessionId))
      ? 'This chat was archived.'
      : null
  return (
    <div role="status">
      {gone ? (
        <div
          data-chat-window-gone=""
          className="flex items-center justify-between gap-3 border-b border-edge bg-panel-raised px-3 py-1.5 font-sans text-sm text-ink"
        >
          {gone}
          <Button
            variant="secondary"
            size="sm"
            onClick={() => becomeWindow('#/')}
          >
            Open the main window
          </Button>
        </div>
      ) : null}
    </div>
  )
}
