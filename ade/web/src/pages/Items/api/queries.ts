import {
  focusManager,
  type Query,
  useInfiniteQuery,
  useQueries,
  useQuery,
  useQueryClient,
} from '@tanstack/react-query'
import { useEffect, useSyncExternalStore } from 'react'
import { useWorkersChanged } from '@/hooks/use-workers-changed'
import { subscribeObserved } from '@/lib/observe-events'
import type {
  FilesAnswer,
  ItemAnswer,
  ItemKind,
  ItemsChanged,
  Problem,
  Source,
} from '../types'
import { callWorker, findItemWorkers, problemOf } from './calls'
import { reading, wantFresh } from './fresh'
import type { ListPage } from './merge-lists'
import { idsOf } from './read-list'

const ROOT = 'items'
const NO_WORKERS: string[] = []
/** Those that had lists, and have none at the moment: since when. */
const away = new Map<string, number>()
/** One that is away for longer was taken out, and doesn't only restart. */
const AWAY_MS = 5 * 60_000
const mayComeBack = (worker: string) =>
  Date.now() - (away.get(worker) ?? 0) < AWAY_MS

const WORKERS = [ROOT, 'workers']

/**
 * The workers that have lists. One that goes away stays among them, since it
 * mostly only restarts: its rows stay for some minutes, its calls say that it
 * is away, and all is read again once it is back.
 */
export function useItemWorkers() {
  const queries = useQueryClient()
  const query = useQuery({
    queryKey: WORKERS,
    queryFn: async () => {
      const there = await findItemWorkers()
      const known = queries.getQueryData<string[]>(WORKERS) ?? NO_WORKERS
      const back = there.filter((worker) => away.delete(worker))
      for (const worker of known)
        if (!there.includes(worker) && !away.has(worker))
          away.set(worker, Date.now())
      if (back.length > 0)
        void queries.invalidateQueries({
          queryKey: [ROOT],
          predicate: ({ queryKey }) => queryKey[1] !== WORKERS[1],
        })
      return [...new Set([...known.filter(mayComeBack), ...there])].sort()
    },
    staleTime: 60_000,
    // Its functions may come later than the word that it is back.
    // And one that doesn't come back leaves with one of these readings.
    refetchInterval: ({ state }) =>
      state.data?.some((worker) => away.has(worker)) ? 10_000 : false,
  })
  useWorkersChanged({
    enabled: true,
    fnId: 'iii::console::items::workers',
    onChange: () => void queries.invalidateQueries({ queryKey: WORKERS }),
  })
  return { ...query, workers: query.data ?? NO_WORKERS }
}

export interface WorkerSource extends Source {
  worker: string
}

export const sourcesKey = (worker: string) => [ROOT, 'sources', worker]

export interface SourcesAnswer {
  sources: Source[]
  /** The accounts themselves couldn't be read, or not all of them. */
  problems?: Problem[] | null
}

const hasProblem = ({ data }: { data?: SourcesAnswer }) =>
  !!data?.problems?.length || !!data?.sources.some(({ problem }) => problem)

/** The accounts and hosts of one kind of item. */
export function useItemSources(
  kind: ItemKind,
  workers: readonly string[],
  visible: boolean,
) {
  const queries = useQueryClient()
  return useQueries({
    queries: workers.map((worker) => ({
      queryKey: sourcesKey(worker),
      // A failure is kept like an answer: it stands there until the next
      // reading goes well, and the accounts known before stay.
      queryFn: async (): Promise<SourcesAnswer> => {
        try {
          return await callWorker<SourcesAnswer>(worker, 'sources')
        } catch (error) {
          const before = queries.getQueryData<SourcesAnswer>(sourcesKey(worker))
          return {
            sources: before?.sources ?? [],
            problems: [problemOf(error)],
          }
        }
      },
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
        (result.data?.problems ?? []).map((problem) => ({
          ...problem,
          worker: workers[index],
        })),
      ),
      sources: results.flatMap((result, index): WorkerSource[] =>
        (result.data?.sources ?? [])
          .filter((source) => source.kinds.includes(kind))
          .map((source) => ({ ...source, worker: workers[index] })),
      ),
    }),
  })
}

