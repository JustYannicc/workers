import { gotNoAnswer, problemOf } from '../api/calls'
import type {
  ItemAction,
  ItemAnswer,
  LineComment,
  OnLines,
  Problem,
  Talk,
  TalkReply,
} from '../types'
import { wordsOf } from './allowed-actions'
import { textField } from './files/actions'

export interface Outcome {
  /** `unsure`: no answer came, and the item doesn't show it. */
  became: 'done' | 'moved' | 'unsure' | 'refused'
  text: string
  problem?: Problem
  /** What became of the words that went along. */
  note?: 'posted' | 'missing' | 'unknown'
}

/** The field for a comment that goes along with another action. */
export const NOTE = 'comment'

/** What has to be known of an item from before a write to it. */
export interface Before {
  read_at: string
  /** The entries that were there, and when somebody last said something. */
  said: string[]
  newest: string
  /** Whether all of them were there. */
  whole: boolean
  head?: string
  approved: boolean
}

const text = (value: unknown) => (typeof value === 'string' ? value.trim() : '')

const said = (talk: readonly Talk[]) =>
  talk.flatMap((entry) => [entry, ...(entry.replies ?? [])])

const isLines = (value: unknown): value is LineComment[] =>
  Array.isArray(value) && value.some((one) => one?.on && one.body)

/** Whether everything said lately is there to be compared with. */
const isWhole = ({ late, unread }: ItemAnswer) =>
  !late && !unread.some((part) => part === 'threads' || part === 'comments')

/** Not a commit: its time is the clock of whoever made it. */
const isSaid = (one: Talk | TalkReply) =>
  !('kind' in one) || (one.kind !== 'commit' && one.kind !== 'event')

export function beforeOf(answer: ItemAnswer): Before {
  const entries = said(answer.talk)
  return {
    read_at: answer.read_at,
    said: entries.map(({ id }) => id),
    newest: entries
      .filter(isSaid)
      .reduce((last, { at }) => (at > last ? at : last), ''),
    whole: isWhole(answer),
    head: answer.item.branch?.head_sha,
    approved: answer.can.some(({ action }) => action === 'unapprove'),
  }
}

/** Everything a write says to others: its own words, and those on lines. */
export function saidWith(
  action: ItemAction,
  extra: Record<string, unknown>,
): { body: string; on?: OnLines }[] {
  const isWords = ['comment', 'review', 'approve'].includes(action.action)
  const own = text(extra[isWords ? textField(action) : NOTE])
  const on = Object.values(extra).find(
    (value): value is OnLines =>
      !!value && typeof value === 'object' && 'path' in value,
  )
  return [
    ...(own ? [{ body: own, on }] : []),
    ...Object.values(extra)
      .filter(isLines)
      .flat()
      .map((line) => ({ body: line.body.trim(), on: line.on })),
  ]
}

/** On the same line, or neither of them on any. */
function isAt(one: OnLines | undefined, other: OnLines | null | undefined) {
  if (!one || !other) return !one && !other
  return (
    other.path === one.path &&
    (other.new_line == null || one.new_line == null
      ? other.old_line === one.old_line
      : other.new_line === one.new_line)
  )
}

/**
 * Whether all of it is there since, said by this person; `null` when that
 * can't be told. Each new entry counts for one of the words only, and only
 * where it was said: an answer in its thread, a comment on its line.
 */
function areNew(
  words: readonly { body: string; on?: OnLines }[],
  before: Before,
  after: ItemAnswer,
  me: string | null | undefined,
  about: string | undefined,
): boolean | null {
  const known = new Set(before.said)
  const thread = after.talk.find(({ id }) => id === about)
  // It stands in a part that isn't here.
  if (about && !thread) return null
  const there: readonly (Talk | TalkReply)[] = thread
    ? (thread.replies ?? [])
    : after.talk
  const isMine = ({ who }: Talk | TalkReply) =>
    !me || !who || who.id.toLowerCase() === me.toLowerCase()
  // An older one may only have come back into the part that is here.
  const left = there.filter(
    (one) => !known.has(one.id) && one.at >= before.newest && isMine(one),
  )
  const all = words.every(({ body, on }) => {
    const at = left.findIndex(
      (one) =>
        one.body?.value.trim() === body &&
        (thread || isAt(on, 'on' in one ? one.on : null)),
    )
    if (at < 0) return false
    left.splice(at, 1)
    return true
  })
  // Without a name anybody could have said it, and what couldn't be read
  // before could have been there.
  if (all) return me && before.whole ? true : null
  const canCompare = left.every(
    ({ body }) => !body || (body.markup === 'markdown' && !body.cut),
  )
  return isWhole(after) && !thread?.more && canCompare ? false : null
}

