import { turnStartedAt } from '@/lib/turn-starts'
import {
  formatTurnDuration,
  harnessTurnOf,
  type TurnTimes,
} from '@/lib/turn-summary'
import type {
  AssistantMessage,
  FunctionCallMessage,
  Message,
} from '@/types/chat'
import { answerBefore } from './answer-before'
import { type FlatTimelineRow, rowEntryIds } from './transcript-window'

/**
 * Which rows of a chat stand behind one line. `turnFolds` says it for a
 * finished turn: the way to an answer is "Worked for 9s". The rule is T3 Code's
 * (`deriveTurnFolds`, see ade/NOTICE), read from iii's rows. Any other rule can
 * make folds of its own: `foldRows` only asks what a fold hides, and where its
 * line stands.
 */
export interface Fold {
  /** Stays the same while the fold grows and older pages load. */
  key: string
  label: string
  /** Key of the row the line stands above. */
  anchor: string
  /** The transcript entries behind the line. */
  hidden: ReadonlySet<string>
  /** The first call of the turn this line speaks for: `TurnTimes` has the
   *  turn's time by it. */
  firstCall?: string
}

/** Calls that put something in front of the person to answer. */
const QUESTION_IDS: ReadonlySet<string> = new Set([
  'harness::ask',
  'ade::working-directory::propose',
])

/** From here on a reply is an answer of its own, also when somebody wrote
 *  into the turn after it. */
const MIN_REPLY_KEPT = 120

const IMAGE_RE = /!\[[^\]]*\]/

/** What one message or event set off, down to the next one. */
interface Stretch {
  opener: Message | null
  rows: FlatTimelineRow[]
  /** The harness's name for the turn, where a row tells it. */
  turn: string | null
}

type Turn = [Stretch, ...Stretch[]]

const messagesOf = (row: FlatTimelineRow): Message[] => {
  if (row.kind === 'fold') return []
  return row.kind === 'activity-group'
    ? row.row.items.map((item) => item.message)
    : [row.message]
}

/** The message a row starts a turn with, if it does. */
function openerOf(row: FlatTimelineRow): Message | null {
  if (row.kind === 'activity-group') {
    // An event that only called a function, or was not due yet, wakes nobody.
    for (const item of row.row.items) {
      if (item.kind !== 'observer-activity') return null
      if (item.notification) return item.notification
    }
    return null
  }
  if (row.kind !== 'message' || row.message.role !== 'user') return null
  // The harness sent the reply back for its form: the turn goes on.
  return row.message.validation ? null : row.message
}

function turnOf(row: FlatTimelineRow): string | null {
  for (const message of messagesOf(row)) {
    const turn = harnessTurnOf(message.id)
    if (turn) return turn
  }
  return null
}

/** The rows by turn. A message the person sent while it ran splits it in
 *  parts, each with a line of its own. */
function turnsOf(rows: readonly FlatTimelineRow[]): Turn[] {
  const stretches: { opening: FlatTimelineRow | null; stretch: Stretch }[] = []
  const start = (opening: FlatTimelineRow | null, opener: Message | null) => {
    const stretch: Stretch = { opener, rows: [], turn: null }
    stretches.push({ opening, stretch })
    return stretch
  }
  let current: Stretch | undefined
  for (const row of rows) {
    const opener = openerOf(row)
    if (opener) {
      current = start(row, opener)
      continue
    }
    const turn = turnOf(row)
    // A turn that is run again has no message of its own.
    if (!current || (turn && current.turn && turn !== current.turn)) {
      current = start(null, null)
    }
    current.turn ??= turn
    current.rows.push(row)
  }

  const turns: Turn[] = []
  for (const { opening, stretch } of stretches) {
    const turn = turns.at(-1)
    const part = turn?.at(-1)
    if (!turn || !part || !stretch.turn || stretch.turn !== part.turn) {
      turns.push([stretch])
      continue
    }
    const { opener } = stretch
    if (opener?.role === 'user' && !opener.notification && !opener.command) {
      turn.push(stretch)
      continue
    }
    // An event or `/compact` in the middle of a turn begins nothing new.
    if (opening) part.rows.push(opening)
    part.rows.push(...stretch.rows)
  }
  return turns
}

/** Of the agent itself, and not about it. */
const isAgents = (message: Message) =>
  message.role !== 'system' && message.role !== 'user'

const isStopNotice = (message: Message) =>
  message.role === 'system' && message.id.endsWith('_stopped')

