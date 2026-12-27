import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from 'react'
import { type FlatTimelineRow, rowEntryIds } from './transcript-window'
import { closedEntries, type Fold, foldRows } from './turn-folds'

const NO_KEYS: ReadonlySet<string> = new Set()
const NONE_ENDED: ReadonlyMap<string, boolean> = new Map()

/** How long the rows of a fold take to go, as in fold-line.css. */
export const LEAVE_MS = 220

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
    still,
  }: {
    /** Whether the reader is at one of these rows, by key. */
    isInUse: (rowKeys: readonly string[]) => boolean
    /** A landing on a hidden entry opens its fold. */
    focusMessageId?: string | null
    /** Rows go at once: the person asked for less motion. */
    still: boolean
  },
) {
  const [chosen, setChosen] = useState<ReadonlyMap<string, boolean>>(NONE_ENDED)
  // Closed folds whose rows are still on their way out.
  const [leaving, setLeaving] = useState(NO_KEYS)
  const setOpen = useCallback(
    (key: string, open: boolean) => {
      setChosen((current) => new Map(current).set(key, open))
      setLeaving((current) => {
        const next = new Set(current)
        if (open || still) next.delete(key)
        else next.add(key)
        return next
      })
    },
    [still],
  )
  useEffect(() => {
    if (leaving.size === 0) return
    const timer = window.setTimeout(() => setLeaving(NO_KEYS), LEAVE_MS)
    return () => window.clearTimeout(timer)
  }, [leaving])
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
    () =>
      folds.length > 0
        ? foldRows(rows, folds, isOpen, (key) => leaving.has(key))
        : rows,
    [rows, folds, isOpen, leaving],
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
    for (const fold of folds) {
      const wasOpen = ended.get(fold.key)
      if (wasOpen === undefined) continue
      const behind = rows.filter((row) =>
        rowEntryIds(row).some((id) => fold.hidden.has(id)),
      )
      setOpen(fold.key, wasOpen || isInUse(behind.map(({ key }) => key)))
    }
  }, [rows, folds, visible, ended, isOpen, isInUse, setOpen])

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
