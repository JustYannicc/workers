import { withStacks } from './pane-stack-edits'
import { type PaneColumn, paneColumns, readStacks } from './pane-stacks'
import { minColumnFraction, type WorkspaceTab } from './workspace-tabs'

export interface RowResize {
  ids: string[]
  heights: number[]
}

export function resizeRows(
  column: PaneColumn,
  position: number,
  delta: number | 'reset',
  previous?: RowResize,
): RowResize {
  const ids = column.rows.map((row) => row.paneId)
  const heights = previous
    ? [...previous.heights]
    : column.rows.map((row) => row.height)
  if (delta === 'reset')
    return { ids, heights: heights.map(() => 1 / heights.length) }
  const above = heights[position - 1]
  const below = heights[position]
  const min = Math.min(minColumnFraction(heights.length), (above + below) / 4)
  const change = Math.max(min - above, Math.min(below - min, delta))
  heights[position - 1] += change
  heights[position] -= change
  return { ids, heights }
}

/** Rebase only if the same rows still share this divider. Preserve the
 * combined weight of the visible rows and every hidden member's weight. */
export function withRowHeights(
  tab: WorkspaceTab,
  change: RowResize,
): WorkspaceTab {
  const { ids, heights } = change
  const column = paneColumns(tab).find((c) => c.rows[0].paneId === ids[0])
  if (
    !column ||
    ids.length < 2 ||
    column.rows.length !== ids.length ||
    heights.length !== ids.length ||
    column.rows.some((r, i) => r.paneId !== ids[i]) ||
    heights.some((h) => !Number.isFinite(h) || h <= 0)
  )
    return tab
  const sum = column.rows.reduce((n, row) => n + row.weight, 0)
  const total = heights.reduce((a, b) => a + b, 0)
  const weights = new Map(ids.map((id, i) => [id, (heights[i] / total) * sum]))
  return withStacks(
    tab,
    readStacks(tab).map((stack) =>
      stack.map((row) => {
        const weight = weights.get(row.paneId)
        return weight === undefined ? row : { ...row, weight }
      }),
    ),
  )
}
