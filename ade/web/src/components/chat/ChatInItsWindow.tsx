import { AppWindow, Sidebar, X } from '@iii-workers/icons'
import { type ReactNode, useEffect } from 'react'
import { Button } from '@/components/ui/Button'
import { IconButton } from '@/components/ui/IconButton'
import { PageHeader } from '@/components/ui/PageChrome'
import type { ChatWindows } from '@/lib/chat-windows'
import {
  useChatPlace,
  useChatWindowNotice,
  useChatWindows,
} from '@/lib/chat-windows-context'
import type { Conversation } from '@/types/chat'
import { ConversationSkeleton } from './ConversationSkeleton'

/** How long a notice about a window stays up. */
export const CHAT_WINDOW_NOTICE_MS = 10_000

const WHERE = {
  opening: 'This chat is on its way to its own window',
  away: 'This chat is in its own window',
  asked: 'This chat is on its way back',
}

/**
 * A chat, unless it is in a window of its own: then this place says so, with
 * the two ways to it. The chat itself is not mounted meanwhile, so nobody
 * writes the same draft in two places.
 */
export function ChatUnlessInItsWindow({
  conversation,
  header = true,
  onClose,
  onBack,
  children,
}: {
  conversation: Pick<Conversation, 'id' | 'title'>
  /** Off where the chat shows without one (a side chat in the side panel). */
  header?: boolean
  onClose?: () => void
  /** Back to the list, in a narrow pane. */
  onBack?: () => void
  children: ReactNode
}) {
  const windows = useChatWindows()
  const place = useChatPlace(conversation.id)
  if (!windows || place === 'here') return children
  return (
    <section
      className="flex min-h-0 min-w-0 flex-1 flex-col"
      data-chat-in-its-window={place}
    >
      {header ? (
        <PageHeader
          title={onBack ? undefined : conversation.title || 'Chat'}
          onClose={onClose}
        >
          {onBack ? (
            <>
              <IconButton label="Show chats" size="sm" onClick={onBack}>
                <Sidebar aria-hidden />
              </IconButton>
              <h2 className="min-w-0 truncate font-sans text-sm font-medium text-ink">
                {conversation.title || 'Chat'}
              </h2>
            </>
          ) : null}
        </PageHeader>
      ) : null}
      {place === 'moving' ? (
        <div className="min-h-0 flex-1 overflow-hidden">
          <ConversationSkeleton />
        </div>
      ) : (
        <div className="flex flex-1 flex-col items-center justify-center gap-4 px-4 text-center font-sans">
          <AppWindow aria-hidden className="size-6 text-ink-faint" />
          <p role="status" className="text-base text-ink">
            {WHERE[place]}
          </p>
          <div className="flex flex-wrap justify-center gap-2">
            <Button
              variant="secondary"
              disabled={place !== 'away'}
              onClick={() => windows.bringBack(conversation.id)}
            >
              Bring back here
            </Button>
            <Button
              variant="primary"
              disabled={place !== 'away'}
              onClick={() => windows.open(conversation.id)}
            >
              Show window
            </Button>
          </div>
        </div>
      )}
    </section>
  )
}

/** What went wrong with a window, over the page until it is read or old. */
export function ChatWindowNotice({ windows }: { windows: ChatWindows }) {
  const notice = useChatWindowNotice(windows)
  useEffect(() => {
    if (notice === null) return
    const timer = window.setTimeout(windows.clearNotice, CHAT_WINDOW_NOTICE_MS)
    return () => window.clearTimeout(timer)
  }, [notice, windows])
  return (
    <div
      role="alert"
      className="pointer-events-none fixed top-14 left-1/2 z-50 w-max max-w-[min(32rem,calc(100vw-2rem))] -translate-x-1/2"
    >
      {notice === null ? null : (
        <div
          data-chat-window-notice=""
          className="pointer-events-auto flex items-center gap-2 rounded-lg bg-popover py-1.5 pr-1.5 pl-3.5 font-inter text-sm text-popover-foreground shadow-md ring-1 ring-popover-edge"
        >
          <p className="min-w-0">{notice}</p>
          <IconButton label="Dismiss" size="sm" onClick={windows.clearNotice}>
            <X aria-hidden />
          </IconButton>
        </div>
      )}
    </div>
  )
}
