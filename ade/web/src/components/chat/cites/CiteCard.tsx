// Copyright (c) 2026 T3 Tools Inc. (MIT, see ade/NOTICE)
// From apps/web/src/components/chat/AssistantCitationChip.tsx (its cards).

import { createContext, useContext } from 'react'
import { Pressable } from '@/components/ui/Pressable'
import { type Cite, citeName, citeOf } from '@/lib/cites/cite'
import { placeOf } from '@/lib/cites/selection'
import type { Attachment } from '@/types/chat'
import { CiteOpenContext } from './context'

/** The cites of the message being drawn, for `@cite(id="…")` in its words. */
export const MessageCitesContext = createContext<ReadonlyMap<string, Cite>>(
  new Map(),
)

const flat = (text: string) => text.replace(/\s+/g, ' ')

/** A quote in a sent message: a press goes to its source, the comment follows. */
export function CiteCard({ id, cite }: { id: string; cite: Cite }) {
  const openSource = useContext(CiteOpenContext)
  const { before, after } = placeOf(cite)
  return (
    <span data-cite-card={id} className="my-2 block first:mt-0 last:mb-0">
      <Pressable
        disabled={!openSource || cite.source.kind !== 'reply'}
        onClick={() => openSource?.(cite)}
        aria-label={`${citeName(cite)}. Show where it is from`}
        className="block w-full min-w-0 rounded-md bg-background px-2.5 py-1.5 text-start text-sm text-ink-faint wrap-break-word enabled:hover:bg-surface-hover focus-visible:outline-2 focus-visible:outline-ring"
      >
        <span className="line-clamp-3" dir="auto">
          {before ? `…${flat(before)}` : null}
          <mark className="rounded-xs bg-surface-selected px-0.5 text-ink">
            {flat(cite.text)}
          </mark>
          {after ? `${flat(after)}…` : null}
        </span>
      </Pressable>
      {cite.comment ? (
        <span className="mt-1.5 block whitespace-pre-wrap" dir="auto">
          {cite.comment}
        </span>
      ) : null}
    </span>
  )
}

/** The card a `@cite(id="…")` in the message's words stands for, or null. */
export function useMessageCite(name: string, id: string): Cite | null {
  const cites = useContext(MessageCitesContext)
  return name === 'cite' ? (cites.get(id) ?? null) : null
}

const tokenOf = (id: string) => `@cite(id=${JSON.stringify(id)})`

/** Lines that end with nothing else on them: a fence, a table row, a heading. */
const OWN_LINE = /^\s*(?:`{3,}|~{3,}|\||#{1,6}\s)/

/**
 * `text` with `tokens` in the place of the blank stretch from `from` to `to`,
 * touching nothing that has a meaning there.
 */
function insertTokens(
  text: string,
  from: number,
  to: number,
  tokens: readonly string[],
): string {
  const head = text.slice(0, from)
  const rest = text.slice(to)
  const lineBefore = head.slice(head.lastIndexOf('\n') + 1)
  const lineEnds = rest === '' || rest.startsWith('\n')
  // A line's own start or end stays what it is, so the card gets a paragraph.
  if (
    lineBefore.trim() === '' ||
    (lineEnds && OWN_LINE.test(lineBefore)) ||
    text.slice(from, to).includes('\n')
  ) {
    const above = head.trimEnd()
    const below = rest.replace(/^(?:[ \t]*\n)+/, '')
    return `${above}${above ? '\n\n' : ''}${tokens.join('\n\n')}${below ? '\n\n' : ''}${below}`
  }
  const lead = /\s$/.test(head) ? '' : ' '
  const trail = lineEnds || /^\s/.test(rest) ? '' : ' '
  return `${head}${lead}${tokens.join(' ')}${trail}${rest}`
}

/**
 * The message's words with a token at each cite's place, for the Markdown to
 * draw the card there. The cites in `apart` get none: theirs isn't drawn, in
 * a code block for example.
 */
export function wordsWithCites(
  text: string,
  attachments: readonly Attachment[],
  apart: ReadonlySet<string> = new Set(),
): { text: string; cites: ReadonlyMap<string, Cite> } {
  const cites = new Map<string, Cite>()
  const placed = attachments.flatMap((attachment) => {
    const cite = citeOf(attachment)
    if (!cite) return []
    cites.set(attachment.id, cite)
    if (apart.has(attachment.id)) return []
    const at = Math.min(attachment.offset ?? text.length, text.length)
    return [{ at, token: tokenOf(attachment.id) }]
  })
  // Cites with only blanks between them go in together.
  const groups: Array<{ from: number; to: number; tokens: string[] }> = []
  for (const { at, token } of placed.sort((a, b) => a.at - b.at)) {
    const last = groups.at(-1)
    if (last && text.slice(last.to, at).trim() === '') {
      last.to = at
      last.tokens.push(token)
    } else groups.push({ from: at, to: at, tokens: [token] })
  }
  let out = text
  for (const { from, to, tokens } of groups.reverse()) {
    out = insertTokens(out, from, to, tokens)
  }
  return { text: out, cites }
}

/**
 * For the file at `index` of `attachments`, its place `offset` in the message's
 * own `text` as a place in `drawn`, the same words with the tokens of
 * `wordsWithCites` in them. Only blanks differ otherwise, so it goes by the
 * characters that are none. Where a file and a cite have one place, their order
 * in `attachments` says which stands first.
 */
export function placeAmongCites(
  text: string,
  attachments: readonly Attachment[],
  drawn: string,
): (offset: number, index: number) => number {
  if (drawn === text) return (offset) => offset
  const tokens = attachments.flatMap((attachment, index) => {
    const token = tokenOf(attachment.id)
    const from = citeOf(attachment) ? drawn.indexOf(token) : -1
    const offset = attachment.offset ?? text.length
    return from < 0 ? [] : [{ from, end: from + token.length, offset, index }]
  })
  return (offset, index) => {
    const words = text.slice(0, offset).trimEnd()
    let left = words.replace(/\s/g, '').length
    let at = 0
    while (left > 0 && at < drawn.length) {
      const token = tokens.find(({ from }) => from === at)
      if (token) at = token.end
      else if (/\S/.test(drawn[at++])) left -= 1
    }
    let blanksFrom = words.length
    for (const token of tokens) {
      const first =
        token.offset < offset ||
        (token.offset === offset && token.index < index)
      if (!first) continue
      at = Math.max(at, token.end)
      blanksFrom = Math.max(blanksFrom, token.offset)
    }
    for (let n = offset - blanksFrom; n > 0; n--) {
      if (!/\s/.test(drawn[at] ?? '')) break
      at += 1
    }
    return at
  }
}
