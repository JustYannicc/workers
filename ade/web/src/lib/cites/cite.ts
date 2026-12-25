/**
 * A cite: text taken from somewhere, with an optional comment on it.
 *
 * In a draft it is an attachment whose file is the record below, so it is
 * kept, copied, queued and placed in the words like any other file. Its type
 * is a `text/` one on purpose: a console that doesn't know cites shows a file
 * and reads the record into the message as text.
 */

import { uid } from '@/hooks/use-conversations'
import { bytesToBase64 } from '@/lib/attachments/shared'
import type { Attachment } from '@/types/chat'

export const CITE_MIME = 'text/x-iii-cite'

export const MAX_QUOTE_CHARS = 8_000
export const MAX_COMMENT_CHARS = 8_000
export const MAX_CITES = 20
export const MAX_CITED_CHARS = 64_000

export type CiteSource =
  | {
      kind: 'reply'
      session_id: string
      entry_id: string
      /** The row in the transcript, when the entry has several. */
      message_id?: string
      /** Up to 32 characters around the quote, to find it again. */
      before: string
      after: string
      /**
       * Whose words they are. Absent: the agent's. A label to show and to
       * tell the agent; nothing may be allowed because of it.
       */
      said_by?: 'person' | 'function'
    }
  | {
      kind: 'code'
      path: string
      from_line: number
      to_line: number
      language?: string
      revision?: string
    }
  | {
      kind: 'diff'
      path: string
      from: DiffLine
      to: DiffLine
      diff: string
      compared_with?: string
    }
  | { kind: 'page'; url: string; title?: string; selector?: string }
  | { kind: 'terminal'; name: string; from_line: number; to_line: number }

export interface DiffLine {
  line: number
  side: 'before' | 'after'
}

/** A source of a kind this console doesn't know: shown, without a way back. */
export interface UnknownCiteSource {
  kind: string
  [field: string]: unknown
}

export interface Cite {
  version: 1
  text: string
  comment?: string
  source: CiteSource | UnknownCiteSource
}

type Fields = Record<string, unknown>

const text = (v: unknown): v is string => typeof v === 'string'
const filled = (v: unknown): v is string => text(v) && v !== ''
const optional = (v: unknown) => v === undefined || text(v)
const line = (v: unknown): v is number =>
  typeof v === 'number' && Number.isInteger(v) && v >= 0
const lines = (s: Fields) =>
  line(s.from_line) && line(s.to_line) && s.from_line <= s.to_line
const isFields = (v: unknown): v is Fields =>
  typeof v === 'object' && v !== null && !Array.isArray(v)
const diffLine = (v: unknown) =>
  isFields(v) && line(v.line) && (v.side === 'before' || v.side === 'after')

const KNOWN: Record<CiteSource['kind'], (s: Fields) => boolean> = {
  reply: (s) =>
    filled(s.session_id) &&
    filled(s.entry_id) &&
    optional(s.message_id) &&
    text(s.before) &&
    text(s.after) &&
    (s.said_by === undefined ||
      s.said_by === 'person' ||
      s.said_by === 'function'),
  code: (s) =>
    filled(s.path) && lines(s) && optional(s.language) && optional(s.revision),
  diff: (s) =>
    filled(s.path) &&
    diffLine(s.from) &&
    diffLine(s.to) &&
    text(s.diff) &&
    optional(s.compared_with),
  page: (s) => filled(s.url) && optional(s.title) && optional(s.selector),
  terminal: (s) => filled(s.name) && lines(s),
}

/** Narrows a source to a kind this console knows. */
export function isKnownSource(source: Cite['source']): source is CiteSource {
  return Object.hasOwn(KNOWN, source.kind)
}

