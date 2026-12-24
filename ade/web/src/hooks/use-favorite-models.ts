import { useMemo } from 'react'
import { DEFAULT_HARNESS_ID } from '@/lib/harnesses'
import {
  arrangeModels,
  type PinnedModel,
  pinnedModelsFor,
  savePinnedModels,
  toggleStar,
  usePinnedModels,
} from '@/lib/pinned-models'
import { saveLastModel, saveLastThinkingLevel } from '@/lib/storage'
import type { ModelId, ModelOption, ThinkingLevel } from '@/types/chat'

export interface FavoriteModels {
  /** This harness's favorites among `options`, in the person's order. */
  pinned: PinnedModel[]
  /**
   * Star a model, or take its star away. One that comes back is the favorite
   * it was: same place, same effort, still shared if it was.
   */
  toggle: (id: ModelId, effort: ThinkingLevel) => void
  /** Store a new order (or a model dropped at a place in it). */
  arrange: (next: PinnedModel[]) => void
}

/** One harness's favorites, for a picker that lists `options`. */
export function useFavoriteModels(
  harness: string,
  options: readonly ModelOption[],
): FavoriteModels {
  const stored = usePinnedModels()
  return useMemo(() => {
    const pinned = pinnedModelsFor(stored, harness, options)
    return {
      pinned,
      toggle: (id, effort) =>
        savePinnedModels(toggleStar(stored, id, harness, effort)),
      arrange: (next) => {
        const arranged = arrangeModels(stored, harness, next)
        savePinnedModels(arranged)
        // New chats follow the last chat's model; putting another model first
        // is the person choosing it, so the next chat starts there.
        const first = pinnedModelsFor(arranged, harness, options)[0]
        if (
          harness === DEFAULT_HARNESS_ID &&
          first &&
          first.id !== pinned[0]?.id
        ) {
          saveLastModel(first.id)
          saveLastThinkingLevel(first.effort)
        }
      },
    }
  }, [stored, harness, options])
}
