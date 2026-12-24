// Copyright (c) 2026 T3 Tools Inc. (MIT, see ade/NOTICE)
// From packages/shared/src/assistantCitations.ts; only the names are iii's.

/** Characters kept before and after a quote. */
const CONTEXT_LENGTH = 32

export interface QuotePlace {
  text: string
  before: string
  after: string
}

function normalizeWhitespace(text: string): string {
  return text.replace(/\s+/g, ' ')
}

function splitsSurrogatePair(text: string, offset: number): boolean {
  const before = text.charCodeAt(offset - 1)
  const after = text.charCodeAt(offset)
  return (
    before >= 0xd800 && before <= 0xdbff && after >= 0xdc00 && after <= 0xdfff
  )
}

/** What to keep of a selection in `text`, or null when it is only blank. */
export function quotePlace(
  text: string,
  rawStart: number,
  rawEnd: number,
): QuotePlace | null {
  const quote = text.slice(rawStart, rawEnd)
  if (quote.trim().length === 0) return null

  const normalized = normalizeWhitespace(text)
  // Folding only shortens whitespace runs, so an unchanged length means every
  // offset is unchanged.
  const preservesOffsets = normalized.length === text.length
  let start = preservesOffsets
    ? rawStart
    : normalizeWhitespace(text.slice(0, rawStart)).length
  if (
    rawStart > 0 &&
    /\s/.test(text[rawStart - 1]) &&
    /\s/.test(text[rawStart])
  ) {
    start -= 1
  }
  const end = preservesOffsets
    ? rawEnd
    : normalizeWhitespace(text.slice(0, rawEnd)).length
  let beforeStart = Math.max(0, start - CONTEXT_LENGTH)
  let afterEnd = Math.min(normalized.length, end + CONTEXT_LENGTH)
  if (splitsSurrogatePair(normalized, beforeStart)) beforeStart += 1
  if (splitsSurrogatePair(normalized, afterEnd)) afterEnd -= 1
  return {
    text: quote,
    before: normalized.slice(beforeStart, start),
    after: normalized.slice(end, afterEnd),
  }
}

/**
 * Where the quote stands in `text` with its whitespace folded: the one place
 * with the same surroundings, or the only place there is. Never a guess.
 */
export function findQuote(
  text: string,
  place: QuotePlace,
): { start: number; end: number } | null {
  const normalized = normalizeWhitespace(text)
  const quote = normalizeWhitespace(place.text)
  if (quote.trim().length === 0) return null

  const before = normalizeWhitespace(place.before)
  const after = normalizeWhitespace(place.after)
  const matchesContext = (start: number, end: number) =>
    normalized.slice(Math.max(0, start - before.length), start) === before &&
    normalized.slice(end, end + after.length) === after

  let match: { start: number; end: number } | null = null
  let onlyQuote: { start: number; end: number } | null = null
  let quoteCount = 0
  for (
    let start = normalized.indexOf(quote);
    start !== -1;
    start = normalized.indexOf(quote, start + 1)
  ) {
    const end = start + quote.length
    quoteCount += 1
    onlyQuote = { start, end }
    if (!matchesContext(start, end)) continue
    if (match !== null) return null
    match = { start, end }
  }
  return match ?? (quoteCount === 1 ? onlyQuote : null)
}
