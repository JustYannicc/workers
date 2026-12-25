/**
 * The harness's side of notices (`harness::notices::*`): it decides once, for
 * every device, what is worth a notice and who gives it. This file only calls
 * and parses.
 */

import type { IIIConnectionState, IiiClient } from '@/lib/iii-client'

const PRESENT = 'harness::notices::present'
const SHOWN = 'harness::notices::shown'
const ON_CHANGED = 'harness::notices::on-changed'
const WATCH_FN = 'ade::notices-watch'
const CALL_MS = 10_000

const KINDS = ['needs-you', 'done', 'failed', 'limit'] as const
export type NoticeKind = (typeof KINDS)[number]

export interface Notice {
  id: string
  /** The main chat, also when it was one of its sub-agents. */
  session_id: string
  kind: NoticeKind
  /** Only ever compared: it rises, by any amount. */
  revision: number
  /** The chats of one notice for several that are done. */
  chats?: string[]
}

export interface NoticeEvent {
  op: 'show' | 'take-back'
  notice: Notice
  /** The one device that makes the sound. */
  ring?: string
  /** Every open console shows it. */
  show_on?: 'all'
}

/** What this device can do for a notice. */
export interface Shows {
  sound: boolean
  system: boolean
  only_needs_you: boolean
}

export interface Presence {
  device_id: string
  /** How long ago, because clocks differ. Absent: never. */
  used_at_ms_ago?: number
  /** The chats on screen in a window in front. */
  chats: string[]
  shows: Shows
  gone?: true
}

export interface NoticesHarness {
  /** Says that this device is there; answers what is open. */
  present: (presence: Presence) => Promise<Notice[]>
  shown: (deviceId: string, notice: Notice) => Promise<void>
  onChanged: (listener: (event: NoticeEvent) => void) => () => void
  /** Calls back with every state, the current one first. */
  onConnection: (listener: (state: IIIConnectionState) => void) => () => void
}

type Raw = Record<string, unknown>
const record = (value: unknown): Raw =>
  value && typeof value === 'object' ? (value as Raw) : {}

/** `null` for one this console doesn't know how to show. */
export function parseNotice(value: unknown): Notice | null {
  const { id, session_id, kind, revision, chats } = record(value)
  const known = KINDS.find((name) => name === kind)
  if (
    typeof id !== 'string' ||
    typeof session_id !== 'string' ||
    typeof revision !== 'number' ||
    !known
  )
    return null
  const ids = Array.isArray(chats)
    ? chats.filter((chat): chat is string => typeof chat === 'string')
    : []
  return {
    id,
    session_id,
    kind: known,
    revision,
    ...(ids.length > 1 ? { chats: ids } : {}),
  }
}

export function parseNoticeEvent(value: unknown): NoticeEvent | null {
  const { op, notice, ring, show_on } = record(value)
  const parsed = parseNotice(notice)
  if (!parsed || (op !== 'show' && op !== 'take-back')) return null
  return {
    op,
    notice: parsed,
    ...(typeof ring === 'string' ? { ring } : {}),
    ...(show_on === 'all' ? { show_on } : {}),
  }
}

export function noticesHarness(client: IiiClient): NoticesHarness {
  const options = { timeoutMs: CALL_MS }
  return {
    present: async (presence) => {
      const answer = await client.call(PRESENT, { ...presence }, options)
      const { open } = record(answer)
      return (Array.isArray(open) ? open : [])
        .map(parseNotice)
        .filter((notice) => notice !== null)
    },
    shown: async (device_id, { id, revision }) => {
      await client.call(SHOWN, { device_id, id, revision }, options)
    },
    onChanged: (listener) => {
      const fn = `${WATCH_FN}::${Math.random().toString(36).slice(2, 10)}`
      const off = client.on(fn, (payload) => {
        const event = parseNoticeEvent(payload)
        if (event) listener(event)
      })
      const stop = client.observe(ON_CHANGED, `${fn}::${client.browserId}`)
      return () => {
        stop()
        off()
      }
    },
    onConnection: (listener) => client.addConnectionStateListener(listener),
  }
}
