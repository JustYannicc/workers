import { useSyncExternalStore } from 'react'
import { type ForkRequest, forkChat } from '@/lib/backend/fork-chat'
import { newMessageId } from '@/lib/session-id'

/**
 * The forks this tab is making. A chat's view can go while its copy is being
 * made (another chat is opened, a phone's menu closes), so what runs is known
 * here and not there.
 *
 * The words behind `/fork` have a place of their own until the copy has them:
 * the composer's draft is the person's to go on writing in. They outlive a
 * reload together with the request's key, so asking again after one answers
 * the same copy.
 */
interface Run {
  reply: string
  made: Promise<string>
}
const runs = new Map<string, Map<string, Run>>()
const listeners = new Set<() => void>()
const NONE: readonly string[] = []
const replies = new Map<string, readonly string[]>()

function changed(chat: string): void {
  const now = [...(runs.get(chat)?.values() ?? [])].map((run) => run.reply)
  if (now.length > 0) replies.set(chat, now)
  else replies.delete(chat)
  for (const listener of [...listeners]) listener()
}

/** The replies of `chat` a copy is being made of right now. */
export function useForking(chat: string): readonly string[] {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    () => replies.get(chat) ?? NONE,
    () => NONE,
  )
}

export interface Unanswered {
  key: string
  words: string
  /** The words are back in the composer: only the key still counts. */
  shown?: true
}

const slot = (chat: string) => `iii.fork.${chat}`

/** What a `/fork` of `chat` that nobody answered yet had to say. */
export function unansweredFork(chat: string): Unanswered | null {
  try {
    const kept = JSON.parse(sessionStorage.getItem(slot(chat)) ?? 'null')
    return typeof kept?.key === 'string' && typeof kept.words === 'string'
      ? kept
      : null
  } catch {
    return null
  }
}

function keep(chat: string, unanswered: Unanswered | null): void {
  try {
    if (unanswered) {
      sessionStorage.setItem(slot(chat), JSON.stringify(unanswered))
    } else sessionStorage.removeItem(slot(chat))
  } catch {
    // Private windows: the words are kept as long as the page is.
  }
}

/** Whether a `/fork` of `chat` is being made in this tab. */
export function isForkingFromHere(chat: string): boolean {
  return [...(runs.get(chat)?.keys() ?? [])].some((of) => of.startsWith('/'))
}

/** The words are back in the composer. */
export function wordsShown(chat: string): void {
  const kept = unansweredFork(chat)
  if (kept) keep(chat, { ...kept, shown: true })
}

/**
 * Forks `chat` at `entryId`, or at its last finished reply with `words` for
 * the copy's composer. The same again, while it runs, is the same fork.
 * `reply` is where the page says that it runs.
 */
export function startFork(
  chat: string,
  { entryId, words = '', reply }: ForkRequest & { reply: string },
): Promise<string> {
  const of = entryId ?? `/${words}`
  const same = runs.get(chat)?.get(of)
  if (same) return same.made
  const before = entryId ? null : unansweredFork(chat)
  const key = before?.words === words ? before.key : newMessageId()
  if (!entryId && words) keep(chat, { key, words })
  const made = forkChat(chat, { entryId, words, key }).then((copy) => {
    if (!entryId && words) keep(chat, null)
    return copy
  })
  const running = runs.get(chat) ?? new Map<string, Run>()
  running.set(of, { reply, made })
  runs.set(chat, running)
  changed(chat)
  const over = () => {
    running.delete(of)
    changed(chat)
  }
  made.then(over, over)
  return made
}

/** Tests: every one starts with none running. */
export function forgetForksForTests(): void {
  runs.clear()
  replies.clear()
}
