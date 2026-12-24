import { ChevronRight } from '@iii-workers/icons'
import { Pressable } from '@/components/ui/Pressable'
import { cn } from '@/lib/utils'
import type { PickerRow } from './picker-list'

/** The last row of a harness's list: its older models, folded away. */
export function OlderRow({
  row,
  active,
  touch,
  onToggle,
  onActive,
}: {
  row: Extract<PickerRow, { kind: 'older' }>
  active: boolean
  touch: boolean
  onToggle: (byPointer: boolean) => void
  onActive: () => void
}) {
  return (
    <Pressable
      id={`model-option-${row.key}`}
      data-model-row={row.key}
      aria-expanded={row.open}
      onClick={(event) => onToggle(event.detail > 0)}
      onMouseEnter={onActive}
      className={cn(
        'flex w-full shrink-0 items-center gap-2.5 rounded-md px-2 text-left text-ink-faint',
        touch ? 'min-h-11' : 'h-9',
        active && 'bg-surface-hover text-ink',
      )}
    >
      <ChevronRight
        aria-hidden
        className={cn('size-4 shrink-0', row.open && 'rotate-90')}
      />
      <span className="flex-1">Older models</span>
      <span className="tabular-nums">{row.count}</span>
    </Pressable>
  )
}
