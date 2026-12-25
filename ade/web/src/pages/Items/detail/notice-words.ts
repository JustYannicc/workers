import { clockTime } from '../list/words'
import type { ItemAnswer, Problem } from '../types'
import { ago } from './Ago'

const PARTS: Record<string, string> = {
  checks: 'the checks',
  labels: 'the labels',
  ties: 'what it is tied to',
  reviewers: 'the reviewers',
  approvals: 'the approvals',
  comments: 'the comments',
}

/** What the answer says is missing, in words (`unread`, `more`). */
export function missingWords(
  { unread, more }: Pick<ItemAnswer, 'unread' | 'more'>,
  service: string,
): string[] {
  return unread.map((part) => {
    if (part === 'own_unsent_review')
      return `A review you began on ${service} isn't sent.`
    if (part === 'threads') {
      if (!more) return 'Some threads are missing.'
      return more === 1
        ? '1 thread is missing.'
        : `${more} threads are missing.`
    }
    return `Not all could be read: ${PARTS[part] ?? part.replaceAll('_', ' ')}.`
  })
}

/** The problem in a sentence, with the time when it can go on. */
export function problemWords(
  { code, message, retry_at }: Problem,
  service: string,
  now: number,
): string {
  if (code !== 'rate_limited') return message
  return retry_at && Date.parse(retry_at) > now
    ? `${service} allows no more until ${clockTime(retry_at, now)}.`
    : `${service} allows no more for now.`
}

export interface Notice {
  key: string
  text: string
  signInUrl?: string
}

/** Why what is on the screen isn't all, or isn't new. */
export function noticesOf(
  answer: ItemAnswer,
  /** Reading it again has failed. */
  failed: Problem | null,
  service: string,
  now: number,
): Notice[] {
  const old = failed ?? answer.late?.problem
  const since = failed ? answer.read_at : answer.late?.since
  const of = (problem: Problem, after = ''): Notice => ({
    key: `${problem.code} ${problem.message}`,
    text: problemWords(problem, service, now) + after,
    ...(problem.sign_in_url ? { signInUrl: problem.sign_in_url } : {}),
  })
  const all = [
    ...(old && since ? [of(old, ` This is from ${ago(since, now)}.`)] : []),
    ...answer.problems.map((problem) => of(problem)),
    ...missingWords(answer, service).map((text) => ({ key: text, text })),
  ]
  // What makes an answer old is often among its problems too.
  return all.filter(
    ({ key }, index) => all.findIndex((one) => one.key === key) === index,
  )
}
