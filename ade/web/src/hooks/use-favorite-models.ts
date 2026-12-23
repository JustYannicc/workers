import { useMemo } from 'react'
import { DEFAULT_HARNESS_ID } from '@/lib/harnesses'
import {
  isPinned,
  mergePinnedModels,
  type PinnedModel,
  pinModel,
  pinnedModelsFor,
  savePinnedModels,
  unpinModel,
  usePinnedModels,
  withPinnedEffort,
} from '@/lib/pinned-models'
import { saveLastModel, saveLastThinkingLevel } from '@/lib/storage'
import type { ModelId, ModelOption, ThinkingLevel } from '@/types/chat'

export interface FavoriteModels {
  /** This harness's favorites among `options`, in the person's order. */
  pinned: PinnedModel[]
  /** Star a model, or take its star away. */
  toggle: (id: ModelId, effort: ThinkingLevel) => void
  /** Store a new order (or a model dropped at a place in it). */
  arrange: (next: PinnedModel[]) => void
  /** A favorite remembers the effort it is used at; other models do nothing. */
  rememberEffort: (id: ModelId, effort: ThinkingLevel) => void
}

/** One harness's favorites, for a picker that lists `options`. */
export function useFavoriteModels(
  harness: string,
  options: readonly ModelOption[],
): FavoriteModels {
  const stored = usePinnedModels()
  return useMemo(() => {
    const pinned = pinnedModelsFor(stored, harness, options)
    const save = (next: PinnedModel[]) =>
      savePinnedModels(
        mergePinnedModels(
          stored,
          pinned,
          next.map((entry) =>
            pinned.some((known) => known.id === entry.id)
              ? entry
              : { ...entry, harness },
          ),
        ),
      )
    return {
      pinned,
      toggle: (id, effort) =>
        save(
          isPinned(pinned, id)
            ? unpinModel(pinned, id)
            : pinModel(pinned, { id, effort }),
        ),
      arrange: (next) => {
        save(next)
        // New chats follow the last chat's model; putting another model first
        // is the person choosing it, so the next chat starts there.
        const first = next[0]
        if (
          harness === DEFAULT_HARNESS_ID &&
          first &&
          first.id !== pinned[0]?.id
        ) {
          saveLastModel(first.id)
          saveLastThinkingLevel(first.effort)
        }
      },
      rememberEffort: (id, effort) => {
        if (isPinned(pinned, id)) save(withPinnedEffort(pinned, id, effort))
      },
    }
  }, [stored, harness, options])
}
