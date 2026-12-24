/**
 * The first message of a new chat while its worktree is being made, so that a
 * reload in between brings it back, files included. The text and the chat's
 * id are this tab's (`sessionStorage`): another tab must not offer a message
 * that this one is about to send. Files go to IndexedDB under that id.
 *
 * Everything here is best effort: without storage only a reload in the middle
 * of the wait loses the message.
 */
import type { Attachment } from '@/types/chat'

const KEY = 'iii-starting-chat'
const STORE = 'files'

export interface HeldMessage {
  chatId: string
  text: string
}

export function holdMessage(
  held: HeldMessage,
  attachments: readonly Attachment[],
): void {
  try {
    sessionStorage.setItem(KEY, JSON.stringify(held))
  } catch {
    return
  }
  if (attachments.length > 0)
    void files('readwrite', (store) =>
      store.put([...attachments], held.chatId),
    ).catch(() => undefined)
}

/** The message is sent, or back in the composer. */
export function releaseMessage(chatId: string): void {
  if (heldMessage()?.chatId !== chatId) return
  try {
    sessionStorage.removeItem(KEY)
  } catch {
    // nothing was held then
  }
  void files('readwrite', (store) => store.delete(chatId)).catch(
    () => undefined,
  )
}

/** What a reload interrupted; null in the ordinary case. */
export function heldMessage(): HeldMessage | null {
  try {
    const held = JSON.parse(sessionStorage.getItem(KEY) ?? 'null')
    return typeof held?.chatId === 'string' && typeof held.text === 'string'
      ? { chatId: held.chatId, text: held.text }
      : null
  } catch {
    return null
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
