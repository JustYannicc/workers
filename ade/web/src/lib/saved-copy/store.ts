/**
 * What this browser keeps of an engine's chats, so that opening the ADE shows
 * the last screen before the engine has answered.
 *
 * It is a copy to look at, never a source: callers show it as saved, act on
 * nothing in it, and drop it once the engine has answered.
 *
 * - The database holds one engine's data. Opened for another engine, it is
 *   emptied first, so a different engine behind the same address never shows
 *   the old one's chats.
 * - A chat that was deleted leaves its id behind, so another tab that still
 *   holds the chat can't write it back.
 * - Nothing here rejects. Where the browser stores nothing (a private window,
 *   a full disk, blocked storage) there is no copy, and the ADE opens as it
 *   does without one.
 */

const DATABASE = 'iii-ade-saved-copy'
const VERSION = 1
/** One small record per saved value: what the limits are checked against. */
const INDEX = 'index'
const VALUES = 'values'
const ENGINE_KEY = 'engine'

export const SAVED_COPY_LIMITS = {
  /** The list, and each chat, as JSON. */
  length: 256 * 1024,
  /** The chats that were on screen last. */
  chats: 10,
  ageMs: 30 * 24 * 60 * 60_000,
  /** What was said, and what a page showed, is kept for less long. */
  chatAgeMs: 7 * 24 * 60 * 60_000,
  /** One answer a worker's page showed, as JSON, and how many there are. */
  pageLength: 64 * 1024,
  pages: 40,
  /** Ids of deleted chats that are remembered. */
  deleted: 500,
}

interface IndexRecord {
  key: string
  savedAt: number
}

export interface Saved<T> {
  value: T
  savedAt: number
}

export interface SavedCopy {
  readList<T extends SavedRow>(): Promise<Saved<T[]> | null>
  /** `value` as of `savedAt`; an older one never replaces a newer one. `false`
   *  when the browser could not store it. */
  writeList(rows: readonly SavedRow[], savedAt: number): Promise<boolean>
  readChat<T>(sessionId: string): Promise<Saved<T[]> | null>
  /** The end of a chat, oldest message first; the oldest go when it is long.
   * `false` when the chat isn't in the saved list, so it may be gone. */
  writeChat(
    sessionId: string,
    messages: readonly unknown[],
    savedAt: number,
  ): Promise<boolean>
  /** Chats the engine no longer has: gone now, and not to be written again.
   *  Another engine's copy is left alone, unless this one's id is not known
   *  yet (`''`). */
  deleteChats(sessionIds: readonly string[], at: number): Promise<void>
  /** What a worker's page showed under `name`. */
  readPage(name: string): Promise<Saved<unknown> | null>
  /** `savedAt` is when its read began: neither an older answer nor one from
   *  before a deletion is kept. One that is too long is not kept, nor is the
   *  one before it. */
  writePage(name: string, value: unknown, savedAt: number): Promise<boolean>
  /** Refused by a read that began `at`. */
  deletePage(name: string, at: number): Promise<boolean>
}

export interface SavedRow {
  session_id: string
}

const LIST_KEY = 'list'
const DELETED = 'deleted:'
const deletedKey = (sessionId: string) => `${DELETED}${sessionId}`
const CHAT = 'chat:'
const chatKey = (sessionId: string) => `${CHAT}${sessionId}`
const PAGE = 'page:'
const pageKey = (name: string) => `${PAGE}${name}`
/** A page's answer that was refused: another tab may still hold it. */
const REFUSED = 'refused:'
const refusedKey = (name: string) => `${REFUSED}${name}`

