/**
 * A chat's watches, read from any worker that keeps
 * docs/sops/events-and-watches.md: an observer of
 * `<worker>::<thing>::on-event` that names a `watch_id` belongs to the watch
 * `<worker>::<thing>::watch-status` answers for. Everything here goes by the
 * names and fields of that standard, never by the worker.
 */

import { formatDateTime } from '@iii-dev/console-ui/format'
import type { SessionObserverInfo } from '@/lib/backend/observers'

export interface WatchTarget {
  /** One per watch, whatever number of observers it has. */
  key: string
  /** `<worker>::<thing>`: `watch-status` and `unwatch` hang off it. */
  prefix: string
  watchId: string
  namespace?: string
}

export interface WatchState {
  /** What is being watched, in the worker's words; null when it names none. */
  thing: string | null
  /** Being watched now. A watch without an observer for the moment still is. */
  live: boolean
  status: string
  stoppedBecause?: string
  snapshot: Record<string, unknown>
  lastError?: string
  expiresAt?: number
}

const EVENT = /^([^:]+::.+)::on-event$/

const recordOf = (value: unknown): Record<string, unknown> =>
  value !== null && typeof value === 'object' && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : {}

const textOf = (value: unknown): string | undefined =>
  typeof value === 'string' && value.trim() ? value.trim() : undefined

/** The one value a filter rule lets through, when it lets through only one. */
function pinnedTo(rule: unknown): string | undefined {
  const { $eq, $in } = recordOf(rule)
  if (Array.isArray($in)) return $in.length === 1 ? textOf($in[0]) : undefined
  return textOf(rule) ?? textOf($eq)
}

/** The watch an observer belongs to, or null for any other observer. */
export function watchTarget(observer: SessionObserverInfo): WatchTarget | null {
  const prefix = EVENT.exec(observer.functionId)?.[1]
  const watchId =
    textOf(observer.args?.watch_id) ??
    pinnedTo(observer.filters?.['input.watch_id']) ??
    pinnedTo(observer.filters?.['output.watch_id'])
  if (!prefix || !watchId) return null
  const { namespace } = observer
  return {
    key: [namespace ?? '', prefix, watchId].join('\0'),
    prefix,
    watchId,
    ...(namespace ? { namespace } : {}),
  }
}

/** Fields of the answer that say how the watch is, not what it watches. */
const ABOUT_THE_WATCH = new Set([
  'watch_id',
  'status',
  'stopped_because',
  'stop_on',
  'expires_at',
  'created_at',
  'updated_at',
])

/** `acme/shop#12`, `#orders`, `example.com/prices`: what the answer names. */
export function watchThing(answer: Record<string, unknown>): string | null {
  const named = Object.entries(answer).flatMap(([field, value]) => {
    const text = ABOUT_THE_WATCH.has(field) ? undefined : textOf(value)
    return text ? [[field, text] as const] : []
  })
  const find = (field: RegExp) => named.find(([name]) => field.test(name))?.[1]
  if (typeof answer.number === 'number') {
    const home = find(/^(repo|repository|project)$/) ?? named[0]?.[1]
    if (home) return `${home}#${answer.number}`
  }
  const thing = find(/(^|_)(name|title)$/) ?? find(/(^|_)url$/) ?? named[0]?.[1]
  return thing
    ? thing.replace(/^https?:\/\/(www\.)?/, '').replace(/\/+$/, '')
    : null
}

/** Epoch milliseconds of an RFC 3339 text or of a number of milliseconds. */
function timeOf(value: unknown): number | undefined {
  const at = typeof value === 'string' ? Date.parse(value) : value
  return typeof at === 'number' && Number.isFinite(at) ? at : undefined
}

