import { useDateTimeFormat } from '@iii-dev/console-ui/hooks'
import { Clock, X } from '@iii-workers/icons'
import { useState } from 'react'
import { Button } from '@/components/shadcn/button'
import { IconButton } from '@/components/ui/IconButton'
import { resetShort } from '@/lib/claude-accounts-words'
import type { OutOfUsage } from '@/lib/new-chats'

/**
 * Above the composer of a new chat that starts on the fallback model, as in
 * T3 Code: which one, why, and one click back to the default.
 */
export function FallbackModelNotice({
  outOfUsage,
  onUseDefault,
  onDismiss,
}: {
  outOfUsage: OutOfUsage
  onUseDefault: () => void
  /** Absent where the notice goes with what it stands in. */
  onDismiss?: () => void
}) {
  useDateTimeFormat()
  // The moment it appeared: "today" and "tomorrow" don't change while it is read.
  const [now] = useState(() => Date.now())
  const { using, provider, name, resetsAt } = outOfUsage
  return (
    <div
      role="status"
      data-fallback-model-notice=""
      className="mb-2 flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1 rounded-lg border border-border bg-card px-3 py-2 font-inter text-sm"
    >
      <Clock aria-hidden className="size-4 shrink-0 text-ink-faint" />
      <span className="font-medium text-ink">{`Using ${using}`}</span>
      <span className="min-w-0 flex-1 text-ink-faint">
        {`${provider} is out of usage`}
        {resetsAt && resetsAt > now
          ? ` · resets ${resetShort(resetsAt, { now })}`
          : ''}
      </span>
      <Button type="button" variant="ghost" size="sm" onClick={onUseDefault}>
        {`Use ${name}`}
      </Button>
      {onDismiss ? (
        <IconButton label="Dismiss fallback model notice" onClick={onDismiss}>
          <X aria-hidden className="size-4" />
        </IconButton>
      ) : null}
    </div>
  )
}
