// Copyright (c) 2026 T3 Tools Inc. (MIT, see ade/NOTICE)
// From apps/web/src/lib/assistantTextSelection.ts. A source is a transcript
// row here, and iii's Markdown has no formulas.

import { belongsToEntry, entryIdOfMessage } from '@/lib/sessions/entry-mapper'
import type { Message } from '@/types/chat'
import type { Cite } from './cite'
import { findQuote, type QuotePlace, quotePlace } from './find'

/** The transcript's scroll container, and one message in it. */
export const TRANSCRIPT = '[data-message-list]'
const ROW = '[data-message-row]'

export interface CiteAnchor {
  source: HTMLElement
  range: Range
  viewport: HTMLElement
  /** Where Cite was clicked, relative to `source`. */
  clickedAt?: { x: number; y: number }
}

/** The words of a message, without its header, clock and buttons. */
const BODY_SELECTOR = '.chat-prose'
/** In the words these are a file's or a function's name, else the page's. */
const CONTROL_SELECTOR = 'button, [role=button], [contenteditable]'
const CHROME_SELECTOR = '.chat-code-block__head, .chat-code-block__copy'
const BLOCK_SELECTOR =
  'address, article, aside, blockquote, dd, div, dl, dt, figcaption, figure, footer, h1, h2, h3, h4, h5, h6, header, hr, li, main, nav, ol, p, pre, section, table, td, th, tr, ul'
/** What must never go into a message, whoever marks it: a card for a secret. */
const PRIVATE_SELECTOR = '[data-cite="off"]'
const EXCLUDED_SELECTOR = `${CHROME_SELECTOR}, ${PRIVATE_SELECTOR}, input, textarea, select, [hidden], [aria-hidden=true], script, style, template, noscript, svg`

const isExcluded = (element: Element) =>
  element.matches(EXCLUDED_SELECTOR) ||
  (element.matches(CONTROL_SELECTOR) && !element.closest(BODY_SELECTOR))

interface TextChunk {
  node: Text
  start: number
  end: number
}

function readRowText(root: HTMLElement) {
  const parts: string[] = []
  const chunks: TextChunk[] = []
  let length = 0
  let separator = false

  const append = (node: Text) => {
    if (separator && length > 0) {
      parts.push('\n')
      length += 1
    }
    separator = false
    chunks.push({ node, start: length, end: length + node.length })
    parts.push(node.data)
    length += node.length
  }

  const visit = (node: Node) => {
    if (node.nodeType === 3) {
      const text = node as Text
      if (text.length > 0) append(text)
      return
    }
    if (node.nodeType !== 1) return
    const element = node as Element
    if (isExcluded(element)) {
      separator ||= element.matches(PRIVATE_SELECTOR)
      return
    }
    const block = element.matches(BLOCK_SELECTOR)
    if (block || element.tagName === 'BR') separator = true
    for (const child of element.childNodes) visit(child)
    if (block) separator = true
  }

  const bodies = [...root.querySelectorAll(BODY_SELECTOR)].filter(
    (body) => !body.parentElement?.closest(BODY_SELECTOR),
  )
  for (const body of bodies.length > 0 ? bodies : [root]) {
    separator = true
    visit(body)
  }
  return { text: parts.join(''), chunks }
}

function excludedAncestor(node: Node): Element | null {
  let element = node.nodeType === 1 ? (node as Element) : node.parentElement
  while (element && !isExcluded(element)) element = element.parentElement
  return element
}

function isUsableRange(root: HTMLElement, range: Range): boolean {
  return (
    !range.collapsed &&
    root.contains(range.startContainer) &&
    root.contains(range.endContainer) &&
    excludedAncestor(range.startContainer) === null &&
    excludedAncestor(range.endContainer) === null
  )
}

function isUnselectable(text: Text): boolean {
  const element = text.parentElement
  if (element?.closest(CHROME_SELECTOR)) return true
  const view = element?.ownerDocument.defaultView
  return (
    !!element && !!view && view.getComputedStyle(element).userSelect === 'none'
  )
}

function selectedTextBoundary(
  range: Range,
  node: Node,
  last: boolean,
): Text | null {
  if (!range.intersectsNode(node)) return null
  if (node.nodeType === 3) {
    const text = node as Text
    const start = node === range.startContainer ? range.startOffset : 0
    const end = node === range.endContainer ? range.endOffset : text.length
    // Triple-click ranges include unselected text from unselectable rows and
    // the next message.
    return start < end && !isUnselectable(text) ? text : null
  }
  for (
    let child = last ? node.lastChild : node.firstChild;
    child !== null;
    child = last ? child.previousSibling : child.nextSibling
  ) {
    const boundary = selectedTextBoundary(range, child, last)
    if (boundary !== null) return boundary
  }
  return null
}

