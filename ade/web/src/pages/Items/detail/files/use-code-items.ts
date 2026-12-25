import type { FileDiffMetadata } from '@pierre/diffs'
import { useState } from 'react'
import type { ChangedFile, Talk } from '../../types'
import type { CodeItem } from './code-context'
import { type Folds, isFolded } from './folds'
import { createKeeper } from './keep'
import { parsePatch, whyNoPatch } from './patch'
import type { ReviewDrafts } from './review-drafts'
import { placeNotes, threadsByPath } from './threads'

interface Large {
  file?: ChangedFile
  failed: string | null
  loading: boolean
}

/** The files as the viewer wants them; one that is the same stays the same. */
export function useCodeItems({
  files,
  large,
  threads,
  drafts,
  folds,
  hideWhitespace,
  isViewed,
  hasChanged,
}: {
  files: readonly ChangedFile[]
  /** Those asked for by name, with their patch. */
  large: ReadonlyMap<string, Large>
  threads: readonly Talk[]
  drafts: ReviewDrafts
  folds: Folds
  hideWhitespace: boolean
  isViewed: (file: ChangedFile) => boolean
  hasChanged: (file: ChangedFile) => boolean
}): { items: CodeItem[]; lost: Talk[]; writingIsLost: boolean } {
  const [keepDiff] = useState(() => createKeeper<FileDiffMetadata>())
  const [keepItem] = useState(() => createKeeper<CodeItem>())
  const byPath = threadsByPath(files, threads)
  const lost = threads.filter(
    ({ on }) =>
      !on ||
      !files.some(({ path, was }) => on.path === path || on.path === was),
  )
  let writingIsLost = drafts.writing !== undefined

  const items = files.map((listed) => {
    const { path } = listed
    const whole = large.get(path)
    const file = whole?.file
      ? { ...listed, patch: whole.file.patch, no_patch: whole.file.no_patch }
      : listed
    const read = (quiet: boolean) =>
      keepDiff(
        `${quiet ? 'quiet' : 'whole'} ${path}`,
        [file.patch, file.status, file.was],
        () => parsePatch(file, quiet),
      )
    const diff = read(hideWhitespace)
    const placed = placeNotes(file, diff, byPath.get(path) ?? [], drafts)
    lost.push(...placed.lost)

    const why =
      whole?.failed ??
      whyNoPatch(file) ??
      (diff.hunks.length === 0 ? 'Only whitespace has changed.' : null)
    const viewed = isViewed(listed)
    const changed = hasChanged(listed)
    const loading = whole?.loading ?? false
    const collapsed = isFolded(folds, listed, viewed)
    const { notes } = placed
    // A folded file would hide what is being written.
    if (!collapsed && notes.some(({ metadata }) => metadata.writing))
      writingIsLost = false
    return keepItem(
      path,
      [
        listed,
        diff,
        why,
        viewed,
        changed,
        loading,
        collapsed,
        ...notes.flatMap(({ side, lineNumber, metadata }) => [
          side,
          lineNumber,
          metadata.writing?.path,
          ...metadata.threads,
          ...metadata.drafts,
        ]),
      ],
      (version): CodeItem => ({
        id: path,
        type: 'diff',
        fileDiff: diff,
        // Line 0 stands above the lines, also when there are none.
        annotations: why
          ? [
              {
                side: 'additions',
                lineNumber: 0,
                metadata: { threads: [], drafts: [], why },
              },
              ...notes,
            ]
          : notes,
        collapsed,
        version,
        file,
        viewed,
        changed,
        loading,
      }),
    )
  })
  // The viewer looks at the list itself first.
  const [keepList] = useState(() => createKeeper<CodeItem[]>())
  return {
    items: keepList('', items, () => items),
    lost,
    writingIsLost,
  }
}
