import {
  type InfiniteData,
  keepPreviousData,
  type QueryKey,
  useInfiniteQuery,
  useQueries,
  useQuery,
  useQueryClient,
} from '@tanstack/react-query'
import { useEffect, useMemo } from 'react'
import { useWorkersChanged } from '@/hooks/use-workers-changed'
import { subscribeObserved } from '@/lib/observe-events'
import type {
  FilesAnswer,
  ItemAnswer,
  ItemKind,
  ItemsChanged,
  ListAnswer,
  ListRequest,
  Source,
} from '../types'
import { callWorker, findItemWorkers, problemOf } from './calls'
import { type ListPage, mergeLists, type WorkerPage } from './merge-lists'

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

/** The accounts and hosts of one kind of item. */
export function useItemSources(kind: ItemKind, workers: readonly string[]) {
  return useQueries({
    queries: workers.map((worker) => ({
      queryKey: [ROOT, 'sources', worker],
      queryFn: () => callWorker<{ sources: Source[] }>(worker, 'sources'),
      staleTime: 5 * 60_000,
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

/** Where each worker goes on; `null` when it has no more. */
type Cursors = Record<string, string | null>

/**
 * One list over all workers. Asks no sooner than they say, and nothing while
 * nobody sees it. A worker that fails keeps its rows and says why.
 */
export function useItemList(
  request: Omit<ListRequest, 'cursor' | 'fresh'>,
  workers: readonly string[],
  visible: boolean,
) {
  const queries = useQueryClient()
  const queryKey: QueryKey = [ROOT, 'list', request, workers]
  const query = useInfiniteQuery({
    queryKey,
    initialPageParam: {} as Cursors,
    queryFn: async ({ pageParam }): Promise<ListPage> => {
      const before = queries.getQueryData<InfiniteData<ListPage>>(queryKey)
      const parts = await Promise.all(
        workers
          .filter((worker) => pageParam[worker] !== null)
          .map(async (worker): Promise<WorkerPage> => {
            const cursor = pageParam[worker]
            // What it had for this very place, not just any older answer.
            const at = before?.pageParams.findIndex(
              (cursors) => (cursors as Cursors)[worker] === cursor,
            )
            const had = before?.pages[at ?? -1]?.parts.find(
              (part) => part.worker === worker,
            )
            const kept = had?.answer ?? had?.kept
            try {
              const answer = await callWorker<ListAnswer>(worker, 'list', {
                ...request,
                ...(cursor ? { cursor } : {}),
              })
              // Nothing but problems: what was there is still the better news.
              if (
                answer.items.length === 0 &&
                answer.problems.length > 0 &&
                kept?.items.length
              )
                return { worker, failed: answer.problems[0], kept }
              return { worker, answer }
            } catch (error) {
              return { worker, failed: problemOf(error), kept }
            }
          }),
      )
      return { parts }
    },
    getNextPageParam: (last, _pages, asked): Cursors | undefined => {
      const next: Cursors = Object.fromEntries(
        workers.map((worker) => {
          const part = last.parts.find((one) => one.worker === worker)
          if (!part) return [worker, null]
          const { answer, kept } = part
          // A failed "Load more" goes on from the same place.
          if (!answer && !kept) return [worker, asked[worker] ?? null]
          return [worker, (answer ?? kept)?.next ?? null]
        }),
      )
      return Object.values(next).some(Boolean) ? next : undefined
    },
    enabled: visible && workers.length > 0,
    placeholderData: keepPreviousData,
    refetchInterval: ({ state }) =>
      visible && state.data
        ? mergeLists(state.data.pages).refreshAfterMs
        : false,
    refetchOnWindowFocus: true,
    staleTime: 15_000,
    retry: false,
  })
  const merged = useMemo(
    () => mergeLists(query.data?.pages ?? []),
    [query.data],
  )
  return { ...query, ...merged }
}

const LIVE_STATES = new Set(['open', 'draft'])

/** One item. A merged or closed one asks nothing more by itself. */
export function useItem(worker: string, id: string, visible: boolean) {
  return useQuery({
    queryKey: [ROOT, 'item', worker, id],
    queryFn: () => callWorker<ItemAnswer>(worker, 'read', { id }),
    enabled: visible,
    refetchInterval: ({ state }) =>
      visible && state.data && LIVE_STATES.has(state.data.item.state.category)
        ? Math.max(state.data.refresh_after_ms, 15_000)
        : false,
    refetchOnWindowFocus: true,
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
  return useQuery({
    queryKey: [ROOT, 'threads', worker, id, headSha],
    queryFn: () =>
      callWorker<FilesAnswer>(worker, 'files', {
        id,
        ...(headSha ? { head_sha: headSha } : {}),
      }),
    initialData: first,
    enabled: visible && first !== undefined,
    staleTime: Number.POSITIVE_INFINITY,
    retry: false,
  })
}

/**
 * Reads again what a worker says has changed. Only `items::on-change`, which
 * is for pages: a watch's own events would count as a chat being there.
 */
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
      void queries.invalidateQueries({ queryKey: [ROOT, 'list'] })
      void queries.invalidateQueries({
        predicate: ({ queryKey: [root, what, , id] }) =>
          root === ROOT &&
          (what === 'item' || what === 'files') &&
          (changed.has('') || changed.has(String(id))),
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