/** Whether the item shows it now; `null` when it can't be told from it. */
export function showsIt(
  whole: ItemAction,
  extra: Record<string, unknown>,
  before: Before,
  after: ItemAnswer,
  /** The entry of the conversation it was about. */
  about?: string,
  me?: string | null,
): boolean | null {
  const { action, input } = whole
  const { category } = after.item.state
  const entry = said(after.talk).find(({ id }) => id === about)
  const isSame = (one: ItemAction) => one.action === action
  switch (action) {
    case 'close':
      return category === 'closed' || category === 'merged'
    case 'reopen':
      return category === 'open' || category === 'draft'
    case 'ready':
      return category === 'open'
    case 'draft':
      return category === 'draft'
    case 'stop_auto_merge':
    case 'leave_queue':
      // Merged, it offers neither, and neither was done.
      return category !== 'merged' && !after.can.some(isSame)
    case 'delete_branch':
    case 'unapprove':
      return !after.can.some(isSame)
    case 'update_branch':
      return after.item.branch?.head_sha !== before.head
    case 'comment':
    case 'review': {
      const words = saidWith(whole, extra)
      return words.length > 0 ? areNew(words, before, after, me, about) : null
    }
    case 'approve': {
      return beforeOf(after).approved && !before.approved ? true : null
    }
    case 'edit': {
      if (about) return entry?.body?.value.trim() === text(extra.body)
      return (
        (extra.title === undefined || after.item.title === text(extra.title)) &&
        (extra.body === undefined ||
          after.body.value.trim() === text(extra.body))
      )
    }
    case 'resolve': {
      const thread = after.talk.find(({ id }) => id === about)
      return thread ? thread.resolved === input.resolved : null
    }
    case 'delete':
      // An older one may only have left the newest part.
      return entry ? false : null
    default:
      return null
  }
}

interface WriteAnswer {
  /** A sentence for the person, though it ended well. */
  note?: string | null
  /** It was so already; a comment sent along isn't there. */
  unchanged?: boolean | null
}

/** There now: what was written for it can go from its box. */
export const isThere = ({ became, note }: Outcome) =>
  note === 'posted' || (became === 'done' && note === undefined)

/**
 * What became of a write, from its failure and from the item as it is now.
 * A write is never done twice, so this has to be plain about what isn't known.
 */
export function outcomeOf({
  action,
  extra,
  before,
  after,
  failure,
  said,
  about,
  me,
}: {
  action: ItemAction
  extra: Record<string, unknown>
  before: Before
  /** `null` when it couldn't be read again. */
  after: ItemAnswer | null
  failure: unknown
  /** What the function answered. */
  said?: unknown
  about?: string
  /** The person's `id` at the service. */
  me?: string | null
}): Outcome {
  const { done, label } = wordsOf(action)
  if (failure === null) {
    const { note, unchanged } = (said ?? {}) as WriteAnswer
    if (!note && !unchanged) return { became: 'done', text: done }
    // A `note` alone says it ended well: a step that failed is `half_done`.
    const isMissing = unchanged === true && saidWith(action, extra).length > 0
    return {
      became: 'done',
      text: [
        unchanged ? 'Nothing had to be changed.' : done,
        note,
        isMissing ? 'What you wrote was not sent.' : '',
      ]
        .filter(Boolean)
        .join(' '),
      ...(isMissing ? { note: 'missing' as const } : {}),
    }
  }
  const problem = problemOf(failure)
  const isLost = gotNoAnswer(failure)
  const isWords = action.action === 'comment' || action.action === 'review'
  // Words that were refused aren't there, whoever says the same by chance.
  const shows =
    after && (isLost || !isWords)
      ? showsIt(action, extra, before, after, about, me)
      : null
  const words = isWords ? [] : saidWith(action, extra)
  if (after && shows !== null && words.length > 0) {
    const posted = areNew(words, before, after, me, about)
    // A service does the one before the other: the words may only be late.
    if (shows && !posted && (isLost || problem.code === 'half_done'))
      return {
        became: 'unsure',
        text: `${done} Your comment doesn't show here yet. Look again before you send it once more.${isLost ? '' : ` ${problem.message}`}`,
        problem,
        note: 'unknown',
      }
    if (shows && !posted)
      return {
        became: 'done',
        text:
          posted === false
            ? `${done} But the comment isn't there: ${problem.message}`
            : `${done} Whether your comment is there can't be told. Look before you send it again.`,
        problem,
        note: posted === false ? 'missing' : 'unknown',
      }
    if (!shows && posted)
      return {
        became: 'refused',
        text: `The comment is posted, but “${label}” wasn't done: ${problem.message}`,
        problem,
        note: 'posted',
      }
  }
  if (problem.code === 'head_moved')
    return {
      became: 'moved',
      text: 'New commits arrived, so nothing was done. Load them, then decide again.',
      problem,
    }
  if (problem.code === 'base_moved')
    return {
      became: 'moved',
      text: 'It goes into another branch now, so nothing was done. Look at it, then decide again.',
      problem,
    }
  if (problem.code === 'half_done')
    return {
      became: 'refused',
      text: `Only a part of it was done: ${problem.message}`,
      problem,
    }
  const isMerged = after?.item.state.category === 'merged'
  if (
    isMerged &&
    (action.action === 'leave_queue' || action.action === 'stop_auto_merge')
  )
    return {
      became: 'refused',
      text: `“${label}” came too late: it is merged.`,
      problem,
    }
  if (isLost)
    return shows
      ? { became: 'done', text: `${done} The answer got lost on the way.` }
      : {
          became: 'unsure',
          text: after
            ? `“${label}” may have been done: no answer came. It doesn't show here yet. Look again before you repeat it.`
            : `“${label}” may have been done: no answer came, and it couldn't be read again. Look before you repeat it.`,
          problem,
        }
  if (shows)
    return { became: 'done', text: `${done} But: ${problem.message}`, problem }
  return {
    became: 'refused',
    text:
      problem.code === 'forbidden'
        ? `This account may not do that. ${problem.message}`
        : `“${label}” wasn't done: ${problem.message}`,
    problem,
  }
}
