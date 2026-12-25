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
  'noProject',
  'projectId',
  'modelOptions',
  'sessionMetadata',
] as const satisfies readonly (keyof Conversation)[]
const STORE = 'files'

export interface HeldMessage {
  chatId: string
  text: string
  choices: Partial<Pick<Conversation, (typeof CHOICES)[number]>>
  /** It is the chat's draft again, which has changed since, maybe. */
  returned?: true
}

/* Which chats have a message held, whether or not the browser stores it. */

let held: Set<string> | null = null
const listeners = new Set<() => void>()

function heldChats(): Set<string> {
  if (held) return held
  held = new Set()
  try {
    for (const key of Object.keys(sessionStorage))
      if (key.startsWith(KEY)) held.add(key.slice(KEY.length))
  } catch {
    // nothing was held then
  }
  return held
}

export function isMessageHeld(chatId: string): boolean {
  return heldChats().has(chatId)
}

export function onHeldMessages(listener: () => void): () => void {
  listeners.add(listener)
  return () => listeners.delete(listener)
}

function changed(): void {
  for (const listener of listeners) listener()
}

export function holdMessage(
  chat: Conversation,
  text: string,
  attachments: readonly Attachment[],
): void {
  heldChats().add(chat.id)
  changed()
  const choices = Object.fromEntries(CHOICES.map((key) => [key, chat[key]]))
  try {
    sessionStorage.setItem(
      KEY + chat.id,
      JSON.stringify({ text, choices, at: Date.now() }),
    )
  } catch {
    return
  }
  if (attachments.length > 0) holdFiles(chat.id, attachments)
}

/** The files of a message that is its chat's draft again, as they are now. */
export function holdFiles(
  chatId: string,
  attachments: readonly Attachment[],
): void {
  void files('readwrite', (store) => store.put([...attachments], chatId)).catch(
    () => undefined,
  )
}

/**
 * The chat did not start and has no session: the message is its draft again.
 * It stays held, because nothing else brings such a chat back.
 */
export function returnMessage(chatId: string): void {
  mark(chatId, { returned: true })
}

/** The chat has its session now, which only waits for the setup script. */
export function holdOn(chatId: string): void {
  mark(chatId, { started: true })
}

function mark(
  chatId: string,
  as: { started: true } | { returned: true },
): void {
  try {
    const stored = sessionStorage.getItem(KEY + chatId)
    if (stored)
      sessionStorage.setItem(
        KEY + chatId,
        JSON.stringify({ ...JSON.parse(stored), ...as }),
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
  if (!heldChats().delete(chatId)) return
  changed()
  try {
    sessionStorage.removeItem(KEY + chatId)
  } catch {
    // nothing was held then
  }
  void files('readwrite', (store) => store.delete(chatId)).catch(
    () => undefined,
  )
}

/**
 * What has not been sent, oldest first; empty in the ordinary case. Those of
 * chats without a session, or with `started` those that have one, where only
 * a reload leaves a message behind (`takeHeldMessage`).
 */
export function heldMessages(started = false): HeldMessage[] {
  try {
    return Object.keys(sessionStorage)
      .filter((key) => key.startsWith(KEY))
      .map((key) => ({
        ...JSON.parse(sessionStorage.getItem(key) ?? '{}'),
        chatId: key.slice(KEY.length),
      }))
      .filter(
        (held) =>
          typeof held.text === 'string' && Boolean(held.started) === started,
      )
      .sort((a, b) => a.at - b.at)
      .map(({ chatId, text, choices, returned }) => ({
        chatId,
        text,
        choices,
        ...(returned ? { returned } : {}),
      }))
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
