/**
 * Where the person put their chats, as the engine keeps it (`session::snooze`,
 * `session::groups`): what this client knows of it, the reads that find what
 * stands past the end of the list, and the calls. The conversations carry it as
 * fields (`snoozed`, `chatGroup`), so an event from any device shows at once.
 */
import { useCallback, useMemo, useState, useSyncExternalStore } from 'react'
import { createBurst } from '@/lib/burst'
import { useKnownChatCapabilities } from '@/lib/chat-capabilities'
import { type ChatSnooze, snoozeHolds, snoozeIn } from '@/lib/chat-snooze'
import { joinedCopies } from '@/lib/joined-copies'
import { createSessionMarks, type MarkResult } from '@/lib/session-marks'
import {
  getSession,
  listSnoozedSessions,
  snoozeSession,
  unsnoozeSession,
} from '@/lib/sessions/api'
import type { MetaUpdatedEvent, SessionMeta } from '@/lib/sessions/types'
import type { Conversation } from '@/types/chat'
import { groupMarks, useChatGrouping } from './use-chat-grouping'
import { usePlacedSessions } from './use-placed-sessions'

type Burst = ReturnType<typeof createBurst>

/** Asleep until then, for good (`{}`), or awake (`null`). */
export type SnoozeWish = { until?: number } | null

export interface ChatSnoozing {
  /** The engine keeps snoozes. */
  available: boolean
  /** Put a main chat to sleep or wake it: shown at once, and taken back with
   *  the reason in `error` when the engine refuses. */
  set: (id: string, to: SnoozeWish) => Promise<MarkResult>
}

/** An engine that keeps none. */
export const NO_SNOOZING: ChatSnoozing = {
  available: false,
  set: async () => ({}),
}

const snoozeMarks = (soon: Burst) =>
  createSessionMarks<ChatSnooze>({
    soon,
    of: snoozeIn,
    same: (a, b) => a.at === b.at && a.until === b.until,
  })

/**
 * What the conversation store tells: every read of sessions, every event. One
 * object for the store's life, so it can be used above the hook below.
 */
export function createChatPlaces() {
  const soon = createBurst()
  const snoozes = snoozeMarks(soon)
  const groups = groupMarks(soon)
  return {
    /** Do it together with what the last events changed. */
    soon,
    snoozes,
    groups,
    /** A read of sessions begins; what comes back is told with their records. */
    beginRead() {
      const began = [snoozes.begin(), groups.begin()]
      return (metas: readonly SessionMeta[]) => {
        snoozes.read(metas, began[0])
        groups.read(metas, began[1])
      }
    },
    /** `false`: the session has to be read, events of one moment disagree. */
    heard({ session_id, metadata, timestamp }: MetaUpdatedEvent): boolean {
      const snooze = snoozes.heard(session_id, metadata, timestamp)
      return groups.heard(session_id, metadata, timestamp) && snooze
    },
    forget(id: string) {
      snoozes.forget(id)
      groups.forget(id)
    },
  }
}

const withSnooze = joinedCopies<ChatSnooze | undefined>((c, snoozed) => ({
  ...c,
  snoozed,
}))

export function useChatPlacement({
  places: { snoozes, groups },
  enabled,
  listReads,
  isArchived,
  beginRead,
  readAgain,
}: {
  places: ReturnType<typeof createChatPlaces>
  /** There is an engine behind the list. */
  enabled: boolean
  /** How often the list was read from its top. */
  listReads: number
  isArchived: (id: string) => boolean
  beginRead: () => (metas: readonly SessionMeta[]) => void
  readAgain: (id: string) => void
}) {
  // A harness without the Needs-you list wakes no chat that asks something.
  const { snooze, needsYou } = useKnownChatCapabilities()
  const available = snooze && needsYou && enabled
  const version = useSyncExternalStore(snoozes.subscribe, snoozes.getSnapshot)
  usePlacedSessions({
    enabled: available,
    listReads,
    list: listSnoozedSessions,
    marks: snoozes,
    holds: (id, snooze) => snoozeHolds(snooze, Date.now()) && !isArchived(id),
    beginRead,
    readAgain,
  })

  const set = useCallback(
    (id: string, to: SnoozeWish): Promise<MarkResult> => {
      const look = async () => {
        const began = snoozes.begin()
        const meta = await getSession(id)
        if (!meta) throw new Error('the chat is gone')
        snoozes.read([meta], began)
      }
      return snoozes.ask(
        id,
        new Map([[id, to ? { at: Date.now(), ...to } : undefined]]),
        async (began) => {
          const meta = to
            ? await snoozeSession(id, to.until)
            : await unsnoozeSession(id)
          const written = snoozeIn(meta.metadata)
          // The engine dates a snooze as its event is dated.
          if (to && written) snoozes.heard(id, meta.metadata, written.at)
          else snoozes.read([meta], began)
        },
        look,
        () => {
          const now = snoozes.known(id)
          return to
            ? now !== undefined && now.until === to.until
            : now === undefined
        },
      )
    },
    [snoozes],
  )

  const { grouping, grouped } = useChatGrouping({
    groups,
    enabled,
    listReads,
    isArchived,
    beginRead,
    readAgain,
  })

  /** The same list and rows, each chat with its place where it has one. */
  const slept = useCallback(
    (list: Conversation[]): Conversation[] => {
      void version
      if (!available) return list
      let changed = false
      const next = list.map((c) => {
        const snoozed = snoozes.get(c.id)
        if (snoozed === undefined && c.snoozed === undefined) return c
        changed = true
        return withSnooze(c, snoozed)
      })
      return changed ? next : list
    },
    [available, snoozes, version],
  )
  const placed = useCallback(
    (list: Conversation[]) => grouped(slept(list)),
    [grouped, slept],
  )
  const snoozing = useMemo<ChatSnoozing>(
    () => ({ available, set }),
    [available, set],
  )
  return { snoozing, grouping, placed }
}

/** One for as long as the store lives. */
export function useChatPlaces() {
  const [places] = useState(createChatPlaces)
  return places
}
