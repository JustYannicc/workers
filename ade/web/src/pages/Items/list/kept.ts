import { useState } from 'react'
import type { ItemKind } from '../types'
import { defaultView, type View } from './view'

/**
 * The last filters and the saved views. In this browser for now; the server
 * is to keep them (P19), and only this file will know.
 */

export interface SavedView {
  id: string
  name: string
  view: View
}

const lastKey = (kind: ItemKind) => `iii-items:1:${kind}:last`
const savedKey = (kind: ItemKind) => `iii-items:1:${kind}:saved`

function read<Value>(key: string, otherwise: Value): Value {
  try {
    const raw = localStorage.getItem(key)
    return raw === null ? otherwise : JSON.parse(raw)
  } catch {
    return otherwise
  }
}

/** False when the browser doesn't keep it. */
function write(key: string, value: unknown): boolean {
  try {
    localStorage.setItem(key, JSON.stringify(value))
    return true
  } catch {
    return false
  }
}

export function useKeptView(kind: ItemKind) {
  const [view, setView] = useState(() => read(lastKey(kind), defaultView(kind)))
  return [
    view,
    (next: View) => {
      setView(next)
      write(lastKey(kind), next)
    },
  ] as const
}

export const readSavedViews = (kind: ItemKind) =>
  read<SavedView[]>(savedKey(kind), [])

export const writeSavedViews = (kind: ItemKind, views: readonly SavedView[]) =>
  write(savedKey(kind), views)
