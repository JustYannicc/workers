import { useState } from 'react'
import type { ItemKind } from '../types'
import { defaultView, type View } from './view'

const lastKey = (kind: ItemKind) => `iii-items:1:${kind}:last`

function readLast(kind: ItemKind): View {
  try {
    const raw = localStorage.getItem(lastKey(kind))
    return raw === null ? defaultView(kind) : JSON.parse(raw)
  } catch {
    return defaultView(kind)
  }
}

/** The last filters, in this browser. The saved views are the server's. */
export function useKeptView(kind: ItemKind) {
  const [view, setView] = useState(() => readLast(kind))
  return [
    view,
    (next: View) => {
      setView(next)
      try {
        localStorage.setItem(lastKey(kind), JSON.stringify(next))
      } catch {
        // Full or blocked: then the next start has the usual filters.
      }
    },
  ] as const
}
