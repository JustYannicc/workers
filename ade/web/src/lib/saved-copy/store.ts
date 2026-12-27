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
  /** The chat list aside. */
  chats: 10,
  /** One value, as JSON. */
  valueLength: 256 * 1024,
  totalLength: 4 * 1024 * 1024,
  ageMs: 30 * 24 * 60 * 60_000,
  /** Ids of deleted chats that are remembered. */
  deleted: 500,
}

interface IndexRecord {
  key: string
  savedAt: number
  length: number
}

export interface Saved<T> {
  value: T
  savedAt: number
}

export interface SavedCopy {
  readList<T extends SavedRow>(): Promise<Saved<T[]> | null>
  readChat<T>(sessionId: string): Promise<Saved<T> | null>
  /** `value` as of `savedAt`; an older one never replaces a newer one. */
  writeList(rows: readonly SavedRow[], savedAt: number): Promise<void>
  writeChat(sessionId: string, value: unknown, savedAt: number): Promise<void>
  /** Chats the engine no longer has: gone now, and not to be written again. */
  deleteChats(sessionIds: readonly string[], at: number): Promise<void>
}

export interface SavedRow {
  session_id: string
}

const LIST_KEY = 'list'
const CHAT = 'chat:'
const DELETED = 'deleted:'
const chatKey = (sessionId: string) => `${CHAT}${sessionId}`
const deletedKey = (sessionId: string) => `${DELETED}${sessionId}`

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

  const read = <T>(key: string) =>
    run<Saved<T> | null>('readonly', null, async (stores) => {
      if (!(await own(stores))) return null
      const [record, value] = await Promise.all([
        answer<IndexRecord | undefined>(stores.index.get(key)),
        answer<T | undefined>(stores.values.get(key)),
      ])
      if (!record || value === undefined) return null
      if (!current(record)) return null
      return { value, savedAt: record.savedAt }
    })

  /** `value` sees what is there, and gives nothing to save nothing. */
  const write = (
    key: string,
    savedAt: number,
    value: (records: readonly IndexRecord[]) => unknown,
  ) =>
    run('readwrite', undefined, async (stores) => {
      await claim(stores)
      const records: IndexRecord[] = await answer(stores.index.getAll())
      const before = records.find((record) => record.key === key)
      if (before && current(before) && before.savedAt > savedAt) return
      const next = value(records)
      if (next === undefined) return
      const length = JSON.stringify(next).length
      const others = records.filter((record) => record.key !== key)
      const record: IndexRecord = { key, savedAt, length }
      // Too long to keep: better none than one that is out of date.
      const keep = withinLimits(
        length > SAVED_COPY_LIMITS.valueLength ? others : [...others, record],
      )
      if (keep.has(key)) {
        stores.values.put(next, key)
        stores.index.put(record)
      }
      for (const { key: old } of records) {
        if (keep.has(old)) continue
        stores.values.delete(old)
        stores.index.delete(old)
      }
    })

  return {
    readList: () => read(LIST_KEY),
    readChat: (sessionId) => read(chatKey(sessionId)),
    writeList: (rows, savedAt) =>
      write(LIST_KEY, savedAt, (records) => {
        const there = new Set(records.map((record) => record.key))
        return rows.filter((row) => !there.has(deletedKey(row.session_id)))
      }),
    writeChat: (sessionId, value, savedAt) =>
      write(chatKey(sessionId), savedAt, (records) =>
        records.some((record) => record.key === deletedKey(sessionId))
          ? undefined
          : value,
      ),
    deleteChats: (sessionIds, at) =>
      run('readwrite', undefined, async (stores) => {
        await claim(stores)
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
            length: 0,
          } satisfies IndexRecord)
        }
      }),
  }
}

/** Not too old, and not from the future: that clock was wrong. */
function current({ savedAt }: IndexRecord): boolean {
  const age = Date.now() - savedAt
  return age >= 0 && age <= SAVED_COPY_LIMITS.ageMs
}

/** The keys that stay: the chat list first, then the newest, up to each limit. */
function withinLimits(records: readonly IndexRecord[]): ReadonlySet<string> {
  const keep = new Set<string>()
  let chats = 0
  let deleted = 0
  let total = 0
  const first = (record: IndexRecord) => (record.key === LIST_KEY ? 0 : 1)
  for (const record of [...records].sort(
    (a, b) => first(a) - first(b) || b.savedAt - a.savedAt,
  )) {
    if (!current(record)) continue
    if (record.key.startsWith(DELETED)) {
      if (deleted >= SAVED_COPY_LIMITS.deleted) continue
      deleted += 1
    } else {
      if (record.key.startsWith(CHAT)) {
        if (chats >= SAVED_COPY_LIMITS.chats) continue
        chats += 1
      }
      if (total + record.length > SAVED_COPY_LIMITS.totalLength) continue
      total += record.length
    }
    keep.add(record.key)
  }
  return keep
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
