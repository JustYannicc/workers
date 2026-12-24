/**
 * Where each chat of the list stands: what the person put aside comes out of
 * the grouping they chose, and stands in sections of its own below it.
 *
 * The first that fits wins: archived, snoozed, then today's grouping with its
 * pins (`conversation-groups`).
 */
import type { ChatProject } from './backend/projects'
import type { ChatListArrangement } from './chat-list-arrangement'
import type { ChatSnooze } from './chat-snooze'
import {
  ARCHIVED_GROUP_KEY,
  type ConversationGroup,
  type ConversationGrouping,
  groupConversationRoots,
  isFiledAway,
} from './conversation-groups'
import {
  type ConvNode,
  flattenConversationTree,
  isInactiveToggle,
  type TreeRow,
} from './conversation-tree'

export const SNOOZED_GROUP_KEY = 'snoozed'

/** Sections that stand aside start folded; the rest starts open. */
export function startsFolded(
  group: Pick<ConversationGroup, 'archived' | 'shelf'>,
): boolean {
  return group.archived === true || group.shelf !== undefined
}

/** What a folded section still shows: the open chat, under its main one. */
export function openRows(
  roots: readonly ConvNode[],
  openId: string | null,
): TreeRow[] {
  if (openId === null) return []
  const holds = (node: ConvNode): boolean =>
    node.conversation.id === openId || node.children.some(holds)
  const root = roots.find(holds)
  return root
    ? flattenConversationTree([root], new Set(), new Set(), openId).filter(
        (row) =>
          !isInactiveToggle(row) &&
          (row.depth === 0 || row.conversation.id === openId),
      )
    : []
}

export interface ListPlaces {
  /** The snooze of each main row that is asleep, or whose main chat is. */
  asleep: ReadonlyMap<string, ChatSnooze>
}

export const NO_PLACES: ListPlaces = { asleep: new Map() }

/** The first to wake first, those without a time last, then the newest. */
function byWakeTime(asleep: ListPlaces['asleep']) {
  const until = (node: ConvNode) =>
    asleep.get(node.conversation.id)?.until ?? Number.MAX_SAFE_INTEGER
  return (a: ConvNode, b: ConvNode) =>
    until(a) - until(b) || b.conversation.updatedAt - a.conversation.updatedAt
}

export function listSections(
  roots: ConvNode[],
  grouping: ConversationGrouping,
  now: number,
  pinned: ReadonlySet<string>,
  chatProjects: readonly ChatProject[] | undefined,
  arrangement: ChatListArrangement,
  { asleep }: ListPlaces = NO_PLACES,
): ConversationGroup[] {
  const filedAway = isFiledAway(arrangement, chatProjects)
  const snoozed: ConvNode[] = []
  const rest: ConvNode[] = []
  for (const node of roots)
    (asleep.has(node.conversation.id) && !filedAway(node)
      ? snoozed
      : rest
    ).push(node)
  const sections = groupConversationRoots(
    rest,
    grouping,
    now,
    pinned,
    chatProjects,
    arrangement,
  )
  const shelves: ConversationGroup[] =
    snoozed.length > 0
      ? [
          {
            key: SNOOZED_GROUP_KEY,
            label: 'Snoozed',
            roots: snoozed.sort(byWakeTime(asleep)),
            shelf: 'snoozed',
          },
        ]
      : []
  if (shelves.length === 0) return sections
  const end = sections.findIndex((group) => group.key === ARCHIVED_GROUP_KEY)
  const at = end === -1 ? sections.length : end
  return [...sections.slice(0, at), ...shelves, ...sections.slice(at)]
}
