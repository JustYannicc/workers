/* A comment on lines of a diff, as the text that goes into a chat's message
   box. React-free so the tests can import it. */

import type { FileDiffComment } from '@iii-dev/console-ui'
import { formatFileReference } from './reference'

/** More than this is no quote but a file: the rest is only counted. */
const MOST_LINES = 60
const MOST_CHARACTERS = 8_000

export interface DiffCommentPlace {
  /** Absolute, so that it is the same file in any chat. */
  path: string
  /** Their side shows the file as it is on disk now. */
  onDisk: boolean
  /** The two versions compared: `HEAD to working copy`. */
  versions: string
}

/** `/w/ide/../a.ts` → `/w/a.ts`: a file outside the IDE's folder. */
function withoutDots(path: string): string {
  const next = path.replace(/\/[^/]+\/\.\.(?=\/)/, '')
  return next === path ? path : withoutDots(next)
}

/** A fence longer than any run of backticks in the text. */
function fenceFor(text: string): string {
  const longest = Math.max(0, ...(text.match(/`+/g) ?? []).map((run) => run.length))
  return '`'.repeat(Math.max(3, longest + 1))
}

/** The lines, then the comment under them. Lines that are on disk as shown
    are named with the `#file(…)` token, which reads them. For all others that
    token would read something else, so they are quoted. */
export function diffCommentText(
  { side, first, last, lines, changed, comment }: FileDiffComment,
  { path: shown, onDisk, versions }: DiffCommentPlace,
): string {
  const path = withoutDots(shown)
  // The token ends at the first `)`, also at one in the path.
  if (onDisk && !changed && !path.includes(')')) {
    return `${formatFileReference(path, { from: first, to: last })}\n${comment}`
  }
  const which = first === last ? `line ${first}` : `lines ${first} to ${last}`
  const all = lines.join('\n')
  // Not half of a character that is a pair of them.
  const quoted = lines.slice(0, MOST_LINES).join('\n').slice(0, MOST_CHARACTERS).replace(/[\ud800-\udbff]$/, '')
  const cut = `${quoted.split('\n').length} of ${lines.length} lines, ${quoted.length} of ${all.length} characters`
  const fence = fenceFor(quoted)
  return [
    `${path}, ${side === 'old' ? 'old ' : ''}${which} (${versions}${changed ? ', changed since' : ''}):`,
    fence,
    quoted,
    fence,
    ...(quoted === all ? [] : [`(cut here: ${cut})`]),
    comment,
  ].join('\n')
}
