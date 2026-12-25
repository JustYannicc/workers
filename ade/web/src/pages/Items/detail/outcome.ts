import { gotNoAnswer, problemOf } from '../api/calls'
import type { ItemAction, ItemAnswer, Problem, Talk } from '../types'
import { wordsOf } from './allowed-actions'

export interface Outcome {
  /** `unsure`: no answer came, and the item doesn't show it. */
  became: 'done' | 'moved' | 'unsure' | 'refused'
  text: string
  problem?: Problem
  /** What became of the comment that went along with closing or reopening. */
  note?: 'posted' | 'missing'
}

/** The field for a comment that goes along with another action. */
export const NOTE = 'comment'

const text = (value: unknown) => (typeof value === 'string' ? value.trim() : '')

const said = (talk: readonly Talk[]) =>
  talk.flatMap((entry) => [entry, ...(entry.replies ?? [])])

/** Whether somebody has said this since. */
function isNew(body: string, before: ItemAnswer, after: ItemAnswer): boolean {
  const known = new Set(said(before.talk).map(({ id }) => id))
  return said(after.talk).some(
    (one) => !known.has(one.id) && one.body?.value.trim() === body,
  )
}

/** Whether the item shows it now; `null` when it can't be told from it. */
export function showsIt(
  { action, input }: ItemAction,
  extra: Record<string, unknown>,
  before: ItemAnswer,
  after: ItemAnswer,
  /** The entry of the conversation it was about. */
  about?: string,
): boolean | null {
  const { category } = after.item.state
  const entry = said(after.talk).find(({ id }) => id === about)
  switch (action) {
    case 'close':
      return category === 'closed' || category === 'merged'
    case 'reopen':
      return category === 'open' || category === 'draft'
    case 'ready':
      return category === 'open'
    case 'draft':
      return category === 'draft'
    case 'delete_branch':
    case 'stop_auto_merge':
    case 'leave_queue':
    case 'unapprove':
      return !after.can.some((one) => one.action === action)
    case 'update_branch':
      return after.item.branch?.head_sha !== before.item.branch?.head_sha
    case 'comment':
    case 'review': {
      const body = text(extra.body)
      return body ? isNew(body, before, after) : null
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
  note === 'posted' || (became === 'done' && note !== 'missing')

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
}: {
  action: ItemAction
  extra: Record<string, unknown>
  before: ItemAnswer
  /** `null` when it couldn't be read again. */
  after: ItemAnswer | null
  failure: unknown
  /** What the function answered. */
  said?: unknown
  about?: string
}): Outcome {
  const { done, label } = wordsOf(action)
  if (failure === null) {
    const { note, unchanged } = (said ?? {}) as WriteAnswer
    if (!note && !unchanged) return { became: 'done', text: done }
    const comment = text(extra[NOTE])
    // Of two steps one can fail, or both were no longer needed.
    const isMissing =
      !!comment &&
      (unchanged === true || (!!after && !isNew(comment, before, after)))
    return {
      became: 'done',
      text: [
        unchanged ? 'Nothing had to be changed.' : done,
        note,
        isMissing ? 'Your comment was not sent.' : '',
      ]
        .filter(Boolean)
        .join(' '),
      ...(isMissing ? { note: 'missing' as const } : {}),
    }
  }
  const problem = problemOf(failure)
  const shows = after && showsIt(action, extra, before, after, about)
  const comment = text(extra[NOTE])
  if (after && comment && shows !== null) {
    const posted = isNew(comment, before, after)
    if (shows && !posted)
      return {
        became: 'done',
        text: `${done} But the comment isn't there: ${problem.message}`,
        problem,
        note: 'missing',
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
  if (gotNoAnswer(failure))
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