export const itemKey = (worker: string, id: string) => [
  ROOT,
  'item',
  worker,
  id,
]

const LIVE_STATES = new Set(['open', 'draft'])

/** One item. A merged or closed one asks nothing more by itself. */
export function useItem(worker: string, id: string, visible: boolean) {
  const queryKey = itemKey(worker, id)
  return useQuery({
    queryKey,
    queryFn: () =>
      reading(queryKey, (how) =>
        callWorker<ItemAnswer>(worker, 'read', { id, ...how }),
      ),
    enabled: visible,
    refetchInterval: ({ state }) =>
      visible && state.data && LIVE_STATES.has(state.data.item.state.category)
        ? Math.max(state.data.refresh_after_ms, 15_000)
        : false,
    refetchOnWindowFocus: ({ state }) =>
      !state.data ||
      state.isInvalidated ||
      LIVE_STATES.has(state.data.item.state.category),
    staleTime: 15_000,
    retry: false,
  })
}

/** The changed files with their patches, for one commit. */
export function useItemFiles(
  worker: string,
  id: string,
  headSha: string | undefined,
  visible: boolean,
) {
  return useInfiniteQuery({
    queryKey: [ROOT, 'files', worker, id, headSha],
    initialPageParam: undefined as string | undefined,
    queryFn: ({ pageParam }) =>
      callWorker<FilesAnswer>(worker, 'files', {
        id,
        patches: true,
        ...(headSha ? { head_sha: headSha } : {}),
        ...(pageParam ? { after: pageParam } : {}),
      }),
    getNextPageParam: (last) => last.next ?? undefined,
    enabled: visible,
    staleTime: Number.POSITIVE_INFINITY,
    retry: false,
  })
}

export const threadsKey = (
  worker: string,
  id: string,
  headSha: string | undefined,
) => [ROOT, 'threads', worker, id, headSha]

/**
 * The threads and ticks as they are now, without the patches: those can't
 * change for one commit, and are far more to send. Starts with what the first
 * part of the files had, and is read again after a write or an event.
 */
export function useItemThreads(
  worker: string,
  id: string,
  headSha: string | undefined,
  first: FilesAnswer | undefined,
  visible: boolean,
) {
  const queryKey = threadsKey(worker, id, headSha)
  return useQuery({
    queryKey,
    queryFn: () =>
      reading(queryKey, (how) =>
        callWorker<FilesAnswer>(worker, 'files', {
          id,
          ...(headSha ? { head_sha: headSha } : {}),
          ...how,
        }),
      ),
    initialData: first,
    enabled: visible && first !== undefined,
    // Said by others, and an event may have come while nobody looked.
    staleTime: 60_000,
    refetchOnWindowFocus: true,
    retry: false,
  })
}

/** What the code tab has read of them; asks for nothing itself. */
export function useReadThreads(
  worker: string,
  id: string,
  headSha: string | undefined,
): FilesAnswer | undefined {
  const queries = useQueryClient()
  return useSyncExternalStore(
    (listener) => queries.getQueryCache().subscribe(listener),
    () => queries.getQueryData<FilesAnswer>(threadsKey(worker, id, headSha)),
  )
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
        predicate: ({ queryKey, queryHash, state }) => {
          const [root, what, , id] = queryKey
          if (root !== ROOT) return false
          if (what === 'list')
            return (
              Object.keys(id as object).length === 0 ||
              isIn(state.data as ListPage | undefined)
            )
          // The patches of a commit don't change; what is said about them does.
          const isIt =
            (what === 'item' || what === 'threads') &&
            (changed.has('') || changed.has(String(id)))
          // The worker may still have what it read a minute ago.
          if (isIt) wantFresh(queryHash)
          return isIt
        },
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
