import { Check } from '@iii-workers/icons'
import {
  type KeyboardEvent,
  type ReactNode,
  type RefObject,
  useEffect,
} from 'react'
import { Pressable } from '@/components/ui/Pressable'
import { formatBinding } from '@/lib/keybindings/bindings'
import { cn } from '@/lib/utils'
import type { ReasoningEffortOption, ThinkingLevel } from '@/types/chat'
import { effortStopLabel } from '../ReasoningEffortSlider'
import { CYCLE_EFFORT_BINDING } from '../reasoning-efforts'

/** `Xhigh`, or `Default (Medium)` where the catalog says what Default is. */
const levelName = ({ effort, label }: ReasoningEffortOption) =>
  label?.replace(/\p{L}+/gu, effortStopLabel) ?? effortStopLabel(effort)

/** Put the focus on the level in use, else the first one; false without levels. */
export function focusEffortLevel(column: HTMLElement | null): boolean {
  const level =
    column?.querySelector<HTMLElement>('[role="radio"][aria-checked="true"]') ??
    column?.querySelector<HTMLElement>('[role="radio"]:not(:disabled)')
  level?.focus()
  return level != null
}

export const CHECKING = 'Checking whether this chat fits the model…'

interface EffortColumnProps {
  columnRef: RefObject<HTMLDivElement | null>
  /** The levels the model offers; fewer than two = fixed. */
  options: ReasoningEffortOption[]
  value: ThinkingLevel
  /** Whether a model is chosen at all. */
  hasModel: boolean
  onChange: (next: ThinkingLevel) => void
  /** Left goes back to the models. */
  onLeave: () => void
  /** Enter on a level: it is chosen, and the picker is done. */
  onDone: () => void
  /** The picked model is being checked; its levels come next. */
  checking?: boolean
  disabled?: boolean
  /** Under the levels: the speed switch. */
  children?: ReactNode
}

/**
 * The picker's right column: how hard the chosen model thinks, one level per
 * row. Up and Down choose as they move, the way radio buttons do; Left goes
 * back to the models. The column keeps its width when a model has no levels.
 */
export function EffortColumn({
  columnRef,
  options,
  value,
  hasModel,
  onChange,
  onLeave,
  onDone,
  checking,
  disabled,
  children,
}: EffortColumnProps) {
  const levels = options.length > 1 ? options : []
  const usable = levels.filter((option) => !option.disabled)

  // A chat may take the picked model first and its effort a moment later: the
  // focus goes along with the check mark.
  useEffect(() => {
    const column = columnRef.current
    const focused = document.activeElement?.getAttribute('data-effort-level')
    if (
      focused &&
      focused !== value &&
      column?.contains(document.activeElement)
    )
      focusEffortLevel(column)
  }, [columnRef, value])

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return
    if (event.key === 'ArrowLeft') {
      event.preventDefault()
      event.stopPropagation()
      onLeave()
      return
    }
    const row = (event.target as HTMLElement).closest('[data-effort-level]')
    if (!row) return
    if (event.key === 'Enter') {
      event.preventDefault()
      event.stopPropagation()
      onDone()
      return
    }
    const at = usable.findIndex(
      (option) => option.effort === row.getAttribute('data-effort-level'),
    )
    const next =
      event.key === 'ArrowDown'
        ? usable[(at + 1) % usable.length]
        : event.key === 'ArrowUp'
          ? usable[(at - 1 + usable.length) % usable.length]
          : event.key === 'Home'
            ? usable[0]
            : event.key === 'End'
              ? usable.at(-1)
              : undefined
    if (!next) return
    event.preventDefault()
    event.stopPropagation()
    onChange(next.effort)
    columnRef.current
      ?.querySelector<HTMLElement>(
        `[data-effort-level="${CSS.escape(next.effort)}"]`,
      )
      ?.focus()
  }

  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: the arrow keys of the radios and the speed switch inside it
    <div
      ref={columnRef}
      onKeyDown={onKeyDown}
      data-effort-column
      className="flex w-40 shrink-0 flex-col border-l border-edge"
    >
      <h3
        id="model-picker-effort"
        title={`${formatBinding(CYCLE_EFFORT_BINDING).join('')} steps through the levels in the chat`}
        className="flex h-11 shrink-0 items-center px-3 text-xs font-medium text-ink-faint"
      >
        Reasoning effort
      </h3>
      <div className="flex min-h-0 flex-1 flex-col overflow-y-auto overscroll-contain px-1.5 pb-1.5">
        {checking ? (
          <p role="status" className="px-2 py-1 text-ink-faint">
            {CHECKING}
          </p>
        ) : levels.length > 0 ? (
          <div
            role="radiogroup"
            aria-labelledby="model-picker-effort"
            className="flex flex-col gap-0.5"
          >
            {levels.map((option) => {
              const checked = option.effort === value
              return (
                <Pressable
                  key={option.effort}
                  role="radio"
                  aria-checked={checked}
                  tabIndex={checked ? 0 : -1}
                  data-effort-level={option.effort}
                  title={option.description}
                  disabled={disabled || option.disabled}
                  onClick={() => onChange(option.effort)}
                  className={cn(
                    'flex h-9 w-full shrink-0 items-center rounded-md px-2 text-left disabled:opacity-40',
                    checked
                      ? 'bg-surface-selected hover:bg-surface-active'
                      : 'hover:bg-surface-hover',
                  )}
                >
                  <span className="min-w-0 flex-1 truncate">
                    {levelName(option)}
                  </span>
                  {checked ? (
                    <Check aria-hidden className="size-4 shrink-0" />
                  ) : null}
                </Pressable>
              )
            })}
          </div>
        ) : (
          <p className="px-2 py-1 text-ink-faint">
            {hasModel ? 'Fixed for this model' : 'Choose a model to adjust'}
          </p>
        )}
      </div>
      {children}
    </div>
  )
}
