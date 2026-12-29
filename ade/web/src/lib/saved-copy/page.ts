/**
 * What a worker's page showed last, kept in this browser so that the page has
 * something to show right after a reload. The same copy as the chats': the
 * same engine check, the same switch in the settings.
 *
 * A page names each answer it wants kept (`keep` of `useWorkerLive`); nothing
 * is kept by itself. Secrets with a known shape are masked in every text.
 */
import type { PageCopy } from '@/types/injectable-ui'
import { savedCopyToShow, writeSavedCopy } from './current'
import { MASK, maskedOrNothing } from './mask'
import type { SavedCopy } from './store'

/** Several lists of one page ask at the same moment. */
const SHARED_MS = 2_000
/** Events can change a list many times a second. */
const WRITE_MS = 1_000

let asked: { at: number; copy: Promise<SavedCopy | null> } | null = null

function copyToShow(): Promise<SavedCopy | null> {
  if (!asked || Date.now() - asked.at > SHARED_MS)
    asked = { at: Date.now(), copy: savedCopyToShow() }
  return asked.copy
}

const NOTHING = Symbol('not to be kept')

/** `value` with its secrets masked; `NOTHING` when they can't be told. */
function maskedValue(value: unknown, name = ''): unknown {
  if (typeof value === 'string') {
    const text = maskedOrNothing(value)
    if (text === undefined) return NOTHING
    // A field can say by its name that it holds one.
    return maskedOrNothing(`${name}=${value}`) === `${name}=${text}`
      ? text
      : MASK
  }
  if (Array.isArray(value)) {
    const items = value.map((item) => maskedValue(item, name))
    return items.includes(NOTHING) ? NOTHING : items
  }
  if (value && typeof value === 'object') {
    const kept: Record<string, unknown> = {}
    for (const [key, item] of Object.entries(value)) {
      const masked = maskedValue(item, key)
      if (masked === NOTHING) return NOTHING
      kept[key] = masked
    }
    return kept
  }
  return value
}

/** The copy for the page script at `path`, e.g. `cron/page.js`. */
export function pageCopyOf(path: string): PageCopy {
  const waiting = new Map<string, ReturnType<typeof setTimeout>>()
  const nameOf = (key: string) => `${path}:${key}`
  const drop = (key: string) => {
    clearTimeout(waiting.get(key))
    waiting.delete(key)
  }
  const forget = (key: string) => {
    drop(key)
    void writeSavedCopy((copy) => copy.deletePage(nameOf(key)))
  }
  return {
    read: async (key) => (await copyToShow())?.readPage(nameOf(key)) ?? null,
    write(key, value, savedAt) {
      drop(key)
      waiting.set(
        key,
        setTimeout(() => {
          waiting.delete(key)
          const kept = maskedValue(value)
          if (kept === NOTHING) return forget(key)
          void writeSavedCopy((copy) =>
            copy.writePage(nameOf(key), kept, savedAt),
          )
        }, WRITE_MS),
      )
    },
    forget,
  }
}

/** Tests: a page that was just opened. */
export function resetPageCopyForTests(): void {
  asked = null
}
