import type { ReactNode } from 'react'
import type { HarnessEntry } from '@/lib/harnesses'
import type {
  ModelId,
  ReasoningEffortOption,
  ThinkingLevel,
} from '@/types/chat'
import type { ModelPickerAutomatic } from '../model-picker-catalog'
import type { HarnessList, ModelRowData } from './picker-list'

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

export interface ModelPanelProps {
  /** The chat's harness and model; the model is null for none (or Automatic). */
  harness: string
  value: ModelId | null
  /** Every harness with its models; the chat's own is one of them. */
  lists: HarnessList[]
  stateOf: (harness: string) => 'loading' | 'ready' | 'failed'
  choice?: HarnessChoice
  /** Why nothing can be changed (an agent profile sets the model). */
  lockedReason?: string | null
  /** The picked model is being checked: nothing else is taken meanwhile. */
  switching?: boolean
  /** Configured providers that list no model at all. */
  modelless: ReadonlySet<string>
  efforts: ReasoningEffortOption[]
  thinkingLevel: ThinkingLevel
  onThinkingLevelChange: (next: ThinkingLevel) => void
  /** The effort a model would start at, for one that gets a star. */
  effortOf: (row: ModelRowData) => ThinkingLevel
  /** Hides the column: the harness takes no effort. */
  showEffort: boolean
  /** The speed switch, under the effort. */
  speed?: ReactNode
  /** Picks a model; `closes` when nothing is left to choose after it. */
  onPick: (row: ModelRowData) => { closes: boolean }
  /** Picks a harness that names no models: it chooses its own. */
  onPickHarness?: (harness: string) => void
  onClose: () => void
  automatic?: ModelPickerAutomatic
  /** The chat's model while its provider is missing, as a row of its own. */
  unavailable?: ReactNode
  onConfigureProvider?: (providerId: string) => void
  onAddProvider?: () => void
  onManage?: () => void
  /** Settings › Harnesses, for one that needs something first. */
  onManageHarnesses?: () => void
  onRetryXai?: () => Promise<void>
  disabled?: boolean
  /** A bottom sheet under a finger: tabs on top, the effort below. */
  phone?: boolean
  /** The tab to open on, for a host that unmounts the panel under a subpage. */
  startTab?: string
  onTabChange?: (tab: string) => void
}
