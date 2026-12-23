import { useEffect, useState } from 'react'
import { withoutUnavailableProviders } from '@/hooks/use-model-picker-source'
import {
  catalogRowsToModelOptions,
  fetchHarnessModels,
  type ProviderListEntry,
  subscribeHarnessModelChanges,
} from '@/lib/models-catalog'
import type { ModelOption } from '@/types/chat'

/** One harness's models, as the picker lists them. */
export interface HarnessModels {
  options: ModelOption[]
  providers: ProviderListEntry[]
  /** `failed` keeps the last list that was read, if there was one. */
  state: 'loading' | 'ready' | 'failed'
}

const LOADING: HarnessModels = { options: [], providers: [], state: 'loading' }

/**
 * The last list each harness gave, for the whole tab: the picker opens on
 * what it showed before and re-reads behind it, so nothing blinks.
 */
const lists = new Map<string, HarnessModels>()

export function resetHarnessModelsForTests(): void {
  lists.clear()
}

/**
 * The model lists of `harnesses` while `enabled` (the picker is open), each
 * read on its own: a slow or broken agent holds back only its own tab. They
 * follow `harness::harnesses::on-models-changed` until the picker closes.
 */
export function useHarnessModels(
  harnesses: readonly string[],
  enabled: boolean,
): (harness: string) => HarnessModels {
  const [, redraw] = useState(0)
  const key = JSON.stringify(harnesses)

  useEffect(() => {
    if (!enabled) return
    let closed = false
    const disposers: Array<() => void> = []
    const latest = new Map<string, number>()

    const read = async (harness: string) => {
      const turn = (latest.get(harness) ?? 0) + 1
      latest.set(harness, turn)
      let next: HarnessModels
      try {
        const { rows, providers } = await fetchHarnessModels(harness)
        next = {
          options: catalogRowsToModelOptions(
            withoutUnavailableProviders(rows, providers),
          ),
          providers,
          state: 'ready',
        }
      } catch {
        next = { ...(lists.get(harness) ?? LOADING), state: 'failed' }
      }
      // A later read of the same harness has the newer answer.
      if (latest.get(harness) !== turn) return
      lists.set(harness, next)
      if (!closed) redraw((count) => count + 1)
    }

    for (const harness of JSON.parse(key) as string[]) {
      void read(harness)
      void subscribeHarnessModelChanges(harness, () => {
        if (!closed) void read(harness)
      }).then((dispose) => {
        if (closed) dispose()
        else disposers.push(dispose)
      })
    }
    return () => {
      closed = true
      for (const dispose of disposers) dispose()
    }
  }, [key, enabled])

  return (harness) => lists.get(harness) ?? LOADING
}
