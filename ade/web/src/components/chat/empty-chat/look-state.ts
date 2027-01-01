import { memo, useLayoutEffect, useSyncExternalStore } from 'react'
import { usePart } from '@/hooks/use-part-choices'
import { useWorkerLook, type WorkerLookState } from '@/hooks/use-worker-look'
import { emptyChatMark, emptyChats } from '@/lib/empty-chat'
import type { EmptyChatProps } from '@/types/injectable-ui'

type Look = WorkerLookState<EmptyChatProps>

const WAITING: Look = { is: 'waiting' }

let now: { of: string; look: Look } = { of: '', look: WAITING }
const listeners = new Set<() => void>()
const read = () => now
function subscribe(listener: () => void) {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

/**
 * Loads the worker's look that was chosen, once for the whole page: a look
 * stands above and below the message box and in every empty chat, and is there
 * or gone in all of them together. Mounted once, by `App`.
 */
export const EmptyChatLookLoader = memo(function EmptyChatLookLoader() {
  const { wanted } = usePart(emptyChats)
  const look = useWorkerLook<EmptyChatProps>(emptyChats, emptyChatMark)
  // Before the page is painted: nobody sees the look from before.
  useLayoutEffect(() => {
    now = { of: wanted, look }
    for (const listener of [...listeners]) listener()
  }, [wanted, look])
  return null
})

/** The worker's look for `wanted`, as far as it can be drawn. */
export function useEmptyChatLook(wanted: string): Look {
  const { of, look } = useSyncExternalStore(subscribe, read, read)
  return of === wanted ? look : WAITING
}
