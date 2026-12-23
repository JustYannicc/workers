import { Star } from '@iii-workers/icons'
import { type RefObject, useLayoutEffect, useRef } from 'react'
import { IconButton } from '@/components/ui/IconButton'
import { cn } from '@/lib/utils'

interface FavoriteStarProps {
  /** The model's name, for the button's label. */
  label: string
  starred: boolean
  /** Shown without a hover: the keyboard is on this row. */
  active?: boolean
  /** A 44px face for a finger. */
  touch?: boolean
  disabled?: boolean
  onToggle: (button: HTMLButtonElement) => void
}

/**
 * The star at the end of a model's row (a `group/model-row`). It is a button
 * of its own beside the row's: starring never picks the model. An unstarred
 * one shows on the row's hover, under the keyboard, and always on touch.
 */
export function FavoriteStar({
  label,
  starred,
  active,
  touch,
  disabled,
  onToggle,
}: FavoriteStarProps) {
  return (
    <span
      className={cn(
        'flex shrink-0 transition-opacity duration-100',
        !starred &&
          !active &&
          !touch &&
          'opacity-0 group-hover/model-row:opacity-100 has-focus-visible:opacity-100 pointer-coarse:opacity-100',
      )}
    >
      <IconButton
        label={
          starred
            ? `Remove ${label} from favorites`
            : `Add ${label} to favorites`
        }
        tooltip={starred ? 'Remove from favorites' : 'Add to favorites'}
        size={touch ? 'touch' : 'xs'}
        // The label says which way it goes, so it is not a pressed toggle too.
        data-model-star={starred ? 'on' : 'off'}
        disabled={disabled}
        onClick={(event) => onToggle(event.currentTarget)}
      >
        <Star
          aria-hidden
          className={cn('size-4', starred ? 'text-warn' : 'text-ink-ghost')}
        />
      </IconButton>
    </span>
  )
}

/**
 * Starring a model adds a row to the favorites above the catalog. `hold`
 * notes where a row is on screen, and the next render scrolls the list so it
 * is still there. (The list turns the browser's own scroll anchoring off:
 * it does nothing at the top of a list, and would count twice elsewhere.)
 */
export function useHeldRow(listRef: RefObject<HTMLElement | null>) {
  const held = useRef<{ row: Element; top: number } | null>(null)
  useLayoutEffect(() => {
    const was = held.current
    held.current = null
    if (!was?.row.isConnected || !listRef.current) return
    listRef.current.scrollTop += was.row.getBoundingClientRect().top - was.top
  })
  return (row: Element) => {
    held.current = { row, top: row.getBoundingClientRect().top }
  }
}
