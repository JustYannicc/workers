import { FILE_MENTION_RE } from '@/lib/file-mention-token'
import { findMentions } from '@/lib/mentions/token'
import { skillTokenRe } from '@/lib/slash-commands'

/**
 * The tokens a draft can hold, as the composer shows them: a function
 * (`@fn(…)`), a file (`#file(…)`), a skill (`/skill:…`) or a worker's item
 * (`@kanban(id="…")`). The token is the saved form, so a chip keeps its
 * `source` untouched and a draft reads the same in every composer.
 */
export type ComposerTokenKind = 'function' | 'file' | 'skill' | 'mention'

/** The editor's node for every kind of token: `{ kind, source }`. */
export const COMPOSER_TOKEN_NODE = 'composer-token'

export type ComposerSegment =
  | { type: 'text'; text: string }
  | { type: ComposerTokenKind; source: string }

interface TokenRange {
  type: ComposerTokenKind
  start: number
  end: number
}

export interface TokenOptions {
  /**
   * The text is still being typed: a skill id at its very end may go on, so
   * it becomes a chip only once whitespace follows. Loaded text is finished.
   */
  typing?: boolean
}

const FUNCTION_TOKEN_RE = /@fn\([^)\s]+\)/g

/** Code spans on one line: tokens inside them are literal. */
function codeSpans(text: string): Array<{ start: number; end: number }> {
  const spans: Array<{ start: number; end: number }> = []
  let index = 0
  while (index < text.length) {
    if (text[index] !== '`') {
      index += 1
      continue
    }
    const start = index
    while (text[index] === '`') index += 1
    const length = index - start
    for (let at = index; at < text.length && text[at] !== '\n'; ) {
      if (text[at] !== '`') {
        at += 1
        continue
      }
      const run = at
      while (text[at] === '`') at += 1
      if (at - run === length) {
        spans.push({ start, end: at })
        index = at
        break
      }
    }
  }
  return spans
}

/** Every token in `text`, in order, none overlapping and none inside code. */
export function findComposerTokens(
  text: string,
  { typing = false }: TokenOptions = {},
): TokenRange[] {
  const found: TokenRange[] = []
  const add = (type: ComposerTokenKind, start: number, source: string) =>
    found.push({ type, start, end: start + source.length })
  for (const m of text.matchAll(FUNCTION_TOKEN_RE)) {
    add('function', m.index, m[0])
  }
  for (const m of text.matchAll(FILE_MENTION_RE)) add('file', m.index, m[0])
  for (const m of text.matchAll(skillTokenRe())) {
    const next = text[m.index + m[0].length]
    if (typing && (next === undefined || !/\s/.test(next))) continue
    add('skill', m.index, m[0])
  }
  for (const m of findMentions(text)) add('mention', m.index, m.token)
  if (found.length === 0) return found
  const code = codeSpans(text)
  let end = 0
  return found
    .sort((a, b) => a.start - b.start)
    .filter((token) => {
      if (token.start < end) return false
      if (code.some((c) => token.start < c.end && token.end > c.start)) {
        return false
      }
      end = token.end
      return true
    })
}

/** `text` as runs of words and tokens; joined, they are `text` again. */
export function splitComposerTokens(
  text: string,
  options?: TokenOptions,
): ComposerSegment[] {
  const segments: ComposerSegment[] = []
  let cursor = 0
  for (const { type, start, end } of findComposerTokens(text, options)) {
    if (start > cursor) {
      segments.push({ type: 'text', text: text.slice(cursor, start) })
    }
    segments.push({ type, source: text.slice(start, end) })
    cursor = end
  }
  if (cursor < text.length) {
    segments.push({ type: 'text', text: text.slice(cursor) })
  }
  return segments
}
