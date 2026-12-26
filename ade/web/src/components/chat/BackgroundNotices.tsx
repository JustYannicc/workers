import { X } from '@iii-workers/icons'
import { useState } from 'react'
import { Button } from '@/components/shadcn/button'
import { IconButton } from '@/components/ui/IconButton'
import { useListedRows } from '@/hooks/use-listed-rows'
import {
  dismissBackgroundNotice,
  noticeKey,
  useBackgroundNotices,
} from '@/lib/background-notices'
import { AWAITING_ANSWER_REASON } from '@/lib/chat-activity'
import { isChatStarting } from '@/lib/chat-start'
import type { Conversation } from '@/types/chat'

interface Shown {
  key: string
  chatId: string
  title: string
  state: 'starting' | 'started' | 'waits' | 'draft'
  text: string
  dismiss?: () => void
}

/**
 * Chats that were started in the background, over the head of the chat that
 * took their place, so nothing moves when a notice comes and goes.
 */
export function BackgroundNotices({
  conversations,
  openId,
  onOpen,
}: {
  conversations: readonly Conversation[]
  openId?: string
  onOpen: (chatId: string) => void
}) {
  const [dismissed, setDismissed] = useState<readonly string[]>([])
  // A phone shows no list beside the chat, where these stand as well.
  const waiting = useListedRows(conversations).filter(
    ({ id, statusReason }) =>
      statusReason === AWAITING_ANSWER_REASON &&
      isChatStarting(id) &&
      id !== openId &&
      !dismissed.includes(id),
  )
  const notices: Shown[] = [
    ...waiting.map(({ id, title }) => ({
      key: id,
      chatId: id,
      title,
      state: 'waits' as const,
      text: 'Waits for you: may its setup script run?',
      dismiss: () => setDismissed((ids) => [...ids, id]),
    })),
    ...useBackgroundNotices().map((notice): Shown => {
      const { chatId, title, reason, unsure, several } = notice
      const key = noticeKey(notice)
      if (reason !== undefined)
        return {
          key,
          chatId,
          title,
          state: 'draft',
          text: `${unsure ? 'May have been sent' : 'Not sent'}: ${reason}`,
          dismiss: () => dismissBackgroundNotice(key),
        }
      if (several && several.started === undefined)
        return {
          key,
          chatId,
          title,
          state: 'starting',
          text: `Starting ${several.of} chats…`,
        }
      return {
        key,
        chatId,
        title,
        state: 'started',
        text: several
          ? `${several.started} of ${several.of} started in background`
          : 'Started in background',
      }
    }),
  ]
  return (
    <div
      role="status"
      className="pointer-events-none absolute inset-x-3 top-14 z-20 flex flex-col items-center gap-2"
    >
      {notices.map(({ key, chatId, title, state, text, dismiss }) => (
        <div
          key={key}
          data-background-notice={state}
          className="pointer-events-auto flex max-w-full items-center gap-1 rounded-md border border-border bg-popover py-1 pr-1 pl-3 text-body text-popover-foreground shadow-md"
        >
          <span className="line-clamp-4 min-w-0 wrap-anywhere" title={title}>
            {text}
          </span>
          {state === 'starting' || chatId === openId ? null : (
            <Button
              variant="ghost"
              size="sm"
              onClick={() => {
                dismissBackgroundNotice(key)
                onOpen(chatId)
              }}
            >
              Open
            </Button>
          )}
          {dismiss ? (
            <IconButton
              label="Dismiss notice"
              tooltip={false}
              size="sm"
              onClick={dismiss}
            >
              <X aria-hidden />
            </IconButton>
          ) : null}
        </div>
      ))}
    </div>
  )
}
