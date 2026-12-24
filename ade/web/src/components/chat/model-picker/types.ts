import type { HarnessEntry } from '@/lib/harnesses'
import type { ModelId, ThinkingLevel } from '@/types/chat'

/** Every harness, the chat's own among them, and whether the chat can run
 *  there, for a picker that chooses one too. */
export interface HarnessChoice {
  entries: HarnessEntry[]
  /** Why this chat can't run there now; null when it can. */
  reasonFor: (entry: HarnessEntry) => string | null
  /**
   * What picking there does to this chat beyond the choice; null for nothing.
   * `entry` is null for a list with models of several harnesses.
   */
  noteFor: (entry: HarnessEntry | null) => string | null
  /**
   * Run the chat there, on `model` (null: whatever that harness starts on).
   * `asks` when a question comes first, which the picker makes room for.
   */
  onPick: (
    entry: HarnessEntry,
    model: ModelId | null,
    effort: ThinkingLevel,
  ) => { asks: boolean }
  /** The picker opened: read the catalogue again. */
  onOpen: () => void
}

/** A choice that stores no model, first in the list (a worker's form). */
export interface ModelPickerAutomatic {
  label: string
  onSelect: () => void
}