/** Nothing was said: a reply that is only calls has empty words. */
const isBlank = (message: AssistantMessage) =>
  !message.content.trim() && !message.pictures?.length

interface Replies {
  /** The turn's last words, which are its answer. */
  answer: AssistantMessage | null
  /** They closed the turn: no call came after them. */
  closed: boolean
  kept: Set<string>
}

/** The replies that never fold. */
function repliesOf(turn: Turn): Replies {
  const kept = new Set<string>()
  let answer: AssistantMessage | null = null
  let closed = false
  for (const part of [...turn].reverse()) {
    const messages = part.rows.flatMap(messagesOf)
    let nextCall: FunctionCallMessage | null = null
    let last: AssistantMessage | null = null
    for (const message of [...messages].reverse()) {
      if (message.role === 'function-call') nextCall = message
      if (message.role !== 'assistant' || isBlank(message)) continue
      const asks = QUESTION_IDS.has(nextCall?.functionId ?? '')
      if (!last) {
        last = message
        const goesOn =
          nextCall !== null || message.stopReason === 'function_call'
        if (!answer) {
          answer = message
          closed = !goesOn && !message.streaming
          kept.add(message.id)
          const before = closed
            ? answerBefore(messages, message, QUESTION_IDS)
            : null
          if (before) kept.add(before.id)
        } else if (!goesOn || message.content.trim().length >= MIN_REPLY_KEPT) {
          // Somebody read it, and wrote the message under it.
          kept.add(message.id)
        }
      }
      if (asks || message.pictures?.length || IMAGE_RE.test(message.content)) {
        kept.add(message.id)
      }
      nextCall = null
    }
  }
  return { answer, closed, kept }
}

/** Whether a message is a step on the way. Calls are asked one by one. */
function isStep(message: Message, kept: ReadonlySet<string>): boolean {
  switch (message.role) {
    case 'thought':
      return true
    case 'assistant':
      return !kept.has(message.id)
    case 'user':
      return message.validation === true
    case 'system':
      // What the model was told, and what the line itself says. Anything
      // else is news for the person.
      return (
        message.kind === 'skills' ||
        message.kind === 'model-note' ||
        (message.kind === 'working-dir' && message.scope?.cause === 'moved') ||
        message.id.endsWith(':checklist') ||
        isStopNotice(message)
      )
    default:
      return false
  }
}

const isCompaction = (message: Message) =>
  message.role === 'system' && message.kind === 'compaction'

/**
 * The folds of every turn that is over and has its answer. A turn that failed
 * has none, and neither has the last one when the person stopped it: there is
 * something to look at.
 *
 * `keepsInSight` is the list's word on a call: it failed, still runs in the
 * background, or shows a card.
 */
