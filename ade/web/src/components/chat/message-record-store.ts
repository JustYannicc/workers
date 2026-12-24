import type { Attachment } from '@/types/chat'
import {
  changeMessages,
  type MessageChange,
  type MessageRecord,
  type MessageStep,
  type SentState,
} from './message-record'

/**
 * The message records of each chat in this tab: one list per chat, however
 * many views of it are open, and kept over a reload of the page in the tab's
 * own storage. What was on its way when the page went is `unsure` afterwards.
 */
export interface MessageRecords {
  get(): readonly MessageRecord[]
  change(change: MessageChange): MessageStep
  /** For `useSyncExternalStore`. */
  subscribe(listener: () => void): () => void
}

const PREFIX = 'iii.chat.messages.'
const chats = new Map<string, MessageRecords>()

export function messageRecordsOf(conversationId: string): MessageRecords {
  const known = chats.get(conversationId)
  if (known) return known
  const listeners = new Set<() => void>()
  let records: readonly MessageRecord[] = load(conversationId)
  const store: MessageRecords = {
    get: () => records,
    change(change) {
      const step = changeMessages(records, change)
      if (step.records === records) return step
      records = step.records
      save(conversationId, records)
      for (const listener of [...listeners]) listener()
      return step
    },
    subscribe(listener) {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
  }
  chats.set(conversationId, store)
  return store
}

/** As if the page had been loaded anew. */
export function forgetMessageRecordsForTests(): void {
  chats.clear()
}

type StoredFile = Pick<Attachment, 'id' | 'name' | 'size' | 'type'> &
  Partial<Pick<Attachment, 'attachmentId' | 'offset'>>
type Stored = Omit<MessageRecord, 'attachments'> & { files: StoredFile[] }

const STATES: readonly SentState[] = [
  'out',
  'unsure',
  'refused',
  'received',
  'in-chat',
  'withdrawn',
]

function save(id: string, records: readonly MessageRecord[]): void {
  try {
    const key = PREFIX + id
    if (records.length === 0) window.sessionStorage.removeItem(key)
    else window.sessionStorage.setItem(key, JSON.stringify(toStored(records)))
  } catch {
    // Blocked or full: they live on in memory.
  }
}

function load(id: string): MessageRecord[] {
  try {
    const raw = window.sessionStorage.getItem(PREFIX + id)
    return raw ? fromStored(JSON.parse(raw)) : []
  } catch {
    return []
  }
}

function toStored(records: readonly MessageRecord[]): Stored[] {
  return records.map(({ attachments, ...record }) => ({
    ...record,
    // Not the bytes: a file comes back from the store by its server id.
    files: attachments.map((a) => ({
      id: a.id,
      name: a.name,
      size: a.size,
      type: a.type,
      attachmentId: a.attachmentId,
      offset: a.offset,
    })),
  }))
}

function fromStored(raw: unknown): MessageRecord[] {
  if (!Array.isArray(raw)) return []
  return raw.filter(isStored).map(({ files, draftBehind, ...record }) => {
    const lostFiles = [
      ...(record.lostFiles ?? []),
      ...files.filter((file) => !file.attachmentId).map((file) => file.name),
    ]
    // The composer shows the draft from before: words that came back may be
    // missing from it, and words that were sent may still be in it.
    const doubtful =
      !record.sentWith && (draftBehind || record.copy === 'check')
    return {
      ...record,
      ...(doubtful && { copy: 'check' as const }),
      state: record.state === 'out' || doubtful ? 'unsure' : record.state,
      attachments: files.filter((file) => file.attachmentId),
      ...(lostFiles.length > 0 ? { lostFiles } : {}),
    }
  })
}

function isStored(value: unknown): value is Stored {
  if (typeof value !== 'object' || value === null) return false
  const { id, text, state, files } = value as Partial<Stored>
  return (
    typeof id === 'string' &&
    typeof text === 'string' &&
    STATES.includes(state as SentState) &&
    Array.isArray(files) &&
    files.every(
      (file) =>
        typeof file?.id === 'string' &&
        typeof file.name === 'string' &&
        typeof file.type === 'string' &&
        typeof file.size === 'number',
    )
  )
}
