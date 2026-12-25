import { createContext } from 'react'
import type { Cite } from '@/lib/cites/cite'
import type { CiteAnchor } from '@/lib/cites/selection'
import type { Attachment } from '@/types/chat'

/** Goes to a cite's source. Null where nothing can be opened. */
export const CiteOpenContext = createContext<((cite: Cite) => void) | null>(
  null,
)

/** What a cite's chip can do to the draft it stands in. */
export interface CiteDraft {
  /** Put `next` in the place of the chip `id`. */
  change: (id: string, next: Attachment) => void
  /** Take a chip out with the space it brought. */
  remove: (id: string) => void
  /** Send the draft, if it can go. */
  send: () => void
  focus: () => void
}

export const CiteDraftContext = createContext<CiteDraft | null>(null)

/**
 * The cite just taken from the transcript. Its chip appears a moment later,
 * once the composer has read it, and opens its comment box at the source.
 */
let started: { record: string; anchor: CiteAnchor; at: number } | null = null
const STARTED_FOR_MS = 5_000

export function startCite(cite: Cite, anchor: CiteAnchor): void {
  started = { record: JSON.stringify(cite), anchor, at: Date.now() }
}

/** The anchor when `cite` is the one just taken; `endStart` uses it up. */
export function startedAnchor(cite: Cite | null): CiteAnchor | null {
  if (!cite || !started || Date.now() - started.at > STARTED_FOR_MS) return null
  return JSON.stringify(cite) === started.record ? started.anchor : null
}

export function endStart(anchor: CiteAnchor): void {
  if (started?.anchor === anchor) started = null
}
