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
    const fields: [string, unknown][] = []
    for (const [key, item] of Object.entries(value)) {
      const kept =
        maskedOrNothing(key) === key ? maskedValue(item, key) : NOTHING
      if (kept === NOTHING) return NOTHING
      fields.push([key, kept])
    }
    return Object.fromEntries(fields)
  }
  return value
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
 *  that was typed, a search word for example, so only its hash is stored. */
async function nameOf(path: string, key: string): Promise<string | null> {
  // Only a page over https, or on this machine, has it.
  if (!globalThis.crypto?.subtle) return null
  const bytes = new TextEncoder().encode(JSON.stringify([path, key]))
  const hash = await crypto.subtle.digest('SHA-256', bytes)
  return [...new Uint8Array(hash)]
    .map((byte) => byte.toString(16).padStart(2, '0'))
    .join('')
}

/** The copy for the page script at `path`, e.g. `cron/page.js`. */
export function pageCopyOf(path: string): PageCopy {
  const timers = new Map<string, ReturnType<typeof setTimeout>>()
  /** The last thing that was asked for a key: only that is done. */
  const last = new Map<string, symbol>()
  const begin = (key: string) => {
    clearTimeout(timers.get(key))
    timers.delete(key)
    const turn = Symbol(key)
    last.set(key, turn)
    return () => last.get(key) === turn
  }
  const store = async (
    key: string,
    isLast: () => boolean,
    change: (copy: SavedCopy, name: string) => Promise<boolean>,
  ) => {
    const name = await nameOf(path, key)
    if (name === null) return
    await writeSavedCopy(async (copy) => isLast() && change(copy, name))
  }
  const forget = (key: string) =>
    void store(key, begin(key), (copy, name) => copy.deletePage(name))
  return {
    async read(key) {
      const name = await nameOf(path, key)
      if (name === null) return null
      return (await copyToShow())?.readPage(name) ?? null
    },
    write(key, value, savedAt) {
      const isLast = begin(key)
      timers.set(
        key,
        setTimeout(() => {
          const kept = keepable(value)
          if (kept === NOTHING) return forget(key)
          void store(key, isLast, (copy, name) =>
            copy.writePage(name, kept, savedAt),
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
