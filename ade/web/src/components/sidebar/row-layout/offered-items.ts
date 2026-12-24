import {
  DEFAULT_SIDEBAR_ROW_LAYOUT,
  findSidebarRowToken,
  isDefaultSidebarRowLayout,
  moveSidebarRowToken,
  SIDEBAR_ROW_LINES,
  type SidebarRowItemId,
  type SidebarRowLayout,
  type SidebarRowLine,
  type SidebarRowToken,
} from '@/lib/sidebar-row-layout'

/**
 * Items a layout can name and the list has nothing to show for yet. It knows a
 * chat's folder, and would have to ask git about each one for its branch; the
 * badges of linked pull requests and issues come with the list's own.
 */
const NOT_OFFERED: ReadonlySet<SidebarRowItemId> = new Set([
  'environment',
  'branch',
  'terminals',
  'pullRequest',
  'issues',
])

const isOffered = (token: SidebarRowToken) => !NOT_OFFERED.has(token.id)

/** The layout as the editor shows it: without the items that are not offered. */
export function offeredSidebarRowLayout(
  layout: SidebarRowLayout,
): SidebarRowLayout {
  return {
    top: layout.top.filter(isOffered),
    middle: layout.middle.filter(isOffered),
    bottom: layout.bottom.filter(isOffered),
    hidden: layout.hidden.filter(isOffered),
    keepLines: layout.keepLines,
  }
}

/**
 * `moveSidebarRowToken` with `index` counted as the editor shows the line.
 * The items it does not offer stay in the layout, where they were.
 */
export function moveOfferedSidebarRowToken(
  layout: SidebarRowLayout,
  key: string,
  line: SidebarRowLine,
  index: number,
): SidebarRowLayout {
  const rest = layout[line].filter((token) => token.key !== key)
  const next = rest.filter(isOffered)[Math.max(0, index)]
  return moveSidebarRowToken(
    layout,
    key,
    line,
    next ? rest.indexOf(next) : rest.length,
  )
}

/**
 * The default itself for a layout that shows as the default. Moving an item
 * away and back can leave it on the other side of one that is not offered,
 * which nobody could see or put right.
 */
export function settledSidebarRowLayout(
  layout: SidebarRowLayout,
): SidebarRowLayout {
  if (!isDefaultSidebarRowLayout(layout)) {
    const standard = DEFAULT_SIDEBAR_ROW_LAYOUT
    const same = (a: SidebarRowToken, b: SidebarRowToken | undefined) =>
      a.id === b?.id && a.form === b.form
    const shown = offeredSidebarRowLayout(layout)
    const standardShown = offeredSidebarRowLayout(standard)
    const looksDefault =
      shown.keepLines.length === standardShown.keepLines.length &&
      SIDEBAR_ROW_LINES.every(
        (line) =>
          shown[line].length === standardShown[line].length &&
          shown[line].every((token, i) => same(token, standardShown[line][i])),
      ) &&
      [...NOT_OFFERED].every((id) => {
        const own = findSidebarRowToken(layout, id)
        const theirs = findSidebarRowToken(standard, id)
        return (
          own?.line === theirs?.line && own?.token.form === theirs?.token.form
        )
      })
    if (!looksDefault) return layout
  }
  return DEFAULT_SIDEBAR_ROW_LAYOUT
}
