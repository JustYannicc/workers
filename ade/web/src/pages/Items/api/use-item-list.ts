import {
  keepPreviousData,
  type QueryKey,
  useQueries,
  useQuery,
  useQueryClient,
} from '@tanstack/react-query'
import { useEffect, useMemo, useRef, useState } from 'react'
import type { ListRequest } from '../types'
import { reading } from './fresh'
import { keepLastList, readLastList } from './last-list'
import { type ListPage, mergeLists } from './merge-lists'
import type { Asked } from './places'
import { type SourcesAnswer, sourcesKey } from './queries'
import {
  type Cursors,
  cursorsAfter,
  idsOf,
  isUnread,
  readPage,
} from './read-list'

/** As many as a worker gives at once: 500 rows are five questions. */
const LIMIT = 100
const START: Cursors = {}
const NO_PAGES: Cursors[] = []

/**
 * One list over all workers. Only its first page is asked for again by itself,
 * no sooner than the workers say and never while nobody sees it. The pages
 * after it are read again when the first one has other rows than before.
 */
export function useItemList(
  request: Omit<ListRequest, 'cursor' | 'fresh' | 'limit' | 'places'>,
  asked: readonly Asked[],
  visible: boolean,
) {
  const queries = useQueryClient()
  const enabled = visible && asked.length > 0
  const list = JSON.stringify([request, asked])
  const [more, setMore] = useState({ list, pages: NO_PAGES })
  const later = more.list === list ? more.pages : NO_PAGES

  const page = (cursors: Cursors) => {
    const queryKey: QueryKey = ['items', 'list', list, cursors]
    return {
      queryKey,
      queryFn: () =>
        reading(queryKey, (how) =>
          readPage({
            request: { ...request, limit: LIMIT, ...how },
            asked,
            cursors,
            before: queries.getQueryData<ListPage>(queryKey),
            sourceOf: (worker, id) =>
              queries
                .getQueryData<SourcesAnswer>(sourcesKey(worker))
                ?.sources.find((source) => source.id === id),
          }),
        ),
      enabled,
      retry: false,
    }
  }
  const { kind } = request
  const last = useMemo(() => readLastList(kind, list), [kind, list])
  const first = useQuery({
    ...page(START),
    initialData: last?.page,
    // Never taken for new: it is read again at once.
    initialDataUpdatedAt: 0,
    // Where nobody is asked, the last answer isn't one to wait with.
    placeholderData: asked.length > 0 ? keepPreviousData : undefined,
    refetchInterval: ({ state }) =>
      visible && state.data ? mergeLists([state.data]).refreshAfterMs : false,
    refetchOnWindowFocus: true,
    staleTime: 15_000,
  })
  const rest = useQueries({
    queries: later.map((cursors) => ({
      ...page(cursors),
      staleTime: Number.POSITIVE_INFINITY,
    })),
    // `read` stays the same array as long as no page has changed.
    combine: (results) => ({
      read: results.flatMap(({ data }) => (data ? [data] : [])),
      lastPage: results.at(-1),
    }),
  })

  // A row that came or went moves the borders between the pages.
  const rows = first.isPlaceholderData
    ? null
    : idsOf(first.data).sort().join('\n')
  const seen = useRef({ list, rows })
  useEffect(() => {
    const before = seen.current
    seen.current = { list, rows }
    if (before.list !== list || before.rows === null || before.rows === rows)
      return
    void queries.invalidateQueries({
      queryKey: ['items', 'list', list],
      predicate: ({ queryKey }) =>
        Object.keys(queryKey[3] as Cursors).length > 0,
    })
  }, [list, rows, queries])

  // Only what a service has answered: not the rows kept over a failure.
  const { dataUpdatedAt } = first
  const fresh =
    first.isPlaceholderData || dataUpdatedAt === 0 ? undefined : first.data
  useEffect(() => {
    if (fresh?.parts.length && fresh.parts.every(({ failed }) => !failed))
      keepLastList(kind, list, fresh)
  }, [fresh, kind, list])

  const { read, lastPage } = rest
  const pages = useMemo(
    () => (first.data ? [first.data, ...read] : read),
    [first.data, read],
  )
  const merged = useMemo(() => mergeLists(pages), [pages])

  const lastFailed = !!lastPage && isUnread(lastPage.data)
  const next =
    first.data && !first.isPlaceholderData && !lastPage?.isPending
      ? cursorsAfter(lastPage?.data ?? first.data, asked)
      : undefined
  // Something couldn't be read there, so it goes on from the same place: that
  // page once more, not another one behind it.
  const isAgain =
    !!next && JSON.stringify(next) === JSON.stringify(later.at(-1))
  return {
    ...merged,
    pages,
    isPending: asked.length > 0 && first.isPending,
    isPlaceholderData: first.isPlaceholderData,
    refetch: first.refetch,
    isLoadingMore:
      !!lastPage &&
      (lastPage.isPending || ((lastFailed || isAgain) && lastPage.isFetching)),
    /** "Load more" failed; what is here stays. */
    moreFailed: lastFailed && !lastPage.isFetching,
    hasMore: lastFailed || !!lastPage?.isPending || next !== undefined,
    loadMore: () => {
      if (lastPage && (lastFailed || isAgain)) void lastPage.refetch()
      else if (next) setMore({ list, pages: [...later, next] })
    },
  }
}
