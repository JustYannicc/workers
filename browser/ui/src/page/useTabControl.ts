/** One tab's control, as its page needs it: who has it, and the two buttons. */

import type { Host } from '@iii-dev/console-ui'
import { useCallback, useEffect, useRef, useState } from 'react'
import type { BrowserSessionInfo } from '../lib/browser'
import { giveTabBack, RENEW_MS, renewTab, takeTab } from '../lib/control'

/** Who has a tab. `none`: the worker knows nothing of control. */
export type Controller = 'none' | 'you' | 'somebody' | 'agent' | 'nobody'

export function controllerOf(session: BrowserSessionInfo): Controller {
  if (session.agent_working === undefined) return 'none'
  if (session.hold) return session.hold.yours ? 'you' : 'somebody'
  return session.agent_working ? 'agent' : 'nobody'
}

/**
 * Go on with a hold while this window's page can be seen; what to call when it
 * ends. A page that goes out of sight says so once more, so that whoever is back
 * within the minute still has the tab, and then lets it go.
 */
export function holdWhileSeen(renew: () => void): () => void {
  let timer: number | undefined
  const follow = () => {
    window.clearInterval(timer)
    renew()
    if (!document.hidden) timer = window.setInterval(renew, RENEW_MS)
  }
  follow()
  document.addEventListener('visibilitychange', follow)
  return () => {
    window.clearInterval(timer)
    document.removeEventListener('visibilitychange', follow)
  }
}

export interface TabControl {
  controller: Controller
  /** The person had the tab, and it ended without them giving it back. */
  away: boolean
  /** A button's answer is on its way. */
  busy: boolean
  /** The button: false when the tab stays with whoever has it. */
  take: () => Promise<boolean>
  /** A first click or key: false while an agent is in the middle of a step, or
   * somebody else has the tab. */
  takeByHand: () => Promise<boolean>
  /** `first`: what has to arrive before the tab goes back. */
  giveBack: (first?: () => Promise<unknown>) => Promise<void>
}

export function useTabControl(
  host: Host,
  session: BrowserSessionInfo,
  /** The page is on screen. */
  enabled: boolean,
  /** The list is read again: it says who has the tab. */
  refresh: () => void,
): TabControl {
  const sessionId = session.session_id
  const controller = controllerOf(session)
  const [busy, setBusy] = useState(false)

  // Whatever the list makes of it: a new `refresh` renews nothing by itself.
  const refreshRef = useRef(refresh)
  useEffect(() => {
    refreshRef.current = refresh
  }, [refresh])

  // While somebody can see the tab its hold goes on. A page that is gone, or
  // in the background, stops asking, and the worker frees the tab in a minute.
  const renewing = enabled && controller === 'you'
  useEffect(() => {
    if (!renewing) return
    return holdWhileSeen(() => {
      renewTab(host.iii, sessionId).then(
        (answer) => {
          if (answer.yours !== true) refreshRef.current()
        },
        // The next one may get through.
        () => {},
      )
    })
  }, [renewing, host, sessionId])

  // It ended, and not by their own hand.
  const hadRef = useRef(false)
  const [away, setAway] = useState(false)
  useEffect(() => {
    if (controller === 'you') {
      hadRef.current = true
      setAway(false)
    } else if (hadRef.current) {
      hadRef.current = false
      setAway(true)
    }
  }, [controller])

  const ask = useCallback(
    async (ifIdle: boolean) => {
      const answer = await takeTab(host.iii, sessionId, ifIdle)
      refreshRef.current()
      return answer.yours === true
    },
    [host, sessionId],
  )
  const take = useCallback(async () => {
    setBusy(true)
    try {
      return await ask(false)
    } finally {
      setBusy(false)
    }
  }, [ask])
  const takeByHand = useCallback(() => ask(true), [ask])
  const giveBack = useCallback(
    async (first?: () => Promise<unknown>) => {
      setBusy(true)
      try {
        await first?.()
        hadRef.current = false
        await giveTabBack(host.iii, sessionId)
        refreshRef.current()
      } finally {
        setBusy(false)
      }
    },
    [host, sessionId],
  )

  return { controller, away, busy, take, takeByHand, giveBack }
}
