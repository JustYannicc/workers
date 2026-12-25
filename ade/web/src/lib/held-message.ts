/**
 * The first message of a new chat while its worktree is being made, so that a
 * reload in between brings it back, files and choices included. One entry for
 * each chat, for this tab only (`sessionStorage`): another tab must not offer
 * a message that this one is about to send. Files go to IndexedDB under the
 * chat's id.
 *
 * Everything here is best effort: without storage only a reload in the middle
 * of the wait loses the message.
 */
import { isChatStarting } from '@/lib/chat-start'
import type { Attachment, Conversation } from '@/types/chat'

const KEY = 'iii-starting-chat:'
/** What the person chose for the chat before it had a session to keep it. */
const CHOICES = [
  'title',
  'titleManual',
  'model',
  'thinkingLevel',
  'speed',
  'harness',
  'agentProfile',
  'systemPrompt',
  'skills',
  'memoryBank',
  'workingDir',
  'keepFolder',
  'ownWorktree',
  'noProject',
  'projectId',
] as const satisfies readonly (keyof Conversation)[]
const STORE = 'files'

export interface HeldMessage {
  chatId: string
  text: string
  choices: Partial<Pick<Conversation, (typeof CHOICES)[number]>>
}

export function holdMessage(
  chat: Conversation,
  text: string,
  attachments: readonly Attachment[],
): void {
  const choices = Object.fromEntries(CHOICES.map((key) => [key, chat[key]]))
  try {
    sessionStorage.setItem(
      KEY + chat.id,
      JSON.stringify({ text, choices, at: Date.now() }),
    )
  } catch {
    return
  }
  if (attachments.length > 0)
    void files('readwrite', (store) =>
      store.put([...attachments], chat.id),
    ).catch(() => undefined)
}

/** The chat has its session now, which only waits for the setup script. */
export function holdOn(chatId: string): void {
  try {
    const held = sessionStorage.getItem(KEY + chatId)
    if (held)
      sessionStorage.setItem(
        KEY + chatId,
        JSON.stringify({ ...JSON.parse(held), started: true }),
      )
  } catch {
    // Without it only a reload in the middle of the wait loses the message.
  }
}

/**
 * The message a reload kept from going out, once, for a chat that has its
 * session already; null when there is none.
 */
export async function takeHeldMessage(
  chatId: string,
): Promise<{ text: string; attachments: Attachment[] } | null> {
  if (isChatStarting(chatId)) return null
  let text: unknown
  try {
    const held = JSON.parse(sessionStorage.getItem(KEY + chatId) ?? 'null')
    if (!held?.started) return null
    text = held.text
  } catch {
    return null
  }
  const attachments = await heldFiles(chatId)
  releaseMessage(chatId)
  return typeof text === 'string' ? { text, attachments } : null
}

/** The message is sent, or back in the composer. */
export function releaseMessage(chatId: string): void {
  try {
    if (sessionStorage.getItem(KEY + chatId) === null) return
    sessionStorage.removeItem(KEY + chatId)
  } catch {
    // nothing was held then
  }
  void files('readwrite', (store) => store.delete(chatId)).catch(
    () => undefined,
  )
}

/** What a reload interrupted before it had a session, oldest first; empty in
    the ordinary case. */
export function heldMessages(): HeldMessage[] {
  try {
    return Object.keys(sessionStorage)
      .filter((key) => key.startsWith(KEY))
      .map((key) => ({
        ...JSON.parse(sessionStorage.getItem(key) ?? '{}'),
        chatId: key.slice(KEY.length),
      }))
      .filter((held) => typeof held.text === 'string' && !held.started)
      .sort((a, b) => a.at - b.at)
      .map(({ chatId, text, choices }) => ({ chatId, text, choices }))
  } catch {
    return []
  }
}

/** The files held with `chatId`'s message. */
export async function heldFiles(chatId: string): Promise<Attachment[]> {
  try {
    const found = await files<Attachment[] | undefined>('readonly', (store) =>
      store.get(chatId),
    )
    return found ?? []
  } catch {
    return []
  }
}

async function files<T>(
  mode: IDBTransactionMode,
  use: (store: IDBObjectStore) => IDBRequest,
): Promise<T> {
  const database = await new Promise<IDBDatabase>((resolve, reject) => {
    const request = indexedDB.open('iii-starting-chats', 1)
    request.onupgradeneeded = () => request.result.createObjectStore(STORE)
    request.onsuccess = () => resolve(request.result)
    request.onerror = () => reject(request.error)
    request.onblocked = () => reject(new Error('blocked'))
  })
  try {
    return await new Promise<T>((resolve, reject) => {
      const request = use(database.transaction(STORE, mode).objectStore(STORE))
      request.onsuccess = () => resolve(request.result as T)
      request.onerror = () => reject(request.error)
    })
  } finally {
    database.close()
  }
}
