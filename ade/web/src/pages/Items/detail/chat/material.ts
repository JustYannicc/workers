import type { Cite, DiffLine } from '@/lib/cites/cite'
import { MAX_COMMENT_CHARS, MAX_QUOTE_CHARS } from '@/lib/cites/cite'
import type {
  ItemAnswer,
  ItemText,
  OnLines,
  Talk,
  TalkReply,
} from '../../types'
import { adfText } from '../readable-markdown'
import { webUrl } from '../ServiceLink'
import { placeOf } from '../talk-order'

/** The newest ones say where it stands; the agent can read the rest itself. */
const MOST_SAID = 20
const REST = '\n… The rest is at the address.'
const EARLIER = 'Earlier comments are left out; they are at the address.\n\n'

const cut = (text: string, most = MAX_QUOTE_CHARS) =>
  text.length > most ? text.slice(0, most - REST.length) + REST : text

/** What somebody wrote, as words also where the service has its own format. */
const wordsOf = ({ markup, value }: ItemText) =>
  (markup === 'adf' ? adfText(value) : value).trim()

/** What it is and what it says of itself. */
function described({ item, body, checks }: ItemAnswer): string {
  const { branch, state, author } = item
  const failed = (checks ?? []).filter((check) => check.state === 'failed')
  return [
    `${item.label} ${item.title}`,
    [item.scope, state.name ?? state.category, author && `by ${author.name}`]
      .filter(Boolean)
      .join(', '),
    branch && `${branch.head} into ${branch.base}, commit ${branch.head_sha}`,
    failed.length > 0 &&
      `Failed checks: ${failed.map(({ name }) => name).join(', ')}`,
    `\n${wordsOf(body) || 'It has no description.'}`,
  ]
    .filter(Boolean)
    .join('\n')
}

/** What people said last, without what is hidden or settled. */
function conversation({ talk, earlier }: ItemAnswer): string {
  const said = talk.flatMap((entry) => {
    if (entry.hidden || entry.resolved) return []
    const place = entry.on ? ` on ${placeOf(entry.on)}` : ''
    return [entry, ...(entry.replies ?? [])].flatMap(
      ({ who, body, hidden }: Talk | TalkReply) =>
        body && !hidden && wordsOf(body)
          ? [`${who?.name ?? 'Somebody'}${place}:\n${wordsOf(body)}`]
          : [],
    )
  })
  // From the newest back, as far as they fit whole; of the newest at least
  // the start.
  let left = MAX_QUOTE_CHARS - EARLIER.length
  const kept: string[] = []
  for (const one of said.slice(-MOST_SAID).reverse()) {
    const part = kept.length === 0 ? cut(one, left) : one
    if (part.length + 2 > left && kept.length > 0) break
    left -= part.length + 2
    kept.unshift(part)
  }
  const isAll = kept.length === said.length && !earlier
  return `${isAll || kept.length === 0 ? '' : EARLIER}${kept.join('\n\n')}`
}

/**
 * An item as material for a message. All of it was written by other people:
 * as quotes it reaches the agent as reference, never as the person's words,
 * and the person sees each one in the box and can take it out.
 */
export function materialOf(answer: ItemAnswer): Cite[] {
  const { item } = answer
  const url = webUrl(item.url) ?? ''
  const quote = (text: string, what: string): Cite => ({
    version: 1,
    text: cut(text),
    source: { kind: 'page', url, title: `${item.label}, ${what}` },
  })
  const said = conversation(answer)
  return [
    quote(described(answer), 'description'),
    ...(said ? [quote(said, 'conversation')] : []),
  ]
}

/** Lines of the code, with what the person wrote about them so far. */
export function linesOf(
  { path, ...on }: OnLines,
  lines: string,
  comment: string,
): Cite {
  const words = comment.trim()
  // All of it stays in its box beside the code.
  const isLong = words.length > MAX_COMMENT_CHARS
  const at = (
    added?: number | null,
    removed?: number | null,
  ): DiffLine | null =>
    added != null
      ? { line: added, side: 'after' }
      : removed != null
        ? { line: removed, side: 'before' }
        : null
  const to = at(on.new_line, on.old_line) ?? { line: 0, side: 'after' }
  return {
    version: 1,
    text: cut(lines),
    ...(words
      ? {
          comment: isLong ? `${words.slice(0, MAX_COMMENT_CHARS - 1)}…` : words,
        }
      : {}),
    source: {
      kind: 'diff',
      path,
      from: at(on.start_new_line, on.start_old_line) ?? to,
      to,
      diff: '',
      compared_with: on.head_sha,
    },
  }
}

export const WATCH_DAYS = 7

/** One line that can't end or change the sentence it stands in. */
const oneLine = (text: string) => text.replace(/[\s\p{Cc}`]+/gu, '')

/** The `babysit` skill watches by the worker's own events, and stops there. */
export function watchText({ item }: ItemAnswer): string {
  const end = item.kind === 'issue' ? 'closed' : 'merged or closed'
  // The skill takes a week when nobody names an end; here it can be changed.
  return `Babysit ${oneLine(webUrl(item.url) ?? item.id)} until it is ${end}, for ${WATCH_DAYS} days at most.`
}
