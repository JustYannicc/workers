import { Plus, Star } from '@iii-workers/icons'
import { type KeyboardEvent, useRef } from 'react'
import { IconButton } from '@/components/ui/IconButton'
import type { HarnessEntry } from '@/lib/harnesses'
import { cn } from '@/lib/utils'
import { HarnessMark } from '../HarnessMark'
import { FAVORITES_TAB } from './picker-list'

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
  addDisabled?: boolean
  /** A phone: the tabs are a row above the models. */
  horizontal?: boolean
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
  addDisabled,
  horizontal = false,
}: HarnessRailProps) {
  const railRef = useRef<HTMLDivElement>(null)
  const tabs = [FAVORITES_TAB, ...harnesses.map((entry) => entry.id)]

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return
    const [forward, backward] = horizontal
      ? ['ArrowRight', 'ArrowLeft']
      : ['ArrowDown', 'ArrowUp']
    const at = Math.max(0, tabs.indexOf(selected))
    const next =
      event.key === forward
        ? (at + 1) % tabs.length
        : event.key === backward
          ? (at - 1 + tabs.length) % tabs.length
          : event.key === 'Home'
            ? 0
            : event.key === 'End'
              ? tabs.length - 1
              : null
    if (next === null && (horizontal || event.key !== 'ArrowRight')) return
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
        size={horizontal ? 'touch' : 'lg'}
        aria-selected={id === selected}
        aria-controls="model-picker-list"
        // While a search shows no tab, the first one takes the focus.
        tabIndex={id === (selected || FAVORITES_TAB) ? 0 : -1}
        data-rail-tab={id}
        onClick={(event) => {
          onSelect(id)
          // A mouse goes on to the models, so typing has to search them.
          if (event.detail > 0 && !horizontal) onLeave()
        }}
      >
        <span className={cn('flex', reason && 'opacity-50')}>{mark}</span>
      </IconButton>
      {id === selected ? (
        <span
          aria-hidden
          className={cn(
            'pointer-events-none absolute rounded-full bg-primary',
            horizontal
              ? 'inset-x-2 -bottom-1 h-0.75'
              : 'inset-y-2 -right-1 w-0.75',
          )}
        />
      ) : null}
    </span>
  )

  return (
    <div
      className={cn(
        'flex shrink-0 items-center border-edge',
        horizontal ? 'border-b px-2' : 'w-11 flex-col border-r',
      )}
    >
      <div
        ref={railRef}
        role="tablist"
        aria-label="Harnesses"
        aria-orientation={horizontal ? 'horizontal' : 'vertical'}
        onKeyDown={onKeyDown}
        className={cn(
          'flex min-h-0 min-w-0 flex-1 gap-1 overscroll-contain px-1 py-1.5 [scrollbar-width:none]',
          horizontal ? 'overflow-x-auto' : 'flex-col overflow-y-auto',
        )}
      >
        {tab(
          FAVORITES_TAB,
          'Favorites',
          null,
          <Star aria-hidden className="size-4" />,
        )}
        <span
          aria-hidden
          className={cn(
            'border-edge',
            horizontal ? 'my-1 border-r' : 'mx-1 border-b',
          )}
        />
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
            disabled={addDisabled}
            onClick={onAddProvider}
          >
            <Plus aria-hidden className="size-4" />
          </IconButton>
        </div>
      ) : null}
    </div>
  )
}