function openDatabase(
  factory: IDBFactory,
  onClosed: () => void,
): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = factory.open(DATABASE, VERSION)
    request.onupgradeneeded = () => {
      const names = request.result.objectStoreNames
      if (!names.contains(INDEX))
        request.result.createObjectStore(INDEX, { keyPath: 'key' })
      if (!names.contains(VALUES)) request.result.createObjectStore(VALUES)
    }
    request.onsuccess = () => {
      // A tab with a newer version, or one that forgets the copy, must not
      // wait for this one.
      request.result.onversionchange = () => {
        request.result.close()
        onClosed()
      }
      resolve(request.result)
    }
    request.onerror = () => reject(request.error)
    request.onblocked = () => reject(new Error('saved copy is blocked'))
  })
}

const answer = <T>(request: IDBRequest<T>): Promise<T> =>
  new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result)
    request.onerror = () => reject(request.error)
  })

interface Stores {
  index: IDBObjectStore
  values: IDBObjectStore
}

function browserFactory(): IDBFactory | undefined {
  try {
    return globalThis.indexedDB ?? undefined
  } catch {
    // Reading the property itself throws where storage is blocked.
    return undefined
  }
}

export function openSavedCopy(
  engine: string,
  factory: IDBFactory | undefined = browserFactory(),
): SavedCopy {
  let database: Promise<IDBDatabase> | null = null

  /** One transaction over both stores; `fallback` when it can't be done. */
  async function run<T>(
    mode: IDBTransactionMode,
    fallback: T,
    work: (stores: Stores) => Promise<T>,
  ): Promise<T> {
    if (!factory) return fallback
    try {
      database ??= openDatabase(factory, () => {
        database = null
      })
      const transaction = (await database).transaction([INDEX, VALUES], mode)
      const done = new Promise<void>((resolve, reject) => {
        transaction.oncomplete = () => resolve()
        transaction.onabort = () => reject(transaction.error)
      })
      // `work` may fail first; its error is the one that is handled below.
      done.catch(() => {})
      const result = await work({
        index: transaction.objectStore(INDEX),
        values: transaction.objectStore(VALUES),
      })
      await done
      return result
    } catch {
      database?.then((broken) => broken.close()).catch(() => {})
      database = null
      return fallback
    }
  }

  /** Whose copy it is. Another engine's is emptied before the first write. */
  async function own({ values }: Stores): Promise<boolean> {
    return (await answer(values.get(ENGINE_KEY))) === engine
  }
  async function claim(stores: Stores): Promise<void> {
    if (await own(stores)) return
    stores.index.clear()
    stores.values.clear()
    stores.values.put(engine, ENGINE_KEY)
  }

  return {
    readList: <T extends SavedRow>() =>
      run<Saved<T[]> | null>('readonly', null, async (stores) => {
        if (!(await own(stores))) return null
        const [record, value] = await Promise.all([
          answer<IndexRecord | undefined>(stores.index.get(LIST_KEY)),
          answer<T[] | undefined>(stores.values.get(LIST_KEY)),
        ])
        if (!record || !value || !current(record)) return null
        return { value, savedAt: record.savedAt }
      }),
    writeList: (rows, savedAt) =>
      run('readwrite', false, async (stores) => {
        await claim(stores)
        const records: IndexRecord[] = await answer(stores.index.getAll())
        const before = records.find((record) => record.key === LIST_KEY)
        if (before && current(before) && before.savedAt > savedAt) return true
        const gone = remembered(records)
        for (const { key } of records) {
          if (key.startsWith(DELETED) && !gone.has(key))
            stores.index.delete(key)
        }
        const kept = rows.filter((row) => !gone.has(deletedKey(row.session_id)))
        // What the engine no longer lists was deleted or archived elsewhere.
        await keepChats(
          stores,
          records,
          new Set(kept.map((row) => chatKey(row.session_id))),
        )
        // Too long to keep: better none than one that is out of date.
        if (JSON.stringify(kept).length > SAVED_COPY_LIMITS.length) {
          stores.values.delete(LIST_KEY)
          stores.index.delete(LIST_KEY)
          return true
        }
        stores.values.put(kept, LIST_KEY)
        stores.index.put({ key: LIST_KEY, savedAt } satisfies IndexRecord)
        return true
      }),
    readChat: <T>(sessionId: string) =>
      run<Saved<T[]> | null>('readonly', null, async (stores) => {
        if (!(await own(stores))) return null
        const key = chatKey(sessionId)
        const [record, value] = await Promise.all([
          answer<IndexRecord | undefined>(stores.index.get(key)),
          answer<T[] | undefined>(stores.values.get(key)),
        ])
        if (!record || !value || !current(record)) return null
        return { value, savedAt: record.savedAt }
      }),
    writeChat: (sessionId, messages, savedAt) =>
      run('readwrite', false, async (stores) => {
        if (!(await own(stores))) return false
        const rows = await answer<SavedRow[] | undefined>(
          stores.values.get(LIST_KEY),
        )
        if (!rows?.some((row) => row.session_id === sessionId)) return false
        const records: IndexRecord[] = await answer(stores.index.getAll())
        const key = chatKey(sessionId)
        const before = records.find((record) => record.key === key)
        if (before && current(before) && before.savedAt > savedAt) return true
        const kept = lastThatFit(messages)
        const others = records.filter((record) => record.key !== key)
        if (kept.length) {
          const record: IndexRecord = { key, savedAt }
          stores.values.put(kept, key)
          stores.index.put(record)
          others.push(record)
        }
        await keepChats(stores, others)
        return true
      }),
    deleteChats: (sessionIds, at) =>
      run('readwrite', undefined, async (stores) => {
        const owner = await answer(stores.values.get(ENGINE_KEY))
        if (owner && engine && owner !== engine) return
        if (!owner) {
          // Nothing is saved yet, and nobody knows whose it would be.
          if (!engine) return
          // Another tab may be about to save a list that still has the chat.
          await claim(stores)
        }
        const gone = new Set(sessionIds)
        const rows = await answer<SavedRow[] | undefined>(
          stores.values.get(LIST_KEY),
        )
        if (rows?.some((row) => gone.has(row.session_id)))
          stores.values.put(
            rows.filter((row) => !gone.has(row.session_id)),
            LIST_KEY,
          )
        for (const sessionId of gone) {
          stores.values.delete(chatKey(sessionId))
          stores.index.delete(chatKey(sessionId))
          stores.index.put({
            key: deletedKey(sessionId),
            savedAt: at,
          } satisfies IndexRecord)
        }
      }),
    readPage: (name) =>
      run<Saved<unknown> | null>('readonly', null, async (stores) => {
        if (!(await own(stores))) return null
        const key = pageKey(name)
        const [record, value] = await Promise.all([
          answer<IndexRecord | undefined>(stores.index.get(key)),
          answer<unknown>(stores.values.get(key)),
        ])
        if (!record || value === undefined || !current(record)) return null
        return { value, savedAt: record.savedAt }
      }),
    writePage: (name, value, savedAt) =>
      run('readwrite', false, async (stores) => {
        await claim(stores)
        const records: IndexRecord[] = await answer(stores.index.getAll())
        const keys = [pageKey(name), refusedKey(name)]
        const isOld = records.some(
          (record) =>
            keys.includes(record.key) &&
            current(record) &&
            (record.savedAt > savedAt ||
              (record.savedAt === savedAt && record.key === refusedKey(name))),
        )
        if (isOld) return true
        stores.index.delete(refusedKey(name))
        if (
          (JSON.stringify(value) ?? '').length > SAVED_COPY_LIMITS.pageLength
        ) {
          stores.values.delete(pageKey(name))
          stores.index.delete(pageKey(name))
          return true
        }
        stores.values.put(value, pageKey(name))
        keepNewest(
          stores,
          records.filter(
            ({ key }) => key.startsWith(PAGE) && key !== pageKey(name),
          ),
          { key: pageKey(name), savedAt },
        )
        return true
      }),
    deletePage: (name, at) =>
      run('readwrite', false, async (stores) => {
        const owner = await answer(stores.values.get(ENGINE_KEY))
        if (owner && owner !== engine) return true
        // Nothing is saved yet, but another tab may be about to.
        if (!owner) await claim(stores)
        const records: IndexRecord[] = await answer(stores.index.getAll())
        const isNewer = (record: IndexRecord) =>
          current(record) && record.savedAt > at
        const page = records.find(({ key }) => key === pageKey(name))
        if (page && isNewer(page)) return true
        stores.values.delete(pageKey(name))
        stores.index.delete(pageKey(name))
        const marks = records.filter(({ key }) => key.startsWith(REFUSED))
        const before = marks.find(({ key }) => key === refusedKey(name))
        if (before && isNewer(before)) return true
        keepNewest(
          stores,
          marks.filter((mark) => mark !== before),
          { key: refusedKey(name), savedAt: at },
        )
        return true
      }),
  }
}

