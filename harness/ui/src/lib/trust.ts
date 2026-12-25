/**
 * What a folder trust question is about (`trust` in `harness::ask::open`,
 * `v: 2`), as the agent's worker sends it. Every part is optional: a worker
 * leaves out what it doesn't know, and one that can't be read is not shown. The
 * texts are ready to show, one line each, and stay plain text.
 */
export interface TrustView {
  /** What to know before the answer, `danger` first. */
  marks: { danger: boolean; text: string }[]
  /** What a yes is for, where that isn't the chat's folder alone. */
  countsFor?: string
  /** Files of the folder or its project that change what the agent does. */
  found: { file: string; what: string }[]
  /** How many more there are that the worker did not list. */
  more: number
}

type Row = Record<string, unknown>
const isRow = (value: unknown): value is Row => typeof value === 'object' && value !== null && !Array.isArray(value)
const textOf = (value: unknown) => (typeof value === 'string' ? value.trim() : '')
const rowsOf = (value: unknown): Row[] => (Array.isArray(value) ? value.filter(isRow) : [])

function countsForOf(trust: Row): string | undefined {
  const scope = trust.counts_for
  if (!isRow(scope)) return undefined
  const note = textOf(scope.note)
  const name = textOf(scope.display) || textOf(scope.path)
  if (!name || scope.path === trust.path) return note || undefined
  const said =
    scope.kind === 'git_project'
      ? `Trusting counts for the whole project: ${name}`
      : scope.kind === 'main_project'
        ? `Trusting counts for the project this worktree belongs to: ${name}`
        : `Trusting counts for ${name}`
  return note ? `${said}. ${note}` : `${said}.`
}

export function trustView(trust: unknown): TrustView | null {
  if (!isRow(trust)) return null
  const marks = rowsOf(isRow(trust.risk) ? trust.risk.marks : undefined)
    .map((mark) => ({ danger: mark.tone === 'danger', text: textOf(mark.text) }))
    .filter(({ text }) => text !== '')
    .sort((a, b) => Number(b.danger) - Number(a.danger))
  const found = rowsOf(trust.found)
    .map(({ file, what }) => ({ file: textOf(file), what: textOf(what) }))
    .filter(({ file }) => file !== '')
  const missing = trust.found_more
  const more = typeof missing === 'number' && missing > 0 ? Math.floor(missing) : 0
  const countsFor = countsForOf(trust)
  if (marks.length === 0 && found.length === 0 && more === 0 && !countsFor) return null
  return { marks, countsFor, found, more }
}
