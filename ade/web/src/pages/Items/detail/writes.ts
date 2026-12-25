import { useSyncExternalStore } from 'react'
import type { ItemAction, ItemAnswer } from '../types'
import type { Outcome } from './outcome'

/** A write that has ended, and what became of it. */
export interface Written {
  action: ItemAction
  extra: Record<string, unknown>
  /** The entry of the conversation it was about. */
  about?: string
  before: ItemAnswer
  failure: unknown
  /** What the function answered. */
  said: unknown
  outcome: Outcome
  /** What is left to do once it is known to be done, such as the draft. */
  onDone?: () => void
}

interface Writes {
  busy: ItemAction | null
  last: Written | null
  /** No answer came, and nobody knows yet: kept until the item tells. */
  open: readonly Written[]
}

const NONE: Writes = { busy: null, last: null, open: [] }

// Not in a component: somebody who opens another item while a comment is on
// its way still learns what became of it.
const writes = new Map<string, Writes>()
const listeners = new Set<() => void>()

function change(key: string, next: Partial<Writes>): void {
  writes.set(key, { ...(writes.get(key) ?? NONE), ...next })
  for (const listener of listeners) listener()
}

const subscribe = (listener: () => void) => {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

/** `key` is `draftsKey` of the item. */
export function useWrites(key: string): Writes {
  return useSyncExternalStore(subscribe, () => writes.get(key) ?? NONE)
}

export const setLast = (key: string, last: Written | null) =>
  change(key, { last })

export const keepOpen = (key: string, one: Written) =>
  change(key, { open: [...(writes.get(key)?.open ?? []), one] })

export const dropOpen = (key: string, one: Written) =>
  change(key, {
    open: (writes.get(key)?.open ?? []).filter((other) => other !== one),
  })

/**
 * Runs one write of an item at a time: from any tab of it, and from any window
 * of this browser, since they share the drafts. `false` when another one is
 * still on its way; then nothing was done.
 */
export async function alone(
  key: string,
  action: ItemAction,
  work: () => Promise<void>,
): Promise<boolean> {
  if (writes.get(key)?.busy) return false
  change(key, { busy: action })
  try {
    // Only there on https and localhost.
    if (!navigator.locks) {
      await work()
      return true
    }
    return await navigator.locks.request(
      `iii::items ${key}`,
      { ifAvailable: true },
      async (lock) => {
        if (!lock) return false
        await work()
        return true
      },
    )
  } finally {
    change(key, { busy: null })
  }
}
