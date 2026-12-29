/**
 * What a worker's page showed last, kept in this browser so that the page has
 * something to show right after a reload. The same copy as the chats': the
 * same engine check, the same switch in the settings.
 *
 * A page names each answer it wants kept (`keep` of `useWorkerLive`); nothing
 * is kept by itself. Secrets with a known shape are masked in every text.
 */
import type { PageCopy } from '@/types/injectable-ui'
import {
  isSavedCopyInDoubt,
  onSavedCopyInDoubt,
  savedCopyToShow,
  writeSavedCopy,
} from './current'
import { MASK, maskedOrNothing } from './mask'
import { isSavedCopyOn, onSavedCopyOff } from './setting'
import { SAVED_COPY_LIMITS, type SavedCopy } from './store'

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

/** Fields that hold a secret by their name, however short it is. */
const SECRET_FIELD =
  /(?:^|[_.-])(?:pin|otp|cvc|cvv|pass(?:word|code|phrase)|secret|token)$/i
/** Codes to sign in or pair with; not an exit code or a status. */
const CODE_FIELD =
  /^(?:(?:auth|login|sign_?in|pair|pairing|security|access|verification|one_?time)[_-]?)?code$/i

function holdsSecret(name: string, value: string): boolean {
  // `accessToken` like `access_token`.
  const field = name.replace(/([a-z0-9])([A-Z])/g, '$1_$2')
  return (
    (value !== '' && SECRET_FIELD.test(field)) ||
    (/^\d{4,8}$/.test(value) && CODE_FIELD.test(field))
  )
}

/** `value` with its secrets masked; `NOTHING` when they can't be told. */
function maskedValue(value: unknown, name = ''): unknown {
  // A text in the place of a number could break the page: then none of it.
  if (typeof value === 'number')
    return holdsSecret(name, String(value)) ? NOTHING : value
  if (typeof value === 'string') {
    if (holdsSecret(name, value)) return MASK
    const text = maskedOrNothing(value)
    if (text === undefined) return NOTHING
    // The mask knows more names than those above, by what they hold.
    return maskedOrNothing(`${name}=${value}`) === `${name}=${text}`
      ? text
      : MASK
  }
  if (Array.isArray(value)) {
    const items = value.map((item) => maskedValue(item, name))
    return items.includes(NOTHING) ? NOTHING : items
  }
  if (value && typeof value === 'object') {
    // A `Map` or a `Date` would come back as something else.
    const kind = Object.getPrototypeOf(value)
    if (kind !== null && kind !== Object.prototype) return NOTHING
    const fields: [string, unknown][] = []
    for (const [key, item] of Object.entries(value)) {
      const kept =
        maskedOrNothing(key) === key ? maskedValue(item, key) : NOTHING
      if (kept === NOTHING) return NOTHING
      fields.push([key, kept])
    }
    return Object.fromEntries(fields)
  }
  return value == null || typeof value === 'boolean' ? value : NOTHING
}

/** What may be kept of `value`. A long one is not even searched. */
function keepable(value: unknown): unknown {
  try {
    const length = JSON.stringify(value)?.length ?? Number.POSITIVE_INFINITY
    return length > SAVED_COPY_LIMITS.pageLength ? NOTHING : maskedValue(value)
  } catch {
    return NOTHING
  }
}

/** The name an answer is stored under. What it depends on can be something
 *  that was typed, a search word for example, so only its hash is stored. A
 *  new version of the script may expect another shape: it starts anew. */
async function nameOf(script: string, key: string): Promise<string | null> {
  // Only a page over https, or on this machine, has it.
  if (!globalThis.crypto?.subtle) return null
  const bytes = new TextEncoder().encode(JSON.stringify([script, key]))
  const hash = await crypto.subtle.digest('SHA-256', bytes)
  return [...new Uint8Array(hash)]
    .map((byte) => byte.toString(16).padStart(2, '0'))
    .join('')
}

/**
 * The copy for one version of a page's script, e.g. `cron/page.js@1f3a`.
 *
 * Another pane or tab may write and delete the same answer. So the store
 * decides what is newer, by when a read began, and nothing here has to know
 * about the others.
 */
export function pageCopyOf(script: string): PageCopy {
  const waiting = new Map<string, { value: unknown; savedAt: number }>()
  const change = async (
    key: string,
    what: (copy: SavedCopy, name: string) => Promise<boolean>,
  ) => {
    const name = await nameOf(script, key)
    if (name !== null) await writeSavedCopy((copy) => what(copy, name))
  }
  const forget = (key: string, at: number) => {
    waiting.delete(key)
    void change(key, (copy, name) => copy.deletePage(name, at))
  }
  return {
    async read(key) {
      const name = await nameOf(script, key)
      if (name === null) return null
      const saved = await (await copyToShow())?.readPage(name)
      // It may have come out meanwhile that another engine is connected.
      return saved && !isSavedCopyInDoubt() && isSavedCopyOn() ? saved : null
    },
    write(key, value, savedAt) {
      const isTimed = waiting.has(key)
      waiting.set(key, { value, savedAt })
      if (isTimed) return
      setTimeout(() => {
        const last = waiting.get(key)
        waiting.delete(key)
        if (!last) return
        const kept = keepable(last.value)
        if (kept === NOTHING) return forget(key, last.savedAt)
        void change(key, (copy, name) =>
          copy.writePage(name, kept, last.savedAt),
        )
      }, WRITE_MS)
    },
    forget,
    onGone(listener) {
      const offDoubt = onSavedCopyInDoubt(listener)
      const offSwitch = onSavedCopyOff(listener)
      return () => {
        offDoubt()
        offSwitch()
      }
    },
  }
}

/** Tests: a page that was just opened. */
export function resetPageCopyForTests(): void {
  asked = null
}
