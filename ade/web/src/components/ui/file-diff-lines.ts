/** The lines a comment is on (`FileDiffComment.tsx`), numbered from 1. */

/** How far lines are looked for when others were put in or taken out above. */
const NEARBY = 200

export function linesOf(contents: string): string[] {
  return contents === '' ? [] : contents.replace(/\r?\n$/, '').split(/\r?\n/)
}

/** What lines `first` to `last` say; nothing unless all of them exist. */
export function linesAt(
  contents: string,
  first: number,
  last: number,
): string[] {
  const all = linesOf(contents)
  return first >= 1 && last <= all.length ? all.slice(first - 1, last) : []
}

/** Where `lines`, once at `first`, are now: there still, or at the only place
 *  nearby that says the same. `null` when that is nowhere or a guess. */
export function findLines(
  contents: string,
  first: number,
  lines: readonly string[],
): number | null {
  const all = linesOf(contents)
  const isAt = (at: number) =>
    lines.every((line, index) => all[at - 1 + index] === line)
  if (isAt(first)) return first
  const found: number[] = []
  for (let at = Math.max(1, first - NEARBY); at <= first + NEARBY; at++)
    if (isAt(at)) found.push(at)
  return found.length === 1 ? found[0] : null
}
