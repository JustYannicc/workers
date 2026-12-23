import { Plus, Star } from '@iii-workers/icons'
import { type KeyboardEvent, useRef } from 'react'
import { IconButton } from '@/components/ui/IconButton'
import type { HarnessEntry } from '@/lib/harnesses'
import { cn } from '@/lib/utils'
import { HarnessMark } from './HarnessMark'

/** The rail's first tab; harness ids never start with a colon. */
export const FAVORITES_TAB = ':favorites'

interface HarnessRailProps {
  harnesses: HarnessEntry[]
  /** The tab on screen: a harness id, or `FAVORITES_TAB`. */
  selected: string
  onSelect: (tab: string) => void
  /** Why a harness's models can't be picked now; null when they can. */
  reasonFor: (entry: HarnessEntry) => string | null
  /** Right leaves the rail for the search beside it. */
  onLeave: () => void
  onAddProvider?: () => void
}

/**
 * The picker's left column: the favorites, then every harness by its mark.
 * One tab stop: Up, Down, Home and End walk it and show each tab at once,
 * Right goes to the models. A harness that can't take the chat still opens,
 * so its models can be looked at; the tooltip and the list say why.
 */
export function HarnessRail({
  harnesses,
  selected,
  onSelect,
  reasonFor,
  onLeave,
  onAddProvider,
}: HarnessRailProps) {
  const railRef = useRef<HTMLDivElement>(null)
  const tabs = [FAVORITES_TAB, ...harnesses.map((entry) => entry.id)]

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return
    const at = Math.max(0, tabs.indexOf(selected))
    const next =
      event.key === 'ArrowDown'
        ? (at + 1) % tabs.length
        : event.key === 'ArrowUp'
          ? (at - 1 + tabs.length) % tabs.length
          : event.key === 'Home'
            ? 0
            : event.key === 'End'
              ? tabs.length - 1
              : null
    if (next === null && event.key !== 'ArrowRight') return
    event.preventDefault()
    event.stopPropagation()
    if (next === null) {
      onLeave()
      return
    }
    onSelect(tabs[next])
    railRef.current
      ?.querySelector<HTMLElement>(
        `[data-rail-tab="${CSS.escape(tabs[next])}"]`,
      )
      ?.focus()
  }

  const tab = (
    id: string,
    label: string,
    reason: string | null,
    mark: React.ReactNode,
  ) => (
    <span key={id} className="relative flex shrink-0">
      <IconButton
        role="tab"
        label={label}
        aria-description={reason ?? undefined}
        tooltip={reason ? `${label}: ${reason}` : label}
        tooltipSide="left"
        size="lg"
        aria-selected={id === selected}
        aria-controls="model-picker-list"
        tabIndex={id === selected ? 0 : -1}
        data-rail-tab={id}
        onClick={() => onSelect(id)}
      >
        <span className={cn('flex', reason && 'opacity-50')}>{mark}</span>
      </IconButton>
      {id === selected ? (
        <span
          aria-hidden
          className="pointer-events-none absolute inset-y-2 -right-1 w-0.75 rounded-full bg-primary"
        />
      ) : null}
    </span>
  )

  return (
    <div className="flex w-11 shrink-0 flex-col items-center border-r border-edge">
      <div
        ref={railRef}
        role="tablist"
        aria-label="Harnesses"
        aria-orientation="vertical"
        onKeyDown={onKeyDown}
        className="flex min-h-0 flex-1 flex-col gap-1 overflow-y-auto overscroll-contain px-1 py-1.5 [scrollbar-width:none]"
      >
        {tab(
          FAVORITES_TAB,
          'Favorites',
          null,
          <Star aria-hidden className="size-4" />,
        )}
        <span aria-hidden className="mx-1 border-b border-edge" />
        {harnesses.map((entry) =>
          tab(
            entry.id,
            entry.name,
            reasonFor(entry),
            <HarnessMark harness={entry} />,
          ),
        )}
      </div>
      {onAddProvider ? (
        <div className="shrink-0 py-1.5">
          <IconButton
            label="Add a provider"
            tooltipSide="left"
            size="lg"
            onClick={onAddProvider}
          >
            <Plus aria-hidden className="size-4" />
          </IconButton>
        </div>
      ) : null}
    </div>
  )
}
