/**
 * Where the person put their chats, as the engine keeps it (`session::snooze`):
 * what this client knows of it, the reads that find what stands past the end of
 * the list, and the calls. The conversations carry it as fields
 * (`Conversation.snoozed`), so an event from any device shows at once.
 */
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
} from 'react'
import { useKnownChatCapabilities } from '@/lib/chat-capabilities'
import { type ChatSnooze, snoozeHolds, snoozeIn } from '@/lib/chat-snooze'
import { joinedCopies } from '@/lib/joined-copies'
import {
  createSessionMarks,
  type MarkResult,
  type SessionMarks,
} from '@/lib/session-marks'
import {
  getSession,
  listSnoozedSessions,
  type PlacedSessions,
  snoozeSession,
  unsnoozeSession,
} from '@/lib/sessions/api'
import type { MetaUpdatedEvent, SessionMeta } from '@/lib/sessions/types'
import type { Conversation } from '@/types/chat'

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

const snoozeMarks = () =>
  createSessionMarks<ChatSnooze>({
    of: snoozeIn,
    same: (a, b) => a.at === b.at && a.until === b.until,
  })

/**
 * What the conversation store tells: every read of sessions, every event. One
 * object for the store's life, so it can be used above the hook below.
 */
export function createChatPlaces() {
  const snoozes = snoozeMarks()
  return {
    snoozes,
    /** A read of sessions begins; what comes back is told with their records. */
    beginRead() {
      const began = snoozes.begin()
      return (metas: readonly SessionMeta[]) => snoozes.read(metas, began)
    },
    /** `false`: the session has to be read, events of one moment disagree. */
    heard: ({ session_id, metadata, timestamp }: MetaUpdatedEvent) =>
      snoozes.heard(session_id, metadata, timestamp),
    forget(id: string) {
      snoozes.forget(id)
    },
  }
}

const RETRY_MS = 2_000
const RETRY_AT_MOST_MS = 60_000

/**
 * Reads every session of one kind each time the list was read from its top.
 * What this tab held for one and the read leaves out is asked about by itself:
 * another device changed it while this one was not listening.
 */
function usePlacedSessions<Mark>({
  enabled,
  listReads,
  list,
  marks,
  holds,
  beginRead,
  readAgain,
}: {
  enabled: boolean
  listReads: number
  list: () => Promise<PlacedSessions>
  marks: SessionMarks<Mark>
  /** Whether the read should have had this one. */
  holds: (id: string, mark: Mark) => boolean
  beginRead: () => (metas: readonly SessionMeta[]) => void
  readAgain: (id: string) => void
}) {
  const latest = useRef({ list, holds, beginRead, readAgain })
  useEffect(() => {
    latest.current = { list, holds, beginRead, readAgain }
  })
  useEffect(() => {
    if (!enabled || listReads === 0) return
    let over = false
    let retry: ReturnType<typeof setTimeout> | undefined
    const read = (delay: number) => {
      const add = latest.current.beginRead()
      const began = marks.begin()
      latest.current.list().then(
        ({ sessions, complete }) => {
          if (over) return
          add(sessions)
          if (!complete) return
          const found = new Set(sessions.map((meta) => meta.session_id))
          for (const id of marks.marked()) {
            const mark = marks.known(id)
            if (found.has(id) || marks.newsSince(id, began)) continue
            if (mark !== undefined && latest.current.holds(id, mark))
              latest.current.readAgain(id)
          }
        },
        // The list itself still has the newest of them.
        () => {
          if (over) return
          retry = setTimeout(
            () => read(Math.min(delay * 2, RETRY_AT_MOST_MS)),
            delay,
          )
        },
      )
    }
    read(RETRY_MS)
    return () => {
      over = true
      clearTimeout(retry)
    }
  }, [enabled, listReads, marks])
}

const withSnooze = joinedCopies<ChatSnooze | undefined>((c, snoozed) => ({
  ...c,
  snoozed,
}))

export function useChatPlacement({
  places: { snoozes },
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
  const available = useKnownChatCapabilities().snooze && enabled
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

  /** The same list and rows, each chat with its place where it has one. */
  const placed = useCallback(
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
  const snoozing = useMemo<ChatSnoozing>(
    () => ({ available, set }),
    [available, set],
  )
  return { snoozing, placed }
}

/** One for as long as the store lives. */
export function useChatPlaces() {
  const [places] = useState(createChatPlaces)
  return places
}
