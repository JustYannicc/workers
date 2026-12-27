/**
 * What functions opened and closed for a chat, as the ADE worker notes it in the
 * stored layout (`note`, `ade/src/functions/chat_panels.rs`). That layout is one
 * window's, but such a panel belongs to its chat, which another window may show.
 * So every window applies the calls it has not seen when it is used next.
 */

import {
  type ChatPanels,
  chatHasScreen,
  parseChatPanels,
  withPanelOpened,
  withPanelsOf,
} from '@/lib/chat-panels'
import { findPaneTab } from '@/lib/pane-tabs'
import {
  isValidScreen,
  newPaneId,
  type OpenDirection,
  parseWorkspaceTabs,
  type TabScreen,
} from '@/lib/workspace-tabs'
import type { WorkspaceLayoutValue } from './workspace-layout'

export const EVENTS_KEY = 'panelEvents'

export interface PanelEvent {
  /** Counts up within one list. */
  seq: number
  /** Absent: every chat's. */
  chatId?: string
  screen: TabScreen
  /** Which side of its chat it was opened on; absent: it was closed. */
  side?: OpenDirection
  /** Share of the tab's width that was asked for. */
  size?: number
}

/** The last call a window has applied, and in which list: one that was started
    again counts from the beginning. */
export interface SeenEvents {
  list: string
  seq: number
}

function listOf(layout: WorkspaceLayoutValue) {
  const raw = layout[EVENTS_KEY] as { id?: unknown; events?: unknown } | null
  if (typeof raw?.id !== 'string' || !Array.isArray(raw.events)) return null
  const events = (raw.events as PanelEvent[]).filter(
    (event) => Number.isInteger(event?.seq) && isValidScreen(event.screen),
  )
  return { id: raw.id, events }
}

export function seenAll(layout: WorkspaceLayoutValue): SeenEvents | undefined {
  const list = listOf(layout)
  return list ? { list: list.id, seq: list.events.at(-1)?.seq ?? 0 } : undefined
}

/** `own` with the calls in `stored` that come after `seen`. */
export function withNewEvents(
  own: WorkspaceLayoutValue,
  stored: WorkspaceLayoutValue,
  seen: SeenEvents | undefined,
): WorkspaceLayoutValue {
  const list = listOf(stored)
  if (!list) return own
  const from = seen?.list === list.id ? seen.seq : 0
  const tabs = parseWorkspaceTabs(own)
  const before = parseChatPanels(own)
  const after = list.events
    .filter((event) => event.seq > from)
    .reduce((all, { chatId, screen, side, size }) => {
      const chats = chatId === undefined ? Object.keys(all) : [chatId]
      if (!side)
        return chats.reduce((next, id) => withoutScreen(next, id, screen), all)
      // Beside every chat already, or this one's.
      const shared = tabs.some((tab) => findPaneTab(tab, screen) !== null)
      if (shared || chatId === undefined || chatHasScreen(all, chatId, screen))
        return all
      const id = newPaneId()
      return withSize(withPanelOpened(all, chatId, screen, id, side), id, size)
    }, before)
  return after === before ? own : { ...own, chatPanels: after }
}

/** A panel that is new gets the width that was asked for. */
function withSize(all: ChatPanels, id: string, size: number | undefined) {
  if (typeof size !== 'number' || !(size > 0 && size < 1)) return all
  return Object.fromEntries(
    Object.entries(all).map(([chatId, set]) => [
      chatId,
      {
        ...set,
        panels: set.panels.map((panel) =>
          panel.id === id ? { ...panel, size } : panel,
        ),
      },
    ]),
  )
}

/** Close `screen` in a chat's panels, as the ADE worker's `close` does: the pane
    keeps its id, and its last tab comes to the front. */
function withoutScreen(all: ChatPanels, chatId: string, screen: TabScreen) {
  const panels = (all[chatId]?.panels ?? []).flatMap((panel) => {
    const { tabs, ...rest } = panel
    const list = tabs ?? [{ id: panel.id, screen: panel.screen }]
    const left = list.filter((entry) => entry.screen !== screen)
    if (left.length === list.length) return [panel]
    const last = left.at(-1)
    if (!last) return []
    // One tab is remembered when it isn't the pane's first: its page keeps
    // what it has open under that tab's id.
    const kept = left.length > 1 || left[0].id !== panel.id
    return [
      {
        ...rest,
        screen: panel.screen === screen ? last.screen : panel.screen,
        ...(kept ? { tabs: left } : {}),
      },
    ]
  })
  return withPanelsOf(all, chatId, panels)
}
