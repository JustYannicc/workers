import { Pressable } from '@/components/ui/Pressable'
import { openMentionSession } from '@/lib/mentions/open-session'
import { useMentionView } from '@/lib/mentions/views'
import { cn } from '@/lib/utils'
import { MentionHoverCard } from '../mentions/WorkerMentionPill'

interface ChatNameProps {
  sessionId: string
  /** Its title when this was written down: what a chat that is gone goes by. */
  fallbackTitle?: string
  /** Layout only. */
  className?: string
  /** Says that it is a chat, as `Chat “its name”`: a chat may be called
   *  anything. Where nothing else on the row says so. */
  saysChat?: boolean
}

/**
 * The name of a chat that something came from or is about, which opens it.
 * The `@session` mention without its pill: the same live title, the same
 * shared read for a chat this tab does not hold, the same card on hover. A
 * chat that no longer exists keeps its last known title and opens nothing.
 *
 * It is a button: never put it inside another button or a link.
 */
export function ChatName({
  sessionId,
  fallbackTitle,
  className,
  saysChat = false,
}: ChatNameProps) {
  const state = useMentionView('session', sessionId, { readLive: false })
  const gone = state.status === 'missing'
  const known =
    (state.status === 'ready' ? state.view.label : gone && state.label) ||
    fallbackTitle?.trim()
  const title = known || (gone ? 'Deleted chat' : 'Chat')
  const nameClass = cn(
    'inline-block min-w-0 max-w-full truncate rounded-xs text-left align-bottom',
    className,
  )

  if (saysChat && known) {
    return (
      <span className={cn('flex min-w-0 text-muted-foreground', className)}>
        {/* The word stays whole when a long name is cut. */}
        <span
          className="shrink-0 whitespace-pre"
          title={`From the chat “${known}”`}
        >
          Chat “
        </span>
        <ChatName sessionId={sessionId} fallbackTitle={fallbackTitle} />
        <span className="shrink-0">”</span>
      </span>
    )
  }

  if (gone) {
    return (
      <span
        dir="auto"
        title="This chat was deleted"
        data-chat-name={sessionId}
        data-chat-gone=""
        className={cn(nameClass, known && 'line-through')}
      >
        {title}
        {known ? <span className="sr-only"> (deleted)</span> : null}
      </span>
    )
  }
  return (
    <MentionHoverCard name="session" id={sessionId}>
      <Pressable
        dir="auto"
        data-chat-name={sessionId}
        aria-label={`Open chat ${title}`}
        // A row this sits in must not toggle too.
        onClick={(event) => {
          event.stopPropagation()
          event.preventDefault()
          openMentionSession(sessionId)
        }}
        // Only the keys that press it: the app's shortcuts go on working.
        onKeyDown={(event) => {
          if (event.key === 'Enter' || event.key === ' ')
            event.stopPropagation()
        }}
        className={cn(
          nameClass,
          'cursor-pointer font-medium text-ink underline-offset-2 hover:underline focus-visible:underline',
        )}
      >
        {title}
      </Pressable>
    </MentionHoverCard>
  )
}
