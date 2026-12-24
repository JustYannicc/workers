/**
 * The archive the engine keeps (`session::archive`): what is in it, a page at a
 * time, and moving chats in and out. The records are the conversation store's
 * own, so an event about one from anywhere shows here at once.
 */
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { type ArchiveResult, createArchiveCalls } from '@/lib/archive-calls'
import {
  getChatCapabilities,
  refreshChatCapabilities,
  useKnownChatCapabilities,
} from '@/lib/chat-capabilities'
import {
  getSession,
  listArchivedSessions,
  setSessionArchived,
} from '@/lib/sessions/api'
import type { SessionMeta } from '@/lib/sessions/types'
import type { Conversation } from '@/types/chat'

export interface ArchivedConversations {
  /** The engine keeps an archive. Without one, chats are filed per browser. */
  available: boolean
  /** The archived chats read so far, the one archived last first. */
  chats: Conversation[]
  hasMore: boolean
  loading: boolean
  /** The last page could not be read; `load` asks for it again. */
  failed: boolean
  /** Read the next page. Does nothing while one is on its way. */
  load: () => void
  /** Archive a chat, or bring it back; `null` where the engine keeps no archive. */
  set: (id: string, archived: boolean) => Promise<ArchiveResult | null>
}

interface ArchiveHost {
  enabled: boolean
  conversations: readonly Conversation[]
  /** How often the list was read from its top: the archive follows it. */
  listReads: number
  /** Moves with every change to what is archived. */
  version: number
  isArchived: (id: string) => boolean
  /** The newest word on a chat, over any read that began before it. */
  note: (id: string, archived: boolean) => void
  /** Begin to read a page of the archive; what comes back adds its chats. */
  beginRead: () => (metas: readonly SessionMeta[]) => void
  /** A chat came back: its sub-agents and side chats are read. */
  onUnarchived: (id: string) => void
  /** Read one chat again: nothing here says any more what became of it. */
  readAgain: (id: string) => void
}

const archivedAt = (metadata: Conversation['sessionMetadata']) =>
  typeof metadata?.archived_at === 'number' ? metadata.archived_at : undefined

type Page = Pick<ArchivedConversations, 'hasMore' | 'loading' | 'failed'>
const UNREAD: Page = { hasMore: false, loading: false, failed: false }

export function useArchivedConversations(host: ArchiveHost) {
  const { enabled, conversations, listReads, version, isArchived } = host
  const hostRef = useRef(host)
  hostRef.current = host
  const available = useKnownChatCapabilities().archive && enabled

  /** When this tab archived a chat, until its session says so. */
  const askedAt = useRef(new Map<string, number>())
  /** The chats the pages held, with the time each was archived. */
  const paged = useRef(new Map<string, number>())
  const cursor = useRef<string | null>(null)
  /** The read whose answer counts: a newer one from the top overtakes it. */
  const reading = useRef(0)
  const [page, setPage] = useState(UNREAD)

  const read = useCallback((from: string | null) => {
    const mine = ++reading.current
    const add = hostRef.current.beginRead()
    setPage((now) => ({ ...now, loading: true, failed: false }))
    listArchivedSessions(from ?? undefined).then(
      ({ sessions, end }) => {
        if (mine !== reading.current) return
        const before = from === null ? paged.current : undefined
        if (from === null) paged.current = new Map()
        for (const meta of sessions)
          paged.current.set(meta.session_id, archivedAt(meta.metadata) ?? 0)
        cursor.current = end
        add(sessions)
        setPage({ hasMore: end !== null, loading: false, failed: false })
        // One that should be on this page and isn't has left the archive.
        const oldest = Math.min(...paged.current.values())
        for (const [id, at] of before ?? [])
          if (!paged.current.has(id) && (end === null || at > oldest))
            hostRef.current.readAgain(id)
      },
      () => {
        if (mine !== reading.current) return
        setPage((now) => ({ ...now, loading: false, failed: true }))
      },
    )
  }, [])

  // An engine without the archive ignores the word and answers with all chats.
  useEffect(() => {
    if (available && listReads > 0) read(null)
  }, [available, listReads, read])

  const load = useCallback(() => {
    if (!page.loading) read(cursor.current)
  }, [page.loading, read])

  const [calls] = useState(() =>
    createArchiveCalls({
      write: setSessionArchived,
      read: async (id) => {
        const meta = await getSession(id)
        if (!meta) throw new Error('the chat is gone')
        return archivedAt(meta.metadata) !== undefined
      },
    }),
  )
  const set = useCallback(
    async (id: string, archived: boolean): Promise<ArchiveResult | null> => {
      const known = getChatCapabilities()
      const { archive } = known.loaded ? known : await refreshChatCapabilities()
      if (!archive || !hostRef.current.enabled) return null
      if (archived) askedAt.current.set(id, Date.now())
      hostRef.current.note(id, archived)
      const result = await calls.set(id, archived)
      hostRef.current.note(id, result.archived)
      if (!result.archived) {
        askedAt.current.delete(id)
        hostRef.current.onUnarchived(id)
      }
      return result
    },
    [calls],
  )

  // biome-ignore lint/correctness/useExhaustiveDependencies: `version` says that `isArchived` answers differently.
  const chats = useMemo(() => {
    const since = (c: Conversation) =>
      archivedAt(c.sessionMetadata) ??
      askedAt.current.get(c.id) ??
      paged.current.get(c.id) ??
      0
    return conversations
      .filter((c) => !c.draft && isArchived(c.id))
      .sort((a, b) => since(b) - since(a))
  }, [conversations, isArchived, version])

  const archived = useMemo<ArchivedConversations>(
    () => ({ available, chats, ...page, load, set }),
    [available, chats, page, load, set],
  )
  return { archived, wanted: calls.wanted }
}