/** The text marked inside one row of the transcript, or null. */
export function captureSelection(
  viewport: HTMLElement,
  selection: Selection | null,
): { source: HTMLElement; place: QuotePlace; range: Range } | null {
  if (!selection || selection.isCollapsed || selection.rangeCount !== 1) {
    return null
  }
  const range = selection.getRangeAt(0).cloneRange()
  const common = range.commonAncestorContainer
  const first = selectedTextBoundary(range, common, false)
  const last = selectedTextBoundary(range, common, true)
  if (first === null || last === null) return null
  const source = first.parentElement?.closest<HTMLElement>(ROW)
  if (!source || !viewport.contains(source)) return null

  // Paragraph selection can end at the next block's offset 0 or a parent
  // boundary. Validate the text actually selected, not that empty endpoint.
  range.setStart(first, first === range.startContainer ? range.startOffset : 0)
  range.setEnd(
    last,
    last === range.endContainer ? range.endOffset : last.length,
  )
  if (!isUsableRange(source, range)) return null
  const inside = range.cloneContents()
  if (inside.querySelector(PRIVATE_SELECTOR)) return null

  const stream = readRowText(source)
  let rawStart: number | null = null
  let rawEnd = 0
  for (const chunk of stream.chunks) {
    if (!range.intersectsNode(chunk.node)) continue
    const start = range.startContainer === chunk.node ? range.startOffset : 0
    const end =
      range.endContainer === chunk.node
        ? range.endOffset
        : chunk.end - chunk.start
    if (start === end) continue
    rawStart ??= chunk.start + start
    rawEnd = chunk.start + end
  }
  if (rawStart === null) return null
  const place = quotePlace(stream.text, rawStart, rawEnd)
  if (!place) return null
  // The Markdown has line breaks of its own between blocks. A quote is found
  // again with its white space folded, so fewer of them change nothing.
  const text = place.text.replace(/\n(?:[ \t]*\n)+/g, '\n\n')
  return { source, place: { ...place, text }, range }
}

/** A row that took in a notification names both: `"<message> <notice>"`. */
function rowIds(row: HTMLElement): string[] {
  return (row.dataset.messageRow ?? '').split(/\s+/)
}

/** The marked text as a cite, and its message; null for a row without one. */
export function citeOfSelection(
  { source, place }: { source: HTMLElement; place: QuotePlace },
  messages: readonly Message[],
  sessionId: string,
): { cite: Cite; message: Message } | null {
  const ids = rowIds(source)
  const message = messages.find((entry) => ids.includes(entry.id))
  if (!message) return null
  const { text, before, after } = place
  const cite: Cite = {
    version: 1,
    text,
    source: {
      kind: 'reply',
      session_id: sessionId,
      entry_id: entryIdOfMessage(message.id),
      ...(message.id === entryIdOfMessage(message.id)
        ? {}
        : { message_id: message.id }),
      before,
      after,
      ...(message.role === 'user' ? { said_by: 'person' } : {}),
      ...(message.role === 'function-call' ? { said_by: 'function' } : {}),
    },
  }
  return { cite, message }
}

function rawTextOffset(text: string, normalizedOffset: number): number {
  let offset = 0
  for (const match of text.matchAll(/\s+|\S+/g)) {
    const whitespace = /\s/.test(match[0][0])
    const length = whitespace ? 1 : match[0].length
    if (normalizedOffset <= offset + length) {
      return (
        match.index +
        (whitespace && normalizedOffset > offset
          ? match[0].length
          : normalizedOffset - offset)
      )
    }
    offset += length
  }
  return text.length
}

/** Where the quote stands in a row now, or null: never a guess. */
export function quoteRange(root: HTMLElement, place: QuotePlace): Range | null {
  const stream = readRowText(root)
  const match = findQuote(stream.text, place)
  if (match === null) return null
  const start = rawTextOffset(stream.text, match.start)
  const end = rawTextOffset(stream.text, match.end)
  const first = stream.chunks.find((chunk) => chunk.end > start)
  const last = stream.chunks.filter((chunk) => chunk.start < end).at(-1)
  if (first === undefined || last === undefined) return null
  const range = root.ownerDocument.createRange()
  range.setStart(first.node, Math.max(0, start - first.start))
  range.setEnd(last.node, Math.min(last.node.length, end - last.start))
  return isUsableRange(root, range) ? range : null
}

/** What a cite of a reply is found by. */
export function placeOf(cite: Cite): QuotePlace {
  const { before, after } = cite.source as { before?: string; after?: string }
  return { text: cite.text, before: before ?? '', after: after ?? '' }
}

/**
 * The cite's source among the rows on screen: the row of its message that
 * holds the quote, else that message's first row. `anywhere` also looks in
 * the other rows, for a fork, whose messages have ids of their own; there
 * only the quote with its surroundings counts.
 */
export function findSource(
  viewport: HTMLElement,
  cite: Cite,
  anywhere = false,
): { source: HTMLElement; range: Range | null } | null {
  const place = placeOf(cite)
  const { entry_id: entry = '', message_id: message } = cite.source as {
    entry_id?: string
    message_id?: string
  }
  const rows = [...viewport.querySelectorAll<HTMLElement>(ROW)]
  const isMessage = (row: HTMLElement) =>
    message !== undefined && rowIds(row).includes(message)
  // An entry can be several rows: the marked one first.
  const own = rows
    .filter((row) => rowIds(row).some((id) => belongsToEntry(id, entry)))
    .sort((a, b) => Number(isMessage(b)) - Number(isMessage(a)))
  for (const source of own) {
    const range = quoteRange(source, place)
    if (range) return { source, range }
  }
  if (own.length > 0) return { source: own[0], range: null }
  if (!anywhere || (place.before + place.after).trim() === '') return null
  const same = rows.flatMap((source) => {
    const range = quoteRange(source, place)
    return range && surroundingsMatch(source, place) ? [{ source, range }] : []
  })
  return same.length === 1 ? same[0] : null
}

function surroundingsMatch(row: HTMLElement, place: QuotePlace): boolean {
  const fold = (text: string) => text.replace(/\s+/g, ' ')
  return fold(readRowText(row).text).includes(
    fold(place.before) + fold(place.text) + fold(place.after),
  )
}
