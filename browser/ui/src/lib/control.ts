/**
 * Control of a tab (`browser::sessions::hold`): a person takes a tab from the
 * agents, and gives it back. The worker decides; this side says who it is with
 * a word only this window knows, and shows what the worker answers.
 *
 * A worker without it lists no `agent_working`: nothing is offered then, and
 * no call carries the word.
 */

import type { ExtensionIii } from '@iii-dev/console-ui'
import { useSyncExternalStore } from 'react'
import { z } from 'zod'
import type { BrowserSessionInfo } from './browser'

export const BROWSER_SESSIONS_HOLD_FUNCTION_ID = 'browser::sessions::hold'
export const BROWSER_HANDOFF_EXTEND_FUNCTION_ID = 'browser::handoff::extend'

/** Asked for each time; the worker holds it to a minute, so a window that is
 * gone lets go within one. */
export const HOLD_SECONDS = 60
/** How often a window that shows its tab goes on with its hold. */
export const RENEW_MS = 20_000

const WORD_KEY = 'iii.browser.holder'
/** The word of this page load, also for a page script that is loaded again. */
const memory = globalThis as unknown as { __iiiBrowserHolder?: string }

/**
 * What this window calls itself: the same after a reload, another in every
 * other window. It lives in memory and is left in the session storage only from
 * the moment the page goes until it is back, so a window that is duplicated,
 * which copies that storage, finds nothing there and makes up its own.
 */
export function holderWord(): string {
  const known = memory.__iiiBrowserHolder
  if (known) return known
  const word =
    takeLeftWord() ??
    globalThis.crypto?.randomUUID?.() ??
    `w-${Math.random().toString(36).slice(2)}${Math.random().toString(36).slice(2)}`
  memory.__iiiBrowserHolder = word
  globalThis.addEventListener?.('pagehide', () => {
    try {
      globalThis.sessionStorage?.setItem(WORD_KEY, word)
    } catch {
      // No storage here: the word lasts as long as the page.
    }
  })
  // Back from the browser's page cache: the page still has it.
  globalThis.addEventListener?.('pageshow', takeLeftWord)
  return word
}

function takeLeftWord(): string | null {
  try {
    const left = globalThis.sessionStorage?.getItem(WORD_KEY) ?? null
    globalThis.sessionStorage?.removeItem(WORD_KEY)
    return left
  } catch {
    return null
  }
}

// ── what the last read of the tab list said ─────────────────────────────────

let supported = false
let tabs: ReadonlyMap<string, BrowserSessionInfo> = new Map()
const listeners = new Set<() => void>()

/** A read of the tab list: who has which tab. */
export function noteTabs(sessions: readonly BrowserSessionInfo[]): void {
  if (sessions.length > 0) supported = sessions.some((s) => s.agent_working !== undefined)
  tabs = new Map(sessions.map((s) => [s.session_id, s]))
  for (const listener of [...listeners]) listener()
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

/** Whether a tab can be taken from here: the worker knows how, and nobody else
 * has it. For the surfaces that don't read the list themselves. */
export function useTakeable(sessionId: string): boolean {
  const read = () => {
    const tab = tabs.get(sessionId)
    return supported && tab?.agent_working !== undefined && tab.hold?.yours !== false
  }
  return useSyncExternalStore(subscribe, read, () => false)
}

// ── calls ───────────────────────────────────────────────────────────────────

/** A call about one tab: it says who asks, to a worker that wants to know. */
export function callTab<T>(iii: ExtensionIii, functionId: string, payload: object): Promise<T> {
  return iii.call<T>(functionId, supported ? { ...payload, holder: holderWord() } : { ...payload })
}

const holdAnswer = z.object({
  hold: z.object({ yours: z.boolean() }).optional(),
  still_running: z.string().optional(),
})

export interface HoldAnswer {
  /** Null when nobody has the tab. */
  yours: boolean | null
  /** The function of a step that goes on, or that kept the tab from us. */
  stillRunning: string | null
}

async function hold(
  iii: ExtensionIii,
  sessionId: string,
  seconds: number,
  how: { renew?: true; if_idle?: true } = {},
): Promise<HoldAnswer> {
  const res = await iii.call<unknown>(BROWSER_SESSIONS_HOLD_FUNCTION_ID, {
    session_id: sessionId,
    seconds,
    holder: holderWord(),
    ...how,
  })
  const answer = holdAnswer.parse(res)
  return { yours: answer.hold?.yours ?? null, stillRunning: answer.still_running ?? null }
}

/** Take the tab; `ifIdle` only between an agent's steps, as a first click does. */
export const takeTab = (iii: ExtensionIii, sessionId: string, ifIdle = false) =>
  hold(iii, sessionId, HOLD_SECONDS, ifIdle ? { if_idle: true } : {})
export const renewTab = (iii: ExtensionIii, sessionId: string) =>
  hold(iii, sessionId, HOLD_SECONDS, { renew: true })
export const giveTabBack = (iii: ExtensionIii, sessionId: string) => hold(iii, sessionId, 0)

/** More time for what an agent asked for; false when it is over. */
export async function extendHandoff(iii: ExtensionIii, handoffId: string): Promise<boolean> {
  const res = await iii.call<{ ok?: unknown } | null>(BROWSER_HANDOFF_EXTEND_FUNCTION_ID, {
    handoff_id: handoffId,
  })
  return res?.ok === true
}

/** What a person reads who takes a tab that is just being closed. */
export const TAB_CLOSES = 'This tab is being closed, or its profile cleared. Try again in a moment'

/** Why the worker refused an input or a tab. The bar over the page says it
 * already when an agent is in the middle of a step, or somebody else has the
 * tab; that it `closes` is for `TAB_CLOSES` to say. */
export function controlRefusal(error: string): 'agent' | 'somebody' | 'closes' | null {
  if (error.includes('an agent is in the middle of a step')) return 'agent'
  if (error.includes('a person has control of this tab')) return 'somebody'
  if (error.includes('this tab is being closed')) return 'closes'
  return null
}

/** Test seam. */
export function resetControl(): void {
  supported = false
  tabs = new Map()
  delete memory.__iiiBrowserHolder
}
