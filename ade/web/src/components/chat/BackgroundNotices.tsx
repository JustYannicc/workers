import { X } from '@iii-workers/icons'
import { Button } from '@/components/shadcn/button'
import { IconButton } from '@/components/ui/IconButton'
import {
  dismissBackgroundNotice,
  useBackgroundNotices,
} from '@/lib/background-notices'

/**
 * Chats that were started in the background, over the head of the chat that
 * took their place, so nothing moves when a notice comes and goes.
 */
export function BackgroundNotices({
  onOpen,
}: {
  onOpen: (chatId: string) => void
}) {
  const notices = useBackgroundNotices()
  return (
    <div
      role="status"
      className="pointer-events-none absolute inset-x-3 top-14 z-20 flex flex-col items-center gap-2"
    >
      {notices.map(({ chatId, title, reason }) => (
        <div
          key={chatId}
          data-background-notice={reason === undefined ? 'started' : 'draft'}
          className="pointer-events-auto flex max-w-full items-center gap-1 rounded-md border border-border bg-popover py-1 pr-1 pl-3 text-body text-popover-foreground shadow-md"
        >
          <span className="min-w-0 truncate" title={title}>
            {reason === undefined
              ? 'Started in background'
              : `Not started: ${reason}`}
          </span>
          <Button
            variant="ghost"
            size="sm"
            onClick={() => {
              dismissBackgroundNotice(chatId)
              onOpen(chatId)
            }}
          >
            Open
          </Button>
          {reason === undefined ? null : (
            <IconButton
              label="Dismiss notice"
              tooltip={false}
              size="sm"
              onClick={() => dismissBackgroundNotice(chatId)}
            >
              <X aria-hidden />
            </IconButton>
          )}
        </div>
      ))}
    </div>
  )
}
