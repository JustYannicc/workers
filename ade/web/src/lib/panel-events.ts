/**
 * Panels a function opened or closed for a chat, as a short list in the stored
 * layout. The stored layout is one window's, but such a panel belongs to its
 * chat, which another window may show. So the window that takes the change over
 * notes it here, and every other one applies what is new to it when it is used.
 */

import {
  type ChatPanels,
  chatHasScreen,
  parseChatPanels,
  withPanelOpened,
  withPanelsOf,
} from '@/lib/chat-panels'
import {
  isValidScreen,
  newPaneId,
  type OpenDirection,
  type TabScreen,
} from '@/lib/workspace-tabs'
import type { WorkspaceLayoutValue } from './workspace-layout'

const EVENTS_KEY = 'panelEvents'
const MAX_EVENTS = 100

export interface PanelEvent {
  /** Counts up; a window remembers the last one it applied. */
  seq: number
  chatId: string
  screen: TabScreen
  /** Which side of its chat it was opened on; absent: it was closed. */
  side?: OpenDirection
}

export function panelEvents(layout: WorkspaceLayoutValue): PanelEvent[] {
  const raw = layout[EVENTS_KEY]
  if (!Array.isArray(raw)) return []
  return raw.filter(
    (event) =>
      Number.isInteger(event?.seq) &&
      typeof event.chatId === 'string' &&
      isValidScreen(event.screen),
  )
}

export const lastSeq = (events: readonly PanelEvent[]): number =>
  events.at(-1)?.seq ?? 0

/** Every screen of a chat's panels, with the side it is on. */
function screensOf(all: ChatPanels, chatId: string) {
  return new Map(
    (all[chatId]?.panels ?? []).flatMap((panel) =>
      [panel.screen, ...(panel.tabs ?? []).map((entry) => entry.screen)].map(
        (screen) => [screen, panel.side] as const,
      ),
    ),
  )
}

/** What was opened and closed between two states of the chats' panels. */
export function panelChanges(
  before: ChatPanels,
  after: ChatPanels,
): Omit<PanelEvent, 'seq'>[] {
  return [...new Set([...Object.keys(before), ...Object.keys(after)])].flatMap(
    (chatId) => {
      const was = screensOf(before, chatId)
      const is = screensOf(after, chatId)
      return [
        ...[...was.keys()]
          .filter((screen) => !is.has(screen))
          .map((screen) => ({ chatId, screen })),
        ...[...is]
          .filter(([screen]) => !was.has(screen))
          .map(([screen, side]) => ({ chatId, screen, side })),
      ]
    },
  )
}

/** The list with `changes` at its end, for the next stored layout. */
export function withPanelEvents(
  layout: WorkspaceLayoutValue,
  events: readonly PanelEvent[],
  changes: readonly Omit<PanelEvent, 'seq'>[],
): WorkspaceLayoutValue {
  if (events.length === 0 && changes.length === 0) return layout
  const next = lastSeq(events) + 1
  const all = [
    ...events,
    ...changes.map((change, index) => ({ ...change, seq: next + index })),
  ]
  return { ...layout, [EVENTS_KEY]: all.slice(-MAX_EVENTS) }
}

export function withoutPanelEvents(
  layout: WorkspaceLayoutValue,
): WorkspaceLayoutValue {
  const { [EVENTS_KEY]: _events, ...rest } = layout
  return rest
}

/** `own` with the panels functions opened and closed for its chats. */
export function withChangesApplied(
  own: WorkspaceLayoutValue,
  changes: readonly Omit<PanelEvent, 'seq'>[],
): WorkspaceLayoutValue {
  const before = parseChatPanels(own)
  const after = changes.reduce((all, { chatId, screen, side }) => {
    if (side)
      return chatHasScreen(all, chatId, screen)
        ? all
        : withPanelOpened(all, chatId, screen, newPaneId(), side)
    return withoutScreen(all, chatId, screen)
  }, before)
  return after === before ? own : { ...own, chatPanels: after }
}

function withoutScreen(all: ChatPanels, chatId: string, screen: TabScreen) {
  const panels = (all[chatId]?.panels ?? []).flatMap((panel) => {
    const { tabs, ...rest } = panel
    const left = (tabs ?? []).filter((entry) => entry.screen !== screen)
    if (panel.screen !== screen)
      return [{ ...rest, ...(left.length > 1 ? { tabs: left } : {}) }]
    const [front] = left
    if (!front) return []
    return [
      {
        ...rest,
        id: front.id,
        screen: front.screen,
        ...(left.length > 1 ? { tabs: left } : {}),
      },
    ]
  })
  return withPanelsOf(all, chatId, panels)
}
