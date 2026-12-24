import { createContext } from 'react'
import { belongsToEntry } from '@/lib/sessions/entry-mapper'
import type { Conversation, Message } from '@/types/chat'

/** The copies of a chat and where it was itself copied from, by row. */
export interface ForkLinks {
  /** Forks at the reply with this entry id. Absent where a chat can't be. */
  fork?: (entryId: string) => Promise<void>
  /** The original, and the last copied row: the line stands under it. */
  original: {
    id: string
    under: string | null
    /** Both chats change the same files. */
    sameFolder: boolean
  } | null
  /** Under which rows copies of this chat were made, oldest first. */
  copies: ReadonlyMap<string, readonly string[]>
}

export const ForkContext = createContext<ForkLinks | null>(null)

type Fork = Pick<
  Conversation,
  | 'id'
  | 'forkedFrom'
  | 'forkPoint'
  | 'createdAt'
  | 'sessionMetadata'
  | 'workingDir'
>

/** A side chat is a copy too, with marks and a panel of its own. */
function isFork(chat: Fork): boolean {
  return Boolean(chat.forkedFrom) && !chat.sessionMetadata?.side_chat_of
}

/**
 * The last reply or message of `entryId`, where a line can stand. A copy can
 * end with a call's result, and one from before `fork_point` names no entry:
 * then the last one written before the copy was made.
 */
function rowOf(
  messages: readonly Message[],
  entryId: string | undefined,
  madeAt: number,
): string | null {
  let before: string | null = null
  for (let at = messages.length - 1; at >= 0; at--) {
    const { id, role, createdAt } = messages[at]
    if (role !== 'user' && role !== 'assistant') continue
    if (entryId && belongsToEntry(id, entryId)) return id
    if (createdAt < madeAt) before ??= id
  }
  return before
}

/** Where `chat` was copied from; `null` for one that is no fork. */
export function originalOf(
  chat: Fork & Pick<Conversation, 'messages'>,
  known: readonly Fork[],
): ForkLinks['original'] {
  const id = chat.forkedFrom
  if (!isFork(chat) || !id) return null
  const folder = known.find((c) => c.id === id)?.workingDir
  return {
    id,
    sameFolder: Boolean(folder) && folder === chat.workingDir,
    under: rowOf(chat.messages, chat.forkPoint?.entry_id, chat.createdAt),
  }
}

/** The rows of `chat` that copies in `known` were made at, as pairs. */
export function copiesOf(
  chat: Pick<Conversation, 'id' | 'messages'>,
  known: readonly Fork[],
): [string, string[]][] {
  const under = new Map<string, string[]>()
  const copies = known.filter((c) => isFork(c) && c.forkedFrom === chat.id)
  copies.sort((a, b) => a.createdAt - b.createdAt)
  for (const copy of copies) {
    const entry = copy.forkPoint?.source_entry_id
    const row = rowOf(chat.messages, entry, copy.createdAt)
    if (row) under.set(row, [...(under.get(row) ?? []), copy.id])
  }
  return [...under]
}
