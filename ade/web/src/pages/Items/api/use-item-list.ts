import {
  keepPreviousData,
  type QueryKey,
  useQueries,
  useQuery,
  useQueryClient,
} from '@tanstack/react-query'
import { useEffect, useMemo, useRef, useState } from 'react'
import type { ListRequest } from '../types'
import { takeFresh } from './fresh'
import { type ListPage, mergeLists } from './merge-lists'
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
  asked: Omit<ListRequest, 'cursor' | 'fresh' | 'limit'>,
  workers: readonly string[],
  visible: boolean,
) {
  const queries = useQueryClient()
  const enabled = visible && workers.length > 0
  const list = JSON.stringify([asked, workers])
  const [more, setMore] = useState({ list, pages: NO_PAGES })
  const later = more.list === list ? more.pages : NO_PAGES

  const page = (cursors: Cursors) => {
    const queryKey: QueryKey = ['items', 'list', list, cursors]
    return {
      queryKey,
      queryFn: () =>
        readPage(
          { ...asked, limit: LIMIT, ...takeFresh(queryKey) },
          workers,
          cursors,
          queries.getQueryData<ListPage>(queryKey),
        ),
      enabled,
      retry: false,
    }
  }
  const first = useQuery({
    ...page(START),
    placeholderData: keepPreviousData,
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
      last: results.at(-1),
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

  const { read, last } = rest
  const pages = useMemo(
    () => (first.data ? [first.data, ...read] : read),
    [first.data, read],
  )
  const merged = useMemo(() => mergeLists(pages), [pages])

  const lastFailed = !!last && isUnread(last.data)
  const next =
    first.data && !first.isPlaceholderData && !last?.isPending
      ? cursorsAfter(last?.data ?? first.data, workers)
      : undefined
  return {
    ...merged,
    pages,
    isPending: first.isPending,
    isPlaceholderData: first.isPlaceholderData,
    refetch: first.refetch,
    isLoadingMore:
      !!last && (last.isPending || (lastFailed && last.isFetching)),
    /** "Load more" failed; what is here stays. */
    moreFailed: lastFailed && !last.isFetching,
    hasMore: lastFailed || !!last?.isPending || next !== undefined,
    loadMore: () => {
      if (lastFailed) void last.refetch()
      else if (next) setMore({ list, pages: [...later, next] })
    },
  }
}
