import { type InfiniteData, useQueryClient } from '@tanstack/react-query'
import { useState, useSyncExternalStore } from 'react'
import { runAction } from '../../data/calls'
import type { ChangedFile, FilesAnswer } from '../../types'
import { findAction } from '../allowed-actions'
import { failureOf } from './actions'
import { createTicks } from './ticks'

/** The "Viewed" boxes of one item. */
export function useTicks(
  worker: string,
  id: string,
  onFailure: (text: string) => void,
) {
  const queries = useQueryClient()
  const [ticks] = useState(() =>
    createTicks({
      done: (path, viewed) =>
        queries.setQueriesData<InfiniteData<FilesAnswer>>(
          { queryKey: ['items', 'files', worker, id] },
          (data) =>
            data && {
              ...data,
              pages: data.pages.map((page) =>
                page.files.some((file) => file.path === path)
                  ? {
                      ...page,
                      files: page.files.map((file) =>
                        file.path === path
                          ? { ...file, viewed, changed_since: false }
                          : file,
                      ),
                    }
                  : page,
              ),
            },
        ),
      failed: (path, error) =>
        onFailure(`“Viewed” wasn’t kept for ${path}. ${failureOf(error)}`),
    }),
  )
  const pressed = useSyncExternalStore(ticks.subscribe, ticks.read)
  return {
    isViewed: (file: ChangedFile) =>
      pressed.get(file.path) ?? (file.viewed === true && !file.changed_since),
    hasChanged: (file: ChangedFile) =>
      file.changed_since === true && !pressed.has(file.path),
    tick: (file: ChangedFile, viewed: boolean) => {
      const action = findAction(file.can, 'view_file')
      if (!action) return
      const field = action.needs?.find(({ of }) => of === 'boolean')?.field
      ticks.press(file.path, viewed, (wanted) =>
        runAction(action, { [field ?? 'viewed']: wanted }),
      )
    },
  }
}
