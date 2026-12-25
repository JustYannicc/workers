/**
 * Prompts put aside for later, each with its files, in this browser.
 *
 * They lie in IndexedDB, which has room for the files as they are, and every
 * change is one transaction: an entry is taken by one tab, never by two, and a
 * stash is confirmed only once it is on the disk. Nothing is ever thrown away
 * to make room.
 *
 * The database keeps its version for good: raised, an older page that is
 * still open could not read it any more. What changes is `v` of an entry. One
 * that a newer page wrote is listed, and otherwise left alone.
 */
import { useEffect, useSyncExternalStore } from 'react'
import { errText } from '@/lib/errors'

export const MAX_STASHED = 100
const VERSION = 1
const NAME = 'iii-prompt-stash'
const STORE = 'entries'

export interface StashedFile {
  name: string
  type: string
  /** Where its chip sits in the words. */
  offset?: number
  data: Blob
}

export interface StashedPrompt {
  v: number
  id: string
  at: number
  text: string
  files: StashedFile[]
}

/** What the list knows; `readable` is false for one of a newer page. */
export interface StashRow {
  id: string
  at: number
  text: string
  files: { name: string; type: string }[]
  readable: boolean
}

export type StashList =
  | { state: 'reading'; rows: readonly StashRow[] }
  | { state: 'ready'; rows: readonly StashRow[] }
  /** The browser keeps nothing here (a private window, say). */
  | { state: 'refused'; rows: readonly StashRow[]; reason: string }

export class StashFullError extends Error {
  constructor() {
    super(`The stash is full: ${MAX_STASHED} prompts. Restore or delete one.`)
  }
}

/** Resolves once it is stored; until then the words are the composer's. */
export async function stashPrompt(
  text: string,
  files: StashedFile[],
): Promise<void> {
  const entry: StashedPrompt = {
    v: VERSION,
    id: crypto.randomUUID(),
    at: Date.now(),
    text,
    files,
  }
  await change((store, fail) => {
    const count = store.count()
    count.onsuccess = () => {
      if (count.result >= MAX_STASHED) fail(new StashFullError())
      else store.add(entry)
    }
  })
}

/** Take one out; null when it is gone: restored or deleted in another tab. */
export async function takeStashed(id: string): Promise<StashedPrompt | null> {
  let taken: StashedPrompt | null = null
  await change((store) => {
    const found = store.get(id)
    found.onsuccess = () => {
      const entry = found.result as StashedPrompt | undefined
      if (!entry || entry.v > VERSION) return
      taken = entry
      store.delete(id)
    }
  })
  return taken
}

/** Back where it was, for a deletion that is undone or a restore that failed. */
export function putBackStashed(entry: StashedPrompt): Promise<void> {
  return change((store) => void store.put(entry))
}

/* ── the list ───────────────────────────────────────────────────────── */

let list: StashList = { state: 'reading', rows: [] }
const listeners = new Set<() => void>()
/** Tells the other tabs; they read again. */
let channel: BroadcastChannel | undefined

function show(next: StashList): void {
  list = next
  for (const listener of listeners) listener()
}

// Reads can overlap; only the one begun last counts.
let reads = 0
async function read(): Promise<void> {
  const mine = ++reads
  try {
    const entries = await inStore<StashedPrompt[]>(
      'readonly',
      (store, done) => {
        const all = store.getAll()
        all.onsuccess = () => done(all.result)
      },
    )
    if (mine !== reads) return
    const rows = entries.map(rowOf).sort((a, b) => b.at - a.at)
    show({ state: 'ready', rows })
  } catch (err) {
    if (mine === reads)
      show({ state: 'refused', rows: [], reason: errText(err) })
  }
}

function rowOf(entry: StashedPrompt): StashRow {
  const readable = entry.v <= VERSION
  return {
    id: entry.id,
    at: entry.at,
    text: readable ? entry.text : '',
    files: readable
      ? entry.files.map(({ name, type }) => ({ name, type }))
      : [],
    readable,
  }
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener)
  if (listeners.size === 1 && typeof BroadcastChannel !== 'undefined') {
    channel = new BroadcastChannel(NAME)
    channel.onmessage = () => void read()
  }
  return () => {
    listeners.delete(listener)
    if (listeners.size > 0) return
    channel?.close()
    channel = undefined
  }
}

const current = () => list

export function usePromptStash(): StashList {
  const shown = useSyncExternalStore(subscribe, current, current)
  useEffect(() => void read(), [])
  return shown
}

/* ── the database ───────────────────────────────────────────────────── */

async function change(
  work: (store: IDBObjectStore, fail: (why: Error) => void) => void,
): Promise<void> {
  await inStore<void>('readwrite', (store, _done, fail) => work(store, fail))
  channel?.postMessage('changed')
  await read()
}

/** Resolves when the transaction is through, with what `done` was given. */
async function inStore<T>(
  mode: IDBTransactionMode,
  work: (
    store: IDBObjectStore,
    done: (result: T) => void,
    fail: (why: Error) => void,
  ) => void,
): Promise<T> {
  const database = await open()
  try {
    return await new Promise<T>((resolve, reject) => {
      // On the disk before the composer lets go of it.
      const transaction = database.transaction(STORE, mode, {
        durability: 'strict',
      })
      let result: T
      let reason: Error | null = null
      transaction.oncomplete = () => resolve(result)
      transaction.onabort = () =>
        reject(reason ?? transaction.error ?? new Error('it was interrupted'))
      work(
        transaction.objectStore(STORE),
        (value) => {
          result = value
        },
        (why) => {
          reason = why
          transaction.abort()
        },
      )
    })
  } finally {
    database.close()
  }
}

function open(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    if (typeof indexedDB === 'undefined')
      return reject(new Error('this browser keeps nothing here'))
    const request = indexedDB.open(NAME, 1)
    request.onupgradeneeded = () =>
      request.result.createObjectStore(STORE, { keyPath: 'id' })
    request.onsuccess = () => resolve(request.result)
    request.onerror = () => reject(request.error)
  })
}
