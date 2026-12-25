/**
 * What a chat at its usage limit says, and what the person can do about it,
 * without any looks: for the row or card that shows it.
 *
 * A press changes nothing by itself: `busy` holds until the harness's record
 * changes, so a view never says "stopped" while the chat starts underneath.
 */
import { errorCode } from '@iii-dev/console-ui/format'
import { useState } from 'react'
import { useLimitWait, useWordsNow } from '@/hooks/use-limit-waits'
import { retryTurn } from '@/lib/backend/claude-accounts'
import { errText } from '@/lib/errors'
import {
  type LimitWaitAction,
  type LimitWaitWords,
  limitWaitWords,
} from '@/lib/limit-wait-words'
import { carryOn, dontWait, type LimitWait } from '@/lib/limit-waits'

/** The harness refused because the record changed first: the new one says it. */
const OVERTAKEN: ReadonlySet<unknown> = new Set([
  'limit_changed',
  'limit_is_back',
  'busy',
  'nothing_to_retry',
])

export interface LimitWaitEntry extends LimitWaitWords {
  /** When it carries on by itself; null when it doesn't. May have passed. */
  untilMs: number | null
  press: (action: LimitWaitAction) => Promise<void>
  /** A press is on its way or done: the buttons are off until the record changes. */
  busy: boolean
  /** Why the last press did nothing. */
  error: string | null
}

/** Null when the chat stands at no limit, or while an answer tries it. */
export function useLimitWaitEntry(
  sessionId: string | null | undefined,
  enabled = true,
): LimitWaitEntry | null {
  const wait = useLimitWait(sessionId, enabled)
  const now = useWordsNow(wait)
  /** The record a button was pressed on; a new one turns the buttons on. */
  const [pressed, setPressed] = useState<LimitWait | null>(null)
  const [failed, setFailed] = useState<{ on: LimitWait; text: string }>()
  const words = wait && limitWaitWords(wait, { now })
  if (!words) return null

  const press = async (action: LimitWaitAction) => {
    if (pressed === wait) return
    setPressed(wait)
    setFailed(undefined)
    try {
      if (action === 'dont-wait') await dontWait(wait)
      else if (action === 'carry-on') await carryOn(wait)
      else await retryTurn(wait.sessionId)
    } catch (err) {
      if (OVERTAKEN.has(errorCode(err))) return
      setPressed(null)
      setFailed({ on: wait, text: errText(err) })
    }
  }

  return {
    ...words,
    untilMs: words.waits ? wait.dueAtMs : null,
    press,
    busy: pressed === wait,
    error: failed?.on === wait ? failed.text : null,
  }
}
