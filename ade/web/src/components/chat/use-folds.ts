import { useCallback, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { type FlatTimelineRow, rowEntryIds } from './transcript-window'
import { closedEntries, type Fold, foldRows } from './turn-folds'

const NO_KEYS: ReadonlySet<string> = new Set()
const NONE_ENDED: ReadonlyMap<string, boolean> = new Map()

/**
 * Which folds of the list are open: the one place that knows. All are closed
 * until somebody opens one. A fold that takes rows away that were on screen,
 * as a turn does when it ends, asks first whether somebody is at them.
 */
export function useFolds(
  rows: FlatTimelineRow[],
  folds: readonly Fold[],
  {
    isInUse,
    focusMessageId,
  }: {
    /** Whether the reader is at one of these rows, by key. */
    isInUse: (rowKeys: readonly string[]) => boolean
    /** A landing on a hidden entry opens its fold. */
    focusMessageId?: string | null
  },
) {
  const [chosen, setChosen] = useState<ReadonlyMap<string, boolean>>(NONE_ENDED)
  // As of the last commit.
  const shownRef = useRef<{
    rows: readonly FlatTimelineRow[]
    folds: ReadonlySet<string>
    open: ReadonlySet<string>
  }>({ rows: [], folds: NO_KEYS, open: NO_KEYS })

  // Folds whose rows were on screen a moment ago, and whether they stood under
  // an open line there. They stay for this one render, so that it can be seen
  // who is at them.
  const ended = useMemo(() => {
    const shown = shownRef.current
    const fresh = folds.filter(
      ({ key }) => !chosen.has(key) && !shown.folds.has(key),
    )
    if (fresh.length === 0 || shown.rows.length === 0) return NONE_ENDED
    const onScreen = new Set(shown.rows.flatMap(rowEntryIds))
    return new Map(
      fresh
        .filter(({ hidden }) => [...hidden].some((id) => onScreen.has(id)))
        .map(({ key, hidden }) => [
          key,
          [...hidden].some((id) => shown.open.has(id)),
        ]),
    )
  }, [folds, chosen])

  const isOpen = useCallback(
    (key: string) => chosen.get(key) ?? ended.has(key),
    [chosen, ended],
  )
  const visible = useMemo(
    () => (folds.length > 0 ? foldRows(rows, folds, isOpen) : rows),
    [rows, folds, isOpen],
  )
  const hidden = useMemo(
    () => (folds.length > 0 ? closedEntries(folds, isOpen) : NO_KEYS),
    [folds, isOpen],
  )

  useLayoutEffect(() => {
    shownRef.current = {
      rows: visible,
      folds: new Set(folds.map(({ key }) => key)),
      open: new Set(
        folds.flatMap((fold) => (isOpen(fold.key) ? [...fold.hidden] : [])),
      ),
    }
    if (ended.size === 0) return
    setChosen((current) => {
      const next = new Map(current)
      for (const fold of folds) {
        const wasOpen = ended.get(fold.key)
        if (wasOpen === undefined || next.has(fold.key)) continue
        const behind = rows.filter((row) =>
          rowEntryIds(row).some((id) => fold.hidden.has(id)),
        )
        next.set(fold.key, wasOpen || isInUse(behind.map(({ key }) => key)))
      }
      return next
    })
  }, [rows, folds, visible, ended, isOpen, isInUse])

  const setOpen = useCallback(
    (key: string, open: boolean) =>
      setChosen((current) => new Map(current).set(key, open)),
    [],
  )
  /** Opens the fold that hides an entry, for good. */
  const reveal = useCallback(
    (entryId: string) => {
      const fold = folds.find(({ hidden }) => hidden.has(entryId))
      if (fold) setOpen(fold.key, true)
    },
    [folds, setOpen],
  )
  // In the render the request arrives: it is handed back once the row is there.
  if (focusMessageId && hidden.has(focusMessageId)) reveal(focusMessageId)

  return { rows: visible, hidden, isOpen, setOpen, reveal }
}
