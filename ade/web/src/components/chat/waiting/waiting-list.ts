/**
 * What a chat waits for (`harness::waiting::list`), and the words for it at the
 * end of the chat. The harness decides what is there and whether the agent
 * waits for it; here it only gets its sentence.
 */

/** `waiting`: the agent goes on by itself after it. `running`: it only runs
 *  along. */
export type WaitingState = 'waiting' | 'running' | 'needs_you' | 'stuck'

export interface WaitingEntry {
  id: string
  /** `subagent`, `command`, `server`, `monitor`, `observer`, `timer`,
   *  `approval`, `question`, `person`, or one a newer harness knows. */
  kind: string
  state: WaitingState
  /** Absent when nobody gave it words. Never a command line. */
  title?: string
  sinceMs?: number
  untilMs?: number
  /** The chat to open for it. */
  sessionId?: string
  canStop: boolean
  /** Something iii did not start ends with it: ask before stopping it. */
  askFirst: boolean
  /** Why its last Stop failed, where its worker says so afterwards. */
  stopError?: string
}

export interface WaitingList {
  entries: WaitingEntry[]
  /** Parts of the answer nobody could give: `commands`, `subagents`, … */
  unknown: string[]
  /** The harness's clock minus this tab's. */
  skewMs: number
  /** When the turn that runs now began, on the harness's clock. */
  turnStartedMs?: number
}

const text = (value: unknown): string | undefined =>
  typeof value === 'string' && value.trim() !== '' ? value : undefined
const time = (value: unknown): number | undefined =>
  typeof value === 'number' && Number.isFinite(value) ? value : undefined
const STATES: readonly unknown[] = ['waiting', 'running', 'needs_you', 'stuck']

/** The harness's answer, asked for at `askedAtMs`: it looks at its clock first
 *  and may take seconds to ask the others. A row that is none is left out. */
export function parseWaitingList(raw: unknown, askedAtMs: number): WaitingList {
  const answer = (raw ?? {}) as Record<string, unknown>
  const items = Array.isArray(answer.items) ? answer.items : []
  const entries = items.flatMap((item): WaitingEntry[] => {
    const row = (item ?? {}) as Record<string, unknown>
    const [id, kind] = [text(row.id), text(row.kind)]
    if (!id || !kind || !STATES.includes(row.state)) return []
    return [
      {
        id,
        kind,
        state: row.state as WaitingState,
        title: text(row.title),
        sinceMs: time(row.since_ms),
        untilMs: time(row.until_ms),
        sessionId: text(row.session_id),
        canStop: row.can_stop === true,
        askFirst: row.ask_first === true,
        stopError: text(row.stop_error),
      },
    ]
  })
  const unknown = Array.isArray(answer.unknown) ? answer.unknown : []
  const now = time(answer.now_ms)
  return {
    entries,
    unknown: unknown.filter((part): part is string => typeof part === 'string'),
    skewMs: now === undefined ? 0 : now - askedAtMs,
    turnStartedMs: time(answer.turn_started_ms),
  }
}

/** Nothing rings when one of these ends: a command, or another harness's own
 *  sub-agent, which nobody here can stop either. */
export function endsUnheard(entry: WaitingEntry): boolean {
  if (entry.kind === 'subagent') return !entry.canStop
  return ['command', 'server', 'monitor'].includes(entry.kind)
}

/** The harness calls it stuck this long after its time. */
const OVERDUE_MS = 60_000

/** When to read the list again although nothing rings, in ms from `now` (the
 *  harness's clock); null when a ring says all. */
export function readAgainIn(list: WaitingList, now: number): number | null {
  if (list.entries.some(endsUnheard)) return 5_000
  const due = list.entries.flatMap(({ untilMs, state }) =>
    untilMs && state !== 'stuck' ? untilMs + OVERDUE_MS + 1_000 - now : [],
  )
  // Whoever could not answer may be back.
  if (list.unknown.length > 0) due.push(30_000)
  return due.length > 0 ? Math.max(1_000, Math.min(...due)) : null
}

/** What a turn started itself is its own work, which the turn shows. */
export function beforeTurn(
  entries: readonly WaitingEntry[],
  turnStartedMs: number,
): WaitingEntry[] {
  return entries.filter(
    (entry) =>
      entry.state === 'needs_you' || (entry.sinceMs ?? 0) < turnStartedMs,
  )
}

const KINDS: Record<string, readonly [one: string, several: string]> = {
  subagent: ['sub-agent', 'sub-agents'],
  command: ['command', 'commands'],
  server: ['server', 'servers'],
  monitor: ['monitor', 'monitors'],
  observer: ['event', 'events'],
  timer: ['timer', 'timers'],
}
const OTHER = ['task', 'tasks'] as const

