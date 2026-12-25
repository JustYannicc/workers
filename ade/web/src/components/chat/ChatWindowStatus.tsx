import { useEffect, useState } from 'react'
import { Button } from '@/components/ui/Button'
import { replaceHash } from '@/hooks/use-hash-route'
import { useChatListArrangement } from '@/lib/chat-list-arrangement'
import { rememberChatWindowSize } from '@/lib/chat-window-browser'
import type { ChatWindows } from '@/lib/chat-windows'
import { useChatWindowLeft } from '@/lib/chat-windows-context'
import { useConversationsCtx } from '@/lib/conversations-context'

/**
 * What one chat's own window is besides its panes: the window's title, its
 * size for next time, a line when the chat was put away elsewhere, and the
 * last word of a window the browser won't let the page close.
 */
export function ChatWindowStatus({
  sessionId,
  windows,
}: {
  sessionId: string
  windows: ChatWindows
}) {
  const {
    conversations,
    conversationRecords,
    activeId,
    select,
    missingConversationIds,
  } = useConversationsCtx()
  const { archivedChats } = useChatListArrangement()
  const left = useChatWindowLeft(windows)
  const record = conversationRecords.find((c) => c.id === sessionId)
  const listed = conversations.some((c) => c.id === sessionId)
  const title = record?.title || 'Chat'

  useEffect(() => {
    document.title = title
  }, [title])
  useEffect(rememberChatWindowSize, [])
  // The panels beside the chat (its files, its terminal) follow the active
  // chat, which in this window is always this one.
  useEffect(() => {
    if (listed && activeId !== sessionId) select(sessionId)
  }, [listed, activeId, sessionId, select])
  const [seen, setSeen] = useState(false)
  useEffect(() => {
    if (record) setSeen(true)
  }, [record])

  if (left)
    return (
      <div className="fixed inset-0 z-50 flex flex-col items-center justify-center gap-4 bg-panel px-4 text-center font-sans">
        <p className="text-base text-ink">
          This window is done. You can close it.
        </p>
        <Button
          variant="secondary"
          onClick={() => {
            replaceHash('#/')
            window.location.reload()
          }}
        >
          Use it as the main window
        </Button>
      </div>
    )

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
          <Button variant="secondary" size="sm" onClick={windows.closeWindow}>
            Close window
          </Button>
        </div>
      ) : null}
    </div>
  )
}
