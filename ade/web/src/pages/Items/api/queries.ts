import {
  focusManager,
  type Query,
  useQueries,
  useQuery,
  useQueryClient,
} from '@tanstack/react-query'
import { useEffect } from 'react'
import { useWorkersChanged } from '@/hooks/use-workers-changed'
import { subscribeObserved } from '@/lib/observe-events'
import type { ItemKind, ItemsChanged, Source } from '../types'
import { callWorker, findItemWorkers, problemOf } from './calls'
import type { ListPage } from './merge-lists'
import { idsOf } from './read-list'

const ROOT = 'items'
const NO_WORKERS: string[] = []

/** The workers that have lists. Looks again when one comes or goes. */
export function useItemWorkers() {
  const queries = useQueryClient()
  const query = useQuery({
    queryKey: [ROOT, 'workers'],
    queryFn: findItemWorkers,
    staleTime: 60_000,
  })
  useWorkersChanged({
    enabled: true,
    fnId: 'iii::console::items::workers',
    onChange: () =>
      void queries.invalidateQueries({ queryKey: [ROOT, 'workers'] }),
  })
  return { ...query, workers: query.data ?? NO_WORKERS }
}

export interface WorkerSource extends Source {
  worker: string
}

export const sourcesKey = (worker: string) => [ROOT, 'sources', worker]

export interface SourcesAnswer {
  sources: Source[]
}

const hasProblem = ({
  data,
  error,
}: {
  data?: SourcesAnswer
  error: unknown
}) => !!error || !!data?.sources.some(({ problem }) => problem)

/** The accounts and hosts of one kind of item. */
export function useItemSources(
  kind: ItemKind,
  workers: readonly string[],
  visible: boolean,
) {
  return useQueries({
    queries: workers.map((worker) => ({
      queryKey: sourcesKey(worker),
      queryFn: () => callWorker<SourcesAnswer>(worker, 'sources'),
      staleTime: 5 * 60_000,
      // Somebody signs in elsewhere and comes back: the page has to notice.
      refetchOnWindowFocus: ({ state }: Query<SourcesAnswer>) =>
        hasProblem(state) ? 'always' : true,
      refetchInterval: ({ state }: Query<SourcesAnswer>) =>
        visible && hasProblem(state) ? 60_000 : false,
      enabled: visible,
    })),
    combine: (results) => ({
      isPending: results.some((result) => result.isPending),
      failed: results.flatMap((result, index) =>
        result.error
          ? [{ worker: workers[index], ...problemOf(result.error) }]
          : [],
      ),
      sources: results.flatMap((result, index): WorkerSource[] =>
        (result.data?.sources ?? [])
          .filter((source) => source.kinds.includes(kind))
          .map((source) => ({ ...source, worker: workers[index] })),
      ),
    }),
  })
}

/** Reads again what a worker says has changed. */
export function useItemsChange(
  kind: ItemKind,
  workers: readonly string[],
  visible: boolean,
): void {
  const queries = useQueryClient()
  const names = workers.join('\n')
  useEffect(() => {
    if (!visible || !names) return
    let gone = false
    const stops: (() => void)[] = []
    const changed = new Set<string>()
    let timer: ReturnType<typeof setTimeout> | undefined
    const read = () => {
      const isIn = (page: ListPage | undefined) =>
        idsOf(page).some((id) => changed.has(id))
      // Behind another window or tab it is only marked: coming back reads it.
      const refetchType = focusManager.isFocused() ? 'active' : 'none'
      void queries.invalidateQueries({
        refetchType,
        queryKey: [ROOT, 'list'],
        predicate: ({ queryKey, state }) =>
          Object.keys(queryKey[3] as object).length === 0 ||
          isIn(state.data as ListPage | undefined),
      })
      changed.clear()
    }
    for (const worker of names.split('\n'))
      subscribeObserved<ItemsChanged>(
        `${worker}::items::on-change`,
        { args: { kinds: [kind] } },
        ({ items }) => {
          // Without ids it isn't known which: all that is open.
          for (const id of items.length > 0 ? items : ['']) changed.add(id)
          clearTimeout(timer)
          timer = setTimeout(read, 300)
        },
        { handler: 'iii::console::items::change' },
      ).then(
        (stop) => (gone ? stop() : stops.push(stop)),
        () => {},
      )
    return () => {
      gone = true
      clearTimeout(timer)
      for (const stop of stops) stop()
    }
  }, [kind, names, queries, visible])
}