/** The answer of `watch-status` (or `unwatch`); null when it is not one. */
export function parseWatch(value: unknown): WatchState | null {
  const answer = recordOf(value)
  const status = textOf(answer.status)
  if (!status) return null
  const stoppedBecause = textOf(answer.stopped_because)
  return {
    thing: watchThing(answer),
    live: !stoppedBecause && (status === 'active' || status === 'preparing'),
    status,
    stoppedBecause,
    snapshot: recordOf(answer.snapshot),
    lastError: textOf(recordOf(answer.health).last_error),
    expiresAt: timeOf(answer.expires_at),
  }
}

const words = (text: string) => text.replaceAll('_', ' ').toLowerCase()

const PASSED = ['success', 'neutral', 'skipped']
const FAILED = [
  'failure',
  'error',
  'cancelled',
  'timed_out',
  'action_required',
  'startup_failure',
]

/** The checks of the snapshot's head in words, when it carries any. */
function checksInWords(snapshot: Record<string, unknown>): string | undefined {
  const outcomes = Object.values(recordOf(snapshot.ci))
    .map(recordOf)
    .filter((check) => !snapshot.head_sha || check.sha === snapshot.head_sha)
    // A commit status has its outcome in `status` and no `conclusion`.
    .map((check) => textOf(check.conclusion) ?? textOf(check.status) ?? '')
  if (outcomes.length === 0) return undefined
  if (outcomes.some((outcome) => FAILED.includes(outcome)))
    return 'a check failed'
  return outcomes.every((outcome) => PASSED.includes(outcome))
    ? 'checks passed'
    : 'checks running'
}

/** How the thing stands at the last look. */
function stateInWords(watch: WatchState): string | undefined {
  if (watch.status === 'preparing') return 'starting'
  if (watch.lastError) return 'the last look failed'
  const state = textOf(watch.snapshot.state)
  return checksInWords(watch.snapshot) ?? (state && words(state))
}

/** `until 18:43`, `until tomorrow`, `until Friday`, `until 3 Aug 2026`. */
function untilInWords(at: number, now: number): string | undefined {
  if (at <= now) return undefined
  const midnight = new Date(now).setHours(0, 0, 0, 0)
  // Rounded: a day is 23 or 25 hours long when the clocks change.
  const days = Math.round(
    (new Date(at).setHours(0, 0, 0, 0) - midnight) / 86_400_000,
  )
  if (days === 0)
    return `until ${formatDateTime(at, { date: false, time: { hour: '2-digit', minute: '2-digit' } })}`
  if (days === 1) return 'until tomorrow'
  if (days < 7)
    return `until ${formatDateTime(at, { date: { weekday: 'long' }, locale: 'en-US' })}`
  return `until ${formatDateTime(at, { date: { dateStyle: 'medium' } })}`
}

const ENDED: Record<string, string> = {
  done: 'it is done',
  expired: 'its time ran out',
  unwatched: 'it was turned off',
  // A worker that does not say why yet.
  stopped: 'it was stopped',
  no_observer: 'this chat no longer observed it',
  unreadable: 'it could not be read any more',
  no_progress: 'many events led to nothing new',
}

function endInWords(watch: WatchState): string {
  const { status, snapshot } = watch
  const reason =
    watch.stoppedBecause ?? (status === 'completed' ? 'done' : status)
  if (reason === 'done') {
    if (snapshot.merged === true) return 'merged'
    const state = textOf(snapshot.state)
    if (state) return words(state)
  }
  return ENDED[reason] ?? words(reason)
}

/** The watch as its row says it: what, and how it stands or why it ended. */
export function watchLine(
  watch: WatchState,
  now = Date.now(),
): { label: string; detail: string } {
  const thing = watch.thing ?? 'one thing'
  if (!watch.live)
    return { label: `Watched ${thing}`, detail: `Ended: ${endInWords(watch)}` }
  const until = watch.expiresAt && untilInWords(watch.expiresAt, now)
  return {
    label: `Watching ${thing}`,
    detail: [stateInWords(watch), until].filter(Boolean).join(' · '),
  }
}
