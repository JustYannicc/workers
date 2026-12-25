/** The cite whose source somebody wants to see, for the chat it is in. */

import { useSyncExternalStore } from 'react'
import type { Cite } from './cite'

export interface CiteReveal {
  id: number
  sessionId: string
  cite: Cite
  /** The request that brings its message on screen (`lib/trace-links`). */
  focusId: number | null
}

let current: CiteReveal | null = null
let nextId = 1
const listeners = new Set<() => void>()
const emit = () => {
  for (const listener of [...listeners]) listener()
}

export function requestCiteReveal(request: Omit<CiteReveal, 'id'>): void {
  current = { ...request, id: nextId++ }
  emit()
}

export function clearCiteReveal(id: number): void {
  if (current?.id !== id) return
  current = null
  emit()
}

export function useCiteReveal(sessionId: string): CiteReveal | null {
  const reveal = useSyncExternalStore(
    (listener) => {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    () => current,
    () => null,
  )
  return reveal?.sessionId === sessionId ? reveal : null
}
