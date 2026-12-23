/**
 * The bar over the live view while the tab waits for a person
 * (`browser::handoff`): what is asked of them, and the one button that says
 * it is done. It reads the tab's own list of waiting handoffs, so a page
 * opened after the request shows it too, and it sits above the page, so it
 * covers none of the site's own buttons.
 */

import { Button, type Host, StatusPanel } from '@iii-dev/console-ui'
import { useCallback, useEffect, useState } from 'react'
import { type BrowserHandoff, confirmBrowserHandoff } from '../lib/browser'

/** After the button: how long the bar says it was heard while whoever asked
 * goes on, asks for something else, or closes the tab. */
export const HEARD_MS = 20_000
/** One request ended and the next is on its way: the bar holds its place. */
export const SWAP_MS = 1_000

export interface HandoffBarState {
  handoff: BrowserHandoff
  /** False once it is confirmed or over: the button is off. */
  waiting: boolean
  /** The person pressed the button here. */
  pressed: boolean
  /** Requests queued behind this one. */
  more: number
}

/** What the bar shows: the oldest request nobody answered here yet, else the
 * last one it showed, until that is let go. */
export function handoffBar(
  handoffs: readonly BrowserHandoff[],
  pressed: readonly string[],
  last: BrowserHandoff | null,
): HandoffBarState | null {
  const open = handoffs.filter((h) => !pressed.includes(h.handoff_id))
  if (open.length > 0) {
    return { handoff: open[0], waiting: true, pressed: false, more: open.length - 1 }
  }
  if (!last) return null
  return { handoff: last, waiting: false, pressed: pressed.includes(last.handoff_id), more: 0 }
}

const NONE: readonly BrowserHandoff[] = []

export function HandoffBar({
  host,
  sessionId,
  handoffs = NONE,
}: {
  host: Host
  sessionId: string
  handoffs?: readonly BrowserHandoff[]
}) {
  const [pressed, setPressed] = useState<readonly string[]>([])
  const [last, setLast] = useState<BrowserHandoff | null>(null)
  const bar = handoffBar(handoffs, pressed, last)
  const id = bar?.handoff.handoff_id
  const waiting = bar?.waiting === true
  const heard = bar?.pressed === true

  // biome-ignore lint/correctness/useExhaustiveDependencies: every read of the list makes new objects; the id says when it is another request
  useEffect(() => {
    if (!bar) return
    if (waiting) {
      setLast(bar.handoff)
      return
    }
    const timer = window.setTimeout(() => setLast(null), heard ? HEARD_MS : SWAP_MS)
    return () => window.clearTimeout(timer)
  }, [id, waiting, heard])

  const confirm = useCallback(() => {
    if (!id) return
    setPressed((ids) => [...ids, id])
    // Not heard: the button comes back.
    confirmBrowserHandoff(host.iii, sessionId, id).catch(() =>
      setPressed((ids) => ids.filter((other) => other !== id)),
    )
  }, [host, sessionId, id])

  if (!bar) return null
  return (
    <div className="br-ui-banner br-ui-handoff" role="alert">
      <StatusPanel
        variant="warn"
        headline={bar.pressed ? 'Got it' : 'Waiting for you'}
        detail={
          bar.pressed
            ? 'iii goes on from here. If anything is left to do, it says so here.'
            : `${bar.handoff.instructions}${bar.more > 0 ? ` (${bar.more} more waiting)` : ''}`
        }
      />
      <Button variant="primary" size="sm" onClick={confirm} disabled={!bar.waiting}>
        {bar.handoff.confirm_label}
      </Button>
    </div>
  )
}