/** The cite in a parsed record, or null when it isn't a whole one. */
export function parseCite(value: unknown): Cite | null {
  if (!isFields(value) || value.version !== 1) return null
  const { text: quote, comment, source } = value
  if (!text(quote) || quote.trim() === '' || quote.length > MAX_QUOTE_CHARS) {
    return null
  }
  if (!optional(comment) || (comment as string)?.length > MAX_COMMENT_CHARS) {
    return null
  }
  if (!isFields(source) || !text(source.kind)) return null
  if (!/^[a-z][a-z0-9-]{0,39}$/.test(source.kind)) return null
  if (
    Object.hasOwn(KNOWN, source.kind) &&
    !KNOWN[source.kind as CiteSource['kind']](source)
  ) {
    return null
  }
  return {
    version: 1,
    text: quote,
    ...(comment ? { comment: comment as string } : {}),
    source: source as unknown as Cite['source'],
  }
}

export function withComment(cite: Cite, comment: string): Cite {
  const { comment: _before, ...rest } = cite
  const trimmed = comment.trim()
  return trimmed ? { ...rest, comment: trimmed } : rest
}

/** What the cite is called where only a name fits. */
export function citeName({ source }: Cite): string {
  if (!isKnownSource(source)) return 'Quote'
  switch (source.kind) {
    case 'reply':
      if (source.said_by === 'person') return 'Quote from a message'
      if (source.said_by === 'function') return "Quote from a function's answer"
      return 'Quote from a reply'
    case 'code':
      return `Quote from ${source.path}`
    case 'diff':
      return `Comment on ${source.path}`
    case 'page':
      return 'Quote from a page'
    case 'terminal':
      return 'Quote from a terminal'
  }
}

/** The cite as a draft holds it. `id` keeps the place of an edited one. */
export function citeAttachment(cite: Cite, id: string = uid()): Attachment {
  const json = JSON.stringify(cite)
  const bytes = new TextEncoder().encode(json)
  const name = citeName(cite)
  return {
    id,
    name,
    size: bytes.length,
    type: CITE_MIME,
    dataUrl: `data:${CITE_MIME};base64,${bytesToBase64(bytes)}`,
    file: new File([bytes], name, { type: CITE_MIME }),
  }
}

export function isCiteAttachment(attachment: Pick<Attachment, 'type'>) {
  return attachment.type.split(';')[0] === CITE_MIME
}

/**
 * The cite an attachment holds, or null: another file, a damaged record, or
 * one whose bytes a restored draft is still waiting for.
 */
export function citeOf(attachment: Attachment): Cite | null {
  if (!isCiteAttachment(attachment) || !attachment.dataUrl) return null
  try {
    const data = attachment.dataUrl.slice(attachment.dataUrl.indexOf(',') + 1)
    const bytes = Uint8Array.from(atob(data), (c) => c.charCodeAt(0))
    return parseCite(JSON.parse(new TextDecoder().decode(bytes)))
  } catch {
    return null
  }
}

/** Every character of a cite that goes to the agent as quoted text. */
function citedChars({ text: quote, source }: Cite): number {
  const diff =
    isKnownSource(source) && source.kind === 'diff' ? source.diff : ''
  return quote.length + diff.length
}

/** Why `next` can't join the cites a draft has, or null. Nothing is cut. */
export function whyNotCite(present: readonly Cite[], next: Cite) {
  if (next.text.length > MAX_QUOTE_CHARS) {
    return `Shorten the selection to ${count(MAX_QUOTE_CHARS)} characters. It has ${count(next.text.length)}.`
  }
  if ((next.comment?.length ?? 0) > MAX_COMMENT_CHARS) {
    return `Shorten the comment to ${count(MAX_COMMENT_CHARS)} characters.`
  }
  if (present.length >= MAX_CITES) {
    return `A message can hold ${MAX_CITES} quotes. Send this one first, or remove a quote.`
  }
  const total = [...present, next].reduce((sum, c) => sum + citedChars(c), 0)
  if (total > MAX_CITED_CHARS) {
    return `A message can hold ${count(MAX_CITED_CHARS)} quoted characters. With this quote it would be ${count(total)}.`
  }
  return null
}

const count = (n: number) => n.toLocaleString('en-US')
