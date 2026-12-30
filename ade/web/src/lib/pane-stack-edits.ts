import { type PaneStack, paneColumns, readStacks } from './pane-stacks'
import {
  tabPaneIds,
  tabSizes,
  type WorkspaceTab,
  withPaneMoved,
} from './workspace-tabs'

export type RowSide = 'above' | 'below'

export function withStacks(
  tab: WorkspaceTab,
  stacks: PaneStack[],
): WorkspaceTab {
  const kept = stacks.filter((stack) => stack.length > 1)
  if (kept.length) return { ...tab, paneStacks: kept }
  const { paneStacks: _old, ...rest } = tab
  return rest
}

function contains(stack: PaneStack, id: string) {
  return stack.some((row) => row.paneId === id)
}

/** Move an existing row within the same stack. A change of order here
 * changes neither the flat widths nor which chat owns each page. */
export function reorderRow(
  tab: WorkspaceTab,
  from: string,
  target: string,
  side: RowSide,
): WorkspaceTab | null {
  const stacks = readStacks(tab)
  const group = stacks.find(
    (stack) => contains(stack, from) && contains(stack, target),
  )
  if (!group) return null
  if (from === target) return tab
  const row = group.find((member) => member.paneId === from)
  if (!row) return tab
  const rest = group.filter((member) => member !== row)
  const at = rest.findIndex((member) => member.paneId === target)
  rest.splice(at + (side === 'below' ? 1 : 0), 0, row)
  if (rest.every((member, i) => member === group[i])) return tab
  return withStacks(
    tab,
    stacks.map((stack) => (stack === group ? rest : stack)),
  )
}

/** The flat split has already shared the target's width. Divide just
 * that row's weight, retaining even the rows a hidden chat will bring back. */
export function stackBeside(
  tab: WorkspaceTab,
  id: string,
  target: string,
  side: RowSide,
): WorkspaceTab {
  const stacks = readStacks(tab)
  const group = stacks.find((stack) => contains(stack, target)) ?? [
    { paneId: target, weight: 1 },
  ]
  const rows = group.flatMap((row) => {
    if (row.paneId !== target) return [row]
    const half = row.weight / 2
    const pair = [
      { ...row, weight: half },
      { paneId: id, weight: half },
    ]
    return side === 'below' ? pair : pair.reverse()
  })
  return withStacks(tab, [...stacks.filter((stack) => stack !== group), rows])
}

/** A removed row gives its flat share back to the surviving members.
 * If no sibling is on screen the usual whole-column normalization applies. */
export function removeStackRow(tab: WorkspaceTab, index: number): WorkspaceTab {
  if (!tab.paneStacks) return tab
  const id = tabPaneIds(tab)[index]
  const stacks = readStacks(tab)
  if (!stacks.some((stack) => contains(stack, id))) return tab
  const sizes = tabSizes(tab)
  const column = paneColumns(tab, sizes).find((c) =>
    c.rows.some((row) => row.index === index),
  )
  const others = column?.rows.filter((row) => row.index !== index) ?? []
  const sum = others.reduce((n, row) => n + sizes[row.index], 0)
  if (column && sum > 0) {
    for (const row of others) sizes[row.index] *= column.width / sum
  }
  return withStacks(
    { ...tab, sizes },
    stacks.map((stack) => stack.filter((row) => row.paneId !== id)),
  )
}

/** A worker or earlier client can close a pane without knowing about
 * stacks. Only the backing document can distinguish closed from hidden. */
export function pruneStacks(
  tab: WorkspaceTab,
  chatFrames: ReadonlySet<string>,
): WorkspaceTab {
  if (!tab.paneStacks) return tab
  const live = new Set(tabPaneIds(tab))
  const stacks = readStacks(tab)
  const keep = (id: string) => live.has(id) || chatFrames.has(id)
  if (stacks.every((stack) => stack.every((row) => keep(row.paneId))))
    return tab
  return withStacks(
    tab,
    stacks.map((stack) => stack.filter((row) => keep(row.paneId))),
  )
}

/** Grip arrows and whole-frame drags use the visible order. A move
 * inside a stack changes row order. Leaving it produces a single column. */
export function moveStackFrame(
  tab: WorkspaceTab,
  from: string,
  target: string,
): WorkspaceTab {
  if (!tab.paneStacks) return withPaneMoved(tab, from, target)
  const columns = paneColumns(tab)
  const origin = columns.findIndex((c) => c.rows.some((r) => r.paneId === from))
  const to = columns.findIndex((c) => c.rows.some((r) => r.paneId === target))
  if (origin < 0 || to < 0 || from === target) return tab
  const rows = columns[to].rows
  if (origin === to) {
    const order = rows.map((row) => row.paneId)
    return (
      reorderRow(
        tab,
        from,
        target,
        order.indexOf(from) < order.indexOf(target) ? 'below' : 'above',
      ) ?? tab
    )
  }
  const ids = tabPaneIds(tab)
  const anchor = Math.min(...rows.map((row) => row.index))
  const without = withStacks(
    tab,
    readStacks(tab).map((stack) => stack.filter((row) => row.paneId !== from)),
  )
  const index = ids.indexOf(from)
  // Insert at the near boundary first and compensate for source removal.
  const gap = anchor + (origin < to ? 1 : 0)
  return withPaneMoved(without, from, ids[gap - (index < gap ? 1 : 0)])
}
