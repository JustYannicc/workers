import { errorCode } from '@iii-dev/console-ui/format'
import { useDateTimeFormat } from '@iii-dev/console-ui/hooks'
import { Clock } from '@iii-workers/icons'
import { useState } from 'react'
import { Button } from '@/components/shadcn/button'
import { useWordsNow } from '@/hooks/use-limit-waits'
import { errText } from '@/lib/errors'
import { type LimitWaitAction, limitWaitWords } from '@/lib/limit-wait-words'
import { carryOn, dontWait, type LimitWait } from '@/lib/limit-waits'

/** The harness refused because the record changed first: the new one says it. */
const OVERTAKEN: ReadonlySet<unknown> = new Set([
  'limit_changed',
  'limit_is_back',
  'busy',
  'nothing_to_retry',
])

/**
 * A chat at its usage limit, above the composer: until when it waits, or why
 * it doesn't, and what the person can do. A press changes nothing here by
 * itself: the buttons stay off until the harness's record changes, so the bar
 * never says "stopped" while the chat starts underneath.
 */
export function LimitWaitBar({
  wait,
  onRetry,
}: {
  wait: LimitWait
  /** Run the failed answer again now (`harness::retry`). */
  onRetry: () => Promise<void>
}) {
  useDateTimeFormat()
  const now = useWordsNow(wait)
  /** The record a button was pressed on; a new one turns the buttons on. */
  const [pressed, setPressed] = useState<LimitWait | null>(null)
  const [failed, setFailed] = useState<{ on: LimitWait; text: string }>()
  const words = limitWaitWords(wait, { now })
  if (!words) return null

  const press = async (action: LimitWaitAction) => {
    setPressed(wait)
    setFailed(undefined)
    try {
      if (action === 'dont-wait') await dontWait(wait)
      else if (action === 'carry-on') await carryOn(wait)
      else await onRetry()
    } catch (err) {
      if (OVERTAKEN.has(errorCode(err))) return
      setPressed(null)
      setFailed({ on: wait, text: errText(err) })
    }
  }

  return (
    <section
      data-limit-wait={wait.state}
      aria-label="Usage limit"
      className="mb-2 flex flex-wrap items-center gap-x-3 gap-y-2 rounded-lg border border-border bg-popover px-4 py-2.5"
    >
      {/* Waiting is no failure: only a chat that stopped wears the colour. */}
      <Clock
        aria-hidden
        className={
          words.waits
            ? 'size-4 shrink-0 text-ink-faint'
            : 'size-4 shrink-0 text-alert'
        }
      />
      <p role="status" className="min-w-0 flex-1 basis-48 text-body text-ink">
        {words.line}
      </p>
      {words.actions.length > 0 ? (
        <div className="flex flex-wrap items-center gap-2">
          {words.actions.map(({ action, label }) => (
            <Button
              key={action}
              variant="secondary"
              data-limit-action={action}
              disabled={pressed === wait}
              onClick={() => void press(action)}
            >
              {label}
            </Button>
          ))}
        </div>
      ) : null}
      {failed?.on === wait ? (
        <p role="alert" className="basis-full pl-7 text-xs text-alert">
          {failed.text}
        </p>
      ) : null}
    </section>
  )
}
