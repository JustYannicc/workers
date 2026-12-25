/**
 * `/usage-limits`: which accounts exist is read once for the tab, so that the
 * menu knows where the command makes sense; the figures are read again each
 * time somebody opens them. Reading costs nothing and starts no agent.
 */
import { useEffect, useState, useSyncExternalStore } from 'react'
import {
  type AccountFamily,
  familyOf,
  readFamilies,
  readUsageNow,
} from '@/lib/account-limits'
import { useChatCapabilities } from '@/lib/chat-capabilities'
import { getIiiClient } from '@/lib/iii-client'

let families: readonly AccountFamily[] = []
let reading: Promise<void> | null = null
const listeners = new Set<() => void>()

function set(next: readonly AccountFamily[]): void {
  families = next
  for (const listener of listeners) listener()
}

function readOnce(): Promise<void> {
  reading ??= getIiiClient()
    .then(readFamilies)
    .then(set, () => {
      // The next chat that opens asks again.
      reading = null
    })
  return reading
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}
const getFamilies = () => families

export interface OpenUsageLimits {
  family: AccountFamily
  /** When it was opened or last read: what the times are worded against. */
  now: number
  reading: boolean
}

/** `runsOn`: the harness of a chat, or the provider in iii's own loop. */
export function useUsageLimits(
  runsOn: string | null | undefined,
  enabled = true,
): {
  /** What is on screen; null while it is closed. */
  shown: OpenUsageLimits | null
  /** Null where nobody knows any limits: the command isn't offered there. */
  open: (() => void) | null
  close: () => void
} {
  const caps = useChatCapabilities(enabled)
  useEffect(() => {
    if (enabled && caps.accounts) void readOnce()
  }, [enabled, caps.accounts])
  const all = useSyncExternalStore(subscribe, getFamilies, getFamilies)
  const family = enabled && caps.accounts ? familyOf(all, runsOn) : null
  const [state, setState] = useState<{
    id: string
    now: number
    reading: boolean
  } | null>(null)

  const open = family
    ? () => {
        const { id } = family
        setState({ id, now: Date.now(), reading: true })
        const read = async () => {
          const fresh = await readUsageNow(await getIiiClient(), family)
          set(families.map((old) => (old.id === id ? fresh : old)))
        }
        // Failed, the figures of before stay, with their age beside them.
        void read()
          .catch(() => {})
          .then(() =>
            setState((now) =>
              now?.id === id ? { id, now: Date.now(), reading: false } : now,
            ),
          )
      }
    : null
  // Another model or harness was picked: those limits are not this chat's.
  const shown = state && family?.id === state.id ? { ...state, family } : null
  return { shown, open, close: () => setState(null) }
}

/** Tests: forget everything. */
export function resetUsageLimitsForTests(): void {
  reading = null
  set([])
}
