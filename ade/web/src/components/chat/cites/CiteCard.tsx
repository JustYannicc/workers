// Copyright (c) 2026 T3 Tools Inc. (MIT, see ade/NOTICE)
// From apps/web/src/components/chat/AssistantCitationChip.tsx (its cards).

import { createContext, useContext } from 'react'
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
export function CiteCard({ cite }: { cite: Cite }) {
  const openSource = useContext(CiteOpenContext)
  const { before, after } = placeOf(cite)
  return (
    <span data-cite-card="" className="my-2 block first:mt-0 last:mb-0">
      <button
        type="button"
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
      </button>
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

/**
 * The message's words with a token at each cite's place, for the Markdown to
 * draw the card there. A token never touches a letter, or it would be read as
 * part of the word.
 */
export function wordsWithCites(
  text: string,
  attachments: readonly Attachment[],
): { text: string; cites: ReadonlyMap<string, Cite> } {
  const cites = new Map<string, Cite>()
  const placed = attachments.flatMap((attachment) => {
    const cite = citeOf(attachment)
    if (!cite) return []
    cites.set(attachment.id, cite)
    const at = Math.min(attachment.offset ?? text.length, text.length)
    return [{ at, token: `@cite(id=${JSON.stringify(attachment.id)})` }]
  })
  let out = text
  for (const { at, token } of placed.sort((a, b) => a.at - b.at).reverse()) {
    const lead = /[\p{L}\p{N}_]$/u.test(out.slice(0, at)) ? ' ' : ''
    out = `${out.slice(0, at)}${lead}${token}${out.slice(at)}`
  }
  return { text: out, cites }
}
