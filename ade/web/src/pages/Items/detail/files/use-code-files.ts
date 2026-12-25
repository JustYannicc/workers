import {
  useInfiniteQuery,
  useQueries,
  useQueryClient,
} from '@tanstack/react-query'
import { useEffect, useMemo, useState } from 'react'
import { callWorker, problemOf } from '../../data/calls'
import { useItemFiles } from '../../data/queries'
import type { ChangedFile, FilesAnswer, Talk } from '../../types'

const NO_FILES: ChangedFile[] = []
const NO_THREADS: Talk[] = []
const NO_PATHS: string[] = []

/**
 * The files read so far, page by page, and with them the large ones somebody
 * asked for by name.
 */
export function useCodeFiles(
  worker: string,
  id: string,
  head: string | undefined,
  /** Only what this one changes. */
  commit: string | undefined,
  visible: boolean,
) {
  const queries = useQueryClient()
  const enabled = visible && head !== undefined
  const all = useItemFiles(worker, id, head, enabled && !commit)
  const single = useInfiniteQuery({
    queryKey: ['items', 'commit', worker, id, head, commit],
    initialPageParam: undefined as string | undefined,
    queryFn: ({ pageParam }) =>
      callWorker<FilesAnswer>(worker, 'files', {
        id,
        head_sha: head,
        commit,
        patches: true,
        ...(pageParam ? { after: pageParam } : {}),
      }),
    getNextPageParam: (last) => last.next ?? undefined,
    enabled: enabled && !!commit,
    staleTime: Number.POSITIVE_INFINITY,
    retry: false,
  })
  const query = commit ? single : all
  const [asked, setAsked] = useState({ head, commit, paths: NO_PATHS })
  const paths =
    asked.head === head && asked.commit === commit ? asked.paths : NO_PATHS
  const large = useQueries({
    queries: paths.map((path) => ({
      queryKey: ['items', 'patch', worker, id, head, commit, path],
      queryFn: () =>
        callWorker<FilesAnswer>(worker, 'files', {
          id,
          head_sha: head,
          ...(commit ? { commit } : {}),
          path,
          patches: true,
        }),
      staleTime: Number.POSITIVE_INFINITY,
      retry: false,
    })),
    combine: (results) =>
      results.map(({ data, error, isFetching }, index) => ({
        path: paths[index],
        file: data?.files.find((file) => file.path === paths[index]),
        failed: error && !isFetching ? problemOf(error).message : null,
        loading: isFetching,
      })),
  })

  const pages = query.data?.pages
  const files = useMemo(() => {
    const seen = new Set<string>()
    // Between two pages a file can shift: the second time it is left out.
    const each = (pages ?? []).flatMap((page) =>
      page.files.filter(
        ({ path }) => !seen.has(path) && Boolean(seen.add(path)),
      ),
    )
    return each.length > 0 ? each : NO_FILES
  }, [pages])

  const problem = query.error ? problemOf(query.error) : null
  const moved = problem?.code === 'head_moved' || problem?.code === 'base_moved'
  useEffect(() => {
    // Then the item says so itself, and offers the newest.
    if (moved)
      void queries.invalidateQueries({
        queryKey: ['items', 'item', worker, id],
      })
  }, [moved, queries, worker, id])

  return {
    query,
    files,
    problem,
    first: pages?.[0],
    threads: pages?.[0].threads ?? NO_THREADS,
    large: new Map(large.map((one) => [one.path, one])),
    load: (path: string) => {
      if (paths.includes(path))
        void queries.invalidateQueries({
          queryKey: ['items', 'patch', worker, id, head, commit, path],
        })
      else setAsked({ head, commit, paths: [...paths, path] })
    },
  }
}
