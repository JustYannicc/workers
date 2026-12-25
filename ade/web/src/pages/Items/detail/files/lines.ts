// From T3 Code (MIT), see ade/NOTICE.
import type { FileDiffMetadata, SelectedLineRange } from '@pierre/diffs'
import type { ChangedFile, OnLines } from '../../types'
import { parsePatch } from './patch'

export type Side = NonNullable<SelectedLineRange['side']>

/** Only lines of a hunk can hold a conversation. */
export function isInDiff(
  diff: FileDiffMetadata,
  { side, line }: { side: Side; line: number },
): boolean {
  return diff.hunks.some((hunk) =>
    side === 'deletions'
      ? line >= hunk.deletionStart &&
        line < hunk.deletionStart + hunk.deletionCount
      : line >= hunk.additionStart &&
        line < hunk.additionStart + hunk.additionCount,
  )
}

/** A line of the diff: an added one has no old number, a removed no new. */
export interface DiffLine {
  hunk: number
  old?: number
  new?: number
  text: string
}

export function linesOf(diff: FileDiffMetadata): DiffLine[] {
  return diff.hunks.flatMap((hunk, index) => {
    let before = hunk.deletionStart
    let after = hunk.additionStart
    return hunk.hunkContent.flatMap((part): DiffLine[] => {
      const oldText = (at: number) =>
        diff.deletionLines[part.deletionLineIndex + at] ?? ''
      const newText = (at: number) =>
        diff.additionLines[part.additionLineIndex + at] ?? ''
      if (part.type === 'context')
        return Array.from({ length: part.lines }, (_, at) => ({
          hunk: index,
          old: before++,
          new: after++,
          text: newText(at),
        }))
      return [
        ...Array.from({ length: part.deletions }, (_, at) => ({
          hunk: index,
          old: before++,
          text: oldText(at),
        })),
        ...Array.from({ length: part.additions }, (_, at) => ({
          hunk: index,
          new: after++,
          text: newText(at),
        })),
      ]
    })
  })
}

/** Where a line stands in the viewer: an unchanged one on the new side. */
export function placeOf(line: DiffLine): { side: Side; line: number } {
  return line.new === undefined
    ? { side: 'deletions', line: line.old ?? 0 }
    : { side: 'additions', line: line.new }
}

/** The same for the lines of a conversation; `null` for one on a whole file. */
export function anchorOf(on: OnLines): { side: Side; line: number } | null {
  if (on.new_line != null) return { side: 'additions', line: on.new_line }
  if (on.old_line != null) return { side: 'deletions', line: on.old_line }
  return null
}

/**
 * What a comment on the selected lines is on, for the service. `null` when
 * they aren't all in one hunk: no service takes a comment there.
 */
export function onOf(
  file: ChangedFile,
  range: SelectedLineRange,
  read: { head_sha: string; version?: string | null },
): OnLines | null {
  // From the whole patch: with whitespace hidden, a changed pair looks like
  // an unchanged line.
  const lines = linesOf(parsePatch(file))
  const indexOf = (side: Side | undefined, number: number) =>
    lines.findIndex((line) =>
      side === 'deletions' ? line.old === number : line.new === number,
    )
  const one = indexOf(range.side, range.start)
  const other = indexOf(range.endSide ?? range.side, range.end)
  if (one < 0 || other < 0) return null
  const first = lines[Math.min(one, other)]
  const last = lines[Math.max(one, other)]
  if (first.hunk !== last.hunk) return null
  const on: OnLines = {
    path: file.path,
    head_sha: read.head_sha,
    ...(file.was && file.was !== file.path ? { old_path: file.was } : {}),
    ...(read.version ? { version: read.version } : {}),
    ...(last.old === undefined ? {} : { old_line: last.old }),
    ...(last.new === undefined ? {} : { new_line: last.new }),
  }
  if (one === other) return on
  // The first selected line that is on the last one's side.
  const chosen = lines.slice(Math.min(one, other), Math.max(one, other) + 1)
  const side = last.new === undefined ? 'old' : 'new'
  const start = chosen.find((line) => line[side] !== undefined)
  if (!start || start === last) return on
  if (last.old !== undefined && start.old !== undefined)
    on.start_old_line = start.old
  if (last.new !== undefined && start.new !== undefined)
    on.start_new_line = start.new
  return on
}

/** `12`, or `8 to 12`. */
export function lineWords(on: OnLines): string {
  const isNew = on.new_line != null
  const end = isNew ? on.new_line : on.old_line
  const start = isNew ? on.start_new_line : on.start_old_line
  const which = isNew ? '' : 'old '
  return start == null || start === end
    ? `${which}line ${end}`
    : `${which}lines ${start} to ${end}`
}

/**
 * The file before the change, from the file after it: outside of the hunks
 * both are the same, so one read is enough to open the lines around them.
 */
export function oldTextOf(diff: FileDiffMetadata, newText: string): string {
  const lines = newText.match(/[^\n]*\n|[^\n]+$/g) ?? []
  const out: string[] = []
  let at = 0
  let index = 0
  for (const hunk of diff.hunks) {
    // An empty side names the line before it.
    const start = hunk.additionStart - (hunk.additionCount > 0 ? 1 : 0)
    out.push(...lines.slice(at, start))
    out.push(...diff.deletionLines.slice(index, index + hunk.deletionCount))
    index += hunk.deletionCount
    at = start + hunk.additionCount
  }
  out.push(...lines.slice(at))
  return out.join('')
}