/** Not too old, and not from the future: that clock was wrong. */
function current({ key, savedAt }: IndexRecord): boolean {
  const age = Date.now() - savedAt
  const { ageMs, chatAgeMs } = SAVED_COPY_LIMITS
  const isShort = key.startsWith(CHAT) || key.startsWith(PAGE)
  return age >= 0 && age <= (isShort ? chatAgeMs : ageMs)
}

/** Of `records` of one kind and `added`, the newest up to the limit. */
function keepNewest(
  stores: Stores,
  records: readonly IndexRecord[],
  added: IndexRecord,
): void {
  stores.index.put(added)
  const all = [added, ...records].sort((a, b) => b.savedAt - a.savedAt)
  for (const [n, record] of all.entries()) {
    if (current(record) && n < SAVED_COPY_LIMITS.pages) continue
    stores.index.delete(record.key)
    stores.values.delete(record.key)
  }
}

/** The marks of deleted chats that stay: the newest, up to the limit. */
function remembered(records: readonly IndexRecord[]): ReadonlySet<string> {
  return new Set(
    records
      .filter((record) => record.key.startsWith(DELETED) && current(record))
      .sort((a, b) => b.savedAt - a.savedAt)
      .slice(0, SAVED_COPY_LIMITS.deleted)
      .map((record) => record.key),
  )
}

