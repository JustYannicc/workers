import type { Cite, DiffLine } from '@/lib/cites/cite'
import { MAX_QUOTE_CHARS } from '@/lib/cites/cite'
import type { ItemAnswer, OnLines, Talk, TalkReply } from '../../types'
import { webUrl } from '../ServiceLink'
import { placeOf } from '../talk-order'

/** The newest ones say where it stands; the agent can read the rest itself. */
const MOST_SAID = 20
const REST = '\n… The rest is at the address.'

const cut = (text: string) =>
  text.length > MAX_QUOTE_CHARS
    ? text.slice(0, MAX_QUOTE_CHARS - REST.length) + REST
    : text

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
    `\n${body.value.trim() || 'It has no description.'}`,
  ]
    .filter(Boolean)
    .join('\n')
}

/** What people said last, without what is hidden or settled. */
function conversation(talk: readonly Talk[]): string {
  const said = talk.flatMap((entry) => {
    if (entry.hidden || entry.resolved) return []
    const place = entry.on ? ` on ${placeOf(entry.on)}` : ''
    return [entry, ...(entry.replies ?? [])].flatMap(
      ({ who, body, hidden }: Talk | TalkReply) =>
        body?.value.trim() && !hidden
          ? [`${who?.name ?? 'Somebody'}${place}:\n${body.value.trim()}`]
          : [],
    )
  })
  // From the newest back, as far as they fit whole.
  const kept: string[] = []
  let left = MAX_QUOTE_CHARS
  for (const one of said.slice(-MOST_SAID).reverse()) {
    if (one.length + 2 > left) break
    left -= one.length + 2
    kept.unshift(one)
  }
  return kept.join('\n\n')
}

/**
 * An item as material for a message. All of it was written by other people:
 * as quotes it reaches the agent as reference, never as the person's words,
 * and the person sees each one in the box and can take it out.
 */
export function materialOf(answer: ItemAnswer): Cite[] {
  const { item, talk } = answer
  const url = webUrl(item.url) ?? ''
  const quote = (text: string, what: string): Cite => ({
    version: 1,
    text: cut(text),
    source: { kind: 'page', url, title: `${item.label}, ${what}` },
  })
  const said = conversation(talk)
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
    ...(comment.trim() ? { comment: comment.trim() } : {}),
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

/** One line that can't end or change the sentence it stands in. */
const oneLine = (text: string) => text.replace(/[\s\p{Cc}`]+/gu, '')

/** The `babysit` skill watches by the worker's own events, and stops there. */
export function watchText({ item }: ItemAnswer): string {
  const end = item.kind === 'issue' ? 'closed' : 'merged or closed'
  return `Babysit ${oneLine(webUrl(item.url) ?? item.id)} until it is ${end}.`
}
