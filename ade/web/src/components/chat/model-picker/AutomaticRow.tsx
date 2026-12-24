import { Pressable } from '@/components/ui/Pressable'
import { cn } from '@/lib/utils'
import type { PickerRow } from './picker-list'

/** Above the models: the choice that stores none, selected while there is none. */
export function AutomaticRow({
  row,
  selected,
  active,
  disabled,
  touch,
  onPick,
  onActive,
}: {
  row: Extract<PickerRow, { kind: 'automatic' }>
  selected: boolean
  active: boolean
  disabled?: boolean
  touch: boolean
  onPick: () => void
  onActive: () => void
}) {
  return (
    <Pressable
      id={`model-option-${row.key}`}
      data-model-option={row.key}
      data-model-row={row.key}
      disabled={disabled}
      aria-pressed={selected}
      onClick={onPick}
      onMouseEnter={onActive}
      className={cn(
        'flex shrink-0 items-center rounded-md px-2 text-left',
        touch ? 'min-h-11' : 'h-9',
        selected
          ? active
            ? 'bg-surface-active'
            : 'bg-surface-selected'
          : active && 'bg-surface-hover',
      )}
    >
      <span className="truncate">{row.label}</span>
    </Pressable>
  )
}