export function turnFolds(
  rows: readonly FlatTimelineRow[],
  {
    idle,
    keepsInSight = () => false,
    wasFolded = () => false,
    worked = new Map(),
  }: {
    idle: boolean
    keepsInSight?: (call: FunctionCallMessage) => boolean
    /** By key: the turn was over once, with the chat at rest. */
    wasFolded?: (key: string) => boolean
    /** By a turn's first call: how long it took, `null` when unknown. */
    worked?: TurnTimes['worked']
  },
): Fold[] {
  const turns = turnsOf(rows)
  const folds: Fold[] = []
  // Right after a message is sent nothing says yet whether it starts a turn or
  // lands in the running one: until then the one above is at work too.
  let atWork = !idle
  for (let index = turns.length - 1; index >= 0; index--) {
    const turn = turns[index]
    const isLast = index === turns.length - 1
    const messages = turn.flatMap((part) => part.rows.flatMap(messagesOf))
    const { answer, closed, kept } = repliesOf(turn)
    const [first] = turn
    const id =
      first.turn ?? first.opener?.id ?? answer?.id ?? messages[0]?.id ?? ''
    const stopped =
      messages.some(isStopNotice) || answer?.stopReason === 'aborted'
    const over =
      !atWork || (!isLast && (stopped || closed || wasFolded(`turn:${id}`)))
    if (messages.some(isAgents)) atWork = false
    // The chat rests while an approval waits, and the turn goes on after it.
    const waits =
      !closed &&
      !stopped &&
      messages.some(
        (m) => m.role === 'function-call' && (m.pendingApproval || m.running),
      )
    if (!over || waits || (stopped ? isLast : !answer)) continue
    if (
      answer?.stopReason === 'error' ||
      messages.some(
        (m) =>
          (m.role === 'system' && m.kind === 'turn-failure') ||
          ((m.role === 'assistant' || m.role === 'thought') && m.streaming),
      )
    ) {
      continue
    }

    const lastCompaction = messages.filter(isCompaction).at(-1)
    const hides = (message: Message) =>
      message.role === 'function-call'
        ? !message.pendingApproval &&
          !message.running &&
          !QUESTION_IDS.has(message.functionId) &&
          !keepsInSight(message)
        : isCompaction(message)
          ? message !== lastCompaction
          : isStep(message, kept)

    const end = stopped ? messages.filter(isAgents).at(-1) : answer
    const firstCall = messages.find((m) => m.role === 'function-call')?.id
    turn.forEach((part, partIndex) => {
      const hidden = new Set<string>()
      let steps = 0
      for (const row of part.rows) {
        const behind = messagesOf(row).filter(hides)
        steps += behind.filter((message) => !isCompaction(message)).length
        // A thought that stands for a run of them takes the others along.
        const ids =
          row.kind === 'activity-group'
            ? behind.map((message) => message.id)
            : behind.length > 0
              ? rowEntryIds(row)
              : []
        for (const entry of ids) hidden.add(entry)
      }
      if (steps === 0) return
      const partEnd =
        partIndex === 0 || partIndex === turn.length - 1
          ? end
          : part.rows.flatMap(messagesOf).filter(isAgents).at(-1)
      const known =
        partIndex === 0 && !stopped && firstCall !== undefined
          ? worked.get(firstCall)
          : undefined
      const ms = known === undefined ? msBetween(part.opener, partEnd) : known
      const time = ms === null ? null : formatTurnDuration(ms)
      folds.push({
        key: partIndex === 0 ? `turn:${id}` : `turn:${id}:${part.opener?.id}`,
        label:
          partIndex > 0
            ? time
              ? `Continued for ${time}`
              : 'Continued'
            : stopped
              ? time
                ? `You stopped after ${time}`
                : 'You stopped this response'
              : time
                ? `Worked for ${time}`
                : 'Worked',
        anchor: part.rows[0].key,
        hidden,
        ...(partIndex === 0 && firstCall !== undefined ? { firstCall } : {}),
      })
    })
  }
  return folds.reverse()
}

/** For what `TurnTimes` doesn't say: a turn without calls, one that was stopped,
 *  and the part after a message sent into a turn. */
function msBetween(
  opener: Message | null,
  end: Message | null | undefined,
): number | null {
  if (!end) return null
  const turn = harnessTurnOf(end.id)
  const start =
    (turn ? turnStartedAt(turn) : undefined) ??
    (opener?.role === 'user' && !opener.command ? opener.createdAt : undefined)
  return start !== undefined && end.createdAt > start
    ? end.createdAt - start
    : null
}

/**
 * The rows with each fold's line in its place, and without what a closed one
 * hides. A batch that keeps some of its calls in sight stays, and names them.
 * The rows of a closed fold that `isLeaving` are still there, marked as going.
 */
export function foldRows(
  rows: readonly FlatTimelineRow[],
  folds: readonly Fold[],
  isOpen: (key: string) => boolean,
  isLeaving: (key: string) => boolean = () => false,
): FlatTimelineRow[] {
  const lines = new Map(folds.map((fold) => [fold.anchor, fold]))
  const closed = closedEntries(folds, isOpen)
  const gone = closedEntries(folds, (key) => isOpen(key) || isLeaving(key))
  return rows.flatMap((row): FlatTimelineRow[] => {
    const line = lines.get(row.key)
    const output: FlatTimelineRow[] = line
      ? [
          {
            kind: 'fold',
            key: line.key,
            label: line.label,
            open: isOpen(line.key),
            staggerIndex: row.staggerIndex,
          },
        ]
      : []
    const ids = rowEntryIds(row)
    const kept = ids.filter((id) => !closed.has(id))
    if (kept.length === ids.length) output.push(row)
    else if (kept.length > 0 && row.kind === 'activity-group') {
      output.push({ ...row, kept: new Set(kept) })
    } else if (row.kind !== 'fold' && !ids.some((id) => gone.has(id))) {
      output.push({ ...row, leaving: true })
    }
    return output
  })
}

/** The entries that are behind a closed line. */
export function closedEntries(
  folds: readonly Fold[],
  isOpen: (key: string) => boolean,
): ReadonlySet<string> {
  const closed = new Set<string>()
  for (const fold of folds) {
    if (isOpen(fold.key)) continue
    for (const id of fold.hidden) closed.add(id)
  }
  return closed
}
