// Copyright (c) 2026 T3 Tools Inc. (MIT, see ade/NOTICE)
// From apps/web/src/components/chat/AssistantCitationSource.tsx. iii's list
// is a plain scroll box, which lands on the message by itself.

import type { Cite } from '@/lib/cites/cite'
import {
  type CiteAnchor,
  findSource,
  placeOf,
  quoteRange,
  TRANSCRIPT,
} from '@/lib/cites/selection'

const PULSE_MS = 650
const HOLD_MS = 1575
const FADE_MS = 450
const TOTAL_MS = 1.5 * PULSE_MS + HOLD_MS + FADE_MS
const OPACITY = '--cite-highlight-opacity'
const COMMENT_HIGHLIGHT = 'iii-cite-comment'
const SOURCE_HIGHLIGHT = 'iii-cite'

const highlights = () =>
  typeof Highlight === 'undefined' || typeof CSS === 'undefined'
    ? undefined
    : CSS.highlights

/** Marks the text while its comment is written, for as long as it is there. */
export function markWhileCommenting(
  { source, range, viewport }: CiteAnchor,
  cite: Cite,
  onGone: () => void,
): () => void {
  const registry = highlights()
  let highlight: Highlight | null = null
  let stopped = false
  const dispose = () => {
    if (stopped) return
    stopped = true
    observer.disconnect()
    if (!highlight) return
    highlight.delete(range)
    if (
      highlight.size === 0 &&
      registry?.get(COMMENT_HIGHLIGHT) === highlight
    ) {
      registry.delete(COMMENT_HIGHLIGHT)
    }
  }
  const gone = () => {
    if (stopped) return
    dispose()
    onGone()
  }
  const validate = (changed: boolean): boolean => {
    if (!source.isConnected || !viewport.contains(source)) {
      gone()
      return false
    }
    if (
      changed ||
      range.collapsed ||
      !source.contains(range.startContainer) ||
      !source.contains(range.endContainer)
    ) {
      const repaired = quoteRange(source, placeOf(cite))
      if (!repaired) {
        gone()
        return false
      }
      range.setStart(repaired.startContainer, repaired.startOffset)
      range.setEnd(repaired.endContainer, repaired.endOffset)
    }
    return true
  }
  const observer = new MutationObserver((records) => {
    if (stopped) return
    validate(records.some((record) => source.contains(record.target)))
  })
  if (!validate(false)) return dispose
  if (registry) {
    const existing = registry.get(COMMENT_HIGHLIGHT)
    highlight = existing ?? new Highlight()
    highlight.add(range)
    if (!existing) registry.set(COMMENT_HIGHLIGHT, highlight)
  }
  observer.observe(viewport, {
    childList: true,
    subtree: true,
    characterData: true,
  })
  return dispose
}

export type SourceFound = 'marked' | 'changed'

/**
 * Brings the quoted words on screen in the transcript under `root`, marks
 * them for a moment and says whether they are still the same. Null when the
 * message isn't there (yet).
 */
export function showSource(
  root: HTMLElement,
  cite: Cite,
  anywhere: boolean,
): SourceFound | null {
  const viewport = root.querySelector<HTMLElement>(TRANSCRIPT)
  const at = viewport && findSource(viewport, cite, anywhere)
  if (!viewport || !at) return null
  const { source, range } = at
  const reduced = window.matchMedia?.(
    '(prefers-reduced-motion: reduce)',
  ).matches
  const box = viewport.getBoundingClientRect()
  const rect = (range ?? source).getBoundingClientRect()
  const top = box.top + Math.min(120, viewport.clientHeight / 3)
  if (rect.top < box.top || rect.bottom > box.bottom) {
    viewport.scrollBy?.({
      top: rect.top - top,
      behavior: reduced ? 'auto' : 'smooth',
    })
  }
  // Screen readers follow focus, not scroll; someone typing is left alone.
  const active = document.activeElement
  if (
    !(active instanceof HTMLElement) ||
    !(active.isContentEditable || active.matches('input, textarea, select'))
  ) {
    if (!source.hasAttribute('tabindex')) source.tabIndex = -1
    source.focus({ preventScroll: true })
  }
  if (!range) return 'changed'

  const registry = highlights()
  const highlight = registry ? new Highlight(range) : null
  if (highlight) registry?.set(SOURCE_HIGHLIGHT, highlight)
  const at_ = (ms: number) => ms / TOTAL_MS
  const holdEnd = at_(TOTAL_MS - FADE_MS)
  const pulse = source.animate?.(
    reduced
      ? [
          { offset: 0, [OPACITY]: 1 },
          { offset: holdEnd, [OPACITY]: 1 },
          { offset: 1, [OPACITY]: 0 },
        ]
      : [
          { offset: 0, [OPACITY]: 0 },
          { offset: at_(PULSE_MS * 0.5), [OPACITY]: 1 },
          { offset: at_(PULSE_MS), [OPACITY]: 0 },
          { offset: at_(PULSE_MS * 1.5), [OPACITY]: 1 },
          { offset: holdEnd, [OPACITY]: 1 },
          { offset: 1, [OPACITY]: 0 },
        ],
    { duration: TOTAL_MS, easing: 'ease-in-out' },
  )
  window.setTimeout(() => {
    pulse?.cancel()
    // A later one marks its own.
    if (registry?.get(SOURCE_HIGHLIGHT) === highlight) {
      registry?.delete(SOURCE_HIGHLIGHT)
    }
  }, TOTAL_MS)
  return 'marked'
}
