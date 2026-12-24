import { useState } from 'react'
import { DEFAULT_HARNESS_ID } from '@/lib/harnesses'
import {
  mergePinnedModels,
  type PinnedModel,
  pinnedModelsFor,
  rememberEffort,
  savePinnedModels,
  toggleStar,
  usePinnedModels,
} from '@/lib/pinned-models'
import { saveLastModel, saveLastThinkingLevel } from '@/lib/storage'
import type { ModelId, ThinkingLevel } from '@/types/chat'
import {
  favoriteEntry,
  favoriteRows,
  type HarnessList,
  isFavorite,
  type ModelRowData,
} from './picker-list'

export interface PickerFavorites {
  /** The favorites tab's rows, in the person's order. */
  rows: ModelRowData[]
  /** As they were when the picker opened, so a star reorders no search. */
  opened: readonly PinnedModel[]
  starred: (harness: string, id: ModelId) => boolean
  /** `hold`: the favorites are on screen, so their rows stay as they are. */
  toggle: (
    harness: string,
    id: ModelId,
    effort: ThinkingLevel,
    hold: boolean,
  ) => void
  /** The favorites are off screen: they are up to date when they come back. */
  release: () => void
  /** The rows in a new order. */
  arrange: (rows: ModelRowData[]) => void
  /** A favorite remembers the effort it is used at; other models do nothing. */
  rememberEffort: (harness: string, id: ModelId, effort: ThinkingLevel) => void
}

/**
 * The favorites of every harness. From the first star that changes in their
 * tab the list keeps the rows it has: one that came or went would put another
 * model's star under the pointer, and the next click would change that one.
 * It is up to date once another tab was shown, or the picker opens again.
 */
export function usePickerFavorites(
  lists: readonly HarnessList[],
  current: string,
): PickerFavorites {
  const stored = usePinnedModels()
  const [opened] = useState(stored)
  const [held, setHeld] = useState<ModelRowData[] | null>(null)
  const entryOf = ({ harness, option }: ModelRowData) =>
    favoriteEntry(stored, harness.id, option.id)
  // Only which rows there are is held. What they say is today's, and one
  // whose model left meanwhile has no row.
  const rows = held
    ? held.flatMap((row) => {
        const list = lists.find(({ harness }) => harness.id === row.harness.id)
        const option = list?.options.find(({ id }) => id === row.option.id)
        if (!option) return []
        return [{ ...row, option, effort: entryOf(row)?.effort ?? row.effort }]
      })
    : favoriteRows(stored, lists, current)

  return {
    rows,
    opened,
    starred: (harness, id) => isFavorite(stored, harness, id),
    release: () => setHeld(null),
    toggle: (harness, id, effort, hold) => {
      if (hold) setHeld(held ?? rows)
      savePinnedModels(toggleStar(stored, id, harness, effort))
    },
    arrange: (next) => {
      const entries = next.flatMap((row) => entryOf(row) ?? [])
      const arranged = mergePinnedModels(stored, entries, entries)
      savePinnedModels(arranged)
      if (held) {
        const shown = new Set(rows.map(({ key }) => key))
        const queue = [...next]
        setHeld(
          held.map((row) =>
            shown.has(row.key) ? (queue.shift() ?? row) : row,
          ),
        )
      }
      // New chats follow the last chat's model; putting another one first is
      // the person choosing it, so iii's next chat starts there.
      const own = lists.find(({ harness }) => harness.id === DEFAULT_HARNESS_ID)
      const first = (list: readonly PinnedModel[]) =>
        pinnedModelsFor(list, DEFAULT_HARNESS_ID, own?.options ?? [])[0]
      const now = first(arranged)
      if (now && now.id !== first(stored)?.id) {
        saveLastModel(now.id)
        saveLastThinkingLevel(now.effort)
      }
    },
    rememberEffort: (harness, id, effort) => {
      if (favoriteEntry(stored, harness, id))
        savePinnedModels(rememberEffort(stored, id, harness, effort))
    },
  }
}
