/** The lines of a diff, for a comment on some of them (`FileDiffComment.tsx`). */

import type { FileDiffMetadata, SelectedLineRange } from '@pierre/diffs'

/** Lines of one side of a diff, numbered as that side numbers them. */
export interface DiffLines {
  side: 'old' | 'new'
  /** 1-based, inclusive. */
  first: number
  last: number
}

/** A row of the unified diff: an added line has no old number, a removed one
 *  no new. */
export interface DiffRow {
  /** Which hunk it is in; none for the unchanged lines between them. */
  hunk?: number
  old?: number
  new?: number
}

/** Every line of both files, in the order the unified diff shows them. */
export function rowsOf(diff: FileDiffMetadata): DiffRow[] {
  const rows: DiffRow[] = []
  let before = 1
  let after = 1
  const unchanged = (count: number, hunk?: number) => {
    for (let at = 0; at < count; at++)
      rows.push({ hunk, old: before++, new: after++ })
  }
  diff.hunks.forEach((hunk, index) => {
    unchanged(hunk.collapsedBefore)
    for (const part of hunk.hunkContent) {
      if (part.type === 'context') {
        unchanged(part.lines, index)
        continue
      }
      for (let at = 0; at < part.deletions; at++)
        rows.push({ hunk: index, old: before++ })
      for (let at = 0; at < part.additions; at++)
        rows.push({ hunk: index, new: after++ })
    }
  })
  unchanged(diff.additionLines.length - after + 1)
  return rows
}

/**
 * The lines a selection is about, all on one side, so that their numbers and
 * their text belong to one version of the file: the new side, or the old one
 * when removed lines are chosen and no added ones. With both, it is the side
 * the selection began on.
 */
export function linesOfSelection(
  rows: readonly DiffRow[],
  range: SelectedLineRange,
): DiffLines | null {
  const indexOf = (side: SelectedLineRange['side'], line: number) =>
    rows.findIndex((row) => (side === 'deletions' ? row.old : row.new) === line)
  const from = indexOf(range.side, range.start)
  const to = indexOf(range.endSide ?? range.side, range.end)
  if (from < 0 || to < 0) return null
  const span = rows.slice(Math.min(from, to), Math.max(from, to) + 1)
  const removed = span.some((row) => row.new === undefined)
  const added = span.some((row) => row.old === undefined)
  const side =
    removed && (!added || range.side === 'deletions') ? 'old' : 'new'
  const numbers = span.flatMap((row) => row[side] ?? [])
  return { side, first: numbers[0], last: numbers[numbers.length - 1] }
}

/** The same lines the way the renderer names them. */
export function rangeOf({ side, first, last }: DiffLines): SelectedLineRange {
  return {
    start: first,
    end: last,
    side: side === 'old' ? 'deletions' : 'additions',
  }
}

/** What lines `first` to `last` say; fewer, or none, where the text ends. */
export function linesAt(
  contents: string,
  { first, last }: Pick<DiffLines, 'first' | 'last'>,
): string[] {
  if (contents === '') return []
  return contents
    .replace(/\r?\n$/, '')
    .split(/\r?\n/)
    .slice(first - 1, last)
}

/** `line 12`, `lines 8 to 12`, `old line 8`. */
export function lineWords({ side, first, last }: DiffLines): string {
  const old = side === 'old' ? 'old ' : ''
  return first === last
    ? `${old}line ${first}`
    : `${old}lines ${first} to ${last}`
}