export const kindWord = (kind: string): string => (KINDS[kind] ?? OTHER)[0]

/** "2 sub-agents and 1 command". */
export function counted(entries: readonly WaitingEntry[]): string {
  const counts = new Map<string, number>()
  for (const { kind } of entries) {
    const known = kind in KINDS ? kind : ''
    counts.set(known, (counts.get(known) ?? 0) + 1)
  }
  const parts = [...counts]
    .sort(([a], [b]) => order(a) - order(b))
    .map(([kind, n]) => `${n} ${(KINDS[kind] ?? OTHER)[n === 1 ? 0 : 1]}`)
  const last = parts.pop() ?? ''
  return parts.length > 0 ? `${parts.join(', ')} and ${last}` : last
}
const order = (kind: string) => {
  const at = Object.keys(KINDS).indexOf(kind)
  return at < 0 ? Number.MAX_SAFE_INTEGER : at
}

const article = (word: string) => (/^[aeiou]/.test(word) ? 'an' : 'a')

export function clockTime(ms: number, now: number): string {
  const at = new Date(ms)
  const words = at.toLocaleTimeString([], {
    hour: '2-digit',
    minute: '2-digit',
  })
  if (at.toDateString() === new Date(now).toDateString()) return words
  const day = at.toLocaleDateString([], { day: 'numeric', month: 'short' })
  return `${words}, ${day}`
}

export interface WorkLine {
  title: string
  /** Quieter, after the title. */
  detail?: string
  /** The entries the title is about. */
  about: WaitingEntry[]
  state: 'waiting' | 'running' | 'stuck'
  /** Since when, for the clock. */
  sinceMs?: number
}

/**
 * One sentence for everything that goes on without the person. Only what is
 * waited for counts when something is; the rest stands in Details.
 */
export function workLine(
  entries: readonly WaitingEntry[],
  now: number,
): WorkLine | null {
  const of = (state: WaitingState) =>
    entries.filter((entry) => entry.state === state)
  const state = (['waiting', 'stuck', 'running'] as const).find(
    (each) => of(each).length > 0,
  )
  if (!state) return null
  const about = of(state)
  const [only] = about
  const since = about.flatMap((entry) => entry.sinceMs ?? [])
  const line = {
    about,
    state,
    sinceMs: since.length > 0 ? Math.min(...since) : undefined,
  }
  if (about.length > 1) {
    const titles = about.flatMap((entry) => entry.title ?? [])
    const verb = { waiting: 'Waiting on', stuck: 'Stuck:', running: 'Running' }
    return {
      ...line,
      title: `${verb[state]} ${counted(about)}`,
      detail: titles.join(', ') || undefined,
    }
  }
  if (state === 'waiting' && only.kind === 'timer' && only.untilMs) {
    // The time says it all: a clock beside it would count the wrong way.
    return {
      ...line,
      title: `Waiting until ${clockTime(only.untilMs, now)}`,
      detail: only.title,
      sinceMs: undefined,
    }
  }
  const words = { waiting: 'Waiting', stuck: 'Stuck', running: 'Running' }
  if (only.title) return { ...line, title: `${words[state]} · ${only.title}` }
  const kind = kindWord(only.kind)
  const verb = { waiting: 'Waiting on', stuck: 'Stuck on', running: 'Running' }
  return { ...line, title: `${verb[state]} ${article(kind)} ${kind}` }
}

/** What nobody could check, in a sentence; never taken for "nothing". */
export function uncheckedWords(unknown: readonly string[]): string | null {
  const parts = [
    unknown.includes('commands') ? 'background commands' : null,
    unknown.includes('subagents') ? 'sub-agents' : null,
    unknown.includes('observers') ? 'what it observes' : null,
  ].filter((part) => part !== null)
  return parts.length > 0 ? `Couldn't check ${parts.join(' and ')}` : null
}

/** The sub-agents that need the person, each once, with what it asked first.
 *  The chat's own cards stand in it. */
export function needingYou(
  entries: readonly WaitingEntry[],
  conversationId: string,
): WaitingEntry[] {
  const asks = entries.filter((entry) => entry.state === 'needs_you')
  // The chat asks itself: that comes first, and the card is there.
  if (asks.some((entry) => entry.sessionId === conversationId)) return []
  const seen = new Set<string>()
  return asks.filter(({ sessionId }) => {
    if (sessionId === undefined || seen.has(sessionId)) return false
    seen.add(sessionId)
    return true
  })
}