/** As many of the last messages as may be kept of one chat. */
function lastThatFit(messages: readonly unknown[]): unknown[] {
  let length = 2
  let from = messages.length
  while (from > 0) {
    length += JSON.stringify(messages[from - 1]).length + 1
    if (length > SAVED_COPY_LIMITS.length) break
    from--
  }
  return messages.slice(from)
}

/**
 * Keep the chats of `records` that were saved last, of those `listed` when it
 * is given. The text of any other chat goes, also one whose record is gone.
 */
async function keepChats(
  stores: Stores,
  records: readonly IndexRecord[],
  listed?: ReadonlySet<string>,
): Promise<void> {
  const chats = records.filter((record) => record.key.startsWith(CHAT))
  const kept = new Set(
    chats
      .filter((record) => current(record) && (listed?.has(record.key) ?? true))
      .sort((a, b) => b.savedAt - a.savedAt)
      .slice(0, SAVED_COPY_LIMITS.chats)
      .map((record) => record.key),
  )
  const keys = await answer(stores.values.getAllKeys())
  for (const key of new Set([...keys, ...chats.map((chat) => chat.key)])) {
    if (typeof key !== 'string' || !key.startsWith(CHAT) || kept.has(key))
      continue
    stores.values.delete(key)
    stores.index.delete(key)
  }
}

/** Delete everything that was saved: the switch is off, or nobody is signed in. */
export function forgetSavedCopy(
  factory: IDBFactory | undefined = browserFactory(),
): Promise<void> {
  return new Promise((resolve) => {
    try {
      if (!factory) return resolve()
      const request = factory.deleteDatabase(DATABASE)
      request.onsuccess = () => resolve()
      request.onerror = () => resolve()
      // Another tab still has it open; it closes on `versionchange`, and the
      // browser deletes it then.
      request.onblocked = () => resolve()
    } catch {
      resolve()
    }
  })
}
