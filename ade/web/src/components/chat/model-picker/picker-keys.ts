import type { KeyboardEvent } from 'react'
import type { ModelRowData, WalkableRow } from './picker-list'

/** Rows the number keys reach. */
export const NUMBERED_ROWS = 9

/**
 * The picker's keys. The caret stays in the search while they are used: Up,
 * Down, Home and End walk the rows, Enter takes one, Left at the start and Right at the end
 * of what is typed go to the columns beside, ⌘1 to ⌘9 pick a row.
 */
export function pickerKeys({
  query,
  rows,
  active,
  numbered,
  onMove,
  onActivate,
  onType,
  onPickNumber,
  onClear,
  onLeft,
  onRight,
}: {
  query: string
  /** The rows the arrows walk. */
  rows: WalkableRow[]
  active: WalkableRow | undefined
  numbered: ModelRowData[]
  onMove: (key: string | null) => void
  onActivate: (row: WalkableRow) => void
  /** A letter typed on a star or a button: it belongs to the search. */
  onType: () => void
  onPickNumber: (row: ModelRowData) => void
  onClear: () => void
  /** Whether there was a column to go to; if not the caret moves. */
  onLeft: () => boolean
  onRight: () => boolean
}) {
  const take = (event: KeyboardEvent) => {
    event.preventDefault()
    event.stopPropagation()
  }
  const walk = (key: string) => {
    const at = active ? rows.findIndex((row) => row.key === active.key) : -1
    const next =
      key === 'ArrowDown'
        ? rows[(at + 1) % rows.length]
        : rows.at(at <= 0 ? -1 : at - 1)
    onMove(next?.key ?? null)
  }
  return {
    /** From anywhere in the picker. */
    panel: (event: KeyboardEvent) => {
      const letter = event.key.length === 1 && event.key !== ' '
      const bare = !event.metaKey && !event.ctrlKey && !event.altKey
      if (letter && bare && !(event.target instanceof HTMLInputElement)) {
        // Not prevented: the search has the focus by the time it is inserted.
        event.stopPropagation()
        onType()
        return
      }
      const arrow = event.key === 'ArrowDown' || event.key === 'ArrowUp'
      // From a star or a button too, and not for the phone's effort slider.
      if (arrow && bare && !(event.target instanceof HTMLInputElement)) {
        take(event)
        onType()
        walk(event.key)
        return
      }
      const mod = event.metaKey !== event.ctrlKey
      if (!mod || event.altKey || event.shiftKey) return
      if (!/^[1-9]$/.test(event.key)) return
      // Also with no such row: the browser would change its tab instead.
      take(event)
      const row = numbered[Number(event.key) - 1]
      if (row && !event.repeat) onPickNumber(row)
    },
    search: (event: KeyboardEvent<HTMLInputElement>) => {
      if (event.nativeEvent.isComposing) return
      if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey)
        return
      const { selectionStart, selectionEnd } = event.currentTarget
      switch (event.key) {
        case 'Escape':
          // With something typed it clears that; the next one closes.
          if (query === '') return
          onClear()
          break
        case 'Enter':
          if (active) onActivate(active)
          break
        case 'ArrowDown':
        case 'ArrowUp':
          walk(event.key)
          break
        case 'Home':
          onMove(rows[0]?.key ?? null)
          break
        case 'End':
          onMove(rows.at(-1)?.key ?? null)
          break
        case 'ArrowLeft':
          if (selectionEnd !== 0 || !onLeft()) return
          break
        case 'ArrowRight':
          if (selectionStart !== query.length || !onRight()) return
          break
        default:
          return
      }
      take(event)
    },
  }
}
